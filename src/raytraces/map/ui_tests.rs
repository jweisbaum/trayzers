use super::*;
use egui::{Event, PointerButton, RawInput, Shape};

const A: LatLon = LatLon::new(0., 179.);

// Find the rendered label so the test exercises the actual controls, including popups.
fn click(ctx: &Context, state: &mut State, label: &str) -> Option<Request> {
    let density = Arc::new(crate::wamipe::Density {
        valid: chrono::DateTime::UNIX_EPOCH,
        label: "Test snapshot".into(),
        heights: vec![],
        levels: vec![],
    });
    let mut request = None;
    let mut frame = |events| {
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(300.);
                if let Some(r) = state.ui(ui, A, 10., &[], Some(&density), true) {
                    assert!(matches!(&r.input, Input::WamIpe(d) if Arc::ptr_eq(d, &density)));
                    request = Some(r);
                }
            },
        );
        for s in &output.shapes {
            if let Shape::Text(t) = &s.shape {
                assert!(!matches!(
                    t.galley.text(),
                    "Ray fan" | "Homing solver" | "Homing Ranges"
                ));
            }
        }
        output.textures_delta.clear();
        output
    };
    let pos = frame(vec![])
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    for pressed in [true, false] {
        let _ = frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    request
}

#[test]
fn selects_each_new_tracer_from_the_dropdown() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut press = |label: &str| click(&ctx, &mut state, label);
    press("New raytrace raster");
    let mut current = "K · PHaRLAP-like";
    for (label, expected) in [
        ("L · AU-Ray", Method::L),
        ("M · IONORT", Method::M),
        ("N · IonoTrace", Method::N),
        ("O · AutoNVIS", Method::O),
        ("P · PyRayHF", Method::P),
    ] {
        press(current);
        press(label);
        let options = press("Run raytrace").unwrap().settings.options;
        assert_eq!(options.methods(), &[expected]);
        current = label;
    }
}

#[test]
fn map_editor_captures_geometry_path_policy_and_frequency_sweep() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut press = |label: &str| click(&ctx, &mut state, label);
    press("New raytrace raster");
    let fan = press("Run raytrace").unwrap().settings;
    assert_eq!(fan.options.methods(), &[Method::K]);
    assert_eq!(fan.sweep, Sweep::Off);
    assert!(!fan.best_frequency() && !fan.refine && !fan.adaptive_launches);
    let frequencies = fan.frequencies().unwrap();
    assert_eq!(frequencies, [fan.options.mhz]);
    assert_eq!(fan.pass_count(frequencies.len()), 1);
    assert_eq!((fan.columns, fan.ranges), (48, 48));
    assert_eq!(fan.geometry, Geometry::Volume);
    assert_eq!(fan.off_gc.policy, PathPolicy::Automatic);
    assert!(!fan.long_path);
    assert_eq!(fan.options.max_hops, 6);
    assert_eq!(fan.options.step_deg, 1.);
    let grid = fan.grid(10.).unwrap();
    assert_eq!(grid.bearings, 360);
    assert_eq!(grid.elevations, (1..=90).map(f64::from).collect::<Vec<_>>());
    assert_eq!(grid.launches().unwrap().len(), 32_400);
    press("HF bands");
    let hf = press("Run raytrace").unwrap().settings;
    assert_eq!(hf.sweep, Sweep::HfBands);
    assert_eq!(hf.frequencies().unwrap().len(), 11);
    press("Either");
    press("Non-great-circle only");
    press("Long path");
    press("Custom");
    press("Use best frequency per cell");
    let custom = press("Run raytrace").unwrap().settings;
    assert_eq!(custom.geometry, Geometry::Volume);
    assert_eq!(custom.options.max_hops, 6);
    assert_eq!(
        custom.grid(10.).unwrap().launches().unwrap(),
        grid.launches().unwrap()
    );
    assert_eq!(custom.off_gc.policy, PathPolicy::OffGreatCircleOnly);
    assert!(custom.long_path && custom.best_frequency());
    assert_eq!(custom.sweep, Sweep::Custom);
    assert_eq!(custom.frequencies().unwrap().len(), 28);
    assert_eq!((custom.columns, custom.ranges), (48, 48));
    press("Off");
    let single = press("Run raytrace").unwrap().settings;
    assert!(!single.best_frequency());
    assert_eq!(single.frequencies().unwrap(), [single.options.mhz]);
    assert_eq!(single.pass_count(1), 1);
    press("Non-great-circle only");
    press("Either");
    press("K · PHaRLAP-like");
    press("Ensemble");
    press("HF bands");
    let ranges = press("Run raytrace").unwrap().settings;
    assert_eq!(ranges.off_gc.policy, PathPolicy::Automatic);
    assert!(ranges.best_frequency());
    assert_eq!(ranges.frequencies().unwrap().len(), 10);
    assert_eq!((ranges.columns, ranges.ranges), (8, 4));
    assert_eq!(ranges.options.methods().len(), Method::ALL.len());
    press("2.5D");
    assert_eq!(
        press("Run raytrace").unwrap().settings.off_gc.policy,
        PathPolicy::GreatCircleOnly
    );
    press("3D");
    assert_eq!(
        press("Run raytrace").unwrap().settings.off_gc.policy,
        PathPolicy::Automatic
    );
}

