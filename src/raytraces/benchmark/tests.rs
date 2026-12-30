use super::*;
use crate::ionoconfig::ModelType;
use egui::{Context, Event, PointerButton, RawInput, Shape};
use std::time::{Duration, Instant};

fn fixture() -> (LocationStore, IonoConfig, Plan) {
    let mut locations = LocationStore::open(None);
    locations
        .create("East", LatLon::new(40., -75.), 10.)
        .unwrap();
    locations
        .create("West", LatLon::new(40., -96.), 10.)
        .unwrap();
    let model = ModelType::NeQuick2;
    let config = IonoConfig {
        id: "density".into(),
        name: "Test density".into(),
        model,
        values: model.defaults(),
        saved_at: String::new(),
        sami3: None,
        archive: None,
        capture: None,
    };
    let map = config::Coverage {
        launch: Launch {
            start: 15.,
            end: 30.,
            interval: 15.,
            mhz: 10.,
            hops: 1,
            search: 10.,
            ..Default::default()
        },
        bearings: 4,
        columns: 4,
        rows: 1,
        radius: 30.,
        ..Default::default()
    };
    let slice = config::Slice {
        launch: Launch {
            start: 5.,
            end: 55.,
            interval: 10.,
            mhz: 10.,
            hops: 1,
            search: 10.,
            ..Default::default()
        },
        ..Default::default()
    };
    let plan = Plan {
        model: config.id.clone(),
        stations: [0, 1].map(|i| locations.items()[i].id.clone()),
        utc: Some("2026-06-20 17:30:00".into()),
        tests: Tests {
            maps: [map.clone(), map],
            slices: [slice.clone(), slice.clone(), slice],
            ..Default::default()
        },
        ..Default::default()
    };
    (locations, config, plan)
}

#[test]
fn settings_freeze_time_and_schedule_each_selected_mode() {
    let (locations, c, mut plan) = fixture();
    let configs = [c];
    let selected = plan.resolve(&locations, &configs).unwrap();
    assert_eq!(selected.time.to_rfc3339(), "2026-06-20T17:30:00+00:00");
    let now = Plan::default();
    assert!(now.utc.is_none() && !now.tests.enabled[1]);
    let coords = selected.sites.map(|l| l.center);
    let short = plan.section(coords, Kind::Fan);
    plan.tests.slices[0].long = true;
    let long = plan.section(coords, Kind::Fan);
    assert!((short.max_km + long.max_km - std::f64::consts::TAU * EARTH_RADIUS_KM).abs() < 1e-6);
    assert!(((long.az_deg - short.az_deg).abs() - 180.).abs() < 1e-6);
    plan.tests.enabled = [true, false, true, true, true];
    let tasks = plan.tasks();
    assert_eq!(tasks.len(), 64);
    for group in tasks.chunks(16) {
        assert_eq!(
            group.iter().map(|t| t.method).collect::<Vec<_>>(),
            Method::ALL
        );
    }
    let o = plan.options(Method::K, RunMode::Fan);
    assert!(!o.volume());
    assert_eq!(o.mhz, 10.);
    assert_eq!(o.step_deg, 10.);
    assert_eq!(
        plan.options(Method::F, RunMode::Fan).mode(),
        RunMode::Homing
    );
    plan.tests.slices[2].route = Route::Either;
    assert!(plan.options(Method::K, RunMode::Ranges).volume());
    plan.tests.enabled = [false; 5];
    assert!(plan.resolve(&locations, &configs).is_err());
    plan.tests.enabled[2] = true;
    plan.utc = Some("invalid".into());
    assert!(plan.resolve(&locations, &configs).is_err());
    plan.utc = None;
    plan.tests.enabled[1] = true;
    plan.tests.sweep.stop_mhz = plan.tests.sweep.start_mhz;
    assert!(plan.resolve(&locations, &configs).is_err());
    plan.tests.enabled[1] = false;
    plan.stations[0] = plan.stations[1].clone();
    assert!(plan.resolve(&locations, &configs).is_err());
}

fn frame(ctx: &Context, events: Vec<Event>, page: &mut Page) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 850.),
            )),
            ..Default::default()
        },
        |ui| page.running_ui(ui),
    );
    output.textures_delta.clear();
    output
}

fn begin_with(name: &str, change: impl FnOnce(&mut Plan)) -> Page {
    let (locations, mut c, mut plan) = fixture();
    plan.name = name.into();
    c.name = format!("{name} density");
    change(&mut plan);
    let mut page = Page {
        draft: Some(plan),
        ..Default::default()
    };
    page.start(
        &locations,
        &[c],
        &AntennaStore::open(None),
        |_, time| Drivers::quiet(time),
        |d| Env::embedded(d.time),
        Ground::test_land_sea(),
        Arc::new(crate::voacap::Voacap::embedded()),
        false,
    );
    assert!(page.active(), "{:?}", page.notice);
    page
}

