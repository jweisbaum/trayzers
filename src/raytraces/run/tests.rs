use super::*;
use crate::geo::LatLon;
use crate::raytraces::{Options, Section};
use hf_raytracers::{Chapman, OffGreatCircle, PathPolicy, Vec3};

// The 14 MHz Chapman skip edge supports J's Airy pair as well as F.
pub(in crate::raytraces) fn ensemble(mode: RunMode) -> Run {
    Run {
        elapsed: None,
        id: 7,
        section: Section {
            center: LatLon::new(0., 175.),
            az_deg: 90.,
            max_km: 1238.18115646,
        },
        from_b: false,
        options: Options {
            ensemble: true,
            method: Method::J, // Previous selection must not force the ensemble into homing.
            mode,
            min_deg: 12.,
            max_deg: 12.,
            max_hops: 1,
            mhz: 14.,
            power_w: 10.,
            ranges: ranges::Settings {
                start_mhz: 14.,
                stop_mhz: 50.,
                step_mhz: 36.,
                max_w: 1.,
                ..Default::default()
            },
            ..Default::default()
        },
        layers: vec![],
        failures: vec![],
    }
}

pub(in crate::raytraces) fn solve_run(
    mode: RunMode,
    sites: Sites,
    progress: &Progress,
) -> Result<Run, String> {
    ensemble(mode).solve(&Chapman::default(), DateTime::UNIX_EPOCH, sites, progress)
}

// A northward gradient on an equatorial path across the date line bends
// both 14 MHz branches out of the endpoint plane. At 50 MHz neither returns.
struct Tilt;

impl Medium for Tilt {
    fn ne(&self, p: Vec3) -> f64 {
        Chapman::default().ne(p) * (1. + 2. * p.unit().2).max(0.1)
    }
}

fn reverse_volume(mode: RunMode, policy: PathPolicy) -> Run {
    let mut run = ensemble(mode);
    run.from_b = true;
    run.options.ensemble = false;
    run.options.method = Method::C;
    run.options.search_step_deg = 2.;
    run.options.miss_km = 0.05;
    run.options.max_seeds = 16;
    run.options.off_gc = OffGreatCircle {
        policy,
        threshold_km: 0.5,
        initial_span_deg: 6.,
        max_span_deg: 6.,
        az_step_deg: 3.,
        max_extra: 16,
        ..OffGreatCircle::default()
    };
    run
}

#[test]
fn reversed_volume_range_winner_matches_the_fixed_homing_link() {
    let time = DateTime::UNIX_EPOCH;
    for policy in [PathPolicy::Automatic, PathPolicy::OffGreatCircleOnly] {
        let mut powers = Vec::new();
        for mode in [RunMode::Homing, RunMode::Ranges] {
            let run = reverse_volume(mode, policy);
            let sites = Sites::default();
            let rx = Geo::new(run.section.center.lat, run.section.center.lon);
            let noise_dbm = -174.
                + 10. * run.options.bandwidth_hz.log10()
                + sites.noise.figure_db(rx, time, 14.);
            let progress = Progress::default();
            let run = run
                .solve(&Tilt, time, sites, &progress)
                .unwrap_or_else(|e| panic!("{policy:?} {mode:?}: {e}"));
            let scanning = mode == RunMode::Ranges;
            assert_eq!(
                progress.completed.load(Ordering::Relaxed),
                if scanning { 2 } else { 1 }
            );
            assert!(run.failures.is_empty());
            assert_eq!(run.layers.len(), 1);
            let layer = &run.layers[0];
            assert!(layer.name.contains("3D") && layer.name.contains("14 MHz"));
            assert!(layer.from_b);
            assert!(layer.peak_cross_km.unwrap() >= run.options.off_gc.threshold_km);
            assert!(layer.details.contains("B → A"));
            assert!(layer.details.contains(&run.options.route_summary()));
            assert!(layer
                .rays
                .iter()
                .any(|ray| ray.label.contains("Non-great-circle")));
            let mut strongest = f64::NEG_INFINITY;
            for ray in &layer.rays {
                if policy == PathPolicy::OffGreatCircleOnly {
                    assert!(ray.label.contains("Non-great-circle"), "{}", ray.label);
                }
                // In the slice, B remains on the right even when it transmits.
                let first = ray.points.first().unwrap();
                let last = ray.points.last().unwrap();
                assert!((first.distance_km - run.section.max_km).abs() < 1e-6);
                assert!(
                    last.distance_km.abs() <= run.options.miss_km + 1e-6,
                    "{last:?}"
                );
                // North is to the right when transmitting westward from B.
                assert!(ray.label.contains("km right"), "{}", ray.label);
                assert!(ray.points.iter().any(|p| p.cross_km < -0.5));
                assert!(first.cross_km.abs() < 1e-6);
                assert!(last.cross_km.abs() <= run.options.miss_km);
                assert_eq!(ray.metrics.hop, 1);
                let dbm = ray.metrics.signal_dbm.unwrap();
                let tx_dbm = if scanning { 30. } else { 40. };
                assert!((dbm + ray.metrics.loss_db.unwrap() - tx_dbm).abs() < 1e-9);
                strongest = strongest.max(dbm);
            }
            powers.push(strongest);
            if scanning {
                let report = layer.report.as_ref().unwrap();
                assert_eq!(report.samples.len(), 2);
                assert_eq!(report.samples[1].mhz, 50.);
                assert!(report.samples[1].link.is_err());
                assert_eq!(report.best().mhz, 14.);
                let link = report.best().link.as_ref().unwrap();
                assert!((link.snr_db - (strongest - noise_dbm)).abs() < 1e-9);
            } else {
                assert!(layer.report.is_none());
            }
        }
        // The scan ceiling is 1 W, the fixed transmitter is 10 W.
        assert!((powers[0] - powers[1] - 10.).abs() < 1e-6);
    }
}

