//! Snapshot selected placements at Run. Any frequency or soil changes are
//! solved on the raytrace worker, leaving the library's design unchanged.
use crate::antenna::{
    model::{AntennaModel, Ground},
    mom,
    store::AntennaStore,
    Pattern,
};
use crate::locations::Placement;
use hf_raytracers::{Pattern as RayPattern, Station};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Endpoint(Option<Selected>);

#[derive(Clone)]
struct Selected {
    name: String,
    azimuth_deg: f64,
    model: Option<Arc<AntennaModel>>,
    saved: Option<Arc<Pattern>>,
    fixed_components: Option<bool>,
    soil: Option<(f64, f64)>,
}

impl Endpoint {
    pub fn capture(
        placement: &Placement,
        store: &AntennaStore,
        ground: Option<(f64, f64)>,
    ) -> Self {
        let idx = store.find(&placement.antenna_id);
        Self(Some(Selected {
            name: idx
                .map(|i| store.items()[i].name.clone())
                .unwrap_or_else(|| placement.antenna_id.clone()),
            azimuth_deg: placement.azimuth_deg,
            model: idx.and_then(|i| store.model(i)),
            saved: idx.and_then(|i| store.pattern(i)),
            fixed_components: idx.and_then(|i| store.items()[i].fixed_components),
            soil: ground,
        }))
    }

    pub(super) fn apply(&self, station: &mut Station, mhz: f64) -> Result<String, String> {
        let Some(selected) = &self.0 else {
            station.antenna = None;
            station.orientation_deg = 0.;
            return Ok("isotropic (0 dBi)".into());
        };
        let pattern = selected
            .pattern(mhz)
            .map_err(|e| format!("Could not use {} at {mhz} MHz. {e}", selected.name))?;
        station.antenna = Some(Arc::new(pattern));
        // Both grids use model +x minus the geographic look bearing. The
        // engine already reverses the arrival direction at the receiver.
        station.orientation_deg = selected.azimuth_deg;
        if selected.fixed_components.is_some() {
            if let Some(p) = &selected.saved {
                return Ok(format!(
                    "{} (+x {:.1}°, fixed {} MHz pattern)",
                    selected.name, selected.azimuth_deg, p.freq_mhz
                ));
            }
        }
        Ok(format!(
            "{} (+x {:.1}°)",
            selected.name, selected.azimuth_deg
        ))
    }
}