#[test]
fn cancel_button_stops_the_queue_and_keeps_partial_history() {
    let mut page = begin_with("Cancel test", |_| {});
    let ctx = Context::default();
    let output = frame(&ctx, vec![], &mut page);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "Cancel benchmark" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("cancel button");
    for pressed in [true, false] {
        frame(
            &ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ],
            &mut page,
        );
    }
    let start = Instant::now();
    while page.active() && start.elapsed() < Duration::from_secs(15) {
        frame(&ctx, vec![], &mut page);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!page.active());
    assert_eq!(page.book.history.len(), 1);
    let run = &page.book.history[0];
    assert!(run.cancelled);
    assert_eq!(
        crate::job_log::recorded_statuses("Raytrace benchmark · Cancel test"),
        ["Cancelled"]
    );
    assert!(run.steps.len() <= 1);
}

// Run with TRAYZERS_RAY_BACKEND=cpu cargo test benchmark_all_methods -- --ignored --nocapture
#[test]
#[ignore = "runs all 32 real map and slice jobs through egui"]
fn benchmark_all_methods() {
    let mut page = begin_with("All methods test", |_| {});
    let dir = std::env::temp_dir().join(crate::antenna::store::new_id("benchmark"));
    page.book = Book::load(Some(&dir));
    page.book.plans.push(page.draft.clone().unwrap());
    let ctx = Context::default();
    let start = Instant::now();
    let mut count = 0;
    while page.active() {
        frame(&ctx, vec![], &mut page);
        if let Some(s) = page.session.as_ref() {
            if s.record.steps.len() > count {
                let step = s.record.steps.last().unwrap();
                eprintln!(
                    "{} {} {} · {:.1} ms · {}",
                    step.test,
                    step.method,
                    step.result,
                    step.time.worker(),
                    if step.failed { &step.details } else { "" }
                );
                count = s.record.steps.len();
                if count == 2 {
                    let recovered = Book::load(Some(&dir));
                    assert_eq!(recovered.history.len(), 1);
                    assert_eq!(recovered.history[0].steps.len(), 2);
                    assert_eq!(recovered.history[0].status(), "Interrupted");
                }
            }
        }
        assert!(start.elapsed() < Duration::from_secs(600));
        std::thread::sleep(Duration::from_millis(6));
    }
    let run = &page.book.history[0];
    assert_eq!(run.steps.len(), 32);
    let log = crate::job_log::recorded_statuses("All methods test density");
    assert_eq!(log.len(), run.steps.len());
    for (status, step) in log.iter().zip(&run.steps) {
        assert_eq!(*status, if step.failed { "Failed" } else { "Succeeded" });
    }
    for group in run.steps.chunks(16) {
        assert!(
            group.iter().all(|s| s.time.density > 0.
                && s.time.trace > 0.
                && s.time.elapsed >= s.time.worker()),
            "missing timing"
        );
        assert!(
            group
                .iter()
                .any(|s| !s.failed && s.time.draw > 0. && s.time.layers > 0.),
            "no usable results"
        );
        assert!(group.iter().all(|s| !s.details.contains("unexpectedly")));
    }
    assert!(run.steps[..16].iter().any(|s| s.time.score > 0.));
    assert!(run.steps.iter().all(|s| s
        .time
        .solver
        .is_some_and(|ms| ms > 0. && ms <= s.time.trace)));
    assert!(run.steps[..16].iter().all(|s| s
        .time
        .raster
        .is_some_and(|ms| ms > 0. && ms <= s.time.layers)));
    assert!(run.steps[16..].iter().all(|s| s.time.raster == Some(0.)));
    let loaded = Book::load(Some(&dir));
    assert_eq!(loaded.history.len(), 1);
    assert_eq!(loaded.history[0].status(), "Complete");
    assert_eq!(loaded.plans.len(), 1);
    assert_eq!(loaded.history[0].steps.len(), 32);
    assert!(loaded.history[0].steps[0].time.trace > 0.);
    ctx.run_ui(RawInput::default(), |ui| {
        loaded.history[0].show(ui, &mut Default::default(), None)
    })
    .textures_delta
    .clear();
    std::fs::remove_dir_all(dir).unwrap();
}

fn setup_clicker<'a>(
    page: &'a mut Page,
    locations: &'a LocationStore,
    configs: &'a [IonoConfig],
) -> impl FnMut(&str) -> bool + 'a {
    let antennas = AntennaStore::open(None);
    let ctx = Context::default();
    let mut editor = move |events| {
        let mut launch = false;
        let mut out = ctx.run_ui(
            RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 850.),
                )),
                ..Default::default()
            },
            |ui| {
                launch |= page.show(ui, locations, configs, &antennas);
            },
        );
        out.textures_delta.clear();
        (launch, out)
    };
    move |label: &str| {
        let (_, output) = editor(vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        let mut launched = false;
        for pressed in [true, false] {
            launched |= editor(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ])
            .0;
        }
        launched
    }
}

