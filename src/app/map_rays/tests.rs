use super::*;
use crate::{geo::AzEq, layers::Alt};
use egui::{Event, Pos2, Rect, Shape};
use hf_raytracers::Geometry;
use layer_picker::{input::click, matches};

#[test]
fn shortcuts_toggle_lines_and_returns_independently_across_enabled_layers() {
    let maps = map::State::test_geographic_paths();
    let mut rays = Overlay::default();
    rays.show_imported(maps.graph_paths().map(|p| p.id()).collect());
    assert_eq!(rays.active.len(), 2);
    for layer in &mut rays.active {
        let tracks = Input::get(layer.key, &Default::default(), &maps).unwrap().tracks().unwrap();
        layer.load(tracks);
    }
    rays.active[0].style.filter.hop_limit = Some(1);
    rays.active[1].style.ground_by = ColorBy::Hop;
    rays.preferences.heat = true;
    rays.toggle_rays();
    assert_eq!(rays.visible_keys().count(), 0);
    rays.toggle_returns();
    assert!(rays.active.iter().all(|a| !a.style.rays && a.style.landings));
    rays.toggle_rays();
    assert!(rays.active.iter().all(|a| a.rays_visible() && a.style.landings));
    rays.toggle_returns();
    assert!(rays.active.iter().all(|a| a.rays_visible() && !a.style.landings));
    assert_eq!(rays.active[0].style.filter.hop_limit, Some(1));
    assert_eq!(rays.active[1].style.ground_by, ColorBy::Hop);
    assert!(rays.preferences.heat);
}

#[test]
fn globe_toggle_tracks_filtered_lines_and_sits_above_the_view_tab() {
    let ctx = Context::default();
    let mut rays = Overlay::default();
    let globe = Alt::Globe { center: LatLon::new(0., 0.), radius_px: 110. };
    let merc = Alt::Mercator { lon0: 0., y0: 0., world_px: 400. };
    let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 330.));
    let frame = |rays: &mut Overlay, alt, events| {
        let mut readout = super::super::map_readout_rect(area, 2);
        let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            ui.allocate_rect(area, egui::Sense::drag());
            rays.globe_toggle(ui, alt, &mut readout);
        });
        out.textures_delta.clear();
        let label = out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "3D rays" => Some(t.visual_bounding_rect()),
            _ => None,
        });
        if let Some(rect) = label {
            assert!(rect.bottom() < area.bottom() - 24.);
            assert!(rect.top() >= readout.bottom());
        } else {
            assert_eq!(readout.bottom(), area.bottom() - 24.);
        }
        label
    };
    assert_eq!(super::super::map_readout_rect(area, 1), area);
    assert!(frame(&mut rays, globe, vec![]).is_none());
    let slices = raytraces::State::test_slice_rays();
    rays.add(Key::Slice(slices.graph_layers().next().unwrap().1.id));
    let layer = &mut rays.active[0];
    layer.style.landings = true;
    layer.load(Loaded::new(vec![Track {
        parent: None,
        points: vec![LatLon::new(0., 0.), LatLon::new(0., 1.), LatLon::new(0., 2.)],
        heights_m: vec![0., 250_000., 0.],
        metrics: RayMetrics { hop: 2, arrival_hop: Some(2), ..Default::default() },
        mode: Mode::X,
    }]));
    assert!(frame(&mut rays, merc, vec![]).is_none());
    let button = frame(&mut rays, globe, vec![]).unwrap().center();
    assert!(!rays.globe_3d);
    for expected in [true, false] {
        frame(&mut rays, globe, click(button, true));
        frame(&mut rays, globe, click(button, false));
        assert_eq!(rays.globe_3d, expected);
    }
    rays.active[0].style.pen.transparency = 100;
    assert!(frame(&mut rays, globe, vec![]).is_none());
    rays.active[0].style.pen.transparency = 0;
    rays.active[0].style.filter.hop_limit = Some(1);
    rays.invalidate();
    assert!(rays.active[0].visible()); // Ground returns alone stay on the surface.
    assert!(frame(&mut rays, globe, vec![]).is_none());
}

