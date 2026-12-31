use super::engine::{Cell, Frame, Path};
use super::failure::Reason;
use super::metrics::Accum;
use super::*;
use crate::ionoconfig::{IonoConfig, ModelType};
use chrono::TimeZone;
use hf_raytracers::PathClass;
use Metric::*;

fn radio(mhz: f64) -> radio::Radio<'static> {
    static MEDIUM: std::sync::LazyLock<hf_raytracers::Chapman> =
        std::sync::LazyLock::new(Default::default);
    radio::Radio::new(&*MEDIUM, mhz, &Control::default()).unwrap()
}

fn frame(cell: Cell) -> Frame {
    Frame {
        cells: vec![cell],
        ground: vec![1.],
        sky: vec![2.],
        ..Default::default()
    }
}
fn hit(dbm1: f64) -> Cell {
    Cell {
        best: Some(Path {
            class: PathClass::GreatCircle,
            dbm1,
            second_dbm1: Some(dbm1 - 5.),
            takeoff: 15.,
            arrival: 11.,
            gain: 4.,
            hops: 2,
            mode: "2F2".into(),
        }),
        opposite_dbm1: Some(dbm1 - 6.),
        antenna: Some(1),
        blocked: false,
        miss: Default::default(),
    }
}
fn layer(layers: &[Raster], metric: Metric) -> &Raster {
    layers.iter().find(|r| r.metric == metric).unwrap()
}

fn assert_layers(layers: &[Raster], sweep: bool, either: bool) {
    assert_eq!(
        layers.len(),
        (if sweep { 30 } else { 22 }) + usize::from(either)
    );
    assert_eq!(layers.iter().any(|r| r.metric == Route), either);
    for metric in [
        Muf, Fot, BestBand, Window, Sprob, TerrainPct, IonoPct, SignalPct,
    ] {
        assert_eq!(
            layers.iter().any(|r| r.metric == metric),
            sweep,
            "{metric:?}"
        );
    }
    for metric in [
        Frequency,
        Reliability,
        Failure,
        Mprob,
        Snr,
        ArcPreference,
        LongAdvantage,
    ] {
        assert!(layers.iter().any(|r| r.metric == metric), "{metric:?}");
    }
}

fn check_bulk_radio() -> super::super::GpuBatches {
    let cfg = Settings {
        reverse_w: 50.,
        ..Default::default()
    };
    let service = cfg.service();
    let reverse = hf_raytracers::Service {
        watts: cfg.reverse_w,
        ..service.clone()
    };
    let noises: Vec<_> = (0..641).map(|i| 18. + (i % 37) as f64 * 0.8).collect();
    let cells = (0..noises.len())
        .map(|i| {
            if i % 7 == 0 {
                return Cell::default();
            }
            let mut cell = hit(-145. + (i % 46) as f64 * 0.8);
            if i % 3 == 0 {
                cell.best.as_mut().unwrap().second_dbm1 = None;
            }
            cell
        })
        .collect();
    let mut seen = 0;
    let used = radio(14.)
        .score(&cfg, cells, &noises, Some(33.), |i, cell, scores| {
            assert_eq!(seen, i);
            seen += 1;
            let Some(path) = cell.best else {
                assert!(scores.primary.is_none() && scores.reverse.is_none());
                return;
            };
            let got = scores.primary.unwrap();
            let expected = service.reading(path.dbm1, 14., Some(noises[i]));
            assert_eq!(got.snr_db, expected.snr_db);
            assert!((got.dbm - expected.dbm).abs() < 1e-4);
            assert!((got.required_w / expected.required_w - 1.).abs() < 2e-5);
            assert!((got.reliability - expected.reliability).abs() < 5e-6);
            let back = reverse.reading(path.dbm1, 14., Some(33.)).reliability;
            assert!((scores.reverse.unwrap() - back).abs() < 5e-6);
            let echo = path.second_dbm1.map_or(0., |dbm| {
                service.reading(dbm, 14., Some(noises[i])).reliability
            });
            assert!((scores.multipath - echo).abs() < 5e-6);
        })
        .unwrap();
    assert_eq!(seen, noises.len());
    used
}

#[test]
fn bulk_radio_preserves_local_noise_reverse_paths_and_gaps() {
    eprintln!("Radio {:?}", check_bulk_radio());
}

#[test]
#[ignore = "requires a physical compute adapter"]
fn gpu_radio_dispatches() {
    let used = check_bulk_radio();
    eprintln!("Radio {used:?}");
    assert!(used.label().is_some());
}