#[test]
fn save_freezes_now_in_the_form_and_on_disk_and_respects_edits() {
    let (locations, c, mut plan) = fixture();
    let configs = [c];
    plan.utc = None;
    let dir = std::env::temp_dir().join(crate::antenna::store::new_id("benchmark-time"));
    let mut page = Page {
        draft: Some(plan),
        book: Book::load(Some(&dir)),
        loaded: true,
        ..Default::default()
    };
    let before = Utc::now().timestamp();
    assert!(!setup_clicker(&mut page, &locations, &configs)(
        "Save benchmark"
    ));
    let saved = Book::load(Some(&dir));
    let time = saved.plans[0].resolve(&locations, &configs).unwrap().time;
    assert!((before..=Utc::now().timestamp()).contains(&time.timestamp()));
    assert_eq!(saved.plans[0].utc, Some(utc_input(time)));
    assert_eq!(page.draft.as_ref().unwrap(), &saved.plans[0]);

    // Reopen the saved plan and change its time explicitly. Running it
    // again must use the edited epoch in the form, history and solver inputs.
    let mut reopened = Page {
        book: saved,
        loaded: true,
        ..Default::default()
    };
    setup_clicker(&mut reopened, &locations, &configs)("Save benchmark");
    assert_eq!(reopened.draft.as_ref().unwrap().utc, Some(utc_input(time)));
    reopened.draft.as_mut().unwrap().utc = Some("2021-01-10 01:02:03".into());
    assert!(setup_clicker(&mut reopened, &locations, &configs)(
        "Run benchmark"
    ));
    reopened.start(
        &locations,
        &configs,
        &AntennaStore::open(None),
        |_, time| Drivers::quiet(time),
        |d| Env::embedded(d.time),
        Ground::test_land_sea(),
        Arc::new(crate::voacap::Voacap::embedded()),
        false,
    );
    let run = &reopened.session.as_ref().unwrap().record;
    assert_eq!(run.epoch, "2021-01-10 01:02:03 UTC");
    assert_eq!(run.inputs["utc"], "2021-01-10T01:02:03+00:00");
    assert_eq!(run.plan, Book::load(Some(&dir)).plans[0]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn older_now_plans_recover_the_latest_matching_model_time_only() {
    let dir = std::env::temp_dir().join(crate::antenna::store::new_id("benchmark-legacy"));
    let mut book = Book::load(Some(&dir));
    let plan = Plan::default();
    let mut other = plan.clone();
    other.tests.maps[0].bearings += 1;
    let mut fixed = plan.clone();
    fixed.utc = Some("2021-02-03 04:05".into());
    book.plans = vec![plan.clone(), other, fixed.clone()];
    let record = |epoch: &str| Record {
        plan: plan.clone(),
        epoch: epoch.into(),
        started: "2020-01-01 00:00:00 UTC".into(),
        path: String::new(),
        source: String::new(),
        inputs: serde_json::Value::Null,
        elapsed: 0.,
        cancelled: true,
        steps: vec![],
    };
    book.history = vec![
        record("2026-12-24 03:17:21 UTC"),
        record("2026-12-24 03:22:31 UTC"),
        record("2026-12-24 03:30:00 UTC"),
    ];
    book.history[2].plan.model = "different".into();
    book.save().unwrap();
    let loaded = Book::load(Some(&dir));
    assert_eq!(loaded.plans[0].utc.as_deref(), Some("2026-12-24 03:22:31"));
    assert_eq!(loaded.plans[1].utc.as_deref(), Some(""));
    assert_eq!(loaded.plans[2], fixed);
    assert_eq!(loaded.history[0].plan, plan);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn run_from_library_saves_the_setup_and_rejects_busy_workers() {
    let (locations, c, mut plan) = fixture();
    plan.tests.enabled = [true, false, true, true, false];
    plan.utc = None;
    let configs = [c];
    let antennas = AntennaStore::open(None);
    let mut page = Page {
        draft: Some(plan),
        ..Default::default()
    };
    {
        let mut click = setup_clicker(&mut page, &locations, &configs);
        click("Select none");
        assert!(!click("Run benchmark"));
        click("Select all");
        click("F · Stationary paths");
        click("J · Airy diffraction");
        assert!(click("Run benchmark"));
    }
    assert_eq!(page.book.plans.len(), 1);
    assert!(page.book.plans[0].utc.is_some());
    assert_eq!(page.draft.as_ref().unwrap(), &page.book.plans[0]);
    let tasks = page.book.plans[0].tasks();
    assert_eq!(tasks.len(), 42);
    for (group, mode) in
        tasks
            .chunks_exact(14)
            .zip([None, Some(RunMode::Fan), Some(RunMode::Homing)])
    {
        assert!(group
            .iter()
            .all(|t| t.kind.mode() == mode && !matches!(t.method, Method::F | Method::J)));
    }
    page.start(
        &locations,
        &configs,
        &antennas,
        |_, time| Drivers::quiet(time),
        |d| Env::embedded(d.time),
        Ground::test_land_sea(),
        Arc::new(crate::voacap::Voacap::embedded()),
        true,
    );
    assert!(!page.active());
    assert!(page.notice.as_deref().unwrap().contains("current raytrace"));
}

#[test]
#[ignore = "exercises live workers, frequency batching and homing"]
fn benchmark_custom_sweep_and_receiver_searches() {
    let mut page = begin_with("Sweep test", |plan| {
        plan.tests.enabled[1] = true;
        plan.tests.sweep.start_mhz = 7.;
        plan.tests.sweep.stop_mhz = 8.;
        plan.tests.sweep.step_mhz = 1.;
        plan.tests.enabled = [false, true, false, true, true];
        plan.tests.ranges = plan.tests.sweep.clone();
        plan.methods = Method::ALL.map(|m| m == Method::K);
    });
    let ctx = Context::default();
    let start = Instant::now();
    while page.active() {
        frame(&ctx, vec![], &mut page);
        assert!(start.elapsed() < Duration::from_secs(150));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(page.book.history[0].status(), "Complete");
    let steps = &page.book.history[0].steps;
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|s| s.method == "K"));
    assert_eq!(
        steps.iter().map(|s| s.frequencies).collect::<Vec<_>>(),
        [2, 1, 2]
    );
    for step in steps {
        eprintln!("{} {} · {}", step.test, step.result, step.details);
        assert!(step.time.trace > 0.);
        assert!(!step.details.contains("unexpectedly"));
    }
    assert!(steps.iter().all(|s| !s.failed));
    assert!(steps.iter().all(|s| s
        .time
        .solver
        .is_some_and(|ms| ms > 0. && ms <= s.time.trace)));
    assert!(steps[0]
        .time
        .raster
        .is_some_and(|ms| ms > 0. && ms <= steps[0].time.layers));
    assert!(steps[1..].iter().all(|s| s.time.raster == Some(0.)));
    assert!(steps[0].details.contains("Average land / sea"));
    assert!(steps[1].details.contains("Homing · 100 W"));
    assert!(steps[2].details.contains("2 frequencies"));
    assert!(steps[0].details.contains("2 samples"));
    assert!(steps[0].details.contains("3D · Either · short"));
}

#[test]
fn method_selection_survives_reloading_and_old_plans_include_every_method() {
    let (locations, c, mut plan) = fixture();
    plan.tests.enabled = [true, false, true, true, true];
    plan.methods.fill(false);
    assert!(plan.resolve(&locations, &[c]).is_err());
    assert!(plan.tasks().is_empty());
    plan.methods = Method::ALL.map(|m| !matches!(m, Method::F | Method::J));
    let mut value = serde_json::to_value(&plan).unwrap();
    let saved: Plan = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(saved.methods, plan.methods);
    assert_eq!(saved.tasks().len(), 56);
    assert!(saved
        .tasks()
        .iter()
        .all(|t| !matches!(t.method, Method::F | Method::J)));
    value.as_object_mut().unwrap().remove("methods");
    let legacy: Plan = serde_json::from_value(value).unwrap();
    assert_eq!(
        legacy.methods_for(Kind::Single).collect::<Vec<_>>(),
        Method::ALL
    );
    assert_eq!(legacy.tasks().len(), 64);
}

#[test]
fn overlapping_solver_calls_share_one_wall_clock() {
    let profile = Profile::enabled();
    let worker = profile.worker();
    profile.phase(Phase::Processing);
    let first = profile.raytrace();
    let second = profile.raytrace();
    drop(first);
    assert!(matches!(profile.status(), Some(Phase::Raytrace)));
    std::thread::sleep(Duration::from_millis(1));
    drop(second);
    assert!(matches!(profile.status(), Some(Phase::Processing)));
    profile.phase(Phase::Raster);
    std::thread::sleep(Duration::from_millis(1));
    profile.phase(Phase::Layers);
    drop(worker);
    let timing = profile.timing();
    assert!(timing.raytrace() > 0. && timing.raytrace() <= timing.trace);
    assert!(timing.raster_creation() > 0. && timing.raster_creation() <= timing.layers);
    assert_eq!(
        timing.worker(),
        timing.density + timing.trace + timing.layers
    );
}

#[test]
fn benchmark_duration_uses_seconds_minutes_and_unbounded_hours() {
    for (millis, expected) in [
        (0., "—"),
        (0.0004, "<0.000001s"),
        (0.25, "0.00025s"),
        (501.25, "0.50125s"),
        (1_000., "1s"),
        (59_999., "59.999s"),
        (59_999.9, "1m 00s"),
        (60_000., "1m 00s"),
        (65_250., "1m 05.25s"),
        (3_599_999., "59m 59.999s"),
        (3_599_999.9, "1h 00m 00s"),
        (3_600_000., "1h 00m 00s"),
        (90_123_456., "25h 02m 03.456s"),
    ] {
        assert_eq!(history::duration(millis), expected);
        assert_eq!(history::phase_time("Raytrace", millis), expected);
        assert_eq!(history::phase_time("Wall", millis), expected);
    }
    assert_eq!(history::phase_time("Density", 1.25), "1.25 ms");
}

#[test]
fn history_shows_separate_timings_for_old_and_new_maps_and_excludes_slice_plots() {
    let ctx = Context::default();
    let map = Step {
        test: Step::MAP.into(),
        time: serde_json::from_value(serde_json::json!({
            "density":1., "sites":2., "trace":100.25, "score":5.,
            "layers":21.75, "draw":1., "elapsed":150.
        }))
        .unwrap(),
        ..Step::default()
    };
    let mut slice = map.clone();
    slice.test = "2D · Ray fan".to_owned();
    slice.time.trace = 15.;
    slice.time.layers = 6.;
    let mut partial = map.clone();
    partial.cancelled = true;
    partial.time.trace = 50.;
    partial.time.layers = 0.;
    let mut record = Record {
        plan: Plan::default(),
        started: String::new(),
        epoch: String::new(),
        path: String::new(),
        source: String::new(),
        inputs: serde_json::Value::Null,
        elapsed: 360.,
        cancelled: true,
        steps: vec![map, slice, partial],
    };
    let render = |record: &Record| {
        let mut text = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900., 1400.),
                    )),
                    ..Default::default()
                },
                |ui| record.show(ui, &mut Default::default(), None),
            );
            out.textures_delta.clear();
            text = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
        }
        text.join("\n")
    };
    let old = render(&record);
    for label in [
        "Backend",
        "Unknown",
        "Raytrace",
        "Raster creation (ms)",
        "Wall",
        "0.10025s",
        "0.15s",
        "21.75",
        "Earlier recording",
        "0.11525s",
        "21.75 ms",
    ] {
        assert!(old.contains(label), "Missing {label} in {old}");
    }
    assert_eq!(old.matches("Raster creation (ms)").count(), 1);
    assert!(!old.contains("N/A"));
    for s in &mut record.steps {
        s.time.solver = Some(s.time.trace - 2.);
        s.time.raster = Some(if s.cancelled || s.test != Step::MAP {
            0.
        } else {
            18.5
        });
    }
    record.inputs = serde_json::json!({"compute_backend": "Auto"});
    let profile = Profile::benchmark(hf_raytracers::Backend::Auto);
    profile.scored(false, true);
    profile.scored(true, false);
    record.steps[0].compute = Some(profile.usage());
    let mut record: Record = serde_json::from_slice(&serde_json::to_vec(&record).unwrap()).unwrap();
    let new = render(&record);
    assert!(new.contains("Compute Backend requested · Auto"), "{new}");
    assert!(new.contains("CPU + GPU"), "{new}");
    assert!(!new.contains("Earlier recording"));
    for label in ["0.09825s", "18.50", "0.11125s", "18.50 ms"] {
        assert!(new.contains(label), "Missing {label} in {new}");
    }
    assert_eq!(new.matches("Raster creation (ms)").count(), 1);
    assert!(!new.contains("Raytrace (ms)") && !new.contains("Wall (ms)"));

    // The recorded kind drives both the heading and its cells, even if the
    // original config has since changed.
    record.steps = Kind::ALL
        .into_iter()
        .map(|kind| {
            let mut step = record.steps[0].clone();
            step.kind = Some(kind);
            step.time.solver = Some(65_250.);
            step.time.trace = 65_251.;
            step.time.elapsed = 3_723_456.;
            step
        })
        .collect();
    let all = render(&record);
    assert_eq!(all.matches("Raster creation (ms)").count(), 2);
    assert_eq!(all.lines().filter(|s| *s == "1h 02m 03.456s").count(), 5);
    assert_eq!(all.lines().filter(|s| *s == "1m 05.25s").count(), 10);
    record.steps.retain(|s| s.kind.unwrap().mode().is_some());
    let slices = render(&record);
    for kind in [Kind::Fan, Kind::Homing, Kind::Ranges] {
        assert!(slices.contains(kind.label()));
    }
    assert!(!slices.contains("Raster creation") && !slices.contains("N/A"));
    assert_eq!(slices.lines().filter(|s| *s == "Wall").count(), 3);
}