#[test]
fn map_editor_uses_endpoint_controls_only_where_needed() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut press = |label: &str| click(&ctx, &mut state, label);
    press("New raytrace raster");
    press("K · PHaRLAP-like");
    press("F · Stationary paths");
    for name in ["F · Stationary paths", "J · Airy diffraction"] {
        let s = press("Run raytrace").unwrap().settings;
        assert!(s.options.requires_endpoint());
        assert_eq!((s.columns, s.ranges), (8, 4));
        assert!(s.grid(10.).unwrap().elevations.is_empty());
        press(name);
        press(if s.options.method == Method::F {
            "J · Airy diffraction"
        } else {
            "C · Scalar Hamiltonian"
        });
    }
    press("Advanced options");
    press("Adaptive launch sampling");
    press("Refine coverage gaps");
    let s = press("Run raytrace").unwrap().settings;
    assert_eq!(s.options.methods(), &[Method::C]);
    assert!(s.refine && s.adaptive_launches);
    assert_eq!((s.columns, s.ranges), (48, 48));
}

fn maps() -> Maps {
    let rasters = || {
        Vec::from([Metric::Reliability, Metric::Snr].map(|metric| Raster {
            carrier_hz: None,
            metric,
            values: vec![1.; 8],
            categories: vec![],
            note: String::new(),
        }))
    };
    Maps {
        elapsed: None,
        valid: None,
        method_ids: Vec::new(),
        path_samples: None,
        paths: vec![],
        id: 7,
        center: A,
        radius_deg: 10.,
        settings: Settings {
            options: Options {
                ensemble: true,
                ..Options::default()
            },
            columns: 4,
            ranges: 2,
            auto_grid: false,
            ..Settings::default()
        },
        caption: "Test run".into(),
        methods: vec![(Method::C, rasters()), (Method::G, rasters())],
        warnings: vec![],
    }
}

impl State {
    pub(crate) fn test_ensemble(center: LatLon) -> Self {
        let mut state = Self::default();
        let mut run = maps();
        run.center = center;
        state.install(run, chrono::DateTime::UNIX_EPOCH);
        state
    }
}

#[test]
fn transfer_preserves_missing_cells_and_rejects_malformed_map_grids() {
    let mut run = maps();
    run.elapsed = Some(std::time::Duration::from_millis(1534));
    run.methods[0].1[0].values[1] = f32::NAN;
    let bytes = serde_json::to_vec(&run).unwrap();
    let mut decoded: Maps = serde_json::from_slice(&bytes).unwrap();
    decoded.validate_result().unwrap();
    assert_eq!(run.elapsed, decoded.elapsed);
    assert!(decoded.methods[0].1[0].values[1].is_nan());
    decoded.methods[0].1[0].values.pop();
    assert!(decoded.validate_result().is_err());
    run.settings.columns = usize::MAX;
    assert!(run.validate_result().is_err());
}

