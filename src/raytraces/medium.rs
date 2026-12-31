//! Freeze native archive, WAM-IPE and SAMI3 grids once per run. Continuous models
//! supply either a whole great circle or a geographic volume.
mod native;
pub(super) use native::supports_volume;
use native::{sami_density, wam_density};

use super::{Ground, Input, Section, SoilSource, Source};
use crate::geo::LatLon;
use crate::ionoconfig::{IonoConfig, ModelType, Val};
pub(super) use crate::ionomodel::supports_density as supports;
use crate::ionomodel::{self, iri, nequick, Drivers, Env};
use crate::wamipe;
use crate::wmm::WmmEpoch;
use hf_raytracers::{
    section_blend as interpolate, Control, DensitySource, DensityUnit, Geo, Medium, Provider,
    SectionStencil, Soil, Vec3, Volume, EARTH,
};
use rayon::prelude::*;
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const COLUMNS: usize = 1152;
const SPACING_KM: f64 = EARTH * TAU / COLUMNS as f64;
const TOP_KM: usize = 1000;
const HEIGHTS: usize = TOP_KM + 1; // One sample per km, including sea level.

type SectionDensity = SectionGrid<f64>;
type SectionField = SectionGrid<Vec3>;

struct SectionGrid<T> {
    up: Vec3,
    along: Vec3,
    columns: Vec<Vec<T>>,
}

pub(super) struct Atmosphere {
    pub(super) python: Option<super::python::Session>,
    table: Option<SectionField>,
    density: Arc<dyn Medium>,
    pub(super) native_axis: Option<[f64; 3]>,
    field: Arc<WmmEpoch>,
    absorption: QuietDRegion,
    ground: Ground,
    soil: SoilSource,
    note: String,
}

// Freeze time and solar activity with the density field. The engine samples
// the two D-layer crossings of each leg independently and averages their dB.
#[derive(Clone)]
struct QuietDRegion {
    subsolar: LatLon,
    r12: f64,
}

impl QuietDRegion {
    fn new(d: &Drivers, r12: f64) -> Self {
        Self {
            subsolar: crate::sun::subsolar_point(d.time),
            r12: r12.max(0.),
        }
    }

    fn configured(c: &IonoConfig, d: &Drivers, env: &Env) -> Self {
        let r12 = match c.model {
            ModelType::NeQuick2 => {
                let s = nequick::Settings::from_values(&c.values);
                ssn_from_flux(nequick::Model::new(&s, d, env).flux)
            }
            ModelType::Iri2026 => {
                let s = iri::Settings::from_values(&c.values);
                let jf = crate::ionoconfig::iri_switches(&c.values);
                if !jf[16] {
                    s.rz12_user
                } else if !jf[26] {
                    // Same inverse IG12(R12) relation as IRI's index reader.
                    247.29 - 17.96 * (178.0066 - s.ig12_user.min(178.0066)).sqrt()
                } else {
                    d.r12
                }
            }
            ModelType::Sami3 => {
                if let Some(saved) = snapshot_drivers(c) {
                    return Self::new(&saved, saved.r12);
                }
                d.r12
            }
            _ => d.r12,
        };
        Self::new(d, r12)
    }
}

// Native products need not start at the south pole or the date line.
// Preserve their axes when exposing the frozen volume to a Python worker.
fn native_axis(source: &Source<'_>) -> Option<[f64; 3]> {
    let grid = match source {
        Source::WamIpe(d) => d.levels.first()?,
        Source::Config(c) => match c.model {
            ModelType::Sami3 => c.sami3.as_ref()?.levels.first()?,
            ModelType::Archive(_) => c.archive.as_ref()?.density.levels.first()?,
            ModelType::WamCapture => c.capture.as_ref()?.density.levels.first()?,
            _ => return None,
        },
    };
    Some([grid.lat0 as f64, grid.dlat as f64, grid.lon0 as f64])
}

/// Capture the source before launching rays. Model-specific profile calls
/// avoid repeating the expensive peak calculations for each height.
pub(super) fn prepare(
    section: &Section,
    source: Source<'_>,
    drivers: &Drivers,
    env: &Env,
    ground: Ground,
    soil: SoilSource,
    ctl: &Control,
) -> Result<Atmosphere, String> {
    if ctl.cancelled() {
        return Err("Raytrace cancelled.".into());
    }
    let native_axis = native_axis(&source);
    let (density, note, absorption): (Arc<dyn Medium>, String, QuietDRegion) = match source {
        Source::Config(c) => {
            let (field, note): (Arc<dyn Medium>, String) = if matches!(c.model, ModelType::Archive(_)) {
                let (v, note) = native::archive_density(c, ctl)?;
                (Arc::new(v), note)
            } else if c.model == ModelType::WamCapture {
                let (v, note) = captured_density(c, ctl)?;
                (Arc::new(v), note)
            } else if c.model == ModelType::Sami3 {
                let (v, note) = sami_density(c, drivers, env, ctl)?;
                (Arc::new(v), note)
            } else {
                let (v, note) = from_config(section, c, drivers, env, ctl)?;
                (Arc::new(v), note)
            };
            (field, note, QuietDRegion::configured(c, drivers, env))
        }
        Source::WamIpe(d) => {
            let volume = wam_density(d, ctl)?;
            (
                Arc::new(volume),
                wam_label(d),
                QuietDRegion::new(drivers, drivers.r12),
            )
        }
    };
    Ok(Atmosphere {
        python: None,
        table: None,
        density,
        native_axis,
        absorption,
        field: Arc::clone(&env.wmm),
        ground,
        soil,
        note: format!("{note} · WMM2025"),
    })
}

fn captured_density(c: &IonoConfig, ctl: &Control) -> Result<(Volume, String), String> {
    let w = c.capture.as_ref().ok_or("The saved WAM-IPE capture is unavailable.")?;
    let volume = wam_density(&w.density, ctl)?;
    Ok((volume, format!("{} · {} · {}", c.name, wam_label(&w.density), w.times())))
}

