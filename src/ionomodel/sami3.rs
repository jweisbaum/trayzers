//! A SAMI3 solve is explicit. Both views sample the same immutable geographic
//! snapshot, even after the live indices or the app clock advance.
use super::{plasma_mhz, Band, Bands, LatLon, LatLonGrid, Model, Output, NLAT, NLON, STEP};
use crate::ionoconfig::{sami3_duration, ModelType, Val, Values};
use crate::realtime::Colormap;
use crate::wamipe::{e_peak, f1_kept, f1_ledge, layer_extent};
use chrono::{DateTime, Datelike, Duration, TimeZone, Timelike, Utc};
use rayon::prelude::*;
use sami_rust::{
    inputs::{Drivers, Epoch, Position, SolarWind},
    sami3::{
        acceleration::{Accelerator, Backend},
        Configuration, Convection, GeographicGrid, Profile, Quadrature, Sami3, SolarEuv, WindModel,
    },
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    Arc,
};

pub fn outputs() -> Vec<Output> {
    vec![
        Output::new(
            "fof2",
            "foF2",
            "MHz",
            2.,
            16.,
            "Critical frequency from the resolved F2 peak.",
        ),
        Output::new(
            "nmf2",
            "NmF2",
            "10^11 m^-3",
            0.,
            30.,
            "Peak F2 electron density from 180 to 700 km.",
        ),
        Output::new(
            "hmf2",
            "hmF2",
            "km",
            180.,
            500.,
            "Height of the resolved F2 maximum.",
        ),
        Output::new(
            "tec",
            "Vertical TEC (90–2000 km)",
            "TECU",
            0.,
            100.,
            "Trapezoidal integral of complete SAMI3 density profiles.",
        ),
        Output::new(
            "foe",
            "foE",
            "MHz",
            0.,
            5.,
            "E-region critical frequency below the F1 search window, using 110 km when there is no local peak.",
        ),
        Output::new(
            "hme",
            "hmE",
            "km",
            95.,
            150.,
            "Height of the E peak, or 110 km when no local peak is resolved.",
        ),
        Output::new(
            "fof1",
            "foF1",
            "MHz",
            0.,
            8.,
            "Frequency of a daytime F1 peak or ledge below F2.",
        ),
        Output::new(
            "hmf1",
            "hmF1",
            "km",
            140.,
            240.,
            "Height of the daytime F1 peak or ledge.",
        ),
        Output::new(
            "ne300",
            "Electron density at 300 km",
            "10^11 m^-3",
            0.,
            30.,
            "Electron density sampled at 300 km.",
        ),
    ]
}

/// Fit one scale to the whole snapshot. A few isolated values on the mesh
/// boundary shouldn't wash out the rest of the map. Only colours saturate,
/// the grid and the slice readouts retain the original physical values.
pub fn scale(output: &Output, grid: &LatLonGrid) -> (Colormap, String) {
    let mut v: Vec<f32> = grid
        .values
        .iter()
        .copied()
        .filter(|x| x.is_finite())
        .collect();
    let f1 = matches!(output.key, "fof1" | "hmf1");
    if v.is_empty() {
        let reason = if f1 {
            "No separate daytime F1 peak or ledge was resolved in this run."
        } else {
            "No valid samples for this layer in this run."
        };
        return (output.colormap(), reason.to_owned());
    }
    v.sort_unstable_by(f32::total_cmp);
    let trim = v.len() / 50;
    let (mut lo, mut hi) = (v[trim], v[v.len() - 1 - trim]);
    if hi <= lo {
        (lo, hi) = (v[0], v[v.len() - 1]);
    }
    // Round outwards to legible ends, allowing finer scales for short runs.
    let step = match hi - lo {
        span if span >= 20. => 1000,
        span if span >= 2. => 100,
        span if span >= 0.2 => 10,
        _ => 1,
    };
    let (lo_milli, hi_milli) = if lo == hi {
        let n = (lo * 1000.).round() as i32;
        (n, n)
    } else {
        let k = 1000. / step as f32;
        (
            ((lo * k).floor() * step as f32) as i32,
            ((hi * k).ceil() * step as f32) as i32,
        )
    };
    let mut legend = if lo_milli == hi_milli {
        format!("Uniform value of {lo} {}", output.unit)
    } else {
        format!(
            "Run scale · {} blue to {} {} red",
            lo_milli as f32 / 1000.,
            hi_milli as f32 / 1000.,
            output.unit
        )
    };
    if f1 {
        legend.push_str(" · Daytime only, where F1 is distinct from F2.");
    } else if output.key == "hme" {
        legend.push_str(" · 110 km where no local E peak is resolved.");
    }
    (Colormap::Profile { lo_milli, hi_milli }, legend)
}

