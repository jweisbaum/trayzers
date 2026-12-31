use super::*;
use crate::geo::LatLon;
use egui::{Event, PointerButton, RawInput, Shape};

fn context(density: &Arc<wamipe::Density>) -> Context<'_> {
    Context {
        section: Section {
            center: LatLon::new(40., -75.),
            az_deg: 32.,
            max_km: 1250.,
        },
        target: true,
        tx_is_a: true,
        configs: &[],
        wam: Some(density),
        terrain: true,
    }
}

#[test]
fn new_map_directed_and_homing_runs_start_at_one_degree() {
    let density = super::super::tests::wam_snapshot();
    let ctx = context(&density);
    let mut draft = Draft::new(&ctx);
    assert_eq!(draft.increment, 1.);
    draft.normalize(true);
    assert_eq!(draft.settings.launch_bearings, 360);
    assert_eq!(draft.settings.options.step_deg, 1.);
    assert_eq!(draft.settings.columns, 360);
    draft.entire = false;
    draft.normalize(true);
    assert_eq!(draft.settings.options.fan_azimuths.step_deg, 1.);
    draft.homing = true;
    draft.normalize(true);
    assert_eq!(draft.settings.options.search_step_deg, 1.);
    assert_eq!(draft.settings.options.off_gc.az_step_deg, 1.);
    draft.settings.options.search_step_deg = 2.5;
    draft.settings.options.off_gc.az_step_deg = 3.;
    let edit = Draft::from_settings(draft.settings, false, Some(1));
    assert_eq!(edit.settings.options.search_step_deg, 2.5);
    assert_eq!(edit.settings.options.off_gc.az_step_deg, 3.);
}

#[test]
fn list_is_sorted_and_deduplicated_at_one_hz_and_range_includes_stop() {
    assert_eq!(
        frequencies(" 14.000001, 7.1;14  7.1000004\n").unwrap(),
        [7100000, 14000000, 14000001]
    );
    for invalid in ["", "14, NaN", "0", "1, 2x", "70.01"] {
        assert!(frequencies(invalid).is_err());
    }
    let density = super::super::tests::wam_snapshot();
    let ctx = context(&density);
    let mut draft = Draft::new(&ctx);
    draft.frequency = Frequency::Range;
    draft.settings.options.ranges.start_mhz = 7.;
    draft.settings.options.ranges.stop_mhz = 14.;
    draft.settings.options.ranges.step_mhz = 4.;
    draft.normalize(true);
    assert_eq!(draft.settings.frequencies().unwrap(), [7., 11., 14.]);
    draft.frequency = Frequency::List;
    draft.list = "12, 7.1, 12".into();
    draft.normalize(true);
    let Some(Submission::Map(request, false)) = draft.submit(&ctx) else {
        panic!()
    };
    assert_eq!(request.settings.frequencies().unwrap(), [7.1, 12.]);
    let edited = Draft::from_settings(request.settings, true, Some(1));
    assert_eq!(edited.list, "7.1, 12");
}

#[test]
fn only_full_fans_create_maps_and_targeted_runs_choose_the_requested_arc() {
    let density = super::super::tests::wam_snapshot();
    let mut ctx = context(&density);
    ctx.section = ctx.section.opposite();
    let mut draft = Draft::new(&ctx);
    draft.normalize(true);
    assert!(draft.settings.options.volume());
    assert_eq!(draft.settings.options.off_gc.policy, PathPolicy::Automatic);
    assert!(!draft.settings.long_path);
    assert_eq!(draft.settings.options.method, hf_raytracers::Method::K);
    for policy in [
        PathPolicy::Automatic,
        PathPolicy::GreatCircleOnly,
        PathPolicy::OffGreatCircleOnly,
    ] {
        let planar = policy == PathPolicy::GreatCircleOnly;
        draft.settings.options.off_gc.policy = policy;
        for arc in [ArcChoice::Short, ArcChoice::Long, ArcChoice::Both] {
            for (homing, entire) in [(false, true), (false, false), (true, true)] {
                draft.homing = homing;
                draft.arc = arc;
                draft.entire = entire;
                draft.increment = 15.;
                draft.normalize(true);
                match draft.submit(&ctx).unwrap() {
                    Submission::Map(r, both) => {
                        assert!(!homing && entire);
                        assert!(!both && !r.settings.long_path);
                        assert_eq!(
                            r.settings.geometry,
                            if planar {
                                Geometry::Sweep
                            } else {
                                Geometry::Volume
                            }
                        );
                        let g = r.settings.grid(r.radius_deg).unwrap();
                        assert_eq!(g.radius_km, std::f64::consts::PI * hf_raytracers::EARTH);
                        assert_eq!(g.bearings, 24);
                        assert_eq!(g.columns, 24);
                        assert_eq!(g.ranges, g.elevations.len());
                    }
                    Submission::Directed(r, both) => {
                        assert!(homing || !entire);
                        assert_eq!(both, arc == ArcChoice::Both);
                        assert_eq!(r.options.is_homing(), homing);
                        assert_eq!(
                            r.options.slice_geometry(),
                            if planar {
                                Geometry::Section
                            } else {
                                Geometry::Volume
                            }
                        );
                        assert_eq!(r.section.long(), arc == ArcChoice::Long);
                        assert_eq!(r.options.fan_azimuths.half_deg, 0.);
                    }
                }
            }
        }
    }
    draft.homing = true;
    draft.entire = false;
    draft.settings.options.method = hf_raytracers::Method::J;
    ctx.target = false;
    draft.normalize(ctx.target);
    assert!(draft.map());
    assert_eq!(draft.settings.options.method, hf_raytracers::Method::K);
    draft.settings.options.ensemble = true;
    assert!(draft
        .settings
        .options
        .methods()
        .iter()
        .copied()
        .all(raytraces::uses_fan));
}