fn wam_label(d: &wamipe::Density) -> String {
    format!(
        "WAM-IPE ipe10 · {} · native {} × {} × {} density grid · density tapers to zero below {:.0} km",
        d.label, d.levels[0].nlat, d.levels[0].nlon, d.heights.len(), d.heights[0]
    )
}

fn background(
    kind: ModelType,
    drivers: &Drivers,
    env: &Env,
) -> Result<Option<nequick::Model>, String> {
    let quick = matches!(kind, ModelType::EChaim | ModelType::Sami3).then(|| {
        nequick::Model::new(
            &nequick::Settings::from_values(&ModelType::NeQuick2.defaults()),
            drivers,
            env,
        )
    });
    if let Some(why) = quick.as_ref().and_then(|m| m.refused.as_ref()) {
        return Err(format!("NeQuick 2 cannot run because {why}."));
    }
    Ok(quick)
}

fn fill_gaps(
    kind: ModelType,
    p: LatLon,
    heights: &[f64],
    ne: &mut [f64],
    quick: Option<&nequick::Model>,
) -> usize {
    let mut background = None;
    let mut missing = 0;
    for (n, &h) in ne.iter_mut().zip(heights) {
        // IRI starts at 65 km by day, 80 by night. Treat air below it as vacuum.
        if kind == ModelType::Iri2026 && h < 80. && n.is_nan() {
            *n = 0.;
        } else if let Some(quick) = quick.filter(|_| !n.is_finite()) {
            *n = background
                .get_or_insert_with(|| quick.profile(p))
                .density(h);
            missing += 1;
        }
    }
    missing
}

fn from_config(
    section: &Section,
    config: &IonoConfig,
    drivers: &Drivers,
    env: &Env,
    ctl: &Control,
) -> Result<(SectionDensity, String), String> {
    let kind = config.model;
    let heights: Vec<_> = (0..HEIGHTS).map(|i| i as f64).collect();
    let profile = ionomodel::density_column(config, drivers, env, &heights)?;
    let origin = Geo::new(section.center.lat, section.center.lon);
    let quick = background(kind, drivers, env)?;
    let sampled: Result<Vec<_>, String> = (0..COLUMNS).into_par_iter().map(|i| {
        if ctl.cancelled() {
            return Err("Raytrace cancelled.".into());
        }
        let at = origin.destination(section.az_deg, SPACING_KM * i as f64);
        let p = LatLon::new(at.lat, at.lon);
        let mut ne = profile(p);
        let missing = fill_gaps(kind, p, &heights, &mut ne, quick.as_ref());
        for (n, &h) in ne.iter_mut().zip(&heights) {
            if !n.is_finite() || *n < 0. {
                return Err(format!(
                    "{} has invalid density near {:.2}°, {:.2}° at {h:.0} km. Check the model settings.",
                    kind.label(), at.lat, at.lon
                ));
            }
        }
        Ok((ne, missing))
    }).collect();

    let (columns, gaps): (Vec<_>, Vec<usize>) = sampled?.into_iter().unzip();
    let visible = ((section.max_km / SPACING_KM) as usize + 1).min(COLUMNS);
    let missing = gaps[..visible].iter().sum::<usize>();
    let total = visible * HEIGHTS;
    if missing == total {
        return Err(format!(
            "{} has no density coverage along this path. Choose a different source.",
            kind.label()
        ));
    }
    let mut note = ionomodel::config_label(config);
    if missing > 0 {
        note.push_str(&format!(
            " · NeQuick 2 filled {missing} of {total} density samples along the path"
        ));
    }
    Ok((
        SectionDensity {
            up: origin.ecef(0.).unit(),
            along: origin.direction(section.az_deg, 0.),
            columns,
        },
        note,
    ))
}

// Resolve the thin E layer more finely than the F peak and topside.
fn map_heights() -> Vec<f64> {
    [0, 40, 50, 60]
        .into_iter()
        .chain((65..=179).step_by(2))
        .chain((180..=400).step_by(5))
        .chain((410..=600).step_by(10))
        .chain((625..=TOP_KM).step_by(25))
        .map(|km| km as f64)
        .collect()
}

fn map_shape(spacing_deg: usize) -> Result<(usize, usize), String> {
    if spacing_deg == 0 {
        return Err("Density grid spacing must be positive.".into());
    }
    let intervals = 180usize.div_ceil(spacing_deg).max(2);
    Ok((intervals + 1, 2 * intervals))
}

fn geographic_density(
    c: &IonoConfig,
    drivers: &Drivers,
    env: &Env,
    spacing_deg: usize,
    ctl: &Control,
) -> Result<(Volume, String), String> {
    let provider = match c.model {
        ModelType::Iri2026 => Provider::Iri2026,
        ModelType::NeQuick2 => Provider::NeQuick2,
        ModelType::Archive(_) => return native::archive_density(c, ctl),
        ModelType::WamCapture => return captured_density(c, ctl),
        ModelType::Sami3 => return sami_density(c, drivers, env, ctl),
        ModelType::EChaim => Provider::EChaim,
        ModelType::Nedm => return Err("NEDM has no electron density profile.".into()),
    };
    let shape = map_shape(spacing_deg)?;
    let valid = drivers.time;
    let label = ionomodel::config_label(c);
    let source = hf_raytracers::Source::new(provider, &label, valid.timestamp());
    let heights = map_heights();
    let profile = ionomodel::density_column(c, drivers, env, &heights)?;
    let quick = background(c.model, drivers, env)?;
    let gaps = AtomicUsize::new(0);
    let volume = Volume::prepare(
        vec![source],
        heights.clone(),
        shape,
        DensityUnit::PerM3,
        |at, z, out| {
            let p = LatLon::new(at.lat, at.lon);
            out.copy_from_slice(&profile(p));
            let n = fill_gaps(c.model, p, z, out, quick.as_ref());
            if n > 0 {
                gaps.fetch_add(n, Ordering::Relaxed);
            }
            Ok(Default::default())
        },
        ctl,
    )
    .map_err(|e| format!("Could not prepare {label} electron density. {e}"))?;
    let missing = gaps.into_inner();
    let total = shape.0 * shape.1 * heights.len();
    if missing == total {
        return Err(format!("{label} has no density coverage on this grid."));
    }
    let mut note = format!(
        "{label} · {} UTC · {:.2}° density grid",
        valid.format("%Y-%m-%d %H:%M"),
        360. / shape.1 as f64
    );
    if missing > 0 {
        note.push_str(&format!(
            " · NeQuick 2 filled {missing} of {total} density samples"
        ));
    }
    Ok((volume, note))
}