#[test]
fn strict_volume_ensemble_never_substitutes_in_plane_arrivals() {
    let mut run = reverse_volume(RunMode::Homing, PathPolicy::OffGreatCircleOnly);
    run.options.ensemble = true;
    // The radial profile has verified direct arrivals. A large excursion
    // requirement excludes even small O/X deflections in the dipole field.
    run.options.off_gc.threshold_km = 1000.;
    run.options.off_gc.az_step_deg = 6.;
    run.options.off_gc.adaptive = false;
    run.options.search_step_deg = 4.;
    run.options.max_seeds = 8;
    let progress = Progress::default();
    let error = run
        .solve(
            &Chapman::default(),
            DateTime::UNIX_EPOCH,
            Sites::default(),
            &progress,
        )
        .err()
        .expect("a method fell back to the great circle");
    assert_eq!(
        progress.completed.load(Ordering::Relaxed),
        Method::ALL.len()
    );
    for method in Method::ALL {
        assert!(error.contains(&format!("{method:?} · ")), "{error}");
    }
}

#[test]
fn ensemble_runs_all_methods_with_shared_settings_and_distinct_layers() {
    for mode in [RunMode::Fan, RunMode::Homing, RunMode::Ranges] {
        let progress = Progress::default();
        let run = solve_run(mode, Sites::default(), &progress).unwrap();
        let scanning = mode == RunMode::Ranges;
        assert_eq!(
            progress.completed.load(Ordering::Relaxed),
            Method::ALL.len() * if scanning { 2 } else { 1 }
        );
        assert!(run.failures.is_empty(), "{mode:?} {:?}", run.failures);
        assert_eq!(run.layers.len(), Method::ALL.len());
        for (layer, method) in run.layers.iter().zip(Method::ALL) {
            assert_eq!(
                layer.id,
                LayerId {
                    projected: false,
                    run: run.id,
                    carrier_hz: None,
                    method
                }
            );
            assert!(layer.name.starts_with(&format!("{method:?} ")));
            assert!(layer.name.contains("14 MHz"));
            assert!(layer.enabled && !layer.rays.is_empty());
            let endpoint_only = matches!(method, Method::F | Method::J);
            if mode == RunMode::Fan {
                assert_eq!(layer.name.contains("endpoint"), endpoint_only);
            }
            assert_eq!(layer.report.is_some(), scanning);
            if let Some(report) = &layer.report {
                assert_eq!(report.best().mhz, 14.);
                assert_eq!(report.samples.len(), 2);
                assert_eq!(report.samples[1].mhz, 50.);
                assert!(report.samples[1].link.is_err());
            }
            for ray in &layer.rays {
                if mode == RunMode::Fan && !endpoint_only {
                    assert_eq!(ray.metrics.elevation_deg, 12.);
                } else {
                    assert!(
                        (ray.points.last().unwrap().distance_km - run.section.max_km).abs() <= 0.5
                    );
                }
                // Use 10 W for fixed runs and the 1 W scan ceiling for ranges.
                let tx_dbm = if scanning { 30. } else { 40. };
                let dbm = ray.metrics.signal_dbm.unwrap() + ray.metrics.loss_db.unwrap();
                assert!((dbm - tx_dbm).abs() < 1e-9, "{mode:?} {method:?}");
            }
        }
    }
}