#[test]
#[ignore = "requires a physical compute adapter"]
fn gpu_radio_counts_secondary_readings_toward_the_threshold() {
    let cfg = Settings::default();
    let service = cfg.service();
    let radio = radio(14.);
    for n in [127, 128, 192, 255] {
        let used = radio
            .score(
                &cfg,
                (0..n).map(|_| hit(-123.)).collect(),
                &vec![25.; n],
                Some(33.),
                |_, _, scores| {
                    let expected = |v| service.reading(v, 14., Some(25.)).reliability;
                    assert!((scores.primary.unwrap().reliability - expected(-123.)).abs() < 5e-6);
                    assert!((scores.multipath - expected(-128.)).abs() < 5e-6);
                },
            )
            .unwrap();
        assert_eq!(used.label().is_some(), n >= 128, "{n} cells {used:?}");
    }
}

#[test]
fn custom_sweep_deduplicates_the_carrier_and_budgets_only_needed_passes() {
    let mut cfg = Settings {
        sweep: Sweep::Custom,
        ..Settings::default()
    };
    cfg.options.ranges.start_mhz = 7.1;
    cfg.options.ranges.stop_mhz = 7.31;
    cfg.options.ranges.step_mhz = 0.1;
    // A value typed or dragged to 7.2 MHz can be a few bits off the grid.
    cfg.options.mhz = 7.2 + 1e-12;
    cfg.options.power_w = 19.;
    let fixed = cfg.frequencies().unwrap();
    assert_eq!(fixed, [7.1, cfg.options.mhz, 7.3, 7.31]);
    assert!(cfg.is_sample(cfg.options.mhz));
    assert_eq!(cfg.pass_count(fixed.len()), 4);
    cfg.best_frequency = true;
    cfg.options.mhz = 20.;
    let best = cfg.frequencies().unwrap();
    assert_eq!(best, [7.1, 7.2, 7.3, 7.31]);
    assert_eq!(cfg.service().watts, 19.);
    assert_eq!(cfg.pass_count(best.len()), 4);
    cfg.options.ensemble = true;
    assert_eq!(cfg.pass_count(best.len()), 4 * Method::ALL.len());
    cfg.options.ranges.step_mhz = 0.000001;
    cfg.options.ranges.stop_mhz = 70.;
    assert!(cfg.frequencies().unwrap_err().contains("memory"));
    cfg.sweep = Sweep::Off;
    assert_eq!(cfg.frequencies().unwrap(), [20.]);
    assert!(!cfg.best_frequency());
    cfg.options.power_w = 0.;
    assert!(cfg.frequencies().is_err());
}

#[test]
fn launch_sampling_depends_on_method_and_is_independent_of_raster_resolution() {
    let mut cfg = Settings {
        launch_bearings: 13,
        ..Settings::default()
    };
    cfg.options.min_deg = 3.;
    cfg.options.max_deg = 8.;
    cfg.options.step_deg = 2.;
    for method in Method::ALL {
        cfg.options.method = method;
        for (columns, ranges) in [(8, 4), (72, 36)] {
            cfg.columns = columns;
            cfg.ranges = ranges;
            let grid = cfg.grid(40.).unwrap();
            assert_eq!((grid.columns, grid.ranges), (columns, ranges));
            if matches!(method, Method::F | Method::J) {
                assert!(grid.elevations.is_empty());
            } else {
                assert_eq!(grid.elevations, [3., 5., 7., 8.]);
                assert_eq!(grid.launches().unwrap().len(), 13 * 4);
            }
        }
    }
}

#[test]
fn operating_frequency_only_colors_cells_with_a_return_at_that_carrier() {
    for best_frequency in [false, true] {
        let cfg = Settings {
            sweep: Sweep::HfBands,
            best_frequency,
            ..Settings::default()
        };
        let mut a = Accum::new(4);
        let blocked = Cell {
            blocked: true,
            ..Default::default()
        };
        let miss = Cell::default();
        // The fourth cell only has a return on the extra band. A fixed
        // carrier must stay blank there even if the scan found another path.
        for (mhz, cells) in [
            (14., vec![hit(-125.), blocked, miss.clone(), miss.clone()]),
            (21., vec![hit(-155.), miss.clone(), miss, hit(-99.)]),
        ] {
            let mut f = frame(Cell::default());
            f.cells = cells;
            f.ground = vec![0.; 4];
            f.sky = vec![0.; 4];
            a.add(&cfg, &radio(mhz), f, &[30.; 4], 30.).unwrap();
        }
        let layers = a.finish(&cfg, true, &[]);
        let carrier = layer(&layers, Frequency);
        assert_eq!(carrier.values[0], 14.);
        assert!(
            carrier.values[1].is_nan() && carrier.values[2].is_nan(),
            "best frequency = {best_frequency}"
        );
        if best_frequency {
            assert_eq!(carrier.values[3], 21.);
        } else {
            assert!(carrier.values[3].is_nan());
        }
        assert_eq!(display::value_text(layer(&layers, BestBand), 3), "15 m");
        // An isolated return has zero width. Without a return the width
        // cannot be measured, even if the scan encountered a blocked ray.
        let width = &layer(&layers, Window).values;
        assert!(width[1].is_nan() && width[2].is_nan());
        assert_eq!(width[3], 0.);
    }
}