pub(super) fn prepare_map(
    input: &Input,
    drivers: &Drivers,
    env: &Env,
    ground: Ground,
    soil: SoilSource,
    spacing_deg: usize,
    ctl: &Control,
) -> Result<Atmosphere, String> {
    if ctl.cancelled() {
        return Err("Raytrace cancelled.".into());
    }
    let (volume, note) = match input {
        Input::WamIpe(d) => (wam_density(d, ctl)?, wam_label(d)),
        Input::Config(c) => geographic_density(c, drivers, env, spacing_deg, ctl)?,
    };
    Ok(Atmosphere {
        python: None,
        table: None,
        density: Arc::new(volume),
        native_axis: native_axis(&match input {
            Input::Config(c) => Source::Config(c),
            Input::WamIpe(d) => Source::WamIpe(d),
        }),
        absorption: match input {
            Input::WamIpe(_) => QuietDRegion::new(drivers, drivers.r12),
            Input::Config(c) => QuietDRegion::configured(c, drivers, env),
        },
        field: Arc::clone(&env.wmm),
        ground,
        soil,
        note: format!("{note} · WMM2025"),
    })
}

// Inverse of the app's F10.7(R12) relation. Use the actual model
// flux, which can come from a table or a user override.
fn ssn_from_flux(flux: f64) -> f64 {
    ((0.728_f64.powi(2) + 4. * 0.00089 * (flux - 63.7)).sqrt() - 0.728) / (2. * 0.00089)
}

fn snapshot_drivers(c: &IonoConfig) -> Option<Drivers> {
    let snapshot = c.sami3.as_ref()?;
    // The app supplies quiet placeholders for saved runs. Use the fixed
    // solar and magnetic inputs used by SAMI3's IRI initialization instead.
    let number = |key: &str| snapshot.used.get(key).copied().or_else(|| match snapshot.values.get(key) {
        Some(Val::Number(v)) => Some(*v),
        _ => None,
    });
    let mean = number("f107_mean")?;
    let ssn = ssn_from_flux(mean).max(0.);
    Some(Drivers {
        time: snapshot.valid_at,
        r12: ssn,
        ig12: ssn,
        f107: number("f107")?,
        peaks: Default::default(),
        f107_27: None,
        dsti: None,
        f107_81: mean,
        f107_365: mean,
        kp: number("kp")?,
        // Daily Ap is not a history of 3-hourly ap observations.
        ap_3h: Vec::new(),
    })
}

impl<T> SectionGrid<T> {
    #[inline]
    fn position(&self, p: Vec3) -> (usize, f64) {
        let n = self.columns.len() as f64;
        let x = p.dot(self.along).atan2(p.dot(self.up)) * (n / TAU);
        ((x.floor() + n) as usize, x - x.floor())
    }
}

impl SectionDensity {
    #[inline]
    fn stencil(&self, p: Vec3) -> SectionStencil<'_> {
        let (i, t) = self.position(p);
        SectionStencil::new(&self.columns, i, t)
    }
}

impl Medium for SectionDensity {
    fn device_density(&self) -> Option<DensitySource<'_>> {
        Some(DensitySource::Section {
            up: self.up,
            along: self.along,
            step_km: 1.,
            columns: &self.columns,
        })
    }

    fn ne(&self, p: Vec3) -> f64 {
        self.stencil(p).sample(p.norm() - EARTH)
    }

    fn ne_column(&self, up: Vec3, heights: &[f64], values: &mut [f64]) {
        let stencil = self.stencil(up);
        for (n, &h) in values.iter_mut().zip(heights) {
            *n = stencil.sample(h);
        }
    }
}

fn wmm_vector(wmm: &WmmEpoch, at: Geo, h: f64) -> Vec3 {
    let sample = |p: Geo| {
        let b = wmm.field(LatLon::new(p.lat, p.lon), h);
        let (north, east, down) = p.ned();
        (north * b.x + east * b.y + down * b.z) * 1e-9
    };
    // WMM's local east component is singular at a pole. Interpolate in
    // Earth-fixed coordinates across the last ~110 m of the meridian, so
    // all approach longitudes give the same polar field for 3D gradients.
    const EDGE: f64 = 89.999;
    if at.lat.abs() > EDGE {
        let lat = EDGE.copysign(at.lat);
        let t = 0.5 * (at.lat.abs() - EDGE) / (90. - EDGE);
        sample(Geo::new(lat, at.lon)) * (1. - t) + sample(Geo::new(lat, at.lon + 180.)) * t
    } else {
        sample(at)
    }
}

// Magnetoionic homing searches repeatedly evaluate the field and its gradient
// along the same section. Interpolate Earth-fixed vectors so the basis stays
// continuous across the date line and poles.
impl SectionField {
    const STEP_KM: usize = 10;
    const MERIDIANS: usize = 360;

    fn new(section: &Section, wmm: &WmmEpoch) -> Self {
        let origin = Geo::new(section.center.lat, section.center.lon);
        let columns = (0..Self::MERIDIANS)
            .into_par_iter()
            .map(|i| {
                let d = EARTH * (i as f64).to_radians();
                let at = origin.destination(section.az_deg, d);
                // Pad both ends for the four-point stencil.
                (-1..=(TOP_KM / Self::STEP_KM) as i32 + 2)
                    .map(|j| wmm_vector(wmm, at, j as f64 * Self::STEP_KM as f64))
                    .collect()
            })
            .collect();
        Self {
            up: origin.ecef(0.).unit(),
            along: origin.direction(section.az_deg, 0.),
            columns,
        }
    }