// Part of the on-disk format. Keep the E and F peak search limits on nodes.
pub fn heights() -> Vec<f64> {
    (90..=180)
        .step_by(5)
        .chain((190..=700).step_by(10))
        .chain((725..=1000).step_by(25))
        .chain((1050..=2000).step_by(50))
        .map(f64::from)
        .collect()
}

pub fn grid(values: Vec<f32>) -> LatLonGrid {
    LatLonGrid {
        nlat: NLAT,
        nlon: NLON,
        lat0: -90.,
        lon0: -180.,
        dlat: STEP,
        dlon: STEP,
        values,
    }
}

pub struct Snapshot {
    pub values: Values,
    /// Valid time and run label of the ipe10 field, independent of later refreshes.
    pub wam_initial: Option<String>,
    /// Fixed numeric inputs actually passed to the solver.
    pub used: std::collections::BTreeMap<String, f64>,
    pub valid_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    /// Committed field steps only, in CubeCL, direct wgpu, CPU order.
    /// Older snapshots predate accelerated stepping and have no counts.
    pub field_steps: [u64; 3],
    pub profile_backend: Backend,
    pub heights: Vec<f64>,
    /// One global grid per altitude, cm⁻³. NaN preserves missing mesh coverage.
    pub levels: Vec<LatLonGrid>,
}

// Config copies share an immutable Arc. Replacing it always invalidates the
// caches, even if the same inputs were run twice in one clock tick.
impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot")
            .field("completed_at", &self.completed_at)
            .field("valid_at", &self.valid_at)
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
pub struct Progress {
    pub percent: AtomicU32,
    pub cancel: AtomicBool,
}

impl Progress {
    fn checkpoint(&self, percent: u32) -> Result<(), String> {
        self.percent.store(percent, Relaxed);
        if self.cancel.load(Relaxed) || crate::priority::active() {
            Err("Generation cancelled.".into())
        } else {
            Ok(())
        }
    }
}

fn run_window(
    values: &Values,
    now: DateTime<Utc>,
) -> Result<(DateTime<Utc>, DateTime<Utc>), String> {
    let (_, seconds) = sami3_duration(values).ok_or("Invalid SAMI3 duration.")?;
    let end = now.with_nanosecond(0).unwrap();
    let start = end
        .checked_sub_signed(Duration::seconds(seconds))
        .ok_or("Invalid start time")?;
    if start.year() < 1900 || end > Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap() {
        return Err(
            "The simulation must fit between 1900-01-01 and 2030-01-01 UTC (IGRF-14).".into(),
        );
    }
    Ok((start, end))
}

// Evaluate IRI at the start epoch, once per geographic column rather than
// once per cell of the (up to 3.6 million point) magnetic mesh. Only the
// initial total density changes. SAMI3 evolves all seven ions from there.
struct InitialDensity {
    heights: Vec<f64>,
    levels: Vec<LatLonGrid>,
}