#[test]
fn long_run_names_leave_room_for_actions_and_indent_details() {
    let ctx = Context::default();
    crate::app::configure_style(&ctx);
    let mut state = State::test_ensemble(A);
    let name = "Wide Atlantic propagation survey";
    state.runs[0].settings.options.name = name.into();
    click(&ctx, &mut state, "Details");
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.);
        state.ui(ui, A, 10., &[], None, true);
    });
    out.textures_delta.clear();
    let row = |prefix: &str| {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                    assert_eq!(t.galley.rows.len(), 1, "{prefix}");
                    Some((t.visual_bounding_rect(), t.galley.elided))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {prefix}"))
    };
    let (title, clipped) = row(name);
    assert!(clipped);
    let details = row("Details").0;
    let delete = row("×").0;
    assert!(title.right() <= details.left() && details.right() < delete.left());
    assert!((title.center().y - details.center().y).abs() < 4.);
    assert!((title.center().y - delete.center().y).abs() < 4.);
    for field in [
        "Duration",
        "Station A",
        "Raytracer",
        "Great-Circle Restrictions",
    ] {
        assert!(row(field).0.left() > title.left(), "{field}");
    }
}

#[test]
fn map_outputs_follow_transmitter_and_station_and_have_read_only_details() {
    let ctx = Context::default();
    let mut state = State::test_ensemble(A);
    let outputs = state.outputs(A, true).collect::<Vec<_>>();
    assert_eq!(outputs.len(), 4);
    assert_eq!(outputs[0].parameter(), "Reliability");
    assert_eq!(state.current_output(A, true), None);
    assert!(!state.showing(A, true));
    state.select(Some(outputs[0]));
    assert_eq!(state.current_output(A, true), Some(outputs[0]));
    assert!(state.outputs(A, false).next().is_none());
    assert!(state.outputs(LatLon::new(1., 179.), true).next().is_none());
    assert!(state.showing(A, true));
    assert!(!state.showing(A, false));
    assert!(!state.showing(LatLon::new(1., 179.), true));
    let press = |state: &mut State, label: &str| click(&ctx, state, label);
    state.select(None);
    assert!(!state.showing(A, true));
    state.select(Some(outputs[3]));
    assert_eq!(state.valid(outputs[3]), Some(chrono::DateTime::UNIX_EPOCH));
    assert_eq!(state.grid(outputs[3]).unwrap().values(), &[1.; 8]);
    state.set_appearance(0., None, Default::default());
    assert!(!state.showing(A, true));
    assert_eq!(state.current_output(A, true), Some(outputs[3]));
    state.set_appearance(1., None, Default::default());
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.);
        state.ui(ui, A, 10., &[], None, true);
    });
    output.textures_delta.clear();
    assert!(!output.shapes.iter().any(|s| {
        matches!(&s.shape, Shape::Text(t) if matches!(t.galley.text(), "Opacity" | "SNR" | "G · Spherical Snell"))
    }));
    assert!(state.showing(A, true));
    assert_eq!(state.current, Some((7, 1, 1)));
    assert_eq!(state.selected().unwrap().1.metric, Metric::Snr);
    assert!(!output.shapes.iter().any(|s| {
        matches!(&s.shape, Shape::Text(t) if matches!(t.galley.text(), "Edit" | "Test run") || t.galley.text().contains("Duration"))
    }));
    press(&mut state, "Details");
    assert!(state.editor.is_none());
    assert_eq!(state.current, Some((7, 1, 1)));
    assert!(!state.runs[0].settings.long_path);
    press(&mut state, "×");
    assert!(state.runs.is_empty() && !state.showing(A, true));
    assert!(state.outputs(A, true).next().is_none());
    assert!(state.grid(outputs[3]).is_none());
}