#[test]
fn click_through_unified_panel_with_and_without_station_b() {
    let density = super::super::tests::wam_snapshot();
    let mut panel = Panel::default();
    let mut maps = State::default();
    let mut slices = raytraces::State::default();
    let gui = egui::Context::default();
    crate::app::configure_style(&gui);
    let mut render = |target, events| {
        let mut result = None;
        let mut output = gui.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(310.);
                let mut ctx = context(&density);
                ctx.target = target;
                result = panel.ui(ui, &mut slices, &mut maps, ctx);
            },
        );
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(t) => {
                    let label = t.galley.text();
                    if !target && matches!(label, "Homing" | "Restrict to Station B Azimuth") {
                        let color = t.override_text_color.unwrap_or(t.fallback_color);
                        assert!(color.a() < 255, "{label} must be grayed out without B");
                    }
                    Some((label.to_owned(), t.visual_bounding_rect().center()))
                }
                _ => None,
            })
            .collect();
        assert!(!labels.iter().any(|(l, _)| matches!(
            l.as_str(),
            "2D" | "3D" | "2.5D" | "Geometry" | "Homing Ranges"
        )));
        (result, labels)
    };
    let mut click = |target, label: &str| {
        render(target, vec![]);
        let (_, rows) = render(target, vec![]);
        assert!(!rows.iter().any(|(label, _)| matches!(
            label.as_str(),
            "Raster grid" | "Automatic grid size" | "Path type"
        )));
        let has = |name: &str| rows.iter().any(|(text, _)| text == name);
        if !target && label == "Ray Fan" {
            assert!(has("Method · 3D"));
            for (heading, selection) in [
                ("Mode", "Ray Fan"),
                ("Azimuth Range", "360 Degrees"),
                ("Frequency Mode", "Single Frequency"),
            ] {
                let y = |name: &str| rows.iter().find(|(s, _)| s == name).unwrap().1.y;
                assert!(y(heading) < y(selection));
            }
            assert!(!has("Path Options") && !has("Short Path"));
            assert!(!has("Advanced options"));
            assert!(has("Adaptive launch sampling") && has("Refine coverage gaps"));
            let numbers = [
                "Operating frequency",
                "Elevation step",
                "Azimuth Increment",
                "Bandwidth",
                "Target reliability",
                "Required SNR",
                "Remote power",
                "Cross-track threshold",
                "Step size",
                "Use terrain horizons",
            ];
            let row_y = |key: &str| {
                rows.iter()
                    .find(|(name, _)| name == key)
                    .unwrap_or_else(|| panic!("Missing {key}"))
                    .1
                    .y
            };
            for pair in numbers.windows(2) {
                assert!(row_y(pair[0]) < row_y(pair[1]), "{pair:?}");
            }
            assert!(!has("List") && !has("Range"));
        }
        if target && label == "Ray Fan" {
            assert!(has("Restrict to Station B Azimuth") && has("Path Options"));
        }
        if label == "Short Path" {
            assert!(!has("Azimuth Range"));
        }
        if label == "Great-circle only" && !egui::Popup::is_any_open(&gui) {
            assert!(has("Method · 2D") && !has("Method · 3D"));
        }
        if label == "List" && !egui::Popup::is_any_open(&gui) {
            assert!(has("Frequencies") && has("MHz") && !has("Start frequency"));
        }
        if label == "Run raytrace" {
            assert!(has("Method · 3D"));
            assert!(has("Start frequency") && has("End frequency") && has("Frequency step"));
            assert!(!has("Frequencies"));
        }
        let pos = rows
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label}: {rows:?}"))
            .1;
        let mut request = None;
        for pressed in [true, false] {
            request = render(
                target,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            )
            .0;
        }
        request
    };
    click(false, "New raytrace");
    click(false, "Great-Circle or Non-GC");
    click(false, "Great-circle only");
    click(false, "Great-circle only");
    click(false, "Great-Circle or Non-GC");
    click(false, "Ray Fan");
    click(false, "Homing");
    egui::Popup::close_all(&gui);
    click(false, "360 Degrees");
    click(false, "Restrict to Station B Azimuth");
    egui::Popup::close_all(&gui);
    click(true, "360 Degrees");
    click(true, "Restrict to Station B Azimuth");
    click(true, "Ray Fan");
    click(true, "Homing");
    let k = raytraces::ui::method_name(hf_raytracers::Method::K);
    let c = raytraces::ui::method_name(hf_raytracers::Method::C);
    click(true, &k);
    click(true, &c);
    // Selecting a solver must keep the popup open for further toggles.
    click(true, &raytraces::ui::method_name(hf_raytracers::Method::J));
    egui::Popup::close_all(&gui);
    click(true, "Short Path");
    click(true, "Both");
    click(true, "Single Frequency");
    click(true, "List");
    click(true, "List");
    click(true, "Range");
    let Some(Submission::Directed(request, true)) = click(true, "Run raytrace") else {
        panic!()
    };
    assert_eq!(request.options.mode, RunMode::Ranges);
    use hf_raytracers::Method;
    assert_eq!(
        request.options.methods(),
        &[Method::K, Method::C, Method::J]
    );
}