impl InitialDensity {
    fn iri(start: DateTime<Utc>, drivers: Drivers) -> Self {
        // A fixed-input run has no historical sunspot series. Use the same
        // flux conversion and IG12 proxy as the app's other models.
        let r12 = super::nequick::r12_from_flux(drivers.f107_mean).max(0.);
        let d = super::Drivers {
            time: start,
            r12,
            ig12: r12,
            f107: drivers.f107_previous_day,
            peaks: Default::default(),
            f107_27: None,
            dsti: None,
            f107_81: drivers.f107_mean,
            f107_365: drivers.f107_mean,
            kp: drivers.kp,
            ap_3h: Vec::new(),
        };
        let settings = super::iri::Settings::from_values(&ModelType::Iri2026.defaults());
        let iri = super::iri::Model::new(&settings, &d, &super::Env::embedded(start));
        let mut heights = heights();
        heights.insert(0, 85.);
        let profiles: Vec<_> = (0..NLAT * NLON)
            .into_par_iter()
            .map(|i| {
                let p = LatLon::new(
                    -90. + (i / NLON) as f64 * STEP,
                    -180. + (i % NLON) as f64 * STEP,
                );
                iri.density_profile(p, &heights)
            })
            .collect();
        let levels = (0..heights.len())
            .map(|k| grid(profiles.iter().map(|v| (v[k] * 1e-6) as f32).collect()))
            .collect();
        Self { heights, levels }
    }

    fn at(&self, p: Position, reference: f64) -> f64 {
        let h = p.altitude_km;
        if h >= 2000. {
            return reference;
        }
        let point = LatLon::new(p.latitude_deg, p.longitude_deg);
        let n = interpolate_height(&self.heights, &self.levels, point, h);
        if !n.is_finite() || n <= 0. {
            return reference;
        }
        // Join the reference plasmasphere continuously above the F region.
        let t = ((h - 1000.) / 1000.).clamp(0., 1.);
        (1. - t) * n + t * reference
    }
}

// Sample the native volume directly. WAM-IPE supplies m⁻³, while the
// solver expects cm⁻³. Keep the reference only outside usable coverage.
fn wam_density(d: &crate::wamipe::Density, p: Position, reference: f64) -> f64 {
    let point = LatLon::new(p.latitude_deg, p.longitude_deg);
    let n = interpolate_height(&d.heights, &d.levels, point, p.altitude_km);
    if n.is_finite() && n > 0. {
        n * 1e-6
    } else {
        reference
    }
}

fn interpolate_height(heights: &[f64], levels: &[LatLonGrid], p: LatLon, h: f64) -> f64 {
    let at = |i: usize| levels[i].sample_profile(p.lat as f32, p.lon as f32) as f64;
    let k = heights.partition_point(|&z| z < h);
    if heights.get(k) == Some(&h) {
        return at(k);
    }
    if k == 0 || k == heights.len() {
        return f64::NAN;
    }
    let t = (h - heights[k - 1]) / (heights[k] - heights[k - 1]);
    (1. - t) * at(k - 1) + t * at(k)
}

#[cfg(test)]
pub fn generate(
    values: Values,
    now: DateTime<Utc>,
    progress: &Progress,
) -> Result<Snapshot, String> {
    generate_on(values, now, progress, crate::compute::current(), None)
}

// The Library runs one SAMI3 job at a time. Cache only a successful
// device, never a model, plan, failed adapter or CPU fallback. A different
// compute policy gets a fresh accelerator, including its fallback rules.
static WARM: std::sync::Mutex<Option<(crate::compute::ComputeBackend, Accelerator)>> =
    std::sync::Mutex::new(None);

fn field_accelerator(backend: crate::compute::ComputeBackend) -> Accelerator {
    let cached = WARM.lock().unwrap().take();
    match cached {
        Some((policy, engine)) if backend == policy => engine,
        _ => backend.sami3(),
    }
}