#[test]
fn hover_uses_the_same_cell_on_either_route_and_clips_at_the_rim() {
    let mut run = maps();
    for long in [false, true] {
        run.settings.long_path = long;
        assert_eq!(run.index(LatLon::new(4., 178.9)), Some(6));
        assert_eq!(run.index(LatLon::new(4., 179.1)), Some(0));
        assert_eq!(run.index(LatLon::new(0., -179.)), Some(2));
        assert_eq!(run.index(LatLon::new(10., 179.)), Some(1));
        assert_eq!(run.index(LatLon::new(10.01, 179.)), None);
    }
}

#[test]
fn catalogue_marks_empty_layers_and_reports_fixed_carrier_coverage() {
    let mut run = maps();
    run.warnings.push("Extra launches".into());
    let layers = &mut run.methods[0].1;
    layers[1].values.fill(f32::NAN);
    let mut values = vec![f32::NAN; 8];
    values[2..5].fill(14.);
    layers.push(Raster {
        carrier_hz: None,
        metric: Metric::Frequency,
        values,
        categories: vec![],
        note: String::new(),
    });
    let mut state = State::default();
    state.install(run, chrono::DateTime::UNIX_EPOCH);
    let ctx = Context::default();
    let outputs = state.outputs(A, true).collect::<Vec<_>>();
    assert!(outputs[1].empty);
    assert!(state.bounds(outputs[1]).is_none());
    state.select(Some(outputs[1]));
    assert_eq!(state.selected().unwrap().1.metric, Metric::Snr);
    state.select(Some(outputs[2]));
    assert_eq!(state.current, Some((7, 0, 2)));
    click(&ctx, &mut state, "Details");
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.);
        state.ui(ui, A, 10., &[], None, true);
    });
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|s| {
        matches!(&s.shape, Shape::Text(t) if t.galley.text() == "3 of 8 cells · 14 MHz")
    }));
    for label in ["Duration · Not recorded", "Max hops · 2", "Rasters · 5", "Test run"] {
        assert!(output.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == label)), "{label}");
    }
    for shape in &output.shapes {
        if let Shape::Text(t) = &shape.shape {
            assert!(!t.galley.text().contains("Run notes"));
            assert!(!t.galley.text().contains("Extra launches"));
        }
    }
}

#[test]
fn reruns_replace_old_outputs_and_keep_other_runs_available() {
    let mut state = State::test_ensemble(A);
    let layer = state.outputs(A, true).next().unwrap();
    state.select(Some(layer));
    state.set_appearance(0.5, None, Default::default());
    let opacity = state.opacity;
    let mut another = maps();
    another.id = 8;
    state.install(another, chrono::DateTime::UNIX_EPOCH);
    assert_eq!(state.outputs(A, true).count(), 8);
    assert_eq!(state.current_output(A, true), Some(layer));
    assert_eq!(state.opacity, opacity);
    let mut updated = maps();
    updated.methods.truncate(1);
    updated.methods[0].1.truncate(1);
    updated.methods[0].1[0].values.fill(9.);
    state.install(updated, chrono::DateTime::UNIX_EPOCH);
    assert_eq!(state.outputs(A, true).count(), 5);
    assert_eq!(state.current_output(A, true), Some(layer));
    assert_eq!(state.bounds(layer).unwrap().high, 9.);
    state.remove(8);
    assert_eq!(state.outputs(A, true).count(), 1);
    assert_eq!(state.current_output(A, true), Some(layer));
}

#[test]
fn rerun_keeps_the_chosen_metric_or_clears_it_when_missing() {
    let mut state = State::test_ensemble(A);
    let snr = state.outputs(A, true).nth(1).unwrap();
    state.select(Some(snr));
    let mut reordered = maps();
    reordered.methods[0].1.swap(0, 1);
    state.install(reordered, chrono::DateTime::UNIX_EPOCH);
    assert_eq!(state.current_output(A, true), Some(snr));
    assert_eq!(state.selected().unwrap().1.metric, Metric::Snr);

    let mut without_snr = maps();
    without_snr.methods[0].1.truncate(1);
    state.install(without_snr, chrono::DateTime::UNIX_EPOCH);
    assert_eq!(state.current_output(A, true), None);
    assert!(!state.showing(A, true));
}