#[test]
fn propagation_mode_is_selectable_in_both_ray_color_pickers() {
    use egui::accesskit::Role;
    use egui_kittest::{kittest::Queryable, Harness};
    use raytraces::filters::Propagation;

    let ray = RayMetrics {
        propagation: Propagation::F2(2),
        hop: 1,
        ..Default::default()
    };
    let domain = Domain::new([&ray].into_iter());
    for map in [true, false] {
        let mut harness = Harness::builder().with_size([335., 400.]).build_ui_state(
            |ui, (by, polarization): &mut (ColorBy, bool)| {
                if map {
                    let scale = by.scale(std::iter::once(&ray));
                    color_options(ui, "Color rays by", by, polarization, &domain, &scale);
                } else {
                    raytraces::color_picker(ui, by);
                }
            },
            (ColorBy::Layer, map),
        );
        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        harness
            .get_by_role(Role::ListBox)
            .get_by_label("Propagation mode")
            .click();
        harness.run();
        assert_eq!(harness.state(), &(ColorBy::Propagation, false));
    }
}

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
        let mut hide = Style::default();
        hide.filter.remove_escapees = true;
        for track in tracks.iter().chain(slice.iter()) {
            assert_eq!(hide.ray(track), !track.metrics.escaped);
        }
        assert_eq!(overlay.active[1].style.filter.hop_limit, None);
        let max = tracks.iter().map(|t| t.metrics.hop).max().unwrap();
        assert_eq!(overlay.active[1].domain.max_hop, max);
        assert!(tracks
            .iter()
            .flat_map(|t| &t.points)
            .all(|p| p.lat.is_finite() && p.lon.is_finite()));
        for set in [slice, tracks] {
            assert!(set.iter().all(|t| t.heights_m.len() == t.points.len()));
            assert!(set.iter().flat_map(|t| &t.heights_m).any(|h| *h > 10_000.));
        }
        let first = tracks.iter().find(|t| t.metrics.hop == 1).unwrap().metrics;
        overlay.active[1].style.by = ColorBy::Hop;
        overlay.active[1].style.filter.hop_limit = Some(1);
        overlay.invalidate();
        assert_eq!(overlay.active[1].domain.max_hop, max);
        assert_eq!(overlay.active[0].style.filter.hop_limit, None);
        assert_eq!(overlay.active[0].style.by, ColorBy::Layer);
        let single = ColorBy::Hop.scale(std::iter::once(&first));
        assert_eq!(
            overlay.active[1].scale.color(Color32::GOLD, &first),
            single.color(Color32::GOLD, &first)
        );
        for _ in 0..2 {
            overlay.show_imported(maps.graph_paths().map(|p| p.id()).collect());
            // One previously visible slice and both carrier streams.
            assert_eq!(overlay.active.len(), 3);
        }
        overlay.poll(&ctx, &slices, &map::State::default());
        assert_eq!(overlay.active.len(), 1);
        overlay.poll(&ctx, &raytraces::State::default(), &map::State::default());
        assert!(overlay.active.is_empty() && overlay.rows.is_empty());
        assert!(overlay.disabled.is_empty());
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
    let tracks = Arc::new(vec![Track {
        parent: None,
        heights_m: vec![0., 0.],
        points: vec![center, left],
        metrics: RayMetrics {
            elevation_deg: 40.,
            off_circle: Some(true),
            hop: 2,
            arrival_hop: Some(2),
            ..Default::default()
        },
        mode: Mode::X,
    }]);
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
            viewport: None,
            rim_label_offset: 0.,
            top_az_deg: 0.,
            alt,
        };
        let mut style = Style::default();
        style.pen.transparency = 0;
        let project = |style: &Style| {
            let sets = [drawing::Set::sample(
                Color32::GOLD,
                tracks.clone(),
                style.clone(),
            )];
            let Shape::Mesh(mesh) = drawing::project(view, 1., &sets, false, &[style.pen], false).0 else {
                panic!()
            };
            mesh
        };
        let mesh = project(&style);
        assert!(!mesh.indices.is_empty());
        style.landings = true;
        style.filter.off_circle = false;
        style.ground_filter.off_circle = false;
        assert!(project(&style).indices.is_empty());
        style.filter.off_circle = true;
        style.ground_filter.off_circle = true;
        style.filter.hop_limit = Some(1);
        style.ground_filter.hop_limit = Some(1);
        assert!(project(&style).indices.is_empty());
        assert!(mesh.vertices.iter().any(|v| v.color == Color32::GOLD));
        let end = view.to_screen(left).unwrap();
        assert!(mesh.vertices.iter().any(|v| v.pos.distance(end) < 2.));
        style.filter.hop_limit = None;
        style.ground_filter.hop_limit = None;
        style.ground_mode = true;
        let marked = project(&style);
        style.rays = false;
        for landings in [true, false] {
            style.landings = landings;
            let only = project(&style);
            assert_eq!(only.indices.is_empty(), !landings);
            assert!(only.vertices.iter().all(|v| v.pos.distance(end) < 5.));
        }
        assert!(marked.vertices.len() > mesh.vertices.len());
        assert!(marked
            .vertices
            .iter()
            .any(|v| v.color == drawing::mode_color(Some(Mode::X))));
    }
}