pub fn generate_on(
    values: Values,
    now: DateTime<Utc>,
    progress: &Progress,
    backend: crate::compute::ComputeBackend,
    current_density: Option<Arc<crate::wamipe::Density>>,
) -> Result<Snapshot, String> {
    let number = |key: &str| match values[key] {
        Val::Number(n) => n,
        _ => unreachable!(),
    };
    let key = |k: &str| values[k].as_key();
    let (start, valid_at) = run_window(&values, now)?;
    let seconds = (valid_at - start).num_seconds() as f64;
    let epoch = Epoch {
        year: start.year(),
        day: start.ordinal(),
        utc_seconds: start.num_seconds_from_midnight() as f64,
    };
    let mut config = if key("grid") == "full" {
        Configuration::REFERENCE
    } else {
        Configuration::REDUCED
    };
    config.wind = match key("wind").as_str() {
        "calm" => WindModel::Calm,
        "hwm14" => WindModel::Hwm14,
        _ => WindModel::Hwm93,
    };
    config.convection = match key("convection").as_str() {
        "none" => Convection::None,
        "volland" => Convection::VollandStern,
        _ => Convection::Weimer,
    };
    config.dynamo = values["dynamo"] == Val::Toggle(true);
    config.corotation = values["corotation"] == Val::Toggle(true);
    let drivers = Drivers {
        f107_previous_day: number("f107"),
        f107_mean: number("f107_mean"),
        ap_daily: number("ap"),
        kp: number("kp"),
        solar_wind: config.requires_solar_wind().then(|| SolarWind {
            by_gsm_nt: number("by"),
            bz_gsm_nt: number("bz"),
            speed_km_s: number("speed"),
            proton_density_cm3: number("density"),
        }),
    };
    let pool = crate::models2::pool();
    progress.checkpoint(0)?;
    let mut wam_initial = None;
    let mut model = match key("initial").as_str() {
        "iri" => {
            let initial = pool.install(|| InitialDensity::iri(start, drivers));
            progress.checkpoint(0)?;
            Sami3::from_reference_with_density(config, epoch, drivers, pool, |p, n| {
                initial.at(p, n)
            })
        }
        "wamipe" => {
            let d = crate::wamipe::initial_density(start, current_density, &progress.cancel)?;
            progress.checkpoint(0)?;
            if d.heights.len() < 2
                || d.heights.len() != d.levels.len()
                || !d
                    .levels
                    .iter()
                    .any(|g| g.values.iter().any(|&v| v.is_finite() && v > 0.))
            {
                return Err("WAM-IPE initial density has no usable profile.".into());
            }
            wam_initial = Some(format!(
                "{} · {} UTC",
                d.label,
                d.valid.format("%Y-%m-%d %H:%M")
            ));
            Sami3::from_reference_with_density(config, epoch, drivers, pool, |p, n| {
                wam_density(&d, p, n)
            })
        }
        "reference" => Sami3::from_reference(config, epoch, drivers, pool),
        _ => return Err("Unknown SAMI3 initial density.".into()),
    }
    .map_err(|e| format!("Could not initialize SAMI3. {e}"))?;
    // Keep the field worker and bounded line workspaces across timesteps.
    // The SAMI3 step transaction replays failures before updating its clock.
    let mut accelerator = field_accelerator(backend);
    if backend == crate::compute::ComputeBackend::ForceGpu && accelerator.backend() == Backend::Cpu
    {
        return Err(format!(
            "Force GPU could not start SAMI3. {}",
            accelerator.notes().join(" · ")
        ));
    }
    let mut field_steps = [0u64; 3];
    let mut elapsed = 0.;
    while seconds - elapsed > 1e-9 {
        progress.checkpoint(1 + (elapsed / seconds * 94.) as u32)?;
        let step = accelerator
            .step(
                &mut model,
                drivers,
                SolarEuv::Euvac,
                seconds - elapsed,
                pool,
            )
            .map_err(|e| format!("SAMI3 stopped after {elapsed:.1} simulated seconds. {e}"))?;
        field_steps[match accelerator.last_backend() {
            Backend::CubeCl => 0,
            Backend::Wgpu => 1,
            _ => 2,
        }] += 1;
        elapsed += step.seconds;
    }
    for note in accelerator.notes() {
        log::info!("SAMI3 field calculation: {note}");
    }
    // Keep a healthy device through the profile pass. If a field kernel
    // failed, retry device selection independently for the output kernel.
    accelerator.release_workspace();
    progress.checkpoint(95)?;
    let heights = heights();
    let plan = GeographicGrid::new((-90., STEP, NLAT), (-180., STEP, NLON), heights.clone())
        .and_then(|g| g.plan(&model, pool, Default::default()))
        .map_err(|e| format!("Sampling failed. {e}"))?;
    progress.checkpoint(97)?;
    if !accelerator.notes().is_empty() {
        accelerator = backend.sami3();
    }
    let profiles = accelerator
        .batch(&model, pool)
        .profiles(&plan)
        .map_err(|e| format!("Sampling failed. {e}"))?;
    let profile_backend = accelerator.last_backend();
    for note in accelerator.notes() {
        log::info!("SAMI3 profile sampling: {note}");
    }
    drop(plan);
    if !profiles
        .iter()
        .any(|p| p.tec(Quadrature::Trapezoidal).is_some())
    {
        return Err("SAMI3 returned no complete geographic profiles.".into());
    }
    progress.checkpoint(99)?;
    let levels = (0..heights.len())
        .map(|k| {
            grid(
                profiles
                    .iter()
                    .map(|p| p.densities_cm3()[k].unwrap_or(f64::NAN) as f32)
                    .collect(),
            )
        })
        .collect();
    if profile_backend != Backend::Cpu && accelerator.notes().is_empty() {
        accelerator.release_workspace();
        *WARM.lock().unwrap() = Some((backend, accelerator));
    }
    Ok(Snapshot {
        wam_initial,
        used: values
            .iter()
            .filter_map(|(k, v)| match v {
                Val::Number(n) => Some((k.clone(), *n)),
                _ => None,
            })
            .collect(),
        values,
        valid_at,
        field_steps,
        profile_backend,
        completed_at: Utc::now(),
        heights,
        levels,
    })
}