#[test]
fn link_budget_uses_the_same_carrier_across_arcs_during_a_sweep() {
    for long_path in [false, true] {
        let cfg = Settings {
            sweep: Sweep::HfBands,
            long_path,
            reverse_w: 1000.,
            ..Settings::default()
        };
        let mut a = Accum::new(1);
        let service = cfg.service();
        let reference = service.reading(-125., 14., Some(30.));
        a.add(&cfg, &radio(14.), frame(hit(-125.)), &[30.], 30.)
            .unwrap();
        a.add(&cfg, &radio(21.), frame(hit(-90.)), &[30.], 30.)
            .unwrap();
        a.add(&cfg, &radio(23.), frame(hit(-80.)), &[30.], 30.)
            .unwrap();
        let layers = a.finish(&cfg, true, &["Low".into(), "High".into()]);
        let value = |m| layer(&layers, m).values[0] as f64;
        let label = |m| display::value_text(layer(&layers, m), 0);
        assert_eq!(value(Frequency), 14.);
        assert_eq!(value(DBw), -135.);
        assert_eq!(value(Loss), 155.);
        assert_eq!(value(Tgain), 4.);
        assert_eq!(value(Takeoff), 15.);
        assert_eq!(value(Arrival), 11.);
        assert_eq!(value(LongAdvantage), if long_path { 6. } else { -6. });
        assert_eq!(value(Bounces), 2.);
        assert_eq!(value(GroundBounces), 1.);
        assert_eq!(value(SkyBounces), 2.);
        assert_eq!(label(Mode), "2F2");
        assert_eq!(label(BestBand), "15 m");
        assert_eq!(label(BestAntenna), "High");
        assert!(value(Asymmetry) > 0.);
        assert!((value(Reliability) - 100. * reference.reliability).abs() < 1e-4);
        assert!(value(Mprob) > 0. && value(Mprob) < value(Reliability));
        assert!(value(Sprob) > 0. && value(Sprob) <= value(Reliability));
        let needed = hf_raytracers::Service {
            watts: value(MinPower),
            ..service
        };
        assert!((needed.reading(-125., 14., Some(30.)).reliability - cfg.goal()).abs() < 1e-5);
        assert!((10. * (value(MinPower) / 100.).log10() - value(Rpwrg)).abs() < 1e-5);
    }
}

#[test]
fn route_layer_requires_both_route_classes_in_3d() {
    for (geometry, policy, show) in [
        (Geometry::Volume, PathPolicy::Automatic, true),
        (Geometry::Volume, PathPolicy::GreatCircleOnly, false),
        (Geometry::Volume, PathPolicy::OffGreatCircleOnly, false),
        (Geometry::Sweep, PathPolicy::GreatCircleOnly, false),
    ] {
        let mut cfg = Settings {
            geometry,
            ..Settings::default()
        };
        cfg.off_gc.policy = policy;
        let mut arrivals = frame(hit(-125.));
        arrivals.cells[0].best.as_mut().unwrap().class = PathClass::OffGreatCircle;
        let mut a = Accum::new(1);
        a.add(&cfg, &radio(14.), arrivals, &[30.], 30.).unwrap();
        let layers = a.finish(&cfg, false, &[]);
        assert_layers(&layers, false, show);
        if show {
            assert_eq!(
                display::value_text(layer(&layers, Route), 0),
                "Non-great-circle"
            );
        }
    }
}