impl Selected {
    fn pattern(&self, mhz: f64) -> Result<RayPattern, String> {
        if let Some(polarized) = self.fixed_components {
            // Fixed patterns are explicitly independent of soil and carrier.
            // Attach the same gain table to each carrier in a frequency sweep.
            let p = self
                .saved
                .as_ref()
                .ok_or("The imported pattern is missing.")?;
            return RayPattern::new(
                mhz,
                p.el_min_deg,
                p.total.clone(),
                polarized.then(|| [p.horizontal.clone(), p.vertical.clone()]),
            )
            .map_err(|e| e.to_string());
        }
        // The library's asynchronous pattern_over can return the original
        // pattern while a soil solve is pending. A frozen trace needs the
        // requested soil from the first run. Free-space models stay in space.
        let matching_soil = match (self.soil, self.model.as_deref()) {
            (None, _) => true,
            (Some((eps_r, sigma)), Some(m)) => {
                !m.ground.has_ground() || m.ground == Ground::Real { eps_r, sigma }
            }
            (Some(_), None) => self.saved.as_ref().is_some_and(|p| p.el_min_deg == -90),
        };
        let pattern = if let Some(p) = self
            .saved
            .as_deref()
            .filter(|p| matching_soil && p.freq_mhz == mhz)
        {
            p.clone()
        } else {
            let mut model = self
                .model
                .as_deref()
                .ok_or("The antenna model is unavailable.")?
                .clone();
            model.freq_mhz = mhz;
            if let Some((eps_r, sigma)) = self.soil.filter(|_| model.ground.has_ground()) {
                model.ground = Ground::Real { eps_r, sigma };
            }
            mom::solve(&model)?.pattern
        };
        RayPattern::new(
            pattern.freq_mhz,
            pattern.el_min_deg,
            pattern.total,
            Some([pattern.horizontal, pattern.vertical]),
        )
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::antenna::formats::Format;
    use crate::geo::LatLon;
    use crate::raytraces::{solve, Options, RunMode, Section};
    use hf_raytracers::{Chapman, Control, Geo, Launch};

    fn placement(antenna_id: String, azimuth_deg: f64) -> Placement {
        Placement {
            id: "test".into(),
            antenna_id,
            azimuth_deg,
            height_agl_m: 10.,
        }
    }

    #[test]
    fn exported_patterns_reopen_and_keep_bearing_for_every_carrier() {
        use crate::antenna::formats;
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("sweep.csv");
        let mut data = "Frequency [MHz],Theta [deg],Phi [deg],Gain [dBi]\n".to_string();
        for f in [7, 14] {
            for t in [0, 45, 90] {
                for p in [0, 90, 180, 270] {
                    let g = if p == 90 { f } else { 1 };
                    data.push_str(&format!("{f},{t},{p},{g}\n"));
                }
            }
        }
        std::fs::write(&input, data).unwrap();
        let formats::Import::Patterns(patterns) =
            formats::read(&input, Default::default()).unwrap()
        else {
            panic!()
        };
        let open = || AntennaStore::open(Some(d.path().into()));
        let ids = open().add_patterns("sweep.csv", patterns).unwrap();
        std::fs::remove_file(input).unwrap();
        let mut store = open();
        assert_eq!(store.len(), 2);
        for (id, expected) in ids.iter().zip([7., 14.]) {
            let i = store.find(id).unwrap();
            assert!(store.model(i).is_none());
            assert_eq!(store.items()[i].fixed_components, Some(false));
            assert_eq!(
                store.pattern_over(i, Some((10., 0.01))).unwrap().at(45, 90),
                expected as f32
            );
            let endpoint = Endpoint::capture(&placement(id.clone(), 135.), &store, Some((40., 1.)));
            for mhz in [7., 11., 14.] {
                let mut station = Station::at(Geo::new(0., 0.));
                let label = endpoint.apply(&mut station, mhz).unwrap();
                assert!(label.contains("fixed"));
                assert_eq!(station.antenna.as_ref().unwrap().mhz, mhz);
                assert_eq!(station.gain(Launch::new(45., 45.), None), Some(expected));
                assert_eq!(station.gain(Launch::new(135., 45.), None), Some(1.));
            }
            store.remove(i).unwrap();
        }
        assert!(open().is_empty());
    }

    #[test]
    fn homing_uses_selected_gains_at_the_launch_and_arrival_bearings() {
        let mut store = AntennaStore::open(None);
        let model = AntennaModel::dipole(14., 10., Ground::FreeSpace);
        let i = store.add(&model, Format::Builtin, "test").unwrap();
        let mut solution = mom::solve(&model).unwrap();
        // An eastward equatorial path sees model azimuths 45° and 60°
        // when the two +x bearings are 135° and 330° respectively.
        let p = &mut solution.pattern;
        for el in 0..=90 {
            for (az, gain) in [(45, 3.), (60, 7.)] {
                let index = p.index(el, az);
                p.total[index] = gain;
                p.horizontal[index] = gain - 1.;
                p.vertical[index] = gain - 6.;
            }
        }
        store.set_solution(i, &solution).unwrap();
        let at = Geo::new(0., 175.);
        let section = Section {
            center: LatLon::new(at.lat, at.lon),
            az_deg: 90.,
            max_km: 1700.,
        };
        let options = Options {
            mode: RunMode::Homing,
            max_hops: 1,
            ..Options::default()
        };
        let signal = |a: &Station, b: &Station| {
            let result = solve::run(
                section,
                &options,
                &Chapman::default(),
                a,
                b,
                &Control::default(),
            )
            .unwrap();
            let ray = &result.rays[0];
            assert_eq!(ray.metrics.takeoff_gain_dbi.is_some(), a.antenna.is_some());
            assert_eq!(ray.metrics.arrival_gain_dbi.is_some(), b.antenna.is_some());
            if b.antenna.is_some() {
                assert!((ray.metrics.takeoff_gain_dbi.unwrap() - 3.).abs() < 1e-6);
                assert!((ray.metrics.arrival_gain_dbi.unwrap() - 7.).abs() < 1e-6);
                assert!(ray.label.contains("TX gain +3.0 dBi · RX gain +7.0 dBi"));
            }
            ray.metrics.signal_dbm.unwrap()
        };
        let mut a = Station::at(at);
        let mut b = Station::at(at.destination(section.az_deg, section.max_km));
        let base = signal(&a, &b);
        let capture = |az| {
            Endpoint::capture(
                &placement(store.items()[i].id.clone(), az),
                &store,
                Some((13., 0.005)),
            )
        };
        capture(135.).apply(&mut a, 14.).unwrap();
        assert!((signal(&a, &b) - base - 3.).abs() < 1e-6);
        capture(330.).apply(&mut b, 14.).unwrap();
        assert!((signal(&a, &b) - base - 10.).abs() < 1e-6);
        let look = Launch::new(270., 15.);
        assert!((b.gain(look, Some(1.)).unwrap() - 6.).abs() < 1e-6);
        assert!((b.gain(look, Some(0.)).unwrap() - 1.).abs() < 1e-6);
        assert_eq!(b.height_m, 0.);
    }

    #[test]
    fn frequency_and_soil_are_solved_on_a_private_copy() {
        let mut store = AntennaStore::open(None);
        let mut model = AntennaModel::dipole(14.15, 10., Ground::Perfect);
        let i = store.add(&model, Format::Builtin, "test").unwrap();
        store.set_solution(i, &mom::solve(&model).unwrap()).unwrap();
        let selected = placement(store.items()[i].id.clone(), 0.);
        let endpoint = Endpoint::capture(&selected, &store, Some((13., 0.005)));
        let mut station = Station::default();
        model.ground = Ground::Real {
            eps_r: 13.,
            sigma: 0.005,
        };
        for mhz in [14.15, 14.0971] {
            endpoint.apply(&mut station, mhz).unwrap();
            model.freq_mhz = mhz;
            let expected = mom::solve(&model).unwrap().pattern.gain(24., 90.);
            let actual = station.gain(Launch::new(270., 24.), None).unwrap();
            assert!((actual - f64::from(expected)).abs() < 1e-5);
            assert_eq!(station.antenna.as_ref().unwrap().mhz, mhz);
        }
        assert_eq!(store.model(i).unwrap().ground, Ground::Perfect);
        assert_eq!(store.pattern(i).unwrap().freq_mhz, 14.15);
    }

    #[test]
    fn only_an_unselected_placement_defaults_to_isotropic() {
        let mut station = Station::default();
        assert!(Endpoint::default()
            .apply(&mut station, 14.)
            .unwrap()
            .contains("isotropic"));
        assert!(station.antenna.is_none());
        let missing = placement("unknown".into(), 0.);
        let selected = Endpoint::capture(&missing, &AntennaStore::open(None), None);
        assert!(selected.apply(&mut station, 14.).is_err());
    }
}