struct Column {
    profile: Profile,
    // Density in cm⁻³ and height in km, ordered like the slice bands.
    peaks: [Option<(f64, f64)>; 4],
}

fn e_region_peak(heights: &[f64], ne: &[f64]) -> Option<(f64, f64)> {
    // F1 candidates start at 140 km. Include that node only as the upper
    // neighbour of an E peak. Otherwise an F1 maximum near 150 km can win
    // the E search, then suppress itself in the F1 density comparison.
    let end = heights.partition_point(|&h| h <= 140.);
    e_peak(&heights[..end], &ne[..end]).filter(|(n, _)| n.is_finite() && *n > 0.)
}

impl Snapshot {
    pub fn sampling_note(&self) -> String {
        let field = ["CubeCL", "direct wgpu", "CPU"]
            .into_iter()
            .zip(self.field_steps)
            .filter(|(_, n)| *n > 0)
            .map(|(name, n)| format!("{name} {n}"))
            .collect::<Vec<_>>();
        let field = if field.is_empty() {
            "CPU simulation".to_string()
        } else {
            format!("Field-line steps ({})", field.join(", "))
        };
        let profiles = match self.profile_backend {
            Backend::CubeCl => "GPU profile sampling (CubeCL)",
            Backend::Wgpu => "GPU profile sampling (direct wgpu)",
            Backend::Cpu => "CPU profile sampling",
            Backend::Auto => "Unknown sampling backend",
        };
        format!("{field} · {profiles}")
    }

    fn geographic(&self) -> Geographic<'_> {
        Geographic {
            heights: &self.heights,
            levels: &self.levels,
            valid_at: self.valid_at,
            to_cm3: 1.,
        }
    }
}