#[test]
fn arc_preference_compares_matching_receivers_and_handles_single_arc_returns() {
    for long_path in [false, true] {
        let cfg = Settings {
            long_path,
            ..Settings::default()
        };
        let mut a = Accum::new(5);
        let mut f = Frame {
            cells: vec![Cell::default(); 5],
            ground: vec![0.; 5],
            sky: vec![0.; 5],
            ..Frame::default()
        };
        let (selected, other) = if long_path {
            (-125., -131.)
        } else {
            (-131., -125.)
        };
        f.cells[0] = hit(selected);
        f.cells[0].opposite_dbm1 = Some(other);
        f.cells[1] = hit(-125.);
        f.cells[1].opposite_dbm1 = Some(-125.);
        f.cells[2] = hit(-125.);
        f.cells[2].opposite_dbm1 = None;
        f.cells[3].opposite_dbm1 = Some(-125.);
        let noises = [39., 30., 35., 42., 30.];
        a.add(&cfg, &radio(14.), f, &noises, 30.).unwrap();
        let layers = a.finish(&cfg, false, &[]);
        let arc = layer(&layers, ArcPreference);
        let chance =
            |dbm, i: usize| 100. * cfg.service().reading(dbm, 14., Some(noises[i])).reliability;
        let sign = if long_path { 1. } else { -1. };
        assert!((arc.values[0] as f64 - (chance(-125., 0) - chance(-131., 0))).abs() < 1e-5);
        assert_eq!(arc.values[1], 0.);
        assert!((arc.values[2] as f64 - sign * chance(-125., 2)).abs() < 1e-5);
        assert!((arc.values[3] as f64 + sign * chance(-125., 3)).abs() < 1e-5);
        assert!(arc.values[4].is_nan());
        assert!(display::value_text(arc, 0).starts_with("Long by "));
        assert_eq!(display::value_text(arc, 1), "Even · 0 pp");
        assert!(display::value_text(arc, if long_path { 3 } else { 2 }).starts_with("Short by "));
        assert!(layer(&layers, Route).values[3..].iter().all(|v| v.is_nan()));
        assert!(layer(&layers, LongAdvantage).values[2..]
            .iter()
            .all(|v| v.is_nan()));
    }
}

#[test]
fn best_frequency_distinguishes_terrain_weak_signals_and_gaps_between_working_bands() {
    let cfg = Settings {
        sweep: Sweep::HfBands,
        best_frequency: true,
        ..Settings::default()
    };
    let mut a = Accum::new(1);
    let blocked = Cell {
        blocked: true,
        ..Default::default()
    };
    for (mhz, cell) in [
        (3.7, hit(-100.)),
        (7.1, hit(-95.)),
        (10.125, Cell::default()),
        (14.1, hit(-90.)),
        (18.1, hit(-175.)),
        (21.2, blocked.clone()),
    ] {
        a.add(&cfg, &radio(mhz), frame(cell), &[30.], 30.).unwrap();
    }
    let layers = a.finish(&cfg, true, &[]);
    let value = |m| layer(&layers, m).values[0];
    assert!((value(Window) - 3.4).abs() < 1e-4);
    assert_eq!(value(Frequency), 14.1);
    assert_eq!(display::value_text(layer(&layers, BestBand), 0), "20 m");
    assert_eq!(value(Muf), 21.2);
    assert!((value(Fot) - 0.85 * 21.2).abs() < 1e-4);
    for m in [IonoPct, SignalPct, TerrainPct] {
        assert!((value(m) - 100. / 3.).abs() < 1e-4);
    }
    assert!(value(Blocked).is_nan() && value(Failure).is_nan());
    let mut b = Accum::new(1);
    b.add(&cfg, &radio(14.), frame(blocked), &[30.], 30.)
        .unwrap();
    let layers = b.finish(&cfg, true, &[]);
    assert_eq!(display::value_text(layer(&layers, Blocked), 0), "Blocked");
    assert_eq!(
        display::value_text(layer(&layers, Failure), 0),
        "TX terrain"
    );
    assert!(layer(&layers, Snr).values[0].is_nan());
}

#[test]
fn custom_sweep_statistics_exclude_the_extra_fixed_carrier() {
    let mut cfg = Settings {
        sweep: Sweep::Custom,
        ..Settings::default()
    };
    cfg.options.ranges.start_mhz = 7.1;
    cfg.options.ranges.stop_mhz = 10.125;
    cfg.options.ranges.step_mhz = 3.025;
    // A strong carrier beyond the sweep should not extend it. A failed
    // carrier between two samples should not split the usable window.
    for (carrier, fixed_dbm) in [(14.1, -80.), (8., -180.)] {
        cfg.options.mhz = carrier;
        let mut a = Accum::new(1);
        for mhz in cfg.frequencies().unwrap() {
            let dbm = if mhz == carrier {
                fixed_dbm
            } else if mhz == 7.1 {
                -105.
            } else {
                -115.
            };
            a.add(&cfg, &radio(mhz), frame(hit(dbm)), &[30.], 30.)
                .unwrap();
        }
        let layers = a.finish(&cfg, true, &[]);
        let value = |metric| layer(&layers, metric).values[0];
        assert_eq!(value(Frequency), carrier as f32);
        assert_eq!(value(DBw), (fixed_dbm - 10.) as f32);
        assert_eq!(value(Muf), 10.125);
        assert!((value(Fot) - 0.85 * 10.125).abs() < 1e-5);
        assert_eq!(display::value_text(layer(&layers, BestBand), 0), "40 m");
        assert!((value(Window) - 3.025).abs() < 1e-5);
        assert!(value(SignalPct).is_nan());
    }
}