    #[inline]
    fn at(&self, p: Vec3) -> Vec3 {
        let (i, t) = self.position(p);
        let h = (p.norm() - EARTH).clamp(0., TOP_KM as f64) / Self::STEP_KM as f64;
        let j = h as usize;
        let at = |k: usize| {
            let v = &self.columns[k % Self::MERIDIANS];
            interpolate(v[j], v[j + 1], v[j + 2], v[j + 3], h - j as f64)
        };
        // At one degree the density interpolant can bias the field by
        // tenths of a nT. Match value, slope and curvature at both knots
        // so the magnetic gradients also stay continuous across cells.
        let [a, b, c, d, e, f] = [i - 2, i - 1, i, i + 1, i + 2, i + 3].map(at);
        let slope = |a: Vec3, b: Vec3, d: Vec3, e: Vec3| (a - e + (d - b) * 8.) * (1. / 12.);
        let curvature = |a: Vec3, b: Vec3, c: Vec3, d: Vec3, e: Vec3| {
            ((b + d) * 16. - c * 30. - a - e) * (1. / 12.)
        };
        // Quintic Hermite basis, evaluated inward from each endpoint.
        let basis = |u: f64, value: Vec3, gradient: Vec3, second: Vec3| {
            (value * (1. + 3. * u + 6. * u * u)
                + gradient * (u + 3. * u * u)
                + second * (0.5 * u * u))
                * (1. - u).powi(3)
        };
        basis(t, c, slope(a, b, d, e), curvature(a, b, c, d, e))
            + basis(1. - t, d, -slope(b, c, e, f), curvature(b, c, d, e, f))
    }
}

/// Shared only within one submission, with the same station(s), model,
/// coordinates and time. Each solver owns its Python process and field table.
#[derive(Default)]
pub(super) struct SharedField {
    base: Option<Atmosphere>,
    pub preparation: std::time::Duration,
}

impl SharedField {
    pub fn get(&mut self, prepare: impl FnOnce() -> Result<Atmosphere, String>) -> Result<Atmosphere, String> {
        self.preparation = std::time::Duration::ZERO;
        if self.base.is_none() {
            let started = std::time::Instant::now();
            self.base = Some(prepare()?);
            self.preparation = started.elapsed();
        }
        let base = self.base.as_ref().unwrap();
        Ok(Atmosphere {
            density: base.density.clone(),
            native_axis: base.native_axis,
            field: base.field.clone(),
            absorption: base.absorption.clone(),
            ground: base.ground.clone(),
            soil: base.soil,
            note: base.note.clone(),
            python: None,
            table: None,
        })
    }
}

impl Atmosphere {
    pub(super) fn tabulate_field(&mut self, section: &Section) {
        self.table = Some(SectionField::new(section, &self.field));
        self.note.push_str(" · 1° magnetic grid");
    }
}

impl Medium for Atmosphere {
    fn ne(&self, p: Vec3) -> f64 {
        self.density.ne(p)
    }

    fn ne_batch(&self, points: &[Vec3], values: &mut [f64]) {
        self.density.ne_batch(points, values)
    }

    fn ne_column(&self, up: Vec3, heights: &[f64], values: &mut [f64]) {
        self.density.ne_column(up, heights, values)
    }