#[test]
fn each_type_can_run_alone_and_keeps_its_own_settings() {
    let (locations, c, mut plan) = fixture();
    let configs = [c];
    plan.tests.maps[0].route = Route::GreatCircle;
    plan.tests.maps[1].route = Route::OffCircle;
    plan.tests.maps[1].threshold_km = 33.;
    plan.tests.maps[1].radius = 88.;
    plan.tests.slices[1].long = true;
    for (i, s) in plan.tests.slices.iter_mut().enumerate() {
        s.miss_km = 1.25 + i as f64;
        s.route = [Route::GreatCircle, Route::Either, Route::OffCircle][i];
        s.launch.hops = i + 1;
    }
    for kind in Kind::ALL {
        plan.tests.enabled.fill(false);
        plan.tests.enabled[kind as usize] = true;
        let method = Method::ALL[kind as usize];
        plan.tests.method_overrides[kind as usize] = Some(Method::ALL.map(|m| m == method));
        assert!(plan.resolve(&locations, &configs).is_ok());
        let tasks = plan.tasks();
        assert_eq!(tasks.len(), 1);
        assert_eq!((tasks[0].kind, tasks[0].method), (kind, method));
        if let Some(mode) = kind.mode() {
            let options = plan.options(method, mode);
            let i = kind as usize - 2;
            assert_eq!(options.miss_km, 1.25 + i as f64);
            assert_eq!(options.max_hops, i + 1);
            assert_eq!(options.off_gc.policy, plan.tests.slices[i].route.policy());
        }
    }
    plan.tests.enabled.fill(true);
    let saved: Plan = serde_json::from_slice(&serde_json::to_vec(&plan).unwrap()).unwrap();
    assert_eq!(saved, plan);
    assert_eq!(saved.tasks().len(), 5);
    plan.tests.sweep.stop_mhz = 0.;
    assert!(plan.validate_tests().is_err());
    plan.tests.enabled[1] = false;
    assert!(plan.validate_tests().is_ok());
    plan.tests.enabled = [true, false, false, false, false];
    plan.tests.ranges.stop_mhz = 0.;
    assert!(plan.validate_tests().is_ok());
}

