//! Import saved geographic nodes without routing them through the display
//! sampler. Each source has one physical longitude period and its own z knots.
use super::*;
use crate::realtime::LatLonGrid;
use hf_raytracers::Source as ModelSource;

struct Native<'a> {
    grid: &'a LatLonGrid,
    levels: &'a [LatLonGrid],
    nx: usize,
}

impl<'a> Native<'a> {
    fn new(heights: &[f64], levels: &'a [LatLonGrid]) -> Result<Self, String> {
        let grid = levels.first().ok_or("Missing density grid.")?;
        let cells = grid
            .nlat
            .checked_mul(grid.nlon)
            .ok_or("Invalid density grid size.")?;
        if heights.len() < 2
            || heights.len() != levels.len()
            || heights[0] < 0.
            || !heights
                .windows(2)
                .all(|w| w[0].is_finite() && w[0] < w[1] && w[1].is_finite())
            || grid.nlat < 2
            || grid.nlon < 2
            || ![grid.lat0, grid.lon0, grid.dlat, grid.dlon]
                .into_iter()
                .all(f64::is_finite)
            || grid.dlat <= 0.
            || grid.dlon <= 0.
            || levels.iter().any(|l| {
                l.nlat != grid.nlat
                    || l.nlon != grid.nlon
                    || l.lat0 != grid.lat0
                    || l.lon0 != grid.lon0
                    || l.dlat != grid.dlat
                    || l.dlon != grid.dlon
                    || l.values.len() != cells
            })
        {
            return Err("Inconsistent native density levels or coordinates.".into());
        }
        // SAMI3 includes the closing meridian. ipe10 normally omits it.
        let periodic = |n: usize| (grid.dlon as f64 * n as f64 - 360.).abs() < 1e-3;
        let nx = if periodic(grid.nlon) {
            grid.nlon
        } else if periodic(grid.nlon - 1) {
            grid.nlon - 1
        } else {
            return Err("Expected a complete longitude period.".into());
        };
        Ok(Self { grid, levels, nx })
    }

    fn volume(
        &self,
        source: ModelSource,
        heights: Vec<f64>,
        ctl: &Control,
        prepare: impl Fn(LatLon, &mut [f64]) -> Result<(), hf_raytracers::Error> + Sync,
    ) -> Result<Volume, String> {
        let g = self.grid;
        let prefix = heights.len() - self.levels.len();
        Volume::prepare_native(
            source,
            heights,
            (g.lat0 as f64, g.dlat as f64, g.nlat),
            (g.lon0 as f64, self.nx),
            DensityUnit::PerM3,
            |i, j, out| {
                let cell = i * g.nlon + j;
                for (dst, l) in out[prefix..].iter_mut().zip(self.levels) {
                    let mut n = l.values[cell];
                    if !n.is_finite() && j == 0 && self.nx < g.nlon {
                        n = l.values[cell + self.nx];
                    }
                    *dst = n as f64;
                }
                let at = LatLon::new(
                    g.lat0 as f64 + g.dlat as f64 * i as f64,
                    g.lon0 as f64 + g.dlon as f64 * j as f64,
                );
                prepare(at, out)
            },
            ctl,
        )
        .map_err(|e| format!("Could not prepare native density volume. {e}"))
    }
}

/// Check the same grid metadata as the solver without loading or sampling
/// any density values while the verification setup page is open.
pub(in crate::raytraces) fn supports_volume(source: &Source<'_>) -> bool {
    let valid = |d: &wamipe::Density| Native::new(&d.heights, &d.levels).is_ok();
    match source {
        Source::WamIpe(d) => valid(d),
        Source::Config(c) if !supports(c) => false,
        Source::Config(c) => match c.model {
            ModelType::Sami3 => c.sami3.as_ref().is_some_and(|s| {
                Native::new(&s.heights, &s.levels).is_ok()
            }),
            ModelType::Archive(_) => c.archive.as_ref().is_some_and(|a| valid(&a.density)),
            ModelType::WamCapture => c.capture.as_ref().is_some_and(|w| valid(&w.density)),
            // Continuous models generate their geographic volume at run time.
            _ => true,
        },
    }
}

