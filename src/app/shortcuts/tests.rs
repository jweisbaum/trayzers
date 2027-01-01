use super::*;
use crate::app::layer_picker::input::key;
use egui_kittest::{kittest::Queryable, Harness};

#[test]
fn change_cancel_clear_and_reset_bindings() {
    let mut harness = Harness::builder().with_size([940., 620.]).build_ui_state(
        |ui, keys: &mut Shortcuts| {
            keys.ui(ui);
        },
        Shortcuts::default(),
    );
    for row in rows() {
        assert_eq!(harness.state().lookup(row.2), Some(row));
    }
    harness.get_by_label("I").click();
    harness.run();
    assert!(harness.state().recording());
    harness.key_press(Key::S);
    harness.run();
    assert!(harness
        .state()
        .error
        .as_ref()
        .unwrap()
        .contains("Show slice panel"));
    harness.key_press_modifiers(Modifiers::SHIFT, Key::L);
    harness.run();
    assert!(harness
        .state()
        .error
        .as_ref()
        .unwrap()
        .contains("Full screen · Location view"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run();
    assert_eq!(
        harness.state().error.as_deref(),
        Some("This shortcut is reserved.")
    );
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().recording());
    assert!(harness.state().overrides.is_empty());

    harness.get_by_label("I").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::V);
    harness.run();
    let restored: Shortcuts =
        serde_json::from_value(serde_json::to_value(harness.state()).unwrap()).unwrap();
    assert!(!restored.recording());
    assert!(restored.lookup(plain(Key::I)).is_none());
    assert_eq!(restored.lookup(plain(Key::L)).unwrap().0, Location);
    assert_eq!(restored.lookup(shift(Key::V)).unwrap().0, Interactive);
    assert_eq!(restored.lookup(shift(Key::L)).unwrap().0, ExpandLocation);

    harness.get_all_by_label("×").next().unwrap().click();
    harness.run();
    assert!(harness.state().overrides.values().any(Option::is_none));
    harness.get_by_label("Reset all to defaults").click();
    harness.run();
    assert!(harness.state().overrides.is_empty());
}

#[test]
fn existing_custom_keys_take_priority_over_new_defaults() {
    let mut keys = Shortcuts::default();
    keys.overrides.insert(DefaultStation, Some(shift(Key::A)));
    assert_eq!(keys.lookup(shift(Key::A)).unwrap().0, DefaultStation);
    assert!(keys.binding(FULL_SCREEN[0]).is_none());
    keys.overrides.clear();
    assert_eq!(keys.lookup(shift(Key::A)).unwrap().0, ExpandAzimuth);
}

#[test]
fn typing_modifiers_and_repeated_keys_do_not_trigger_toggles() {
    let ctx = Context::default();
    let keys = Shortcuts::default();
    let mut text = String::new();
    let mut frame = |events, focus| {
        let mut actions = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                actions.extend(keys.actions(&ctx));
                let field = ui.text_edit_singleline(&mut text);
                if focus {
                    field.request_focus();
                }
            },
        );
        out.textures_delta.clear();
        actions
    };
    let mut events = key(Key::T);
    for mut e in [key(Key::T), key(Key::F)] {
        if let Event::Key { modifiers, .. } = &mut e[0] {
            *modifiers = Modifiers::SHIFT;
        }
        events.extend(e);
    }
    events.extend(key(Key::T)); // egui marks the second press as a repeat.
    assert_eq!(frame(events, true), [Time]);
    let mut events = key(Key::N);
    events.push(Event::Text("n".to_owned()));
    assert!(frame(events, true).is_empty());
    assert_eq!(text, "n");
}

#[test]
fn popups_get_priority_and_each_press_is_consumed_once() {
    let ctx = Context::default();
    let keys = Shortcuts::default();
    let mut out = ctx.run_ui(
        egui::RawInput {
            events: key(Key::X),
            ..Default::default()
        },
        |ui| {
            egui::Popup::open_id(ui.ctx(), egui::Id::unique("popup"));
            assert!(keys.actions(&ctx).is_empty());
            egui::Popup::close_all(&ctx);
            assert_eq!(keys.actions(&ctx), [ClearRaster]);
            assert!(keys.actions(&ctx).is_empty());
        },
    );
    out.textures_delta.clear();
}