    fn device_density(&self) -> Option<DensitySource<'_>> {
        self.density.device_density()
    }

    fn allow_field_table(&self) -> bool {
        // Volumes use global WMM2025. For section homing, field() uses
        // the same periodic projection as the CPU solver and L–P GPU integrators.
        // These rays stay in the section plane.
        true
    }

    fn top_km(&self) -> f64 {
        self.density.top_km().min(TOP_KM as f64)
    }

    fn field(&self, p: Vec3) -> Vec3 {
        match &self.table {
            Some(table) => table.at(p),
            None => wmm_vector(&self.field, Geo::from_ecef(p), p.norm() - EARTH),
        }
    }

    fn empirical_loss(&self, at: Geo, mhz: f64, sine: f64) -> f64 {
        let chi =
            crate::iono::solar_zenith_deg(LatLon::new(at.lat, at.lon), self.absorption.subsolar);
        // Same electron gyromagnetic ratio as WMM's gyrofrequency_mhz,
        // here converting the Earth-fixed vector from tesla to MHz.
        let fh = self.field(at.ecef(100.)).norm() * 27_992.490_9;
        crate::iono::quiet_absorption_db(self.absorption.r12, chi, fh, mhz, 1. / sine.max(0.1))
    }

    fn external(&self) -> Option<&dyn hf_raytracers::ExternalSolver> {
        self.python
            .as_ref()
            .map(|w| w as &dyn hf_raytracers::ExternalSolver)
    }
    fn ground(&self, at: Geo) -> Soil {
        self.ground_sample(at).0
    }
    fn ground_sample(&self, at: Geo) -> (Soil, &'static str) {
        let ((epsilon, sigma), source) = self.soil.ground_at(
            LatLon::new(at.lat, at.lon),
            &self.ground.land,
            &self.ground.points,
            self.ground.moisture.as_deref(),
        );
        (Soil { epsilon, sigma }, source)
    }

    fn provenance(&self) -> String {
        let mut text = format!(
            "{} · quiet D-region absorption (R12 {:.1})\nGround conductivity · {}",
            self.note,
            self.absorption.r12,
            self.soil.label()
        );
        if self.soil == SoilSource::Combined {
            text.push_str(&format!(
                " · {} cached soil samples (30 km radius)",
                self.ground.points.0.len()
            ));
            match &self.ground.moisture {
                Some(m) => text.push_str(&format!(
                    " · ECMWF {} UTC for permittivity at SoilGrids samples",
                    m.valid().format("%Y-%m-%d %H:%M")
                )),
                None => text.push_str(" · ECMWF unavailable"),
            }
            text.push_str(" · average land outside SoilGrids coverage");
        }
        if let Some(session) = &self.python {
            if session.local_fields.iter().any(|k| k == "field") {
                text.push_str("\nPython · magnetic field interpolated on a 2° grid (≤50 km vertical)");
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    mod profiles;

    fn config(model: ModelType) -> IonoConfig {
        IonoConfig {
            id: "test".into(),
            name: "Test".into(),
            model,
            values: model.defaults(),
            saved_at: String::new(),
            sami3: None,
            archive: None,
            capture: None,
        }
    }

    fn inputs() -> (Section, Drivers, Env, Ground) {
        let section = Section {
            center: LatLon::new(40., 179.),
            az_deg: 90.,
            max_km: 30_000.,
        };
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        (
            section,
            Drivers::quiet(time),
            Env::embedded(time),
            Ground::test_land_sea(),
        )
    }

    #[test]
    fn map_loss_tracks_sun_frequency_obliquity_and_selected_ssn() {
        let (_, d, env, ground) = inputs();
        let ctl = Control::default();
        let soil = SoilSource::LandSea;
        let mut c = config(ModelType::NeQuick2);
        c.values
            .insert("solar_source".into(), Val::Choice("user".into()));
        c.values
            .insert("solar_index".into(), Val::Choice("r12".into()));
        c.values.insert("r12_user".into(), Val::Number(95.));
        let input = Input::Config(c);
        let field = prepare_map(&input, &d, &env, ground.clone(), soil, 30, &ctl).unwrap();
        let sun = crate::sun::subsolar_point(d.time);
        let day = Geo::new(sun.lat, sun.lon);
        let night = Geo::new(-sun.lat, sun.lon + 180.);
        let loss = |f: &Atmosphere| f.empirical_loss(day, 5., 0.5);
        let gyro = env.wmm.field(sun, 100.).gyrofrequency_mhz();
        let expected = crate::iono::quiet_absorption_db(95., 0., gyro, 5., 2.);
        assert!((loss(&field) - expected).abs() < 1e-8);
        assert!(field.empirical_loss(night, 5., 0.5) < 0.1 * expected);
        assert!(field.empirical_loss(day, 15., 0.5) < 0.25 * expected);
        assert!((field.empirical_loss(day, 5., 0.) - 5. * expected).abs() < 1e-8);
    }

    #[test]
    fn map_wmm_at_geographic_poles_is_independent_of_approach() {
        let (_, _, env, _) = inputs();
        for lat in [-90., 90.] {
            let pole = wmm_vector(&env.wmm, Geo::new(lat, 0.), 100.);
            for lon in [-141., -90., 59., 90., 177.] {
                let b = wmm_vector(&env.wmm, Geo::new(lat, lon), 100.);
                assert!((b - pole).norm() * 1e9 < 0.1, "{lat} {lon}");
            }
        }
    }

    #[test]
    fn map_volume_matches_model_knots() {
        let (_, d, env, ground) = inputs();
        let ctl = Control::default();
        let soil = SoilSource::LandSea;
        for model in [ModelType::Iri2026, ModelType::NeQuick2] {
            let c = config(model);
            let direct = ionomodel::build(&c, &d, &env).unwrap();
            let input = Input::Config(c.clone());
            let field = prepare_map(&input, &d, &env, ground.clone(), soil, 30, &ctl).unwrap();
            let Some(DensitySource::Grid(v)) = field.device_density() else {
                panic!("missing map grid")
            };
            assert_eq!(v.native_shape(), (7, 12, map_heights().len()));
            assert!(field.table.is_none());
            let sites = [Geo::new(0., 0.), Geo::new(-30., -180.), Geo::new(60., 120.)];
            for p in sites {
                let ll = LatLon::new(p.lat, p.lon);
                let expected = direct.density(ll, 300.);
                assert!((field.ne(p.ecef(300.)) / expected - 1.).abs() < 1e-8);
                assert!((field.field(p.ecef(300.)) - wmm_vector(&env.wmm, p, 300.)).norm() < 1e-12);
                if model == ModelType::Iri2026 {
                    assert_eq!(field.ne(p.ecef(50.)), 0.);
                }
            }
        }
    }

    #[test]
    fn map_rejects_invalid_density_spacing_and_cancellation() {
        let (_, d, env, ground) = inputs();
        let ctl = Control::default();
        let input = Input::Config(config(ModelType::Iri2026));
        assert!(prepare_map(
            &input,
            &d,
            &env,
            ground.clone(),
            SoilSource::LandSea,
            0,
            &ctl
        )
        .is_err());
        ctl.cancel();
        assert!(prepare_map(&input, &d, &env, ground, SoilSource::LandSea, 1, &ctl).is_err());
    }

    #[test]
    fn archive_profiles_keep_original_nodes_for_maps_and_slice() {
        use crate::ionoconfig::archive::{tests::fixture, Source as Archive};
        let (section, drivers, _, ground) = inputs();
        let ctl = Control::default();
        let soil = SoilSource::LandSea;
        for (source, provider) in [
            (Archive::Gis, Provider::Gis),
            (Archive::Wam, Provider::WamIpe),
            (Archive::Icon, Provider::IconSami3),
        ] {
            let config = fixture(source);
            let grid = &config.archive.as_ref().unwrap().density;
            let d = config.ray_drivers(drivers.clone());
            let env = Env::embedded(d.time);
            let slice = prepare(&section, Source::Config(&config), &d, &env, ground.clone(), soil, &ctl).unwrap();
            let map = prepare_map(&Input::Config(config.clone()), &d, &env, ground.clone(), soil, 0, &ctl).unwrap();
            for saved in [&slice, &map] {
                let Some(DensitySource::Grid(native)) = saved.device_density() else {
                    panic!("Expected archived nodes for {source:?}");
                };
                assert_eq!(native.sources.len(), 1);
                assert_eq!(native.sources[0].provider, provider);
                assert_eq!(native.sources[0].config, grid.label);
                assert_eq!(native.sources[0].utc, grid.valid.timestamp());
                let extra = if source == Archive::Gis { 0 } else { 2 };
                assert_eq!(native.native_shape(), (5, 8, grid.heights.len() + extra));
                assert_eq!(&native.heights_km()[extra..], grid.heights.as_slice());
                for (k, &h) in grid.heights.iter().enumerate() {
                    let expected = grid.levels[k].values[2 * 8 + 4] as f64;
                    let ne = saved.ne(Geo::new(0., 0.).ecef(h));
                    assert!((expected - ne).abs() < expected * 1e-5, "{source:?} {h}: {ne} vs {expected}");
                }
            }
        }
    }

    #[test]
    fn captured_wam_uses_the_live_native_volume_for_map_and_slice() {
        let (section, d, _, ground) = inputs();
        let now = wamipe::capture_fixture();
        let data = now.profiles.as_ref().unwrap().density.clone().unwrap();
        let mut c = config(ModelType::WamCapture);
        assert!(!supports(&c));
        c.capture = Some(Arc::new(ionomodel::wam::Capture::from_nowcast(&now).unwrap()));
        assert!(supports(&c));
        let d = c.ray_drivers(d);
        let env = Env::embedded(d.time);
        let ctl = Control::default();
        let soil = SoilSource::LandSea;
        let live = prepare(&section, Source::WamIpe(&data), &d, &env, ground.clone(), soil, &ctl).unwrap();
        let slice = prepare(&section, Source::Config(&c), &d, &env, ground.clone(), soil, &ctl).unwrap();
        // Spacing zero would reject a model resampled on the geographic grid.
        let map = prepare_map(&Input::Config(c), &d, &env, ground, soil, 0, &ctl).unwrap();
        for saved in [&slice, &map] {
            let Some(DensitySource::Grid(grid)) = saved.device_density() else {
                panic!("expected a native WAM-IPE grid");
            };
            assert_eq!(grid.native_shape(), (5, 8, data.heights.len() + 2));
            for h in [81., 89., 90., 96.5, 100., 185., 300., 822., 1000.] {
                let p = Geo::new(39.6, 179.7).ecef(h);
                assert_eq!(live.ne(p), saved.ne(p));
            }
        }
    }

    #[test]
    fn map_snapshot_preserves_native_grid_across_sampling_paths() {
        let (_, d, env, ground) = inputs();
        let ctl = Control::default();
        let soil = SoilSource::LandSea;
        let input = Input::WamIpe(Arc::new(wamipe::Density {
            valid: d.time,
            label: "test".into(),
            heights: vec![90., 300., 900.],
            levels: [1e8, 9e11, 1e10]
                .into_iter()
                .map(|n| crate::realtime::LatLonGrid {
                    nlat: 5,
                    nlon: 8,
                    lat0: -90.,
                    lon0: 0.,
                    dlat: 45.,
                    dlon: 45.,
                    values: vec![n; 40],
                })
                .collect(),
        }));
        let field = prepare_map(&input, &d, &env, ground.clone(), soil, 30, &ctl).unwrap();
        let Some(DensitySource::Grid(v)) = field.device_density() else {
            panic!("missing native WAM grid")
        };
        assert_eq!(v.native_shape(), (5, 8, 5));
        assert_eq!(field.top_km(), 900.);
        let up = Geo::new(30., -90.).ecef(0.).unit();
        let z = map_heights();
        let points: Vec<_> = z.iter().map(|h| up * (EARTH + h)).collect();
        let mut column = vec![0.; z.len()];
        let mut batch = column.clone();
        field.ne_column(up, &z, &mut column);
        field.ne_batch(&points, &mut batch);
        for (i, &point) in points.iter().enumerate() {
            let direct = field.ne(point);
            for value in [column[i], batch[i]] {
                assert!((value - direct).abs() < direct * 1e-8 + 1e-4);
            }
        }
    }

    // A launch predictor with a wave-normal-dependent index can miss the
    // upper ordinary path when P takes its angle from the local vertical.
    #[test]
    #[ignore = "requires a physical compute adapter"]
    fn pyrayhf_gpu_recovers_both_wmm_arrivals_in_each_mode() {
        use hf_raytracers::{
            Chapman, Geometry, Method, Mode, OffGreatCircle, Search, Settings, Station,
        };
        let ctl = Control::default();
        let density = Volume::prepare(
            vec![hf_raytracers::Source::new(Provider::Other, "WMM test", 0)],
            (0..=200).map(|i| i as f64 * 5.).collect(),
            (37, 72),
            DensityUnit::PerM3,
            |g, z, v| {
                let a = g.ecef(0.).unit();
                let layer = Chapman {
                    fo_mhz: 8. + 0.4 * a.1,
                    hm_km: 300. + 5. * a.2,
                    ..Default::default()
                };
                for (&h, x) in z.iter().zip(v) {
                    *x = layer.ne(g.ecef(h));
                }
                Ok(Default::default())
            },
            &ctl,
        )
        .unwrap();
        let (_, drivers, _, ground) = inputs();
        let air = Atmosphere {
            python: None,
            density: Arc::new(density),
            native_axis: None,
            field: Arc::new(crate::wmm::Wmm::embedded().at(2026.97)),
            table: None,
            absorption: QuietDRegion::new(&drivers, 80.),
            ground,
            soil: SoilSource::LandSea,
            note: String::new(),
        };
        let tx = Station::at(Geo::new(40., -75.));
        let target = tx.at.destination(90., 1700.);
        let search = Search {
            long_path: false,
            off_gc: OffGreatCircle {
                initial_span_deg: 6.,
                max_span_deg: 6.,
                adaptive: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let engine = crate::raytraces::ray_engine(
            &air,
            Settings {
                method: Method::P,
                geometry: Geometry::Volume,
                mhz: 14.,
                max_hops: 1,
                ..Settings::default()
            },
        )
        .unwrap();
        let paths = engine.connect(&tx, target, search, &ctl).unwrap().paths;
        let stats = engine.acceleration_stats();
        assert!(
            stats.cubecl_batches + stats.wgpu_batches > 0 && stats.gpu_legs > 0,
            "{stats:?}"
        );
        eprintln!("Homing {stats:?}");
        // Elevations from an independent CPU-only search with the same inputs.
        for (mode, elevation) in [
            (Mode::O, 13.72609),
            (Mode::X, 13.16343),
            (Mode::O, 27.37458),
            (Mode::X, 30.90471),
        ] {
            assert!(
                paths.iter().any(|p| {
                    p.hit.history == [mode]
                        && (p.hit.launch.el_deg - elevation).abs() < 0.01
                        && p.miss_km <= search.miss_km
                }),
                "missing {mode:?} at {elevation} degrees"
            );
        }
    }

    #[test]
    fn homing_field_matches_wmm_across_poles_and_date_line() {
        let (mut s, _, env, _) = inputs();
        for (lat, lon, az) in [(0., 0., 0.), (80., 179., 20.), (40., -75., 90.)] {
            s.center = LatLon::new(lat, lon);
            s.az_deg = az;
            let origin = Geo::new(lat, lon);
            let table = SectionField::new(&s, &env.wmm);
            // Offset probes from the knots to exercise interpolation, including
            // points just past the two polar knots on the meridian.
            for i in 0..2000 {
                let pos = origin.destination(az, (i as f64 + 0.17) * (EARTH * TAU / 2000.));
                let h = ((i * 53) % TOP_KM) as f64 + 0.77;
                let err = (table.at(pos.ecef(h)) - wmm_vector(&env.wmm, pos, h)).norm() * 1e9;
                assert!(err < 0.1, "WMM error of {err} nT at {pos:?}, {h} km");
            }
        }
    }

    #[test]
    fn configured_density_tracks_the_great_circle_and_wmm_vectors() {
        let (s, d, env, ground) = inputs();
        let c = config(ModelType::NeQuick2);
        let field = prepare(
            &s,
            Source::Config(&c),
            &d,
            &env,
            ground,
            SoilSource::LandSea,
            &Control::default(),
        )
        .unwrap();
        let Some(DensitySource::Section {
            columns, step_km, ..
        }) = field.device_density()
        else {
            panic!("expected the original section samples");
        };
        assert_eq!(columns.len(), COLUMNS);
        assert_eq!(step_km, 1.);
        assert!(columns.iter().all(|col| col.len() == HEIGHTS));
        let direct = ionomodel::build(&c, &d, &env).unwrap();
        let origin = Geo::new(s.center.lat, s.center.lon);
        let sun = crate::sun::subsolar_point(d.time);
        assert!(
            field.empirical_loss(Geo::new(sun.lat, sun.lon), 7., 0.5)
                > 10. * field.empirical_loss(Geo::new(-sun.lat, sun.lon + 180.), 7., 0.5)
        );
        // Probe ahead, over the date line, at the antipode and beyond it.
        for i in [0, 12, COLUMNS / 2, COLUMNS * 2 / 3, COLUMNS - 1] {
            let p = origin.destination(s.az_deg, i as f64 * SPACING_KM);
            let ll = LatLon::new(p.lat, p.lon);
            let n = direct.density(ll, 300.);
            assert!(n > 0. && (field.ne(p.ecef(300.)) / n - 1.).abs() < 1e-8);
            let b = env.wmm.field(ll, 300.);
            let mag = field.field(p.ecef(300.)) * 1e9;
            let (north, east, down) = p.ned();
            assert!((mag - (north * b.x + east * b.y + down * b.z)).norm() < 1e-6);
        }
    }

    #[test]
    fn nighttime_nequick_homing_finds_both_nearby_one_hop_arrivals() {
        use hf_raytracers::{Engine, Search, Settings, Station};

        let time = Utc.with_ymd_and_hms(2026, 12, 21, 20, 50, 0).unwrap();
        let drivers = Drivers::quiet(time);
        let env = Env::embedded(time);
        let ground = Ground::test_land_sea();
        let c = config(ModelType::NeQuick2);
        let ctl = Control::default();
        let search = Search {
            long_path: false,
            ..Search::default()
        };
        // A dense forward sweep found these pairs on the night side. The
        // original 1° search missed the higher launch in each pair.
        let berlin = Geo::new(52.52, 13.405);
        let istanbul = Geo::new(41.0082, 28.9784);
        let london = Geo::new(51.5074, -0.1278);
        let athens = Geo::new(37.9838, 23.7275);
        for (a, b, mhz, elevations) in [
            (berlin, istanbul, 7.1, [18.7, 20.0]),
            (london, athens, 3.6, [1.1, 2.2]),
        ] {
            let section = Section {
                center: LatLon::new(a.lat, a.lon),
                az_deg: a.bearing(b),
                max_km: a.distance(b),
            };
            let field = prepare(
                &section,
                Source::Config(&c),
                &drivers,
                &env,
                ground.clone(),
                SoilSource::Combined,
                &ctl,
            )
            .unwrap();
            let settings = Settings {
                mhz,
                max_hops: 2,
                ..Settings::default()
            };
            let routes = Engine::new(&field, settings)
                .unwrap()
                .connect_station(&Station::at(a), &Station::at(b), search, &ctl)
                .unwrap();
            for elevation in elevations {
                assert!(
                    routes.paths.iter().any(|p| {
                        p.hit.hops == 1
                            && (p.hit.launch.el_deg - elevation).abs() < 0.4
                            && p.hit.at.distance(b) <= 0.5
                    }),
                    "missing {mhz} MHz one-hop arrival near {elevation}°"
                );
            }
        }
    }

    #[test]
    fn conductivity_changes_power_only_after_the_intermediate_reflection() {
        use hf_raytracers::{Chapman, Engine, Launch, Settings, Station};
        use SoilSource::{Combined, LandSea};

        let (_, drivers, env, mut ground) = inputs();
        ground.moisture = Some(Arc::new(crate::ecmwf::SoilMoisture {
            init: drivers.time,
            step_h: 0,
            grid: Arc::new(crate::realtime::LatLonGrid {
                nlat: 3,
                nlon: 4,
                lat0: -90.,
                lon0: 0.,
                dlat: 90.,
                dlon: 90.,
                values: vec![0.05; 12],
            }),
        }));
        let tx = Station::at(Geo::new(40., -114.));
        let power = |ground: &Ground, soil| {
            let field = Atmosphere {
                python: None,
                density: Arc::new(Chapman::default()),
                native_axis: None,
                field: Arc::clone(&env.wmm),
                absorption: QuietDRegion::new(&drivers, drivers.r12),
                table: None,
                ground: ground.clone(),
                soil,
                note: String::new(),
            };
            let settings = Settings {
                max_hops: 2,
                ..Settings::default()
            };
            let survey = Engine::new(&field, settings)
                .unwrap()
                .survey(&tx, &[Launch::new(90., 12.)], &Control::default())
                .unwrap();
            let hits = &survey.traces[0].hits;
            assert_eq!(hits.len(), 2);
            let dbm = |i: usize| hits[i].dbm1(&tx, None, 14.).unwrap();
            (hits[0].at, dbm(0), dbm(1))
        };
        let (at, first, average) = power(&ground, LandSea);
        assert!(ground.land.is_land(at.lat as f32, at.lon as f32));
        // Moisture alone must have no effect on either hop.
        assert_eq!(power(&ground, Combined), (at, first, average));
        ground
            .points
            .0
            .push((LatLon::new(at.lat, at.lon), 38., 0.025));
        let (_, first_live, live) = power(&ground, Combined);
        ground.moisture = None;
        let (_, first_static, soil) = power(&ground, Combined);
        assert_eq!(first, first_live);
        assert_eq!(first, first_static);
        assert!((average - soil).abs() > 0.1);
        assert!((live - soil).abs() > 1e-6);
    }

    fn wam_fixture(drivers: &Drivers) -> wamipe::Density {
        let heights = vec![90., 96.5, 150., 200., 260., 300., 390., 600., 1002.];
        let levels = [1e8, 2e8, 5e9, 2e10, 6e11, 1.24e12, 4e11, 7e10, 1e10]
            .into_iter()
            .map(|n| crate::realtime::LatLonGrid {
                nlat: 5,
                nlon: 8,
                lat0: -90.,
                lon0: 0.,
                dlat: 45.,
                dlon: 45.,
                values: vec![n; 40],
            })
            .collect();
        let mut data = wamipe::Density {
            valid: drivers.time,
            label: "wrs 12z".into(),
            heights,
            levels,
        };
        // A distinct F2 maximum at 225° east checks the longitude rotation.
        data.levels[5].values[2 * 8 + 5] = 9.1e11;
        data
    }

    #[test]
    fn wam_ipe_native_density_changes_section_returns() {
        use hf_raytracers::{Engine, Launch, Settings, Station, Stop};

        let (s, drivers, env, ground) = inputs();
        let ctl = Control::default();
        let mut data = wam_fixture(&drivers);
        let sample = |data: &wamipe::Density| {
            prepare(
                &s,
                Source::WamIpe(data),
                &drivers,
                &env,
                ground.clone(),
                SoilSource::LandSea,
                &ctl,
            )
            .unwrap()
        };
        let trace = |medium: &dyn Medium| {
            let settings = Settings {
                max_hops: 1,
                ..Default::default()
            };
            let tx = Station::at(Geo::new(s.center.lat, s.center.lon));
            Engine::new(medium, settings)
                .unwrap()
                .survey(&tx, &[Launch::new(s.az_deg, 12.)], &ctl)
                .unwrap()
        };
        let field = sample(&data);
        let p = Geo::new(0., -135.);
        assert!((field.ne(p.ecef(300.)) / 9.1e11 - 1.).abs() < 1e-6);
        assert_eq!(field.ne(p.ecef(80.)), 0.);
        assert!((0.0..1e8).contains(&field.ne(p.ecef(87.))));
        assert!(field.provenance().contains("WAM-IPE ipe10"));
        assert_eq!(field.top_km(), 1000.);
        assert_eq!(trace(&field).traces[0].stops, [Stop::Ground]);

        for grid in &mut data.levels {
            for v in &mut grid.values {
                *v *= 0.005;
            }
        }
        assert_eq!(trace(&sample(&data)).traces[0].stops, [Stop::Escape]);
        data.levels[5].values.fill(f32::NAN);
        assert!(wam_density(&data, &ctl).is_err());
        data.heights.swap(2, 3);
        assert!(wam_density(&data, &ctl).is_err());
    }

    #[test]
    fn only_available_density_profiles_can_be_selected() {
        assert!(!supports(&config(ModelType::Nedm)));
        assert!(!supports(&config(ModelType::Sami3)));
        let mut iri = config(ModelType::Iri2026);
        assert!(supports(&iri));
        iri.values.insert("ne".into(), Val::Toggle(false));
        assert!(!supports(&iri));
    }

    #[test]
    fn sami_snapshot_converts_units_once_and_reports_the_background() {
        let (s, d, env, ground) = inputs();
        let mut c = config(ModelType::Sami3);
        let level = || crate::realtime::LatLonGrid {
            nlat: 2,
            nlon: 2,
            lat0: -90.,
            lon0: -180.,
            dlat: 180.,
            dlon: 180.,
            values: vec![350_000.; 4],
        };
        c.sami3 = Some(Arc::new(ionomodel::sami3::Snapshot {
            wam_initial: None,
            used: Default::default(),
            field_steps: [0; 3],
            profile_backend: Default::default(),
            values: c.values.clone(),
            valid_at: d.time,
            completed_at: d.time,
            heights: vec![90., 1000.],
            levels: vec![level(), level()],
        }));
        let saved = snapshot_drivers(&c).unwrap();
        assert_eq!(saved.f107_81, 125.);
        assert!((nequick::flux_from_r12(saved.r12) - saved.f107_81).abs() < 1e-9);
        assert_ne!(saved.r12, d.r12);
        let field = prepare(
            &s,
            Source::Config(&c),
            &d,
            &env,
            ground,
            SoilSource::LandSea,
            &Control::default(),
        )
        .unwrap();
        let p = Geo::new(s.center.lat, s.center.lon);
        let Some(DensitySource::Grid(native)) = field.device_density() else {
            panic!("Expected a native SAMI3 snapshot");
        };
        assert_eq!(native.sources[0].provider, Provider::Sami3);
        assert!((field.ne(p.ecef(300.)) / 3.5e11 - 1.).abs() < 1e-6);
        assert!(field.ne(p.ecef(75.)).is_finite());
        assert!(field.provenance().contains("NeQuick 2 filled"));
    }

    #[test]
    fn echaim_cannot_silently_return_only_the_background() {
        let (mut s, d, env, ground) = inputs();
        s.center = LatLon::new(0., 0.);
        let c = config(ModelType::EChaim);
        let result = prepare(
            &s,
            Source::Config(&c),
            &d,
            &env,
            ground,
            SoilSource::LandSea,
            &Control::default(),
        );
        assert!(matches!(result, Err(e) if e.contains("no density coverage")));
    }
}