#[test]
fn geographic_nequick_map_runs_once_per_distinct_frequency() {
    let time = chrono::Utc
        .with_ymd_and_hms(2026, 12, 21, 16, 0, 0)
        .unwrap();
    let model = ModelType::NeQuick2;
    let config = IonoConfig {
        id: "test".into(),
        name: "Map".into(),
        model,
        values: model.defaults(),
        saved_at: String::new(),
        sami3: None,
        archive: None,
        capture: None,
    };
    let mut settings = Settings {
        geometry: Geometry::Sweep,
        sweep: Sweep::HfBands,
        launch_bearings: 24,
        columns: 12,
        ranges: 24,
        spacing_deg: 10,
        ..Settings::default()
    };
    settings.options.step_deg = 7.;
    let request = Request {
        input: Input::Config(config),
        center: LatLon::new(40., -75.),
        radius_deg: 55.,
        replace: None,
        settings,
    };
    let resources = Resources {
        drivers: Drivers::quiet(time),
        env: Env::embedded(time),
        ground: Ground::test_land_sea(),
        terrain: None,
        antennas: vec![(Endpoint::default(), 10.)],
        noise: ReceiverNoise::default(),
    };
    let progress = Mutex::new(Progress::default());
    let map = request
        .compute(1, resources, &Control::default(), &progress)
        .unwrap();
    let status = progress.lock().unwrap();
    assert_eq!((status.done, status.total), (11, 11));
    let layers = &map.methods[0].1;
    assert_layers(layers, true, false);
    for r in layers {
        assert_eq!(r.values.len(), 12 * 24);
        assert!(r.values.iter().all(|x| !x.is_infinite()));
        if matches!(
            r.metric,
            Snr | Reliability
                | DBw
                | Takeoff
                | Muf
                | BestBand
                | SkyBounces
                | BestAntenna
                | Rpwrg
                | Asymmetry
        ) {
            assert!(
                r.values.iter().any(|v| v.is_finite()),
                "{:?} missing. {:?}",
                r.metric,
                map.warnings
            );
        }
    }
    assert!(layer(layers, Blocked).values.iter().all(|v| v.is_nan()));
    let frequency = layer(layers, Frequency);
    assert!(frequency.values.iter().any(|v| v.is_nan()));
    for (&mhz, snr) in frequency.values.iter().zip(&layer(layers, Snr).values) {
        assert_eq!(mhz.is_finite(), snr.is_finite());
        assert!(mhz.is_nan() || mhz == 14.);
    }
    assert!(
        layer(layers, Snr)
            .values
            .iter()
            .filter(|v| v.is_finite())
            .count()
            > 10
    );
}

pub(super) fn wam_snapshot() -> Arc<crate::wamipe::Density> {
    let time = chrono::Utc
        .with_ymd_and_hms(2026, 12, 21, 16, 0, 0)
        .unwrap();
    Arc::new(crate::wamipe::Density {
        valid: time,
        label: "test".into(),
        heights: vec![90., 150., 300., 600., 1002.],
        levels: [1e8, 5e9, 1e12, 8e10, 1e10]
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
    })
}

fn wam_map(density: &Arc<crate::wamipe::Density>, settings: Settings) -> Maps {
    let time = density.valid;
    let request = Request {
        input: Input::WamIpe(Arc::clone(density)),
        center: LatLon::new(40., -75.),
        radius_deg: 32.,
        replace: None,
        settings,
    };
    let resources = Resources {
        drivers: Drivers::quiet(time),
        env: Env::embedded(time),
        ground: Ground::test_land_sea(),
        terrain: None,
        antennas: vec![(Endpoint::default(), 10.)],
        noise: ReceiverNoise::default(),
    };
    let expected =
        request.settings.options.methods().len() * request.settings.frequencies().unwrap().len();
    let progress = Mutex::new(Progress::default());
    let map = request
        .compute(1, resources, &Control::default(), &progress)
        .unwrap();
    let status = progress.into_inner().unwrap();
    assert_eq!((status.done, status.total), (expected, expected));
    map
}