#[test]
fn blocked_receiver_keeps_fans_and_reports_both_endpoint_failures() {
    let mut sites = Sites::default();
    sites.horizons[1] = Some(vec![90.; 4].into());
    let progress = Progress::default();
    let run = solve_run(RunMode::Fan, sites, &progress).unwrap();
    assert_eq!(
        progress.completed.load(Ordering::Relaxed),
        Method::ALL.len()
    );
    assert_eq!(run.layers.len(), Method::ALL.len() - 2);
    let failed: Vec<_> = run.failures.iter().map(|(method, _)| *method).collect();
    assert_eq!(failed, [Method::F, Method::J]);
}

#[test]
fn cancelling_during_an_ensemble_discards_the_partial_run() {
    let mut progress = Progress::default();
    let stop = progress.clone();
    progress.control = progress.control.on_progress(move |_| {
        if stop.completed.load(Ordering::Relaxed) >= 1 {
            stop.control.cancel();
        }
    });
    let outcome = solve_run(RunMode::Fan, Sites::default(), &progress);
    assert!(outcome.err().unwrap().contains("cancelled"));
    // Other methods may have finished before the next progress callback.
    assert!((1..Method::ALL.len()).contains(&progress.completed.load(Ordering::Relaxed)));
}

// Exercise the slice solver with a frozen native volume, empirical loss and
// the app's WMM field. Keep grid preparation outside both measurements.
#[test]
#[ignore = "requires a physical compute adapter"]
fn slice_ensemble_gpu_matches_individual_methods() {
    use crate::raytraces::{medium, Drivers, Env, Ground, SoilSource, Source};
    use chrono::TimeZone;
    use std::time::Instant;
    let _ = env_logger::try_init();
    let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
    let heights: Vec<_> = (9..=100).map(|i| i as f64 * 10.).collect();
    let data = crate::wamipe::Density {
        valid: time,
        label: "synthetic section".into(),
        levels: heights
            .iter()
            .map(|&h| {
                let n = Chapman::default().ne(Geo::new(0., 0.).ecef(h)) as f32;
                crate::realtime::LatLonGrid {
                    nlat: 37,
                    nlon: 72,
                    lat0: -90.,
                    lon0: 0.,
                    dlat: 5.,
                    dlon: 5.,
                    values: vec![n; 37 * 72],
                }
            })
            .collect(),
        heights,
    };
    let mut field = medium::prepare(
        &ensemble(RunMode::Fan).section,
        Source::WamIpe(&data),
        &Drivers::quiet(time),
        &Env::embedded(time),
        Ground::test_land_sea(),
        SoilSource::LandSea,
        &hf_raytracers::Control::default(),
    )
    .unwrap();
    for mode in [RunMode::Fan, RunMode::Homing] {
        let request = |method: Option<Method>| {
            let mut run = ensemble(mode);
            run.options = Options {
                mode,
                method: method.unwrap_or(Method::C),
                ensemble: method.is_none(),
                max_hops: 1,
                ..Default::default()
            };
            run
        };
        if mode == RunMode::Homing {
            field.tabulate_field(&request(None).section);
        }
        let solve =
            |method| request(method).solve(&field, time, Sites::default(), &Progress::default());
        eprintln!("warm {mode:?}");
        solve(None).unwrap();
        let begin = Instant::now();
        let together = solve(None).unwrap();
        let grouped = begin.elapsed();
        let begin = Instant::now();
        let mut gpu = Vec::new();
        for method in Method::ALL {
            let layer = together.layers.iter().find(|l| l.id.method == method);
            let individual = solve(Some(method));
            match (layer, individual) {
                (Some(group), Ok(single)) => {
                    let one = &single.layers[0];
                    assert_eq!(group.details, one.details, "{mode:?} {method:?}");
                    assert_eq!(group.rays.len(), one.rays.len(), "{mode:?} {method:?}");
                    for (a, b) in group.rays.iter().zip(&one.rays) {
                        assert_eq!(a.mode, b.mode);
                        assert_eq!(a.label, b.label);
                        assert!(a.points == b.points, "{mode:?} {method:?} path changed");
                    }
                    if group.details.contains("GPU-assisted") {
                        gpu.push(method);
                    }
                }
                (None, Err(why)) => assert!(together
                    .failures
                    .iter()
                    .any(|(m, s)| *m == method && s == &why)),
                _ => panic!("different result for {mode:?} {method:?}"),
            }
        }
        eprintln!(
            "{mode:?} ensemble {grouped:?}, individuals {:?}, GPU {gpu:?}",
            begin.elapsed()
        );
        assert!(gpu.contains(&Method::K), "{mode:?} {gpu:?}");
        if mode == RunMode::Homing {
            for method in [Method::C, Method::D, Method::I] {
                assert!(gpu.contains(&method), "{method:?} missing from {gpu:?}");
            }
        }
    }
}