#[test]
fn legacy_setup_migrates_shared_options_and_old_task_order() {
    let old = serde_json::json!({
        "name":"Earlier","model":"test","stations":["A","B"],"placements":[null,null],
        "utc":null,"terrain":true,
        "map":Launch::default(),"bearings":28,"columns":60,"rows":20,"radius":55.,
        "custom":true,"sweep":ranges::Settings::default(),
        "slice":Launch::default(),"modes":[true,false,true],"route":"Either","long":true,
        "ranges":ranges::Settings::default()
    });
    let plan: Plan = serde_json::from_value(old).unwrap();
    assert_eq!(plan.tests.enabled, [false, true, true, false, true]);
    assert_eq!(plan.tests.maps[0], plan.tests.maps[1]);
    assert_eq!(plan.tests.maps[1].bearings, 28);
    assert!(plan
        .tests
        .slices
        .iter()
        .all(|s| s.long && s.route == Route::Either));
    assert_eq!(plan.tasks().len(), 48);
    assert_eq!(plan.tasks()[0].kind, Kind::Sweep);
}

#[test]
fn slowest_phase_excludes_wall_draw_and_overlapping_totals() {
    let mut step = Step {
        kind: Some(Kind::Single),
        ..Default::default()
    };
    step.time.elapsed = 1000.;
    step.time.draw = 200.;
    assert_eq!(step.slowest(), ("—", 0.));
    step.time.trace = 100.;
    step.time.solver = Some(52.);
    step.time.layers = 90.;
    step.time.raster = Some(64.);
    assert_eq!(step.slowest(), ("Raster creation", 64.));
    step.time.raster = Some(46.);
    assert_eq!(step.slowest(), ("Raytrace", 52.));
    step.time.solver = Some(30.);
    assert_eq!(step.slowest(), ("Processing", 70.));
    step.kind = Some(Kind::Fan);
    assert_eq!(step.slowest(), ("Slice assembly", 90.));
}