#[test]
fn best_frequency_fan_matches_independent_fixed_runs_at_each_cell() {
    let density = wam_snapshot();
    let mut cfg = Settings {
        launch_bearings: 24,
        columns: 8,
        ranges: 12,
        sweep: Sweep::Custom,
        best_frequency: true,
        ..Settings::default()
    };
    cfg.options.max_hops = 1;
    cfg.options.min_deg = 3.;
    cfg.options.max_deg = 83.;
    cfg.options.step_deg = 4.;
    cfg.options.mhz = 28.;
    cfg.options.power_w = 7.5;
    cfg.options.ranges.start_mhz = 7.;
    cfg.options.ranges.stop_mhz = 14.;
    cfg.options.ranges.step_mhz = 7.;
    cfg.options.plan = crate::raytraces::FrequencyPlan::Range;
    let grid = cfg.grid(32.).unwrap();
    assert_eq!((grid.bearings, grid.columns, grid.ranges), (24, 8, 12));
    let sweep = wam_map(&density, cfg.clone());
    let best = &sweep.methods[0].1;
    assert_layers(&best[..31], true, true);
    assert_eq!(best.len(), 31 + 2 * 23);
    sweep.validate_result().unwrap();
    let fixed = [7., 14.].map(|mhz| {
        let mut single = cfg.clone();
        single.sweep = Sweep::Off;
        single.options.plan = crate::raytraces::FrequencyPlan::Single;
        single.options.mhz = mhz;
        assert!(!single.best_frequency());
        wam_map(&density, single)
    });
    for map in &fixed {
        assert_layers(&map.methods[0].1, false, true);
        let hz = (map.settings.options.mhz * 1e6) as u32;
        for expected in &map.methods[0].1 {
            let r = best.iter().find(|r| r.metric == expected.metric && r.carrier_hz == Some(hz)).unwrap();
            assert_eq!(r.categories, expected.categories);
            for (&a, &b) in r.values.iter().zip(&expected.values) {
                assert!((a.is_nan() && b.is_nan()) || (a-b).abs() < 1e-4, "{hz} {:?}: {a}, {b}", r.metric);
            }
        }
    }
    let mut overlap = 0;
    let mut winners = [0; 2];
    let frequency = &layer(best, Frequency).values;
    let snr = &layer(best, Snr).values;
    assert_eq!(frequency.len(), grid.columns * grid.ranges);
    for i in 0..frequency.len() {
        let [a, b] = fixed
            .each_ref()
            .map(|m| layer(&m.methods[0].1, Snr).values[i]);
        if !a.is_finite() && !b.is_finite() {
            assert!(snr[i].is_nan() && frequency[i].is_nan());
            continue;
        }
        overlap += usize::from(a.is_finite() && b.is_finite());
        let winner = usize::from(!a.is_finite() || b > a);
        winners[winner] += 1;
        assert_eq!(frequency[i], [7., 14.][winner], "cell {i}");
        assert!((snr[i] - a.max(b)).abs() < 1e-4, "cell {i}");
        for metric in [Route, ArcPreference] {
            assert_eq!(
                layer(best, metric).values[i],
                layer(&fixed[winner].methods[0].1, metric).values[i]
            );
        }
        let power = layer(&fixed[winner].methods[0].1, DBw).values[i];
        assert!(
            (layer(best, DBw).values[i] - power).abs() < 1e-4,
            "cell {i}"
        );
    }
    assert!(overlap > 0, "expected competing arrivals");
    assert!(winners.iter().all(|&n| n > 0), "{winners:?}");
}

#[test]
fn three_dimensional_single_frequency_has_one_pass_and_no_sweep_layers() {
    let mut cfg = Settings {
        launch_bearings: 12,
        columns: 8,
        ranges: 4,
        sweep: Sweep::Off,
        // This value can remain checked after switching off a sweep.
        best_frequency: true,
        ..Settings::default()
    };
    cfg.options.step_deg = 7.;
    cfg.options.max_hops = 1;
    assert_eq!(cfg.frequencies().unwrap(), [cfg.options.mhz]);
    assert_eq!(cfg.pass_count(1), 1);
    let map = wam_map(&wam_snapshot(), cfg);
    assert_eq!(map.methods.len(), 1);
    assert_layers(&map.methods[0].1, false, true);
}

#[test]
fn three_dimensional_ensemble_reuses_one_wam_snapshot() {
    let density = wam_snapshot();
    let mut settings = Settings {
        geometry: Geometry::Volume,
        launch_bearings: 24,
        columns: 4,
        ranges: 1,
        sweep: Sweep::Off,
        ..Settings::default()
    };
    settings.options.ensemble = true;
    settings.options.max_hops = 1;
    settings.options.search_step_deg = 6.;
    settings.options.min_deg = 3.;
    settings.options.max_deg = 33.;
    settings.options.step_deg = 5.;
    settings.off_gc.max_span_deg = 10.;
    settings.off_gc.adaptive = false;
    let map = wam_map(&density, settings);
    assert_eq!(map.methods.len(), Method::ALL.len(), "{:?}", map.warnings);
    assert_eq!(map.paths.len(), map.methods.len());
    for &method in &Method::ALL {
        let a = map.paths.iter().find(|a| a.method == method).unwrap();
        if uses_fan(method) {
            assert!(
                a.legs().iter().any(|leg| leg.count >= 2),
                "{method:?} missing path vertices"
            );
        }
    }
    for ((m, layers), method) in map.methods.iter().zip(Method::ALL) {
        assert_eq!(*m, method);
        assert_layers(layers, false, true);
        if !matches!(method, Method::F | Method::J) {
            assert!(
                layer(layers, Snr).values.iter().any(|v| v.is_finite()),
                "{method:?} · {:?}",
                map.warnings
            );
        }
    }
    assert_eq!(Arc::strong_count(&density), 1);
}

