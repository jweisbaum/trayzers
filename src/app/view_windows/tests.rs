use super::*;
use crate::app::layer_picker::input::{click, key};
use egui::{RawInput, Rect, ViewportEvent, ViewportInfo};

const AZIMUTH: Expanded = Expanded::Map(ViewKind::Azimuth);
const INTERACTIVE: Expanded = Expanded::Map(ViewKind::Interactive);
const LOCATION: Expanded = Expanded::Map(ViewKind::Location);

#[test]
fn only_a_release_outside_the_window_detaches_the_pressed_view() {
    let ctx = Context::default();
    let mut views = ViewWindows::default();
    let mut expanded = None;
    let size = Vec2::new(720., 500.);
    let button = Pos2::new(18., 18.);
    let outside = Pos2::new(770., 240.);
    let mut frame = |events: Vec<Event>| {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        viewport.inner_rect = Some(Rect::from_min_size(Pos2::new(100., 100.), size));
        viewport.outer_rect = Some(Rect::from_min_max(
            Pos2::new(100., 70.),
            Pos2::new(820., 600.),
        ));
        let mut out = ctx.run_ui(input, |ui| {
            let _ = views.begin_frame(&ctx);
            if !views.contains(AZIMUTH) {
                // Like the real map, the area underneath can drag as well.
                ui.allocate_rect(
                    ui.available_rect_before_wrap(),
                    egui::Sense::click_and_drag(),
                );
                views.expand_pane(ui, &mut expanded, AZIMUTH, Some(Pos2::new(8., 8.)));
            }
        });
        out.textures_delta.clear();
        (views.contains(AZIMUTH), expanded)
    };
    frame(vec![]);
    frame(click(Pos2::new(200., 200.), true));
    assert_eq!(frame(click(outside, false)), (false, None));
    frame(click(button, true));
    assert_eq!(frame(vec![Event::PointerMoved(outside)]), (false, None));
    assert_eq!(frame(click(Pos2::new(420., 100.), false)), (false, None));
    frame(click(button, true));
    assert_eq!(frame(click(Pos2::new(24., -15.), false)), (false, None));
    frame(click(button, true));
    frame(key(Key::Escape));
    assert_eq!(frame(click(outside, false)), (false, None));
    frame(click(button, true));
    assert_eq!(frame(click(button, false)), (false, Some(AZIMUTH)));
    frame(click(button, true));
    frame(vec![Event::PointerGone, Event::PointerMoved(outside)]);
    let mut release = click(outside, false);
    release.push(Event::PointerGone);
    assert!(frame(release).0);
    assert_eq!(views.open.len(), 1);
    assert_eq!(views.open[0].position, Some(Pos2::new(470., 324.)));
}

#[test]
fn independent_viewports_close_and_restore_in_any_order() {
    // The viewport renderer is thread-local and the app reads process-wide
    // settings. Run this test with its own temporary desktop configuration.
    const CHILD: &str = "TRAYZERS_VIEW_WINDOWS_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "app::view_windows::tests::independent_viewports_close_and_restore_in_any_order",
            ])
            .env("TRAYZERS_CONFIG_DIR", dir.path())
            .env("TRAYZERS_CACHE_DIR", dir.path().join("cache"))
            .env(CHILD, "1")
            .status()
            .unwrap();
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
    app.interactive = true;
    app.location_view = true;
    app.layers.indices = true;
    app.set_station_b_point(crate::geo::LatLon::new(42., 10.));
    app.slice_open = true;
    let order = app.view_order;
    let closing = std::rc::Rc::new(std::cell::Cell::new(None));
    let close = closing.clone();
    ctx.set_embed_viewports(false);
    Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
        let id = viewport.ids.this;
        assert_eq!(viewport.ids.parent, ViewportId::ROOT);
        let mut info = ViewportInfo {
            parent: Some(ViewportId::ROOT),
            ..Default::default()
        };
        if close.get() == Some(id) {
            info.events.push(ViewportEvent::Close);
        }
        let mut input = RawInput {
            viewport_id: id,
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                viewport.builder.inner_size.unwrap(),
            )),
            ..Default::default()
        };
        input.viewports.insert(id, info);
        let mut out = ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui));
        if close.get() != Some(id) {
            assert!(!out.shapes.is_empty());
        }
        out.textures_delta.clear();
    });
    let panes = [
        AZIMUTH,
        Expanded::Charts,
        INTERACTIVE,
        Expanded::Slice,
        LOCATION,
    ];
    let render = |app: &mut TrayzersApp, events| {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 700.))),
                events,
                ..Default::default()
            },
            |ui| {
                app.begin_view_frame(ui.ctx());
                let mut indicator =
                    slice::MapIndicator::new(app.view_windows.contains(Expanded::Slice));
                app.show_view_windows(ui.ctx(), &mut indicator);
            },
        );
        out.textures_delta.clear();
        out.viewport_output
    };
    for (i, pane) in panes.into_iter().enumerate() {
        if pane == INTERACTIVE {
            app.interactive = false;
            app.expanded = Some(pane);
        }
        app.view_windows.pressed = Some(pane);
        let output = render(&mut app, click(Pos2::new(-30., 100.), false));
        assert_eq!(app.view_windows.open.len(), i + 1);
        assert!(app.expanded.is_none());
        for p in &panes[..=i] {
            assert!(output.contains_key(&p.viewport_id()));
            assert!(app.pane_enabled(*p));
            assert!(!app.docked(*p));
        }
    }
    assert_eq!(app.view_windows.open.last().unwrap().pane, Expanded::Slice);
    for pane in [
        INTERACTIVE,
        LOCATION,
        AZIMUTH,
        Expanded::Charts,
        Expanded::Slice,
    ] {
        closing.set(Some(pane.viewport_id()));
        render(&mut app, vec![]);
        assert!(app.docked(pane));
        assert_eq!(app.view_order, order);
        closing.set(None);
        let output = render(&mut app, vec![]);
        assert!(!output.contains_key(&pane.viewport_id()));
        for window in &app.view_windows.open {
            assert!(output.contains_key(&window.pane.viewport_id()));
        }
    }
    assert!(app.view_windows.open.is_empty());
}