fn click_editor<T>(
    ctx: &Context,
    label: &str,
    mut draw: impl FnMut(&mut egui::Ui) -> Option<T>,
) -> T {
    let mut request = None;
    let mut render = |events| {
        let mut out = ctx.run_ui(
            RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(430., 1900.),
                )),
                ..Default::default()
            },
            |ui| {
                if let Some(r) = draw(ui) {
                    request = Some(r);
                }
            },
        );
        out.textures_delta.clear();
        out
    };
    render(vec![]);
    let pos = render(vec![])
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    for pressed in [true, false] {
        render(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    request.unwrap_or_else(|| panic!("editor did not submit {label}"))
}

// Launch through an actual button click in an enabled editor, independent of
// the benchmark's disabled UI, queued submit, timing and archiving.
fn manual_result(
    kind: Kind,
    plan: &Plan,
    locations: &LocationStore,
    configs: &[IonoConfig],
) -> output::Saved {
    use super::super::{Editor, Endpoint, ReceiverNoise, State};
    let selection = plan.resolve(locations, configs).unwrap();
    let coords = selection.sites.map(|s| s.center);
    let section = plan.section(coords, kind);
    let ctx = Context::default();
    let deadline = Instant::now() + Duration::from_secs(120);
    let drivers = Drivers::quiet(selection.time);
    let env = Env::embedded(selection.time);
    let ground = Ground::test_land_sea();
    let noise = ReceiverNoise {
        profile: None,
        voa: Some(Arc::new(crate::voacap::Voacap::embedded())),
    };
    if let Some(mode) = kind.mode() {
        let mut state = State::default();
        state.editor = Some(Editor {
            options: plan.options(plan.methods_for(kind).next().unwrap(), mode),
            ..Default::default()
        });
        let req = click_editor(&ctx, "Run raytrace", |ui| {
            state.editor_ui(ui, section, true, true, configs, None)
        });
        let sites = req.sites([None, None], Default::default(), |_| noise.clone());
        state.start(req, drivers, env, ground, sites);
        while state.running() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(6));
            state.poll(&ctx);
        }
        output::Saved::slice(&mut state).expect("manual slice result")
    } else {
        let sweep = kind == Kind::Sweep;
        let mut state = plan.map_panel(
            plan.methods_for(kind).next().unwrap(),
            sweep,
            Profile::default(),
        );
        let request = click_editor(&ctx, "Run map", |ui| {
            state.ui(
                ui,
                coords[0],
                plan.tests.map(sweep).radius,
                configs,
                None,
                false,
            )
        });
        state.start(
            request,
            map::Resources {
                env,
                drivers,
                ground,
                terrain: None,
                antennas: vec![(Endpoint::default(), 10.)],
                noise,
            },
        );
        while state.running() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(6));
            state.poll(&ctx);
        }
        output::Saved::Map(state.take_result().expect("manual map result"))
    }
}

#[test]
#[ignore = "launches five real workers through both the benchmark and the normal editors"]
fn all_five_saved_outputs_match_interactive_runs() {
    compare_snapshot(None, None, None);
}

#[test]
#[ignore = "downloads the current NOMADS nowcast and launches ten real workers"]
fn live_wam_capture_matches_interactive_runs() {
    compare_snapshot(Some(crate::wamipe::live_test_nowcast()), None, None);
}

#[test]
#[ignore = "runs ten workers on a reopened capture without a live feed"]
fn saved_wam_capture_matches_interactive_runs() {
    compare_snapshot(Some(crate::wamipe::capture_fixture()), None, None);
}

// Keep the large daily ICON ZIP optional for developers verifying a
// different source. Every test uses the same five UI and benchmark paths.
mod archive_benchmark_matches_interactive {
    use super::compare_snapshot;
    use crate::ionoconfig::archive::{tests::sample, Source};