#[test]
fn hop_slider_follows_the_maximum_until_lowered_and_resets_at_the_top() {
    let ctx = Context::default();
    let frame = |limit: &mut Option<usize>, max, events| {
        let mut slider = Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                slider = Rect::from_min_size(
                    ui.next_widget_position(),
                    egui::vec2(ui.spacing().slider_width, ui.spacing().interact_size.y),
                );
                raytraces::hop_slider(ui, limit, max);
            },
        );
        out.textures_delta.clear();
        assert!(out.shapes.iter().any(|s| {
            matches!(&s.shape, Shape::Text(t) if t.galley.text() == "Max visible hops")
        }));
        slider
    };
    let mut limit = None;
    frame(&mut limit, 1, vec![]);
    let slider = frame(&mut limit, 5, vec![]);
    assert_eq!(limit, None);
    for down in [true, false] {
        frame(&mut limit, 5, click(slider.center(), down));
    }
    assert_eq!(limit, Some(3));
    frame(&mut limit, 6, vec![]);
    assert_eq!(limit, Some(3));
    for down in [true, false] {
        frame(
            &mut limit,
            6,
            click(slider.right_center() - egui::vec2(2., 0.), down),
        );
    }
    assert_eq!(limit, None);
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
    let rows = layer_picker::matches(&overlay.rows, "");
    let fields = layer_picker::completions("", &rows);
    assert!(!fields
        .iter()
        .any(|c| matches!(c.label.as_str(), "parameter:" | "units:")));
    assert!(layer_picker::completions("par", &rows).is_empty());
    assert!(layer_picker::completions("uni", &rows).is_empty());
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
    assert!(labels["raytracer:"].y < labels["frequency:"].y);
    assert!(labels["frequency:"].y < labels["model:"].y);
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
    assert!(!labels.contains_key("Show ground returns"));
    let header = labels["Ray options"];
    frame(&mut overlay, click(header, true));
    frame(&mut overlay, click(header, false));
    // Let egui finish expanding the options before interacting with the last row.
    for _ in 0..12 {
        frame(&mut overlay, vec![]);
    }
    let labels = frame(&mut overlay, vec![]);
    for label in [
        "Ray options",
        "Color rays by",
        "Show rays",
        "Show ground returns",
    ] {
        assert!(labels.contains_key(label), "{label} {labels:?}");
    }
    assert!(!overlay.active[0].style.landings);
    assert!(!labels.contains_key("Max visible hops"));
    assert!(labels.contains_key("Points"));
    assert!(labels.contains_key("Color ground returns by"));
    assert!(labels["Points"].y < header.y);
    let returns = labels["Show ground returns"];
    frame(&mut overlay, click(returns, true));
    frame(&mut overlay, click(returns, false));
    assert!(overlay.active[0].style.landings);
    assert!(overlay.active[0].style.rays);
    let points = labels["Points"];
    frame(&mut overlay, click(points, true));
    frame(&mut overlay, click(points, false));
    let heat = frame(&mut overlay, vec![])["Heat map"];
    frame(&mut overlay, click(heat, true));
    frame(&mut overlay, click(heat, false));
    assert!(overlay.preferences.heat);
    let rays = labels["Show rays"];
    frame(&mut overlay, click(rays, true));
    frame(&mut overlay, click(rays, false));
    assert!(!overlay.active[0].style.rays && overlay.active[0].style.landings);
    let labels = frame(&mut overlay, vec![]);
    assert!(!labels.contains_key("Color ground returns by"));
    let color = labels["Raytrace"];
    frame(&mut overlay, click(color, true));
    frame(&mut overlay, click(color, false));
    let angle = frame(&mut overlay, vec![])["Launch angle"];
    frame(&mut overlay, click(angle, true));
    frame(&mut overlay, click(angle, false));
    assert_eq!(overlay.active[0].style.by, ColorBy::Elevation);
    overlay.active[0].domain.max_hop = 3;
    let pos = frame(&mut overlay, vec![])["Filters"];
    for down in [true, false] {
        frame(&mut overlay, click(pos, down));
    }
    for _ in 0..12 {
        frame(&mut overlay, vec![]);
    }
    let labels = frame(&mut overlay, vec![]);
    assert!(labels.contains_key("Max visible hops"));
    let pos = labels["Remove escapees"];
    for down in [true, false] {
        frame(&mut overlay, click(pos, down));
    }
    assert!(overlay.active[0].style.filter.remove_escapees);
    let pos = frame(&mut overlay, vec![])["Reset filters"];
    for down in [true, false] {
        frame(&mut overlay, click(pos, down));
    }
    assert!(!overlay.active[0].style.filter.remove_escapees);
}

