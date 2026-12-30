use super::*;
use crate::{geo::AzEq, layers::Alt};
use egui::{Event, Pos2, Rect, Shape};
use hf_raytracers::Geometry;
use layer_picker::{input::click, matches};

#[test]
fn catalog_includes_hidden_slices_and_each_map_frequency_but_no_rasters() {
    let mut slices = raytraces::State::test_slice_rays();
    let id = slices.graph_layers().next().unwrap().1.id;
    slices.set_enabled(id, false);
    let old = map::State::test_ensemble(LatLon::new(0., 0.));
    assert!(catalogue(&Default::default(), &old).is_empty());
    for geometry in [Geometry::Sweep, Geometry::Volume] {
        let maps = map::State::test_map_paths(geometry);
        let mut overlay = Overlay::default();
        let ctx = Context::default();
        overlay.poll(&ctx, &slices, &maps);
        let dim = if geometry == Geometry::Sweep {
            "2.5D"
        } else {
            "3D"
        };
        let query = format!("parameter:{dim} units:MHz dataset:scalar 14");
        let rows = matches(&overlay.rows, &query);
        assert_eq!(rows.len(), 1);
        let map = maps.graph_paths().find(|m| m.archive.mhz == 14.).unwrap();
        assert_eq!(rows[0].key, Key::map(&map));
        assert_eq!(matches(&overlay.rows, "2D").len(), 1);
        assert_eq!(overlay.searchable().count(), 3);
        overlay.toggle(Key::Slice(id));
        overlay.toggle(Key::map(&map));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while overlay.active.iter().any(|a| a.tracks.is_none()) {
            overlay.poll(&ctx, &slices, &maps);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let slice = overlay.active[0].tracks.as_ref().unwrap();
        assert!(!slice.is_empty());
        let a = slice[0].points[0];
        assert!(a.lat.abs() < 1e-4 && (a.lon - 175.).abs() < 1e-4);
        assert!(!slices.graph_layers().next().unwrap().1.enabled);
        let tracks = overlay.active[1].tracks.as_ref().unwrap();
        assert_eq!(
            tracks.len(),
            map.archive.legs().iter().filter(|l| l.count >= 2).count()
        );
        assert!(tracks.iter().any(|t| t.metrics.escaped));
        assert!(tracks
            .iter()
            .flat_map(|t| &t.points)
            .all(|p| p.lat.is_finite() && p.lon.is_finite()));
        overlay.poll(&ctx, &slices, &map::State::default());
        assert_eq!(overlay.active.len(), 1);
        overlay.poll(&ctx, &raytraces::State::default(), &map::State::default());
        assert!(overlay.active.is_empty() && overlay.rows.is_empty());
    }
}

#[test]
fn footprints_use_real_cross_track_offsets_and_clip_on_all_maps() {
    let center = LatLon::new(0., 175.);
    let section = Section {
        center,
        az_deg: 90.,
        max_km: 2000.,
    };
    let p = raytraces::RayPoint {
        distance_km: 1600.,
        height_km: 100.,
        cross_km: 100.,
    };
    let left = section.location(&p, false);
    let right = section.location(&p, true);
    assert!(left.lat > 0. && right.lat < 0. && left.lon < -160.);
    let sets = [(
        Color32::GOLD,
        Arc::new(vec![Track {
            points: vec![center, left],
            metrics: RayMetrics {
                elevation_deg: 40.,
                hop: 1,
                arrival_hop: Some(1),
                ..Default::default()
            },
            mode: Mode::X,
        }]),
    )];
    let scale = ColorBy::Layer.scale(std::iter::empty());
    for alt in [
        None,
        Some(Alt::Mercator {
            lon0: 175.,
            y0: 0.,
            world_px: 600.,
        }),
        Some(Alt::Globe {
            center,
            radius_px: 300.,
        }),
    ] {
        let view = MapView {
            proj: AzEq::new(center),
            center_px: Pos2::new(300., 300.),
            radius_px: 300.,
            max_c: std::f64::consts::FRAC_PI_2,
            rim_label_offset: 0.,
            top_az_deg: 0.,
            alt,
        };
        let style = Style {
            transparency: 0,
            ..Default::default()
        };
        let Shape::Mesh(mesh) = drawing::project(view, 1., &sets, style, scale) else {
            panic!()
        };
        assert!(!mesh.indices.is_empty());
        assert!(mesh.vertices.iter().any(|v| v.color == Color32::GOLD));
        let end = view.to_screen(left).unwrap();
        assert!(mesh.vertices.iter().any(|v| v.pos.distance(end) < 2.));
        let Shape::Mesh(marked) = drawing::project(
            view,
            1.,
            &sets,
            Style {
                landings: true,
                mode: true,
                ..style
            },
            scale,
        ) else {
            panic!()
        };
        assert!(marked.vertices.len() > mesh.vertices.len());
        assert!(marked
            .vertices
            .iter()
            .any(|v| v.color == drawing::mode_color(Some(Mode::X))));
    }
}

#[test]
fn picker_search_overlays_controls_and_toggles_multiple_layers() {
    let ctx = Context::default();
    let mut overlay = Overlay::default();
    overlay.poll(
        &ctx,
        &Default::default(),
        &map::State::test_geographic_paths(),
    );
    let first = overlay.rows[0].label.clone();
    let second = overlay.rows[1].label.clone();
    let mut frame = |events| {
        let mut button = Pos2::ZERO;
        let mut below = Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 760.))),
                ..Default::default()
            },
            |ui| {
                ui.set_width(395.);
                let id = ui.make_persistent_id(egui::IdSalt::new("map_ray_layers"));
                overlay.controls(ui);
                button = ctx.read_response(id).unwrap().rect.center();
                let behind = ui.add_sized([380., 320.], egui::Button::new("Behind"));
                assert!(!behind.clicked());
                below = behind.rect;
            },
        );
        out.textures_delta.clear();
        let labels: std::collections::HashMap<_, _> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect().center(),
                )),
                _ => None,
            })
            .collect();
        (button, below, labels, overlay.active.len())
    };
    let (button, before, ..) = frame(vec![]);
    frame(click(button, true));
    frame(click(button, false));
    let (_, after, labels, _) = frame(vec![]);
    assert_eq!(before, after);
    assert!(labels["dataset:"].y < labels["units:"].y);
    frame(vec![Event::Text("dataset:scalar".into())]);
    let row = frame(vec![]).2[&first];
    frame(click(row, true));
    assert_eq!(frame(click(row, false)).3, 1);
    let row = frame(vec![]).2[&second];
    frame(click(row, true));
    assert_eq!(frame(click(row, false)).3, 2);
}