// Closed-form link budget, independent of the tracer, Service::reading and
// the inverse-power routine. Noise is -174 + 30 + 34 = -110 dBm. A 100 W
// transmitter adds 20 dB to -129 dBm/W. Thus SNR = +1 dB and margin = +11.
// Normal CDFs at 11/8 and 5/8 and the 90th percentile give the constants.
#[test]
fn all_rasters_match_known_link_and_failure_cases() {
    let mut cfg = Settings {
        sweep: Sweep::HfBands,
        reverse_w: 10.,
        ..Settings::default()
    };
    cfg.options.mhz = 14.1;
    cfg.options.bandwidth_hz = 1000.;
    let blocked = Cell {
        blocked: true,
        ..Cell::default()
    };
    let mut operating = hit(-129.);
    operating.best.as_mut().unwrap().second_dbm1 = Some(-135.);
    let mut a = Accum::new(1);
    for (mhz, cell) in [
        (3.7, hit(-180.)),
        (5.35, Cell::default()),
        (7.1, blocked.clone()),
        (10.125, hit(-129.1)),
        (14.1, operating),
    ] {
        a.add(&cfg, &radio(mhz), frame(cell), &[34.], 35.).unwrap();
    }
    let result = a.finish(&cfg, true, &["West".into(), "East".into()]);
    let mut obstruction = Accum::new(1);
    obstruction
        .add(&cfg, &radio(14.1), frame(blocked), &[34.], 35.)
        .unwrap();
    let masked = obstruction.finish(&cfg, true, &[]);
    let expected = [
        (Reliability, 91.543428),
        (Frequency, 14.1),
        (Muf, 14.1),
        (Takeoff, 15.),
        (Arrival, 11.),
        (SUnits, 3.),
        (DBw, -139.),
        (GroundBounces, 1.),
        (SkyBounces, 2.),
        (Snr, 1.),
        (Rpwrg, -0.747587),
        (Sprob, 45.771714),
        (Mprob, 73.401447),
        (Loss, 159.),
        (Tgain, 4.),
        (Window, 3.975),
        (Fot, 11.985),
        (Bounces, 2.),
        (MinPower, 84.186267),
        (Asymmetry, -41.543428),
        (
            ArcPreference,
            100. * (cfg.service().reading(-135., 14.1, Some(34.)).reliability
                - cfg.service().reading(-129., 14.1, Some(34.)).reliability),
        ),
        (LongAdvantage, -6.),
        (TerrainPct, 100. / 3.),
        (SignalPct, 100. / 3.),
        (IonoPct, 100. / 3.),
    ];
    let categories = [
        (BestAntenna, &result, "East"),
        (BestBand, &result, "20 m"),
        (Mode, &result, "2F2"),
        (Route, &result, "Great-circle"),
        (Blocked, &masked, "Blocked"),
        (Failure, &masked, "TX terrain"),
    ];
    assert_eq!(result.len(), expected.len() + categories.len());
    for (metric, value) in expected {
        let actual = layer(&result, metric).values[0] as f64;
        assert!(
            (actual - value).abs() < 1e-4,
            "{metric:?} gave {actual}, expected {value}"
        );
    }
    for (metric, source, value) in categories {
        assert_eq!(display::value_text(layer(source, metric), 0), value);
    }
    for m in [
        Frequency,
        Sprob,
        Window,
        Takeoff,
        Arrival,
        Snr,
        Tgain,
        Loss,
        DBw,
        SUnits,
        MinPower,
        Rpwrg,
        Mode,
        Bounces,
        Asymmetry,
        Route,
        ArcPreference,
        LongAdvantage,
    ] {
        assert!(layer(&masked, m).values[0].is_nan(), "{m:?} needs a return");
    }
    assert_eq!(layer(&masked, Reliability).values[0], 0.);
    assert_eq!(layer(&masked, TerrainPct).values[0], 100.);
}