#[test]
fn nested_options_keep_both_filter_groups_inside_the_menu() {
    let ctx = Context::default();
    crate::app::configure_style(&ctx);
    ctx.all_styles_mut(|s| s.animation_time = 0.);
    let mut overlay = Overlay::default();
    overlay.poll(
        &ctx,
        &Default::default(),
        &map::State::test_geographic_paths(),
    );
    let name = "A long custom name for this trace · 3D #42 · 360° · 14 MHz";
    overlay.rows[0].label = name.into();
    overlay.toggle(overlay.rows[0].key);
    overlay.active[0].domain.max_hop = 3;
    let mut frame = |events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(700., 2200.))),
                ..Default::default()
            },
            |ui| {
                ui.set_width(290.);
                find::group(ui, "Map Panel", true, true, |ui| overlay.ui(ui, true));
            },
        );
        out.textures_delta.clear();
        let mut rows = std::collections::HashMap::<String, Vec<Rect>>::new();
        for shape in out.shapes {
            if let Shape::Text(t) = shape.shape {
                let s = t.galley.text();
                let r = t.visual_bounding_rect();
                assert_eq!(t.galley.rows.len(), 1, "{s} split across lines");
                assert!(r.right() <= 293., "{s} outside menu at {r:?}");
                if s == name {
                    assert!(t.galley.elided);
                }
                rows.entry(s.to_owned()).or_default().push(r);
            }
        }
        rows
    };
    for header in ["Ray options", "Filters", "Ground return filters"] {
        let p = frame(vec![])[header][0].center();
        for down in [true, false] {
            frame(click(p, down));
        }
    }
    let rows = frame(vec![]);
    let x = |s: &str| rows[s][0].left();
    assert!(x("Ray options") > x(name));
    assert!(x("Show rays") >= x("Ray options"));
    for (i, group) in ["Filters", "Ground return filters"].iter().enumerate() {
        assert!(x(group) > x("Ray options"));
        assert!(rows["Remove escapees"][i].left() >= x(group));
        assert!(rows["Signal strength"][i].left() >= x(group));
    }
}