// The same peak and layer algorithms apply to every saved geographic grid.
// Only the in-memory density unit differs. No second copy of the volume.
struct Geographic<'a> {
    heights: &'a [f64],
    levels: &'a [LatLonGrid],
    valid_at: DateTime<Utc>,
    to_cm3: f64,
}

impl Geographic<'_> {
    fn at(&self, k: usize, p: LatLon) -> f64 {
        self.levels[k].sample_profile(p.lat as f32, p.lon as f32) as f64
    }

    fn column(&self, p: LatLon) -> Option<Column> {
        let ne: Vec<_> = (0..self.levels.len())
            .map(|i| self.at(i, p) * self.to_cm3)
            .collect();
        let profile = Profile::new(
            self.heights.to_vec(),
            ne.iter().map(|&v| v.is_finite().then_some(v)).collect(),
        )
        .ok()?;
        let f2 = profile
            .f2_peak(180., 700.)
            .map(|peak| (peak.nmf2_cm3, peak.hmf2_km));
        let e = e_region_peak(self.heights, &ne);
        let f1 = f1_ledge(self.heights, &ne, e.map_or(0., |v| v.0)).filter(|&(n, h)| {
            n.is_finite()
                && f1_kept(
                    h,
                    f2.map(|v| v.1),
                    crate::iono::solar_zenith_deg(p, crate::sun::subsolar_point(self.valid_at)),
                )
        });
        Some(Column {
            profile,
            peaks: [None, e, f1, f2],
        })
    }

    fn eval(&self, p: LatLon) -> Vec<f32> {
        let Some(c) = self.column(p) else {
            return vec![];
        };
        let freq = |i: usize| c.peaks[i].map_or(f64::NAN, |(n, _)| plasma_mhz(n * 1e6));
        let hm = |i: usize| c.peaks[i].map_or(f64::NAN, |(_, h)| h);
        [
            freq(3),
            c.peaks[3].map_or(f64::NAN, |(n, _)| n * 1e-5),
            hm(3),
            c.profile.tec(Quadrature::Trapezoidal).unwrap_or(f64::NAN),
            freq(1),
            hm(1),
            freq(2),
            hm(2),
            self.density(p, 300.) * 1e-11,
        ]
        .map(|x| x as f32)
        .to_vec()
    }

    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        interpolate_height(self.heights, self.levels, p, h_km) * (self.to_cm3 * 1e6)
    }

    fn bands(&self, p: LatLon) -> Bands {
        let Some(c) = self.column(p) else {
            return [None; 4];
        };
        let ne: Vec<_> = c
            .profile
            .densities_cm3()
            .iter()
            .map(|n| n.unwrap_or(f64::NAN))
            .collect();
        std::array::from_fn(|i| {
            let (n, h) = c.peaks[i]?;
            let limit = if i == 2 { 2. } else { f64::INFINITY };
            let (lo, hi) = layer_extent(self.heights, &ne, h, n, limit)?;
            // Don't bridge a gap between the two edges of a band.
            if self
                .heights
                .iter()
                .zip(&ne)
                .any(|(&z, x)| (lo..=hi).contains(&z) && !x.is_finite())
            {
                return None;
            }
            Band::new(h, lo, hi, plasma_mhz(n * 1e6))
        })
    }
}

impl crate::ionoconfig::archive::Snapshot {
    fn geographic(&self) -> Geographic<'_> {
        Geographic {
            heights: &self.density.heights,
            levels: &self.density.levels,
            valid_at: self.density.valid,
            to_cm3: 1e-6,
        }
    }
}

impl Model for Arc<crate::ionoconfig::archive::Snapshot> {
    fn eval(&self, p: LatLon) -> Vec<f32> {
        self.geographic().eval(p)
    }
    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        self.geographic().density(p, h_km)
    }
    fn bands(&self, p: LatLon) -> Bands {
        self.geographic().bands(p)
    }
    fn note(&self) -> String {
        self.description()
    }
}