#[test]
fn empty_section_cannot_open_and_import_enables_it() {
    let ctx = Context::default();
    let mut overlay = Overlay::default();
    let frame = |overlay: &mut Overlay, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(700., 750.))),
                ..Default::default()
            },
            |ui| {
                ui.set_width(360.);
                overlay.ui(ui, true);
            },
        );
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect().center(),
                )),
                _ => None,
            })
            .collect::<std::collections::HashMap<_, _>>()
    };
    let head = frame(&mut overlay, vec![])["Rays"];
    frame(&mut overlay, click(head, true));
    frame(&mut overlay, click(head, false));
    assert!(!frame(&mut overlay, vec![]).contains_key("Select raytraces"));
    overlay.poll(
        &ctx,
        &Default::default(),
        &map::State::test_geographic_paths(),
    );
    let labels = frame(&mut overlay, vec![]);
    assert!(labels.contains_key("Select raytraces"));
    let key = overlay.rows[0].key;
    overlay.toggle(key);
    let labels = frame(&mut overlay, vec![]);
    for label in ["Ray options", "Color rays by", "Show ground returns"] {
        assert!(labels.contains_key(label), "{label} {labels:?}");
    }
    assert!(!overlay.style.landings);
    let returns = labels["Show ground returns"];
    frame(&mut overlay, click(returns, true));
    frame(&mut overlay, click(returns, false));
    assert!(overlay.style.landings);
    let color = labels["Layer"];
    frame(&mut overlay, click(color, true));
    frame(&mut overlay, click(color, false));
    let angle = frame(&mut overlay, vec![])["Launch angle"];
    frame(&mut overlay, click(angle, true));
    frame(&mut overlay, click(angle, false));
    assert_eq!(overlay.style.by, ColorBy::Elevation);
}