#[test]
fn ray_fields_compose_and_filters_retain_the_selected_runs() {
    let maps = map::State::test_geographic_paths();
    let mut overlay = Overlay::default();
    overlay.poll(&Context::default(), &Default::default(), &maps);
    let found = matches(
        &overlay.rows,
        "raytracer:C freq:14 model:wam-ipe mode:fan path:short scope:entire hops:2",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(matches(&overlay.rows, "scope:360 freq:14").len(), 1);
    assert!(matches(&overlay.rows, "raytracer:K").is_empty());
    let by_frequency =
        layer_picker::completions("solver:C frequency:", &matches(&overlay.rows, "solver:C"));
    assert_eq!(by_frequency.len(), 2);
    for item in by_frequency {
        let selected = matches(&overlay.rows, &item.query);
        assert_eq!(selected.len(), 1);
        overlay.toggle(selected[0].key);
    }
    let first = overlay.active[0].key;
    overlay.active[0].style.rays = false;
    overlay.active[0].style.landings = true;
    overlay.active[0].style.filter.hop_limit = Some(1);
    overlay.toggle(first);
    overlay.toggle(first);
    assert_eq!(overlay.active.len(), 2);
    assert!(overlay.active[0].style.rays && !overlay.active[0].style.landings);
    assert!(!overlay.active[1].style.rays && overlay.active[1].style.landings);
    assert_eq!(overlay.active[1].style.filter.hop_limit, Some(1));
    assert_eq!(overlay.active[0].style.filter.hop_limit, None);
}

#[test]
fn expand_and_restore_take_precedence_over_a_draggable_map() {
    use super::super::{view_windows::ViewWindows, Expanded, ViewKind};
    let mut windows = ViewWindows::default();
    let ctx = Context::default();
    let mut selected = None;
    let mut frame = |events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.))),
                ..Default::default()
            },
            |ui| {
                let background = ui.allocate_rect(
                    ui.available_rect_before_wrap(),
                    egui::Sense::click_and_drag(),
                );
                assert!(!background.clicked());
                windows.expand_pane(
                    ui,
                    &mut selected,
                    Expanded::Map(ViewKind::Interactive),
                    Some(Pos2::new(8., 8.)),
                );
            },
        );
        out.textures_delta.clear();
        selected
    };
    frame(vec![]);
    for expanded in [true, false] {
        let p = Pos2::new(17., 17.);
        frame(click(p, true));
        assert_eq!(frame(click(p, false)).is_some(), expanded);
    }
}

#[test]
fn run_names_are_visible_and_searchable_alone_or_with_fields() {
    let row = item(
        Key::map(
            &map::State::test_geographic_paths()
                .graph_paths()
                .next()
                .unwrap(),
        ),
        "3D",
        11,
        "K".into(),
        14.,
        LatLon::new(40., 15.),
        None,
        "",
        vec![
            ("name:", "Atlantic test".into()),
            ("path:", "Short Path".into()),
        ],
    );
    assert!(row.label.starts_with("Atlantic test · 3D #11 · 360° · "));
    let rows = [row.map_key(find::Target::Ray)];
    assert_eq!(matches(&rows, "Atlantic").len(), 1);
    assert_eq!(
        matches(&rows, r#"name:"Atlantic test" frequency:14"#).len(),
        1
    );
    assert!(matches(&rows, "name:Pacific").is_empty());
}

#[test]
fn older_ray_settings_keep_lines_and_the_saved_marker_preference() {
    let old = serde_json::json!({"heat": true, "width": 3., "landings": true, "off_circle": false});
    let preferences: Preferences = serde_json::from_value(old).unwrap();
    assert!(preferences.heat && preferences.defaults.landings);
    assert_eq!(preferences.defaults.pen.width, 3.);
    assert!(!preferences.defaults.filter.off_circle);
    let mut legacy = serde_json::to_value(Style::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("rays");
    legacy["landings"] = true.into();
    let mut style: Style = serde_json::from_value(legacy).unwrap();
    assert!(style.rays && style.landings);
    style.rays = false;
    let saved: Style = serde_json::from_value(serde_json::to_value(style).unwrap()).unwrap();
    assert!(!saved.rays && saved.landings);
}

#[test]
fn azimuth_tooltip_disappears_on_press_and_stays_hidden_until_dismissal() {
    let ctx = Context::default();
    let frame = |events| {
        let mut state = (false, false);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let response =
                    ui.allocate_rect(ui.available_rect_before_wrap(), egui::Sense::click());
                egui::Popup::context_menu(&response).show(|ui| {
                    ui.label("Station A");
                });
                state = (
                    super::super::map_hover(&response).is_some(),
                    response.context_menu_opened(),
                );
            },
        );
        output.textures_delta.clear();
        state
    };
    let at = Pos2::new(150., 140.);
    let outside = Pos2::new(50., 70.);
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(vec![]);
    assert_eq!(frame(vec![Event::PointerMoved(at)]), (true, false));
    assert_eq!(frame(vec![button(true)]), (false, false));
    assert_eq!(frame(vec![button(false)]), (false, true));
    assert_eq!(frame(vec![Event::PointerMoved(outside)]), (false, true));
    frame(click(outside, true));
    frame(click(outside, false));
    assert_eq!(frame(vec![Event::PointerMoved(at)]), (true, false));
}