impl Model for Arc<Snapshot> {
    fn eval(&self, p: LatLon) -> Vec<f32> {
        self.geographic().eval(p)
    }
    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        self.geographic().density(p, h_km)
    }
    fn bands(&self, p: LatLon) -> Bands {
        self.geographic().bands(p)
    }
    fn note(&self) -> String {
        format!(
            "SAMI3 · valid {} UTC · generated {} UTC · {} grid · {} with fixed inputs · {} initial density{}. {}",
            self.valid_at.format("%Y-%m-%d %H:%M:%S"),
            self.completed_at.format("%Y-%m-%d %H:%M:%S"),
            self.values["grid"].as_key(),
            sami3_duration(&self.values)
                .expect("validated run duration")
                .0,
            ModelType::Sami3.option("initial").unwrap().show(&self.values["initial"]),
            self.wam_initial.as_ref().map_or_else(String::new, |s| format!(" ({s})")),
            self.sampling_note()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wam_seed_interpolates_native_grid_and_converts_to_solver_units_once() {
        let level = |n: f32| LatLonGrid {
            nlat: 2,
            nlon: 2,
            lat0: -90.,
            lon0: 0.,
            dlat: 180.,
            dlon: 180.,
            values: vec![n, 2. * n, 3. * n, 4. * n],
        };
        let volume = crate::wamipe::Density {
            valid: DateTime::UNIX_EPOCH,
            label: "test".into(),
            heights: vec![100., 300., 800.],
            levels: vec![level(1e10), level(1e11), level(5e10)],
        };
        let at = |lon, altitude_km| {
            wam_density(
                &volume,
                Position {
                    latitude_deg: 0.,
                    longitude_deg: lon,
                    altitude_km,
                },
                42.,
            )
        };
        assert!((at(0., 300.) - 200_000.).abs() < 1.);
        assert!((at(-90., 400.) - 225_000.).abs() < 1.);
        assert_eq!(at(0., 90.), 42.);
        assert_eq!(at(0., 1000.), 42.);
    }

    #[test]
    #[ignore = "downloads the current NOAA ipe10 field and runs SAMI3"]
    fn live_wam_initialized_nowcast() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let now = Utc::now();
        let mut values = ModelType::Sami3.defaults();
        values.insert("initial".into(), Val::Choice("wamipe".into()));
        let run = Arc::new(
            generate_on(
                values,
                now,
                &Progress::default(),
                crate::compute::ComputeBackend::ForceCpu,
                None,
            )
            .unwrap(),
        );
        eprintln!("{}", run.note());
        assert!(run.note().contains("WAM-IPE initial density"));
        assert!(run.wam_initial.is_some());
        assert!(run.density(LatLon::new(30., 0.), 300.) > 0.);
    }

    #[test]
    #[ignore = "runs the SAMI3 field steps and full geographic profile grid"]
    fn forced_cpu_nowcast_uses_cpu_for_both_stages() {
        let now = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        let run = generate_on(
            ModelType::Sami3.defaults(),
            now,
            &Progress::default(),
            crate::compute::ComputeBackend::ForceCpu,
            None,
        )
        .unwrap();
        eprintln!("{}", run.sampling_note());
        assert!(run.field_steps[2] > 0);
        assert_eq!(run.field_steps[0] + run.field_steps[1], 0);
        assert_eq!(run.profile_backend, Backend::Cpu);
    }

    #[test]
    #[ignore = "requires a physical compute adapter"]
    fn nowcast_uses_gpu_for_the_first_snapshot() {
        use crate::compute::ComputeBackend::{ForceCpu, ForceGpu};
        let now = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        let run = |at, backend| {
            let snap = generate_on(
                ModelType::Sami3.defaults(),
                at,
                &Progress::default(),
                backend,
                None,
            )
            .unwrap();
            eprintln!("{}", snap.sampling_note());
            snap
        };
        // Reusing a worker must not reuse a previous epoch's plasma or plan.
        let later = now + Duration::hours(6);
        let first = run(now, ForceGpu);
        let second = run(later, ForceGpu);
        for snap in [&first, &second] {
            assert!(snap.field_steps[0] + snap.field_steps[1] > 0);
            assert_eq!(snap.field_steps[2], 0);
            assert!(matches!(
                snap.profile_backend,
                Backend::CubeCl | Backend::Wgpu
            ));
            assert_eq!(snap.levels.len(), heights().len());
            assert!(snap.levels.iter().all(|g| g.values.len() == NLAT * NLON));
        }
        let cpu = run(later, ForceCpu);
        assert_eq!(cpu.profile_backend, Backend::Cpu);
        assert_eq!(
            cpu.field_steps[2],
            second.field_steps[0] + second.field_steps[1]
        );
        for (a, b) in cpu.levels.iter().zip(&second.levels) {
            for (&x, &y) in a.values.iter().zip(&b.values) {
                if x.is_nan() {
                    assert!(y.is_nan());
                } else {
                    assert!(x.is_finite() && y.is_finite());
                    assert!((x - y).abs() <= 1e-8 + 2e-4 * x.abs(), "{x} vs {y}");
                }
            }
        }
    }

    #[test]
    fn e_and_low_daytime_f1_peaks_stay_separate() {
        let alt = [95., 105., 110., 115., 130., 140., 145., 150., 155., 160.];
        let ne = [20., 60., 90., 60., 80., 140., 180., 220., 180., 160.];
        let (e, he) = e_region_peak(&alt, &ne).unwrap();
        assert!((he - 110.).abs() < 0.01);
        let (_, h1) = f1_ledge(&alt, &ne, e).unwrap();
        assert!((h1 - 150.).abs() < 0.01);
    }

    #[test]
    fn run_scale_shows_small_changes_and_preserves_the_mask() {
        let mut g = grid(vec![f32::NAN; NLAT * NLON]);
        let outputs = outputs();
        let (_, reason) = scale(&outputs[6], &g);
        assert!(reason.contains("No separate daytime F1"));
        g.values[0] = 5.351;
        let (flat, legend) = scale(&outputs[0], &g);
        assert!(legend.contains("Uniform"));
        assert!(flat.rgba(g.values[0]).is_some());
        for i in 1..100 {
            g.values[i] = if i < 50 { 5.351 } else { 5.359 };
        }
        g.values[99] = 100.;
        let (map, legend) = scale(&outputs[0], &g);
        assert!(legend.contains("MHz"));
        assert_eq!(map.rgba(5.351), map.rgba(0.));
        assert_eq!(map.rgba(5.359), map.rgba(100.));
        assert_ne!(map.rgba(5.351), map.rgba(5.359));
        assert_eq!(map.sample(&g, -90., -180.), 5.351);
        assert!(map.rgba(map.sample(&g, -87.5, -180.)).is_none());
    }

    #[test]
    fn all_durations_end_at_run_time_across_midnight() {
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 10).unwrap();
        let mut values = ModelType::Sami3.defaults();
        assert_eq!(sami3_duration(&values), Some(("Nowcast", 60)));
        assert!(!values.contains_key("utc") && !values.contains_key("seconds"));
        for (key, label, seconds) in [
            ("nowcast", "Nowcast", 60),
            ("1h", "1 Hour", 3600),
            ("12h", "12 Hours", 43200),
        ] {
            values.insert("duration".into(), Val::Choice(key.into()));
            assert_eq!(sami3_duration(&values), Some((label, seconds)));
            let (start, end) = run_window(&values, now).unwrap();
            assert_eq!(end, now);
            assert_eq!(start, now - Duration::seconds(seconds));
        }
    }
}