#[test]
fn unavailable_terrain_and_missing_primary_do_not_report_false_zeroes() {
    let cfg = Settings {
        sweep: Sweep::HfBands,
        ..Settings::default()
    };
    let mut a = Accum::new(1);
    a.add(&cfg, &radio(14.), frame(Cell::default()), &[30.], 30.)
        .unwrap();
    let layers = a.finish(&cfg, false, &[]);
    for m in [Frequency, TerrainPct, Blocked, Sprob, Mprob, Window] {
        assert!(layer(&layers, m).values[0].is_nan(), "{m:?}");
    }
    assert_eq!(layer(&layers, IonoPct).values[0], 100.);
    assert_eq!(
        display::value_text(layer(&layers, Failure), 0),
        "No verified arrival"
    );
}

#[test]
fn no_path_reasons_respect_the_operating_carrier_and_preserve_sweep_statistics() {
    for best_frequency in [false, true] {
        let cfg = Settings {
            sweep: Sweep::HfBands,
            best_frequency,
            ..Settings::default()
        };
        for reverse in [false, true] {
            let mut a = Accum::new(1);
            let mut runs = [(14., Reason::Short), (21., Reason::Beyond)];
            if reverse {
                runs.reverse();
            }
            for (mhz, miss) in runs {
                let cell = Cell {
                    miss,
                    ..Cell::default()
                };
                a.add(&cfg, &radio(mhz), frame(cell), &[30.], 30.).unwrap();
            }
            let layers = a.finish(&cfg, false, &[]);
            let expected = if best_frequency {
                Reason::Mixed
            } else {
                Reason::Short
            };
            assert_eq!(Reason::at(layer(&layers, Failure), 0), Some(expected));
            assert_eq!(layer(&layers, IonoPct).values[0], 100.);
            assert_eq!(layer(&layers, SignalPct).values[0], 0.);
        }
    }
}

#[test]
fn below_target_return_still_reports_frequency_and_service() {
    let cfg = Settings {
        sweep: Sweep::HfBands,
        ..Settings::default()
    };
    let mut a = Accum::new(1);
    a.add(&cfg, &radio(14.), frame(hit(-160.)), &[30.], 30.)
        .unwrap();
    let layers = a.finish(&cfg, false, &[]);
    assert_eq!(layer(&layers, Frequency).values[0], 14.);
    assert!(layer(&layers, Sprob).values[0] > 0.);
    assert_eq!(layer(&layers, Window).values[0], 0.);
    assert_eq!(
        display::value_text(layer(&layers, Failure), 0),
        "Insufficient SNR"
    );
}

// An actual geographic solver run, independent of the slice state and live feeds.
impl State {
    pub(crate) fn test_geographic_paths() -> Self {
        Self::test_map_paths(Geometry::Volume)
    }
    pub(crate) fn test_map_paths(geometry: Geometry) -> Self {
        Self::test_paths_with_method(geometry, Method::C)
    }
    pub(crate) fn test_paths_with_method(geometry: Geometry, method: Method) -> Self {
        let density = wam_snapshot();
        let mut cfg = Settings {
            geometry,
            launch_bearings: 12,
            columns: 4,
            ranges: 3,
            sweep: Sweep::Custom,
            best_frequency: true,
            adaptive_launches: true,
            ..Default::default()
        };
        cfg.options.method = method;
        cfg.options = cfg.options.jobs().remove(0);
        cfg.options.step_deg = 10.;
        cfg.options.min_deg = 5.;
        cfg.options.max_deg = 85.;
        cfg.options.max_hops = 2;
        // As in the editor, list mode leaves the independent range inputs untouched.
        cfg.options.plan = crate::raytraces::FrequencyPlan::List(vec![7_000_000, 14_000_000]);
        let mut s = State::default();
        s.install(wam_map(&density, cfg), density.valid);
        s
    }
}

#[test]
fn geographic_paths_cover_every_frequency_bearing_and_launch() {
    let state = State::test_geographic_paths();
    let maps: Vec<_> = state.graph_paths().collect();
    assert_eq!(
        maps.iter().map(|m| m.archive.mhz).collect::<Vec<_>>(),
        [7., 14.]
    );
    for m in maps {
        let records = m.archive.legs();
        let mut launches = std::collections::HashSet::new();
        for (i, leg) in records.iter().enumerate() {
            assert!(leg.count > 1, "no coordinates in {leg:?}");
            if let Some(parent) = leg.parent {
                assert!(parent < i);
                assert_eq!(records[parent].launch, leg.launch);
            }
            launches.insert(leg.launch);
        }
        assert!(launches.len() >= 12 * 9);
        if m.archive.mhz == 14. {
            assert!(records.iter().any(|l| l.metrics.escaped));
        } else {
            assert!(records.iter().any(|l| l.parent.is_some()));
        }
        assert!(records.iter().any(|l| l.metrics.delay_ms.is_some()));
    }
}