pub(super) fn wam_density(d: &wamipe::Density, ctl: &Control) -> Result<Volume, String> {
    density_volume(d, Provider::WamIpe, ctl)
}

pub(super) fn archive_density(c: &IonoConfig, ctl: &Control) -> Result<(Volume, String), String> {
    use crate::ionoconfig::archive::Source;
    let a = c.archive.as_ref().filter(|_| c.ready()).ok_or("Missing saved archive grid.")?;
    let provider = match a.source {
        Source::Gis => Provider::Gis,
        Source::Wam => Provider::WamIpe,
        Source::Icon => Provider::IconSami3,
    };
    Ok((density_volume(&a.density, provider, ctl)?, format!("{} · {}", c.name, a.description())))
}

fn density_volume(d: &wamipe::Density, provider: Provider, ctl: &Control) -> Result<Volume, String> {
    let alt = &d.heights;
    let native = Native::new(alt, &d.levels)?;
    // Add only the vacuum boundary below the first measured level.
    let transition = (alt[1] - alt[0]).min(10.).min(alt[0] / 2.);
    // GIS already includes a measured sea-level node.
    let mut z = if alt[0] == 0. { vec![] } else { vec![0., alt[0] - transition] };
    let prefix = z.len();
    z.extend_from_slice(alt);
    let source = ModelSource::new(provider, &d.label, d.valid.timestamp());
    native.volume(source, z, ctl, |_, out| {
        out[..prefix].fill(0.);
        if !out[prefix..].iter().any(|&n| n > 0.) {
            return Err(hf_raytracers::Error::Missing("empty plasma profile"));
        }
        Ok(())
    })
}

pub(super) fn sami_density(
    c: &IonoConfig,
    drivers: &Drivers,
    env: &Env,
    ctl: &Control,
) -> Result<(Volume, String), String> {
    let snapshot = c
        .sami3
        .as_ref()
        .filter(|_| c.ready())
        .ok_or("Generate SAMI3 first.")?;
    let native = Native::new(&snapshot.heights, &snapshot.levels)?;
    let label = ionomodel::config_label(c);
    let source = ModelSource::new(Provider::Sami3, &label, snapshot.valid_at.timestamp());
    let quick = background(ModelType::Sami3, drivers, env)?;
    // Keep the configured lower-atmosphere background below the first
    // snapshot level. The state above it is copied at every original knot.
    let mut z: Vec<f64> = (0..=TOP_KM)
        .step_by(5)
        .map(|k| k as f64)
        .take_while(|&h| h < snapshot.heights[0])
        .collect();
    let prefix = z.len();
    z.extend_from_slice(&snapshot.heights);
    let gaps = AtomicUsize::new(0);
    let volume = native.volume(source, z.clone(), ctl, |at, out| {
        out[..prefix].fill(f64::NAN);
        for n in &mut out[prefix..] {
            *n *= 1e6; // Saved cm⁻³ to raytracer m⁻³, exactly once.
        }
        let n = fill_gaps(ModelType::Sami3, at, &z, out, quick.as_ref());
        gaps.fetch_add(n, Ordering::Relaxed);
        Ok(())
    })?;
    let missing = gaps.into_inner();
    let total = native.grid.nlat * native.nx * z.len();
    if missing == total {
        return Err(format!("{label} has no density coverage on this grid."));
    }
    let note = format!("{label} · {} UTC · native {} × {} × {} density grid · NeQuick 2 filled {missing} of {total} density samples",
        snapshot.valid_at.format("%Y-%m-%d %H:%M"), native.grid.nlat,native.nx,snapshot.heights.len());
    Ok((volume, note))
}
