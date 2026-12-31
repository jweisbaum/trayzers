//! Electron density along the selected section. Sampling uses only the
//! supplied snapshot and keeps gaps transparent, including at model limits.

use crate::geo::{destination, EARTH_RADIUS_KM};
use crate::ionoconfig::IonoConfig;
pub use crate::ionomodel::supports_density as supports;
use crate::ionomodel::{density_column, wam::wam_column, Drivers, Env};
use crate::raytraces::Section;
use crate::wamipe;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone)]
pub enum Input {
    WamIpe(Arc<wamipe::Density>),
    Config(IonoConfig, Drivers, Env),
}

/// Uniform, endpoint-inclusive samples from A to the end of the slice
/// and sea level to top_km. Row zero is sea level.
pub struct Grid {
    pub nx: usize,
    pub nz: usize,
    pub max_km: f64,
    pub top_km: f64,
    /// Electron density in m⁻³ at [iz * nx + ix]. NaN means no coverage.
    pub values: Vec<f32>,
}

pub fn sample(section: Section, input: &Input, cancelled: &AtomicBool) -> Result<Grid, String> {
    let check = || {
        if cancelled.load(Ordering::Relaxed) || crate::priority::active() {
            Err("Density sampling cancelled.".to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    let max_km = section.max_km;
    if !max_km.is_finite() || max_km <= 0. || !section.az_deg.is_finite() {
        return Err("Choose a valid slice path to display electron density.".into());
    }
    // About 20 km horizontally for regional slices, bounded for long arcs.
    let nx = (max_km / 20.).ceil().clamp(256., 800.) as usize + 1;
    let heights: Vec<_> = (0..=1000).step_by(2).map(f64::from).collect();
    let nz = heights.len();
    let column = match input {
        Input::WamIpe(density) => wam_column(density, &heights)?,
        Input::Config(c, drivers, env) => density_column(c, drivers, env, &heights)?,
    };
    let columns: Result<Vec<_>, String> = (0..nx)
        .into_par_iter()
        .map(|ix| {
            check()?;
            let angle = (max_km / EARTH_RADIUS_KM) * (ix as f64 / (nx - 1) as f64);
            Ok(column(destination(section.center, section.az_deg, angle)))
        })
        .collect();
    let columns = columns?;
    check()?;
    let mut values = vec![f32::NAN; nx * nz];
    for (ix, col) in columns.into_iter().enumerate() {
        for (iz, n) in col.into_iter().enumerate() {
            let n = n as f32;
            if n.is_finite() && n >= 0. {
                values[iz * nx + ix] = n;
            }
        }
    }
    if !values.iter().any(|&n| n > 0.) {
        return Err("No electron density coverage along this slice.".into());
    }
    Ok(Grid {
        nx,
        nz,
        max_km,
        top_km: 1000.,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use crate::ionoconfig::{ModelType, Val};
    use crate::ionomodel::{self, sami3};
    use crate::realtime::LatLonGrid;
    use chrono::{TimeZone, Utc};

    fn config(model: ModelType) -> IonoConfig {
        IonoConfig {
            id: "sample".into(),
            name: "Test".into(),
            model,
            values: model.defaults(),
            saved_at: String::new(),
            sami3: None,
            archive: None,
            capture: None,
        }
    }

    fn grid(row: [f32; 4]) -> LatLonGrid {
        LatLonGrid {
            nlat: 3,
            nlon: 4,
            lat0: -90.,
            lon0: 0.,
            dlat: 90.,
            dlon: 90.,
            values: row.repeat(3),
        }
    }

    fn path() -> Section {
        Section {
            center: LatLon::new(0., 90.),
            az_deg: 90.,
            max_km: EARTH_RADIUS_KM * std::f64::consts::PI,
        }
    }

    #[test]
    fn wam_uses_native_heights_and_wraps_longitudes_past_the_date_line() {
        let data = Input::WamIpe(Arc::new(wamipe::Density {
            valid: Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap(),
            label: "test".into(),
            heights: vec![90., 110., 170., 1000.],
            levels: vec![
                grid([1e8; 4]),
                grid([1e10, 2e10, 3e10, 4e10]),
                grid([3e10, 4e10, 5e10, 6e10]),
                grid([1e9; 4]),
            ],
        }));
        assert!(sample(path(), &data, &AtomicBool::new(true)).is_err());
        let g = sample(path(), &data, &AtomicBool::new(false)).unwrap();
        assert_eq!(g.max_km, path().max_km);
        assert_eq!(g.top_km, 1000.);
        assert_eq!(g.values.len(), g.nx * g.nz);
        let at = |ix, h: usize| g.values[(h / 2) * g.nx + ix];
        assert!(at(0, 88).is_nan());
        assert_eq!(at(0, 90), 1e8);
        assert_eq!(at(0, 110), 2e10);
        assert!((at(g.nx / 2, 140) / 4e10 - 1.).abs() < 1e-6);
        assert_eq!(at(g.nx - 1, 170), 6e10);
        assert_eq!(at(g.nx - 1, 1000), 1e9);
    }

    #[test]
    fn sami3_converts_units_once_and_preserves_gaps() {
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        let mut c = config(ModelType::Sami3);
        assert!(!supports(&c));
        c.sami3 = Some(Arc::new(sami3::Snapshot {
            wam_initial: None,
            used: Default::default(),
            field_steps: [0; 3],
            profile_backend: Default::default(),
            values: c.values.clone(),
            valid_at: time,
            completed_at: time,
            heights: vec![90., 300., 600.],
            levels: vec![grid([1e3; 4]), grid([3e5; 4]), grid([f32::NAN; 4])],
        }));
        assert!(supports(&c));
        let input = Input::Config(c, Drivers::quiet(time), Env::embedded(time));
        let g = sample(path(), &input, &AtomicBool::new(false)).unwrap();
        assert!(g.values[0].is_nan());
        assert_eq!(g.values[150 * g.nx], 3e11);
        assert!(g.values[151 * g.nx].is_nan());
    }

    #[test]
    fn library_density_matches_point_models_without_filling_missing_regions() {
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        let d = Drivers::quiet(time);
        let env = Env::embedded(time);
        let section = Section {
            center: LatLon::new(40., -75.),
            az_deg: 90.,
            max_km: 1500.,
        };
        let cancel = AtomicBool::new(false);
        for kind in [ModelType::Iri2026, ModelType::NeQuick2] {
            let c = config(kind);
            let expected = ionomodel::build(&c, &d, &env)
                .unwrap()
                .density(section.center, 300.);
            let g = sample(section, &Input::Config(c, d.clone(), env.clone()), &cancel).unwrap();
            assert!((g.values[150 * g.nx] as f64 / expected - 1.).abs() < 1e-6);
            if kind == ModelType::Iri2026 {
                assert!(g.values[0].is_nan());
            }
        }
        let mut iri = config(ModelType::Iri2026);
        iri.values.insert("ne".into(), Val::Toggle(false));
        assert!(!supports(&iri));
        assert!(!supports(&config(ModelType::Nedm)));
        let echaim = Input::Config(config(ModelType::EChaim), d, env);
        assert!(matches!(sample(path(), &echaim, &cancel), Err(e) if e.contains("coverage")));
    }
}