#[test]
fn both_arcs_publish_one_global_map_and_two_directed_slices() {
    use super::super::{Endpoint, Ground, ReceiverNoise, Resources};
    use crate::ionomodel::{Drivers, Env};
    use std::time::{Duration, Instant};
    let density = super::super::tests::wam_snapshot();
    let ctx = context(&density);
    let mut draft = Draft::new(&ctx);
    draft.increment = 90.;
    draft.settings.options.name = "  Atlantic test  ".into();
    use hf_raytracers::Method;
    draft
        .settings
        .options
        .select_methods(vec![Method::K, Method::C]);
    draft.settings.options.off_gc.policy = PathPolicy::GreatCircleOnly;
    draft.settings.options.min_deg = 5.;
    draft.settings.options.max_deg = 85.;
    draft.settings.options.step_deg = 10.;
    draft.settings.options.max_hops = 1;
    draft.settings.columns = 4;
    draft.settings.ranges = 3;
    draft.frequency = Frequency::List;
    draft.list = "7, 14".into();
    let mut maps = State::default();
    let mut slices = raytraces::State::default();
    let drivers = Drivers::quiet(density.valid);
    let env = Env::embedded(density.valid);
    let ground = Ground::test_land_sea();
    let gui = egui::Context::default();
    for entire in [true, false] {
        draft.arc = ArcChoice::Both;
        draft.entire = entire;
        draft.normalize(true);
        let preview = draft.workload().unwrap();
        assert_eq!(preview.rays, 2 * 2 * 9 * if entire { 4 } else { 2 });
        assert_eq!(preview.passes, if entire { 4 } else { 8 });
        assert!(!preview.adaptive);
        assert!(preview.seconds.is_finite() && preview.seconds > 0.);
        let interrupted = crate::priority::interrupted_since_now();
        match draft.submit(&ctx).unwrap() {
            Submission::Map(req, both) => maps.start_paths(
                req,
                Resources {
                    drivers: drivers.clone(),
                    env: env.clone(),
                    ground: ground.clone(),
                    terrain: None,
                    antennas: vec![(Endpoint::default(), 10.)],
                    noise: ReceiverNoise::default(),
                },
                both,
            ),
            Submission::Directed(req, both) => slices.start_paths(
                req,
                drivers.clone(),
                env.clone(),
                ground.clone(),
                raytraces::Sites::default(),
                both,
            ),
        }
        assert!(interrupted(), "both map and directed jobs preempt background work");
        let deadline = Instant::now() + Duration::from_secs(30);
        while slices.running() || maps.running() {
            assert!(Instant::now() < deadline);
            slices.poll(&gui);
            maps.poll(&gui);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(maps.error.is_none(), "{:?}", maps.error);
        assert!(slices.error.is_none(), "{:?}", slices.error);
        assert_eq!(maps.graph_paths().count(), 4);
        assert!(maps.graph_paths().all(|p| p.name == "Atlantic test"));
        assert!(maps.outputs(ctx.section.center, true).all(|o| o.dataset().starts_with("Atlantic test · ")));
        assert_eq!(
            maps.outputs(ctx.section.center, true).count(),
            2 * (30 + 2 * 22)
        );
        assert_eq!(maps.runs.len(), 2);
        for method in [Method::C, Method::K] {
            let map = maps
                .runs
                .iter()
                .find(|m| !m.settings.long_path && m.settings.options.method == method)
                .unwrap();
            assert_eq!(map.settings.options.methods(), &[method]);
            assert!(map.elapsed.is_some_and(|elapsed| !elapsed.is_zero()));
            // Even a short A–B section must yield a grid out to the antipode.
            let antipode = LatLon::new(-map.center.lat, map.center.lon + 180.);
            let outer = map.index(antipode).unwrap();
            assert_eq!(outer % map.settings.ranges, map.settings.ranges - 1);
            assert_eq!(map.methods.len(), 1);
            assert!(map.paths.iter().all(|p| p.method == method));
            if !entire {
                for long in [true, false] {
                    let run = slices
                        .runs
                        .iter()
                        .find(|r| r.section.long() == long && r.options.method == method)
                        .unwrap();
                    assert_eq!(run.options.methods(), &[method]);
                    assert!(run.elapsed.is_some_and(|elapsed| !elapsed.is_zero()));
                    assert_eq!(run.layers.len(), 2);
                    assert!(run.layers.iter().all(|l| l.name.starts_with("Atlantic test · ")));
                    assert!(run
                        .layers
                        .iter()
                        .all(|l| l.id.run == run.id && l.id.method == method));
                }
            }
        }
    }
    assert_eq!(slices.runs.len(), 4);
    assert_eq!(slices.graph_layers().count(), 8);
    assert_eq!(slices.visible(ctx.section).len(), 4);
    assert_eq!(slices.visible(ctx.section.opposite()).len(), 4);
}

#[test]
fn ensembles_and_individual_pickers_share_eligibility() {
    use hf_raytracers::Method;
    let density = super::super::tests::wam_snapshot();
    let mut d = Draft::new(&context(&density));
    for homing in [true, false] {
        for policy in [
            PathPolicy::Automatic,
            PathPolicy::OffGreatCircleOnly,
            PathPolicy::GreatCircleOnly,
        ] {
            d.homing = homing;
            d.settings.options.off_gc.policy = policy;
            d.settings.options.ensemble = true;
            d.settings.options.method = Method::G;
            d.normalize(true);
            let o = &d.settings.options;
            assert_eq!(o.methods().contains(&Method::F), homing);
            assert_eq!(o.methods().contains(&Method::J), homing);
            assert_eq!(
                o.methods().contains(&Method::G),
                policy == PathPolicy::GreatCircleOnly
            );
            assert!(o.allows(o.method));
        }
    }
}

#[test]
fn selection_tracks_mode_and_preview_counts_initial_search_columns() {
    use hf_raytracers::Method;
    let density = super::super::tests::wam_snapshot();
    let ctx = context(&density);
    let mut d = Draft::new(&ctx);
    d.normalize(true);
    d.settings.options.select_methods(vec![]);
    assert!(d.submit(&ctx).is_none() && d.workload().is_none());
    d.homing = true;
    let o = &mut d.settings.options;
    o.off_gc.policy = PathPolicy::GreatCircleOnly;
    o.search_min_deg = 10.;
    o.search_max_deg = 21.;
    o.search_step_deg = 5.;
    d.normalize(true);
    d.settings
        .options
        .select_methods(vec![Method::C, Method::J, Method::F, Method::G]);
    let w = d.workload().unwrap();
    assert_eq!(w.rays, 3 * 4); // F is adaptive. Other methods include the stop.
    assert!(w.adaptive);
    d.settings.options.off_gc.policy = PathPolicy::Automatic;
    d.normalize(true);
    assert_eq!(
        d.settings.options.methods(),
        &[Method::C, Method::J, Method::F]
    );
    // 1° through ±10°, then two wider guard bands at 2° and 4°.
    assert_eq!(d.workload().unwrap().rays, 2 * 4 * 41);
    d.settings.options.off_gc.az_step_deg = 10.;
    assert_eq!(d.workload().unwrap().rays, 2 * 4 * 7);
    d.homing = false;
    d.normalize(true);
    assert_eq!(d.settings.options.methods(), &[Method::C]);
    assert_eq!(raytraces::run_ids(2, 10, 2, true), [2, 11, 12, 13]);
}

#[test]
fn entire_map_preserves_the_original_fan_and_reliability_at_matching_resolution() {
    use super::super::{Endpoint, Ground, Metric, ReceiverNoise, Resources};
    use crate::ionomodel::{Drivers, Env};

    let density = super::super::tests::wam_snapshot();
    let mut ctx = context(&density);
    ctx.target = false;
    let mut draft = Draft::new(&ctx);
    // Use a small, reproducible fan, keeping the regular editor's default
    // solver, radio, route, and hop limit. Each input is set independently.
    draft.increment = 30.;
    draft.settings.options.step_deg = 5.;
    draft.normalize(ctx.target);
    let Some(Submission::Map(mut current, false)) = draft.submit(&ctx) else {
        panic!("Expected one short-path map");
    };
    current.settings.options = current.settings.options.jobs().remove(0);
    let mut original = Settings::default();
    original.launch_bearings = 12;
    original.options.step_deg = 5.;

    let run = |request: Request| {
        let res = Resources {
            drivers: Drivers::quiet(density.valid),
            env: Env::embedded(density.valid),
            ground: Ground::test_land_sea(),
            terrain: None,
            antennas: vec![(Endpoint::default(), 0.)],
            noise: ReceiverNoise::default(),
        };
        request
            .compute(1, res, &Default::default(), &Default::default())
            .unwrap()
    };
    let regional = Request {
        input: Input::WamIpe(density.clone()),
        center: ctx.section.center,
        radius_deg: 32.,
        settings: original,
        replace: None,
    };
    let mut full = regional.clone();
    full.radius_deg = 180.;
    full.settings.columns = 12;
    full.settings.ranges = 19; // 1, 6, …, 86 and the inclusive 90° endpoint
    let actual = run(current);
    let reference = run(full);
    let old = run(regional);
    // A change to output sampling must never move a recorded ray.
    assert_eq!(actual.paths[0].checksum(), old.paths[0].checksum());
    assert_eq!(actual.paths[0].checksum(), reference.paths[0].checksum());
    let reliability = |map: &super::super::Maps| {
        map.methods[0]
            .1
            .iter()
            .find(|r| r.metric == Metric::Reliability)
            .unwrap()
            .values
            .clone()
    };
    let values = reliability(&actual);
    assert_eq!(values.len(), 12 * 19);
    assert!(values.iter().any(|&v| v > 0.));
    assert_eq!(values, reliability(&reference));
}

#[test]
fn framed_settings_fit_the_menu_and_resume_without_starting_a_job() {
    let density = super::super::tests::wam_snapshot();
    let ctx = context(&density);
    let mut draft = Draft::new(&ctx);
    draft.settings.options.name = "Sunrise".into();
    draft.increment = 5.;
    draft.normalize(true);
    let mut panel = Panel::default();
    panel.draft = Some(draft);
    let saved = panel.preferences();
    panel = Panel::default();
    panel.restore(&saved);
    assert!(!panel.submitted);
    let editor = panel.draft.as_ref().unwrap();
    assert_eq!(editor.increment, 5.);
    assert_eq!(editor.settings.options.name, "Sunrise");
    let gui = egui::Context::default();
    crate::app::configure_style(&gui);
    let mut maps = State::default();
    let mut slices = raytraces::State::default();
    for _ in 0..3 {
        let mut output = gui.run_ui(Default::default(), |ui| {
            ui.set_width(300.);
            assert!(panel.ui(ui, &mut slices, &mut maps, context(&density)).is_none());
        });
        output.textures_delta.clear();
        for shape in &output.shapes {
            if let Shape::Text(text) = &shape.shape {
                let label = text.galley.text();
                let right = text.visual_bounding_rect().right();
                assert!(right < 303., "{label} ends at {right}");
            }
        }
    }
}
