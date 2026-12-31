use super::super::RunMode;
use super::*;
use crate::geo::LatLon;
use hf_raytracers::{dipole, Chapman, Geo, OffGreatCircle, PathPolicy};

// Near the skip edge both scalar roots reach B. A northward density
// gradient bends them by different amounts. Remove the magnetic field
// in the control because D, I and K can bend in radial density alone.
struct Layer(bool);

impl Medium for Layer {
    fn ne(&self, p: Vec3) -> f64 {
        let scale = if self.0 {
            (1. + 2. * p.unit().2).max(0.)
        } else {
            1.
        };
        Chapman::default().ne(p) * scale
    }

    fn field(&self, p: Vec3) -> Vec3 {
        if self.0 {
            dipole(p)
        } else {
            Vec3::default()
        }
    }

    fn stratified(&self) -> bool {
        !self.0
    }
}

const SKIP_KM: f64 = 1238.18115646;

fn options(method: Method) -> Options {
    Options {
        method,
        mode: RunMode::Homing,
        max_hops: 1,
        off_gc: OffGreatCircle {
            policy: PathPolicy::OffGreatCircleOnly,
            threshold_km: 1.,
            initial_span_deg: 6.,
            max_span_deg: 6.,
            max_extra: 32,
            ..Default::default()
        },
        ..Options::default()
    }
}

fn solve(o: &Options, km: f64, tilted: bool, blocked: bool) -> Result<Output, String> {
    let tx = Station::at(Geo::new(0., 175.));
    let mut rx = Station::at(tx.at.destination(90., km));
    if blocked {
        rx.horizon = Some(vec![89.; 4].into());
    }
    let section = Section {
        center: LatLon::new(0., 175.),
        az_deg: 90.,
        max_km: km,
    };
    run(section, o, &Layer(tilted), &tx, &rx, &Control::default())
}

#[test]
fn all_methods_verify_displaced_paths_and_reject_radial_controls() {
    for method in Method::ALL {
        let mut o = options(method);
        let displaced =
            solve(&o, SKIP_KM, true, false).unwrap_or_else(|e| panic!("{method:?}: {e}"));
        assert!(displaced.summary.contains("3D short arc"));
        for ray in &displaced.rays {
            assert!(
                ray.label.contains("Non-great-circle · az "),
                "{method:?} {}",
                ray.label
            );
            assert!(ray.label.contains("peak cross-track") && ray.label.contains("km left"));
            assert!(
                ray.points
                    .iter()
                    .any(|p| p.cross_km >= o.off_gc.threshold_km),
                "{method:?}"
            );
            let end = ray.points.last().unwrap();
            assert!((end.distance_km - SKIP_KM).abs() <= o.miss_km);
            assert!(end.cross_km.abs() <= o.miss_km);
            assert!(ray.metrics.loss_db.is_some_and(f64::is_finite));
        }
        let rejected = solve(&o, SKIP_KM, false, false).err().unwrap();
        assert!(
            rejected.contains("1 km of cross-track"),
            "{method:?}: {rejected}"
        );
        // Confirm that a missing 3D path wasn't the reason for rejection.
        o.off_gc.policy = PathPolicy::Automatic;
        let radial = solve(&o, SKIP_KM, false, false).unwrap_or_else(|e| panic!("{method:?}: {e}"));
        assert!(radial
            .rays
            .iter()
            .all(|r| r.label.contains("Great-circle · az ")));
    }
}

#[test]
fn ranges_filter_each_root_and_require_both_members_of_an_airy_pair() {
    let mut o = options(Method::C);
    o.mode = RunMode::Ranges;
    o.off_gc.threshold_km = 5.;
    o.off_gc.policy = PathPolicy::Automatic;
    let both = solve(&o, SKIP_KM, true, false).unwrap();
    assert!(both.summary.contains("1 of 2 rays non-great-circle"));
    assert!(both.rays.iter().all(|r| r.metrics.arrival_miss_km.is_some_and(|d| d <= o.miss_km)));
    o.off_gc.policy = PathPolicy::OffGreatCircleOnly;
    let strict = solve(&o, SKIP_KM, true, false).unwrap();
    assert_eq!(strict.rays.len(), 1);
    assert!(strict.rays[0].label.contains("Non-great-circle"));
    o.method = Method::J;
    let err = solve(&o, SKIP_KM, true, false).err().unwrap();
    assert!(err.contains("5 km of cross-track"), "{err}");
    o.off_gc.policy = PathPolicy::Automatic;
    let pair = solve(&o, SKIP_KM, true, false).unwrap();
    assert_eq!(pair.rays.len(), 2);
    assert_eq!(pair.rays[0].metrics.loss_db, pair.rays[1].metrics.loss_db);
}

#[test]
fn long_volume_reserves_the_search_budget_and_honors_b_terrain() {
    let mut o = options(Method::G);
    o.off_gc.policy = PathPolicy::Automatic;
    o.max_seeds = 4;
    o.max_hops = 16;
    let km = 1.5 * PI * EARTH;
    let long = solve(&o, km, false, false).unwrap();
    assert!(long.summary.contains("3D long arc"));
    assert!(long
        .rays
        .iter()
        .any(|r| (r.points.last().unwrap().distance_km - km).abs() <= o.miss_km));
    assert!(long.rays.iter().all(|r| r.label.contains("az 90.00°")));
    let err = solve(&o, km, false, true).err().unwrap();
    assert!(err.contains("terrain blocked"), "{err}");
}