#[test]
fn rays_redraw_without_a_raster_during_a_trace() {
    // The download pause is process-wide. Keep other tests out of it.
    const CHILD: &str = "TRAYZERS_RAY_REDRAW_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "app::map_rays::tests::rays_redraw_without_a_raster_during_a_trace",
            ])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }

    let ctx = Context::default();
    let slices = raytraces::State::default();
    let mut maps = map::State::test_geographic_paths();
    let (raster, center) = maps.graph_outputs().next().unwrap();
    let key = Key::map(&maps.graph_paths().next().unwrap());
    let mut rays = Overlay::default();
    let draw = |rays: &mut Overlay, maps: &mut map::State, radius: f32| {
        rays.poll(&ctx, &slices, maps);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let mercator = Alt::Mercator {
                lon0: center.lon,
                y0: 0.,
                world_px: 2. * radius as f64,
            };
            for alt in [None, Some(mercator)] {
                let (rect, response) =
                    ui.allocate_exact_size(egui::Vec2::splat(2. * radius), egui::Sense::hover());
                let view = MapView {
                    proj: AzEq::new(center),
                    center_px: rect.center(),
                    radius_px: radius,
                    max_c: std::f64::consts::PI,
                    viewport: alt.map(|_| rect),
                    rim_label_offset: 0.,
                    top_az_deg: 0.,
                    alt,
                };
                maps.draw(&ctx, ui.painter(), &view, center, true, alt.is_some());
                rays.draw(ui.painter(), &view, &response);
            }
        });
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter(|s| matches!(s.shape, Shape::Callback(_)))
            .count()
    };
    // The headless painter leaves the GL callbacks queued, one for each
    // nonempty ray batch. Wait for local path loading and projection.
    let expect_both = |rays: &mut Overlay, maps: &mut map::State, radius| {
        let start = std::time::Instant::now();
        while draw(rays, maps, radius) != 2 {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "ray overlays did not redraw"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    maps.select(Some(raster));
    rays.toggle(key);
    expect_both(&mut rays, &mut maps, 150.);
    let _trace = crate::priority::trace();
    maps.select(None);
    assert!(!maps.showing(center, true));
    expect_both(&mut rays, &mut maps, 150.);
    // A layout change also invalidates the projected geometry.
    expect_both(&mut rays, &mut maps, 155.);
    rays.active[0].style.rays = false;
    rays.invalidate();
    assert_eq!(draw(&mut rays, &mut maps, 155.), 0);
    rays.active[0].style.rays = true;
    rays.invalidate();
    expect_both(&mut rays, &mut maps, 155.);
    rays.toggle(key);
    assert_eq!(draw(&mut rays, &mut maps, 155.), 0);
    rays.toggle(key);
    expect_both(&mut rays, &mut maps, 155.);
    assert!(crate::priority::active());
    assert!(crate::priority::background_idle());
}