    #[test]
    #[ignore = "requires the GIS archive fixture"]
    fn gis() {
        compare_snapshot(None, Some(sample(Source::Gis)), None);
    }

    #[test]
    #[ignore = "requires the WAM-IPE archive fixture"]
    fn wam() {
        compare_snapshot(None, Some(sample(Source::Wam)), None);
    }

    #[test]
    #[ignore = "requires the full ICON SAMI3 ZIP"]
    fn icon() {
        compare_snapshot(None, Some(sample(Source::Icon)), None);
    }
}

#[test]
#[ignore = "requires PYTRAZERS_PYTHON pointing to a Python with pytrazers installed"]
fn python_matches_interactive_runs() {
    use crate::ionoconfig::archive::{tests::fixture, Source};
    let solver = Some(super::super::python::register_fixture());
    compare_snapshot(None, None, solver);
    // Exercise the Python worker with a fixed-epoch grid as well as a live model.
    compare_snapshot(None, Some(fixture(Source::Icon)), solver);
}

fn compare_snapshot(
    nowcast: Option<crate::wamipe::WamIpe>,
    archive: Option<IonoConfig>,
    python: Option<u64>,
) {
    let (locations, mut c, mut plan) = fixture();
    let dir = std::env::temp_dir().join(crate::antenna::store::new_id("benchmark-output"));
    if let Some(w) = nowcast {
        use crate::ionoconfig::IonoConfigStore;
        let mut store = IonoConfigStore::open(Some(dir.clone()));
        let epoch = w.profiles.as_ref().unwrap().density.as_ref().unwrap().valid;
        store.create_capture("Test capture", &w).unwrap();
        drop((store, w));
        let reopened = IonoConfigStore::open(Some(dir.clone()));
        c = reopened.items()[0].clone();
        assert_eq!(c.snapshot_time(), Some(epoch));
        plan.model = c.id.clone();
        assert_eq!(
            plan.resolve(&locations, reopened.items()).unwrap().time,
            epoch
        );
        eprintln!(
            "Reopened {} · {:?}",
            dir.display(),
            c.capture.as_ref().unwrap()
        );
    }
    if let Some(saved) = archive {
        c = saved;
        plan.model = c.id.clone();
        let selected = plan.resolve(&locations, std::slice::from_ref(&c)).unwrap();
        assert_eq!(selected.time, c.snapshot_time().unwrap());
    }
    let configs = [c];
    plan.tests.enabled.fill(true);
    plan.methods = Method::ALL.map(|m| m == Method::K);
    plan.tests.sweep.start_mhz = 7.;
    plan.tests.sweep.stop_mhz = 8.;
    if let Some(a) = &configs[0].archive {
        use crate::ionoconfig::archive::Source;
        // Keep this comparison in a band with returns on the 1,785 km
        // route. The WRS sample is at night, with foF2 near 2.5–3 MHz.
        let (carrier, start, stop) = match a.source {
            Source::Wam => (4., 3., 4.),
            Source::Icon => (7., 6., 7.),
            Source::Gis => (10., 7., 8.),
        };
        for slice in &mut plan.tests.slices {
            slice.launch.mhz = carrier;
        }
        plan.tests.maps[0].launch.mhz = carrier;
        plan.tests.sweep.start_mhz = start;
        plan.tests.sweep.stop_mhz = stop;
    }
    plan.tests.ranges = plan.tests.sweep.clone();
    if let Some(key) = python {
        plan.methods.fill(false);
        plan.tests.python.push(key);
        plan.tests.maps[0].launch.hops = 2;
    }
    plan.tests.maps[0].threshold_km = 2.5;
    plan.tests.maps[0].columns = 16;
    plan.tests.maps[0].rows = 16;
    plan.tests.maps[0].bearings = 12;
    plan.tests.maps[0].launch.interval = 5.;
    plan.tests.maps[1].rows = 12;
    plan.tests.maps[1].radius = 42.;
    plan.tests.maps[1].route = Route::GreatCircle;
    plan.tests.maps[1].columns = 8;
    if configs[0].capture.is_some() {
        // Exercise populated sweep cells across different nowcast conditions.
        let sweep = &mut plan.tests.maps[1];
        sweep.bearings = 24;
        sweep.launch.start = 5.;
        sweep.launch.end = 65.;
        sweep.launch.interval = 5.;
    }
    plan.tests.slices[0].route = Route::Either;
    plan.tests.slices[1].miss_km = 1.;
    let mut page = Page {
        book: Book::load(Some(&dir)),
        loaded: true,
        draft: Some(plan.clone()),
        ..Default::default()
    };
    page.book.plans.push(plan.clone());
    page.start(
        &locations,
        &configs,
        &AntennaStore::open(None),
        |_, time| Drivers::quiet(time),
        |d| Env::embedded(d.time),
        Ground::test_land_sea(),
        Arc::new(crate::voacap::Voacap::embedded()),
        false,
    );
    assert!(page.active(), "{:?}", page.notice);
    let ctx = Context::default();
    let start = Instant::now();
    while page.active() {
        frame(&ctx, vec![], &mut page);
        assert!(start.elapsed() < Duration::from_secs(200));
        std::thread::sleep(Duration::from_millis(5));
    }
    let loaded = Book::load(Some(&dir));
    let record = &loaded.history[0];
    assert_eq!(record.steps.len(), 5);
    let policy = crate::compute::current();
    assert_eq!(record.inputs["compute_backend"], policy.label());
    for (kind, step) in Kind::ALL.into_iter().zip(&record.steps) {
        assert_eq!(step.kind, Some(kind));
        assert!(!step.failed, "{} {}", step.test, step.details);
        if let Some(key) = python {
            let report = step.python.as_ref().expect("Missing Python report");
            assert_eq!(report.key, key);
            assert!(report.calls > 0 && report.legs > 0 && report.setup_ms > 0.);
        }
        let usage = step
            .compute
            .expect("missing measured hardware in saved step");
        eprintln!("Hardware {kind:?} · {usage:?}");
        assert!(usage.trace.cpu || usage.trace.gpu, "{kind:?}");
        match policy.rays() {
            hf_raytracers::Backend::Cpu => assert_eq!(usage.combined().label(), "CPU"),
            hf_raytracers::Backend::Gpu => assert!(usage.trace.gpu, "{kind:?}"),
            _ => {}
        }
        let saved = step.load_result(loaded.output_dir().as_deref()).unwrap();
        let manual = manual_result(kind, &plan, &locations, &configs);
        let mut normal = Step::default();
        normal.capture(Some(manual));
        let reference = normal.load_result(None).unwrap();
        let a = serde_json::to_value(saved).unwrap();
        let b = serde_json::to_value(reference).unwrap();
        assert!(
            a == b,
            "saved output differs from the regular editor for {kind:?}"
        );
        eprintln!("Matched {kind:?} · {} · {}", step.result, step.details);
    }
    // Exercise the real row hit targets and lazy disk reads for every table.
    for (n, kind) in Kind::ALL.into_iter().enumerate() {
        let ctx = Context::default();
        let mut viewer = output::Viewer::default();
        let mut render = |events| {
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1030., 2400.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        record.show(ui, &mut viewer, loaded.output_dir().as_deref())
                    });
                },
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    Shape::Text(t) => Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        render(vec![]);
        let labels = render(vec![]);
        let pos = labels
            .iter()
            .filter(|(s, _)| s == &format!("▸  {}", record.steps[n].method))
            .nth(n)
            .unwrap_or_else(|| panic!("Missing table row {n}: {labels:?}"))
            .1;
        for pressed in [true, false] {
            render(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ]);
        }
        let updated = render(vec![]);
        let expected = if kind.mode().is_some() {
            "Color rays by"
        } else {
            "Map layer"
        };
        assert!(
            updated.iter().any(|(s, _)| s == expected),
            "Missing {expected} for {kind:?}: {updated:?}"
        );
        if kind == Kind::Ranges {
            assert!(updated.iter().any(|(s, _)| s == "Min power (W)"));
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn homing_elevation_settings_are_independent_and_survive_reload() {
    let (_, _, mut plan) = fixture();
    plan.tests.enabled = [false, false, false, true, true];
    let settings = [
        (RunMode::Homing, [4., 23., 0.25]),
        (RunMode::Ranges, [8.5, 16.5, 2.]),
    ];
    for (mode, [start, end, step]) in settings {
        let launch = &mut plan.tests.slices[Tests::slice_index(mode)].launch;
        launch.start = start;
        launch.end = end;
        launch.search = step;
    }
    let mut saved: Plan = serde_json::from_slice(&serde_json::to_vec(&plan).unwrap()).unwrap();
    saved.validate_tests().unwrap();
    for (mode, expected) in settings {
        let o = saved.options(Method::C, mode);
        assert_eq!(
            [o.search_min_deg, o.search_max_deg, o.search_step_deg],
            expected
        );
    }
    saved.tests.slices[2].launch.end = 5.;
    assert!(saved
        .validate_tests()
        .unwrap_err()
        .contains("2D homing ranges"));
    saved.tests.enabled[4] = false;
    saved.validate_tests().unwrap();
    saved.tests.slices[1].launch.search = 0.;
    assert!(saved
        .validate_tests()
        .unwrap_err()
        .contains("2D homing solver"));
}

#[test]
fn python_selections_survive_reload_and_per_type_overrides() {
    let (_, _, mut plan) = fixture();
    plan.methods.fill(false);
    plan.tests.python = vec![92, 93];
    plan.tests.python_overrides[Kind::Fan as usize] = vec![93];
    plan.tests.method_overrides[Kind::Fan as usize] = Some([false; Method::ALL.len()]);
    let data = serde_json::to_vec(&plan).unwrap();
    let restored: Plan = serde_json::from_slice(&data).unwrap();
    assert_eq!(restored, plan);
    let selected = |kind| restored.methods_for(kind).collect::<Vec<_>>();
    assert_eq!(selected(Kind::Fan), vec![Method::External(93, false)]);
    assert_eq!(
        selected(Kind::Single),
        vec![Method::External(92, false), Method::External(93, false)]
    );
    // Unknown registrations must stay unavailable, without matching by name.
    let options = restored.options(Method::External(93, false), RunMode::Fan);
    assert!(super::super::python::problem(
        &options,
        options.slice_geometry(),
        hf_raytracers::Backend::Cpu,
    )
    .is_some());
}