#[test]
fn both_homing_modes_constrain_the_actual_transmitter_elevation() {
    let env = Chapman::default();
    let at = Geo::new(0., 175.);
    let engine = hf_raytracers::Engine::new(
        &env,
        hf_raytracers::Settings {
            max_hops: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let survey = engine
        .survey(
            &Station::at(at),
            &[hf_raytracers::Launch::new(90., 12.)],
            &hf_raytracers::Control::default(),
        )
        .unwrap();
    let distance = at.distance(survey.traces[0].hits[0].at);
    for mode in [RunMode::Homing, RunMode::Ranges] {
        let solve = |start, stop| {
            let mut run = ensemble(mode);
            run.section.max_km = distance;
            run.options.ensemble = false;
            run.options.method = Method::C;
            run.options.search_min_deg = start;
            run.options.search_max_deg = stop;
            run.options.search_step_deg = 0.25;
            run.options.miss_km = 1.;
            run.solve(
                &env,
                DateTime::UNIX_EPOCH,
                Sites::default(),
                &Progress::default(),
            )
        };
        let allowed = solve(12., 12.).unwrap();
        let layer = &allowed.layers[0];
        assert!(!layer.rays.is_empty());
        assert!(layer.rays.iter().all(|r| r.metrics.elevation_deg == 12.));
        assert!(layer.details.contains("12°–12° · 0.25° increment"));
        if mode == RunMode::Ranges {
            assert_eq!(layer.report.as_ref().unwrap().samples.len(), 2);
        }
        assert!(solve(12.5, 13.).is_err());
    }
}

impl crate::raytraces::State {
    pub(crate) fn test_slice_rays() -> Self {
        let mut run = ensemble(RunMode::Fan);
        run.options.ensemble = false;
        run.options.method = Method::C;
        run.options.off_gc.policy = PathPolicy::GreatCircleOnly;
        let mut state = Self::default();
        state.install(
            run.solve(
                &Chapman::default(),
                DateTime::UNIX_EPOCH,
                Sites::default(),
                &Progress::default(),
            )
            .unwrap(),
        );
        state
    }
}

#[test]
fn frequency_list_keeps_each_solved_fan_and_homing_layer() {
    use crate::raytraces::FrequencyPlan;
    for mode in [RunMode::Fan, RunMode::Ranges] {
        let mut run = ensemble(mode);
        run.options.ensemble = false;
        run.options.method = Method::C;
        run.options.plan = FrequencyPlan::List(vec![12_000_000, 14_000_000]);
        let progress = Progress::default();
        let run = run.solve(&Chapman::default(), DateTime::UNIX_EPOCH, Sites::default(), &progress).unwrap();
        assert_eq!(progress.completed.load(Ordering::Relaxed), 2);
        assert_eq!(run.layers.len(), 2, "{:?}", run.failures);
        assert_ne!(run.layers[0].id, run.layers[1].id);
        assert_eq!(run.layers.iter().filter(|l| l.report.is_some()).count(), usize::from(mode == RunMode::Ranges));
        let mut state = crate::raytraces::State::default();
        let path = run.section;
        state.install(run);
        assert_eq!(state.visible(path).len(), 2);
        let mut mhz: Vec<_> = state.graph_layers().map(|(_,_,f,_)| f).collect();
        mhz.sort_by(f64::total_cmp);
        assert_eq!(mhz, [12.,14.]);
    }
}
