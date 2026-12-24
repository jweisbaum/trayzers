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
    press("+ Add raytrace map…");
    let mut current = "C · Scalar Hamiltonian";
    for (label, expected) in [
        ("L · AU-Ray", Method::L),
        ("M · IONORT", Method::M),
        ("N · IonoTrace", Method::N),
        ("O · AutoNVIS", Method::O),
        ("P · PyRayHF", Method::P),
    ] {
        press(current);
        press(label);
        let options = press("Run map").unwrap().settings.options;
        assert_eq!(options.methods(), &[expected]);
        current = label;
    }
}

#[test]
fn map_editor_captures_geometry_path_policy_and_frequency_sweep() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut press = |label: &str| click(&ctx, &mut state, label);
    press("+ Add raytrace map…");
    let fan = press("Run map").unwrap().settings;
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
    assert_eq!(grid.bearings, 180);
    assert_eq!(grid.elevations, (1..=90).map(f64::from).collect::<Vec<_>>());
    assert_eq!(grid.launches().unwrap().len(), 16_200);
    press("HF bands");
    let hf = press("Run map").unwrap().settings;
    assert_eq!(hf.sweep, Sweep::HfBands);
    assert_eq!(hf.frequencies().unwrap().len(), 11);
    press("Either");
    press("Non-great-circle only");
    press("Long path");
    press("Custom");
    press("Use best frequency per cell");
    let custom = press("Run map").unwrap().settings;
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
    let single = press("Run map").unwrap().settings;
    assert!(!single.best_frequency());
    assert_eq!(single.frequencies().unwrap(), [single.options.mhz]);
    assert_eq!(single.pass_count(1), 1);
    press("Non-great-circle only");
    press("Either");
    press("C · Scalar Hamiltonian");
    press("Ensemble");
    press("HF bands");
    let ranges = press("Run map").unwrap().settings;
    assert_eq!(ranges.off_gc.policy, PathPolicy::Automatic);
    assert!(ranges.best_frequency());
    assert_eq!(ranges.frequencies().unwrap().len(), 10);
    assert_eq!((ranges.columns, ranges.ranges), (8, 4));
    assert_eq!(ranges.options.methods().len(), Method::ALL.len());
    press("2.5D");
    assert_eq!(
        press("Run map").unwrap().settings.off_gc.policy,
        PathPolicy::GreatCircleOnly
    );
    press("3D");
    assert_eq!(
        press("Run map").unwrap().settings.off_gc.policy,
        PathPolicy::Automatic
    );
}

#[test]
fn map_editor_uses_endpoint_controls_only_where_needed() {
    let ctx = Context::default();
    let mut state = State::default();
    let mut press = |label: &str| click(&ctx, &mut state, label);
    press("+ Add raytrace map…");
    press("C · Scalar Hamiltonian");
    press("F · Stationary paths");
    for name in ["F · Stationary paths", "J · Airy diffraction"] {
        let s = press("Run map").unwrap().settings;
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
    let s = press("Run map").unwrap().settings;
    assert!(s.refine && s.adaptive_launches);
    assert_eq!((s.columns, s.ranges), (48, 48));
}

fn maps() -> Maps {
    let rasters = || {
        Vec::from([Metric::Reliability, Metric::Snr].map(|metric| Raster {
            metric,
            values: vec![1.; 8],
            categories: vec![],
            note: String::new(),
        }))
    };
    Maps {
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

#[test]
fn map_outputs_follow_transmitter_and_station_and_can_be_edited() {
    let ctx = Context::default();
    let mut state = State::default();
    state.runs.push(maps());
    state.current = Some((7, 0, 0));
    assert!(state.showing(A, true));
    assert!(!state.showing(A, false));
    assert!(!state.showing(LatLon::new(1., 179.), true));
    let press = |state: &mut State, label: &str| click(&ctx, state, label);
    press(&mut state, "Ensemble · Map #7");
    assert!(!state.showing(A, true));
    for label in [
        "Reliability",
        "SNR",
        "C · Scalar Hamiltonian",
        "G · Spherical Snell",
    ] {
        press(&mut state, label);
    }
    assert!(state.showing(A, true));
    assert_eq!(state.current, Some((7, 1, 1)));
    assert_eq!(state.selected().unwrap().1.metric, Metric::Snr);
    press(&mut state, "Edit");
    press(&mut state, "Long path");
    let req = press(&mut state, "Run again").unwrap();
    assert_eq!(req.replace, Some(7));
    assert!(req.settings.long_path && req.settings.options.ensemble);
    assert_eq!((req.settings.columns, req.settings.ranges), (4, 2));
    press(&mut state, "Cancel");
    assert!(!state.runs[0].settings.long_path);
    press(&mut state, "×");
    assert!(state.runs.is_empty() && !state.showing(A, true));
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
fn result_picker_marks_empty_layers_and_reports_fixed_carrier_coverage() {
    let mut run = maps();
    let layers = &mut run.methods[0].1;
    layers[1].values.fill(f32::NAN);
    let mut values = vec![f32::NAN; 8];
    values[2..5].fill(14.);
    layers.push(Raster {
        metric: Metric::Frequency,
        values,
        categories: vec![],
        note: String::new(),
    });
    let mut state = State::default();
    state.runs.push(run);
    state.current = Some((7, 0, 0));
    let ctx = Context::default();
    // Empty maps remain selectable so the user can read the explanation.
    for label in ["Reliability", "SNR · empty", "SNR", "Operating frequency"] {
        click(&ctx, &mut state, label);
    }
    assert_eq!(state.current, Some((7, 0, 2)));
    let output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.);
        state.ui(ui, A, 10., &[], None, true);
    });
    assert!(output.shapes.iter().any(|s| {
        matches!(&s.shape, Shape::Text(t) if t.galley.text() == "3 of 8 cells · 14 MHz")
    }));
}