#[test]
fn command_bindings_are_portable_across_platforms() {
    let mut event = key(Key::I).remove(0);
    for platform in [Modifiers::CTRL, Modifiers::MAC_CMD] {
        if let Event::Key { modifiers, .. } = &mut event {
            *modifiers = platform | Modifiers::COMMAND;
        }
        assert_eq!(
            pressed(&event),
            Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::I))
        );
    }
}

#[test]
fn workspace_keys_use_the_existing_panels_raster_and_station_controls() {
    // A complete app reads process-wide settings. Use an isolated location store.
    const CHILD: &str = "TRAYZERS_SHORTCUT_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app::shortcuts::tests::workspace_keys_use_the_existing_panels_raster_and_station_controls"])
            .env("TRAYZERS_CONFIG_DIR", dir.path())
            .env("TRAYZERS_CACHE_DIR", dir.path().join("cache"))
            .env(CHILD, "1")
            .status().unwrap();
        assert!(status.success());
        return;
    }
    let _pause = crate::priority::trace();
    let ctx = Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let icon = egui::IconData {
        rgba: vec![255; 4],
        width: 1,
        height: 1,
    };
    let mut app = TrayzersApp::new(&cc, Default::default(), &icon);
    let events = |binding: KeyboardShortcut| {
        let mut events = key(binding.logical_key);
        if let Event::Key { modifiers, .. } = &mut events[0] {
            *modifiers = binding.modifiers;
        }
        let mut up = events[0].clone();
        if let Event::Key { pressed, .. } = &mut up {
            *pressed = false;
        }
        events.push(up);
        events
    };
    let render = |app: &mut TrayzersApp, events| {
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200., 800.),
                )),
                ..Default::default()
            },
            |ui| eframe::App::ui(app, ui, &mut frame),
        );
        out.textures_delta.clear();
        out.shapes
    };
    let shortcut = |app: &mut TrayzersApp, binding: KeyboardShortcut| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events: events(binding),
                ..Default::default()
            },
            |_| {
                app.workspace_shortcuts(&ctx);
            },
        );
        out.textures_delta.clear();
    };
    let press = |app: &mut TrayzersApp, k| shortcut(app, plain(k));
    assert!(!app.slice_open);
    press(&mut app, Key::S);
    assert!(!app.slice_open);
    assert_eq!(app.shortcuts.notice.unwrap().0, "Station B is not set");
    shortcut(&mut app, shift(Key::S));
    assert_eq!(app.shortcuts.notice.unwrap().0, "Station B is not set");
    assert!(app.expanded.is_none());
    let b = crate::geo::LatLon::new(25., 21.);
    app.set_station_b_point(b);
    app.expanded = Some(Expanded::Slice);
    let state = |app: &TrayzersApp| {
        [
            app.interactive,
            app.location_view,
            app.slice_open,
            app.layers.indices,
            app.time_panel.visible(app.slice_target.is_some()),
            app.slice_long_path,
            app.slice_curved,
        ]
    };
    for (index, k) in [Key::I, Key::L, Key::S, Key::C, Key::T, Key::P, Key::F]
        .into_iter()
        .enumerate()
    {
        let before = state(&app);
        let mut expected = before;
        expected[index] ^= true;
        press(&mut app, k);
        assert_eq!(state(&app), expected);
        assert!(app.expanded.is_none());
        press(&mut app, k);
        assert_eq!(state(&app), before);
    }
    let panes = [
        (Key::A, Expanded::Map(ViewKind::Azimuth)),
        (Key::L, Expanded::Map(ViewKind::Location)),
        (Key::I, Expanded::Map(ViewKind::Interactive)),
        (Key::S, Expanded::Slice),
        (Key::C, Expanded::Charts),
    ];
    for visible in [true, false] {
        app.interactive = visible;
        app.location_view = visible;
        app.slice_open = visible;
        app.layers.indices = visible;
        let initial = state(&app);
        for (key, pane) in panes {
            shortcut(&mut app, shift(key));
            assert_eq!(app.expanded, Some(pane));
            assert!(app.docked(pane));
            assert_eq!(state(&app), initial);
            assert!(app.shortcuts.notice.is_none());
            if !visible {
                // A hidden view must survive the next frame's layout checks.
                assert!(!render(&mut app, vec![]).is_empty());
                assert_eq!(app.expanded, Some(pane));
            }
            shortcut(&mut app, shift(key));
            assert_eq!(app.expanded, None);
            assert_eq!(app.docked(pane), visible || key == Key::A);
            assert_eq!(state(&app), initial);
        }
    }
    shortcut(&mut app, shift(Key::L));
    shortcut(&mut app, shift(Key::I));
    assert_eq!(app.expanded, Some(Expanded::Map(ViewKind::Interactive)));
    assert!(!app.docked(Expanded::Map(ViewKind::Location)));
    shortcut(&mut app, shift(Key::I));
    assert!(app.expanded.is_none());
    assert!(!app.interactive && !app.location_view);

    app.layers.fof2 = true;
    press(&mut app, Key::X);
    assert_eq!(
        app.current_raster(&crate::app::Raster::all()),
        Choice::Layer(None)
    );
    app.right_panel_open = false;
    press(&mut app, Key::N);
    assert!(app.right_panel_open);
    let mut out = ctx.run_ui(Default::default(), |ui| app.raytracing_section(ui));
    out.textures_delta.clear();
    assert!(!app.ray_panel.preferences()["draft"].is_null());
    assert!(!app.ray_maps.running() && !app.raytraces.running());
    let home = crate::geo::LatLon::new(41., -72.);
    let i = app.locations.create("Home", home, 10.).unwrap();
    app.default_station_a = Some(app.locations.items()[i].id.clone());
    press(&mut app, Key::A);
    assert_eq!(app.station_center(0), Some(home));
    assert_eq!(app.center, home);
    assert_eq!(app.slice_target, Some(b));

    // A saved panel can be enabled but have every clock unchecked.
    // Verify the actual time displayed in the workspace on each keypress.
    let mut empty = serde_json::to_value(&app.time_panel).unwrap();
    empty["show_utc"] = false.into();
    for column in empty["columns"].as_array_mut().unwrap() {
        column["flags"].as_array_mut().unwrap().fill(false.into());
    }
    app.time_panel = serde_json::from_value(empty).unwrap();
    let shows_utc = |app: &mut TrayzersApp, input| {
        render(app, input).iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text().len() == 12 && t.galley.text().ends_with(" UTC")
                    && s.clip_rect.contains(t.visual_bounding_rect().center()))
        })
    };
    assert!(!shows_utc(&mut app, vec![]));
    for visible in [true, false, true] {
        assert_eq!(shows_utc(&mut app, events(plain(Key::T))), visible);
        assert_eq!(shows_utc(&mut app, vec![]), visible);
    }
    assert!(!shows_utc(&mut app, events(shift(Key::L))));
    assert!(shows_utc(&mut app, events(plain(Key::T))));
    assert!(app.expanded.is_none());
    assert!(!app.location_view);

    app.shortcuts.overrides.insert(Time, None);
    app.shortcuts.overrides.insert(
        Interactive,
        Some(KeyboardShortcut::new(Modifiers::NONE, Key::V)),
    );
    app.save_menu(true);
    app.shortcuts = Shortcuts::default();
    let (_, _, menu) = crate::app::load_map_settings(&app.locations);
    app.restore_menu(&Default::default(), menu);
    let before = state(&app);
    for k in [Key::T, Key::I] {
        press(&mut app, k);
        assert_eq!(state(&app), before);
    }
    press(&mut app, Key::V);
    assert_ne!(app.interactive, before[0]);
}
