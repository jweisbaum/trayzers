use super::*;
use crate::{
    geo::LatLon,
    raytraces::{Ray, RayMetrics, RayPoint, Section},
};
use data::*;
use schema::{Meta, Metric};
use std::sync::Arc;

fn options(k: Kind) -> Options {
    Options::new(k, [44., -63.])
}
fn input(name: &str, schema: Schema, data: Data) -> Arc<Sample> {
    Arc::new(Sample {
        stamp: "2026-08-04 12:00 UTC".into(),
        meta: Meta {
            key: name.into(),
            name: name.into(),
            schema,
        },
        data,
    })
}
fn trace(i: usize) -> Arc<Sample> {
    let mut r = Ray {
        ionosphere: None,
        points: vec![
            RayPoint::default(),
            RayPoint {
                distance_km: 450.,
                height_km: 280. + i as f64,
                cross_km: 10.,
            },
            RayPoint {
                distance_km: 900.,
                ..Default::default()
            },
        ],
        mode: hf_raytracers::Mode::O,
        label: "O".into(),
        metrics: RayMetrics {
            hop: 1,
            elevation_deg: 30.,
            delay_ms: Some(4. + i as f64 / 10.),
            absorption_db: Some(2.),
            surface_km: Some(900.),
            ..Default::default()
        },
    };
    let key = return_key(7., &r);
    let mut rays = vec![r.clone()];
    r.metrics = RayMetrics {
        elevation_deg: 42.,
        escaped: true,
        hop: 1,
        ..Default::default()
    };
    r.points.pop();
    rays.push(r);
    let s = Schema::Rays {
        volume: true,
        metrics: Metric::Delay.bit() | Metric::Absorption.bit() | Metric::Elevation.bit(),
        pairs: 1 << Metric::Delay as u8,
        vertical: false,
        oblique: true,
        escaped: true,
        matched: true,
        time: true,
        route: "path/false".into(),
        keys: Arc::new(vec![key]),
    };
    input(
        &format!("Solver {i}"),
        s,
        Data::Paths(Paths {
            section: Section {
                center: LatLon::new(45., -65.),
                az_deg: 90.,
                max_km: 1000.,
            },
            from_b: false,
            time: Some(123),
            mhz: 7.,
            solver: i.to_string(),
            rays,
        }),
    )
}
fn field(z: f32, polar: bool) -> Field {
    Field {
        nx: 2,
        ny: 2,
        origin: if polar { [-63., 44.] } else { [-90., -45.] },
        step: if polar { [10., 180.] } else { [180., 90.] },
        radius: polar.then_some(20.),
        values: vec![z, z + 2., f32::NAN, z + 1.],
        labels: vec![],
    }
}
fn raster(z: f32, polar: bool) -> Arc<Sample> {
    input(
        &format!("Layer {z}"),
        Schema::Map {
            quantity: if polar { "MUF" } else { "foF2" }.into(),
            unit: "MHz".into(),
            categories: false,
            polar,
            site: String::new(),
        },
        Data::Map(field(z, polar)),
    )
}
fn profile() -> Arc<Sample> {
    input(
        "Density",
        Schema::Volume,
        Data::Profile(vec![[80., 0.], [300., 1e12], [500., 1e11]]),
    )
}

#[test]
fn native_figures_build_and_render_with_no_measured_data_substitutions() {
    use Kind::*;
    let ctx = egui::Context::default();
    for &kind in Kind::ALL {
        let inputs = match kind {
            Measured | Stacked | Reverse | Spectrum | Time | Flux => {
                for s in [trace(0), raster(0., true), profile()] {
                    assert!(!options(kind).accepts(&s.meta.schema))
                }
                continue;
            }
            Map | Errors | Distribution => vec![raster(5., false), raster(7., false)],
            Polar | Muf | MufDiff => vec![raster(5., true), raster(7., true)],
            Iso => vec![
                trace(0),
                input(
                    "Model",
                    Schema::Volume,
                    Data::Surfaces([field(110., false), field(170., false)]),
                ),
            ],
            Coast => vec![trace(0), profile()],
            Section | Curved => vec![
                trace(0),
                trace(1),
                input("Model", Schema::Volume, Data::Slice(field(1e11, false))),
            ],
            Ionogram | Grid | Heights | Profile => vec![profile()],
            Group => vec![trace(0), profile()],
            _ => vec![trace(0), trace(1)],
        };
        let figure = Figure::build(&Graph {
            options: options(kind),
            inputs,
        })
        .unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        assert!(!figure.panels.is_empty());
        for p in &figure.panels {
            for [a, b] in p.bounds {
                assert!(a.is_finite() && b.is_finite() && a < b, "{kind:?}")
            }
        }
        match kind {
            Ortho | Metrics => assert_eq!(figure.panels.len(), 4),
            Errors => assert_eq!(figure.panels[0].heat.as_ref().unwrap().range, [-40., 40.]),
            Wedges => assert_eq!(figure.panels[0].wedges[0][3], 42.),
            Dual => assert!(figure.panels[0].right >= 2.49),
            _ => {}
        }
        let mut views = vec![];
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render::show(ui, &figure, &mut views, false, &mut Default::default())
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "{kind:?}")
    }
}

#[test]
fn constraints_use_quantity_geometry_and_ray_observables() {
    let r = trace(0);
    let s = &r.meta.schema;
    assert!(!options(Kind::Ionogram).accepts(s));
    let mut delay = options(Kind::Ionogram);
    delay.delay = true;
    assert!(delay.accepts(s));
    assert!(!delay.accepts(&Schema::Volume));
    let mut scatter = options(Kind::Scatter);
    assert!(scatter.accepts(s));
    scatter.y = Metric::Absorption;
    assert!(!scatter.accepts(s));
    let mut mismatched = s.clone();
    if let Schema::Rays { keys, volume, .. } = &mut mismatched {
        Arc::make_mut(keys)[0].1 += 1;
        *volume = false
    }
    assert!(!options(Kind::Dual).compatible(s, &mismatched));
    assert!(!options(Kind::Geo3).accepts(&mismatched));
    assert!(!options(Kind::Section).compatible(s, &Schema::Band("other/".into())));
    let a = raster(1., false);
    let mut b = a.meta.schema.clone();
    if let Schema::Map { quantity, .. } = &mut b {
        *quantity = "foE".into()
    }
    assert!(!options(Kind::Errors).compatible(&a.meta.schema, &b));
    if let Schema::Map { quantity, unit, .. } = &mut b {
        *quantity = "foF2".into();
        *unit = "Hz".into()
    }
    assert!(!options(Kind::Distribution).compatible(&a.meta.schema, &b));
    if let Schema::Map { categories, .. } = &mut b {
        *categories = true
    }
    assert!(!options(Kind::Distribution).accepts(&b));
    assert!(!options(Kind::Muf).accepts(&a.meta.schema));
    assert_eq!(compare::percent(2., 0.), None);
    assert_eq!(compare::percent(3., 4.), Some(-25.));
}

#[test]
fn vertical_curve_obeys_the_linear_density_integral() {
    let curve = soundings::vertical_curve(&[[100., 0.], [400., 1e12]]);
    assert!(curve.len() >= 255);
    for p in curve {
        let h = 100. + 600. * (p[0] / plasma(1e12)).powi(2);
        assert!((p[1] - h).abs() < 1e-5);
    }
}

#[test]
fn definitions_persist_without_plotted_data_and_resolve_only_by_identity() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Offer {
        pick: Pick::Raster(crate::app::Raster::Fof2),
        meta: raster(3., false).meta.clone(),
    };
    let mut def = Definition {
        options: options(Kind::Map),
        sources: vec![Source::from(&a)],
    };
    save(dir.path(), &[def.clone(), def.clone()]).unwrap();
    let mut items = load(dir.path()).unwrap();
    assert_eq!(items.len(), 2);
    assert!(items[0]
        .resolve(&[], false)
        .err()
        .unwrap()
        .contains(&a.meta.name));
    a.meta.name = "Renamed layer".into();
    assert_eq!(
        items[0].resolve(&[a.clone()], false).unwrap()[0].meta.name,
        "Renamed layer"
    );
    a.meta.key = "other".into();
    assert!(items[0].resolve(&[a], false).is_err());
    def.options.name = "Edited".into();
    items[1] = def.clone();
    items.remove(0);
    save(dir.path(), &items).unwrap();
    assert_eq!(load(dir.path()).unwrap(), [def]);
    save(dir.path(), &[]).unwrap();
    assert!(load(dir.path()).unwrap().is_empty());
}

#[test]
fn editor_checks_sources_and_switches_graph_types() {
    use egui::{Context, Event, PointerButton, RawInput, Shape};
    let ctx = Context::default();
    let all = [
        Offer {
            meta: raster(5., false).meta.clone(),
            pick: Pick::Raster(crate::app::Raster::Fof2),
        },
        Offer {
            meta: profile().meta.clone(),
            pick: Pick::Raster(crate::app::Raster::Density(
                crate::app::DensitySource::WamIpe,
            )),
        },
    ];
    let mut page = Editor::new([0., 0.], false, None);
    let click = |page: &mut Editor, label: &str| {
        let mut frame = |events| {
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
                    page.show(ui, &all);
                },
            );
            out.textures_delta.clear();
            out.shapes
        };
        let _ = frame(vec![]);
        let pos = frame(vec![])
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
        for pressed in [true, false] {
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
    };
    click(&mut page, "Layer 5");
    assert_eq!(page.draft.sources.len(), 1);
    click(&mut page, "3D geographic ray paths");
    assert_eq!(page.draft.options.kind, Kind::Map);
    click(&mut page, "Layer histogram");
    assert_eq!(page.draft.options.kind, Kind::Distribution);
    assert!(page.draft.sources.is_empty());
}

#[test]
fn comparison_needs_matched_returns_for_each_frequency() {
    let mut second = trace(0);
    let s = Arc::get_mut(&mut second).unwrap();
    if let Schema::Rays { keys, .. } = &mut s.meta.schema {
        Arc::make_mut(keys)[0].0 = 9_000_000
    }
    let items = [trace(0).meta.clone(), trace(1).meta.clone(), s.meta.clone()];
    assert!(options(Kind::Dual).validate(&items).is_err());
    let Data::Paths(p) = &mut s.data else {
        unreachable!()
    };
    let r = &mut p.rays[0];
    r.metrics.arrival_hop = Some(2);
    assert_eq!(Metric::Delay.value(r), None);
    r.metrics.hop = 2;
    assert!(Metric::Delay.value(r).is_some());
}

#[test]
fn geographic_maps_include_coastlines_even_without_land_borders() {
    let fig = Figure::build(&Graph {
        options: options(Kind::Map),
        inputs: vec![raster(1., false)],
    })
    .unwrap();
    // Iceland has no shared land border.
    assert!(fig.panels[0]
        .series
        .iter()
        .filter(|s| s.mark == figure::Mark::Coast)
        .flat_map(|s| &s.points)
        .any(|p| (-24.8..-13.).contains(&p[0]) && (63.3..66.7).contains(&p[1])));
}

#[test]
fn geographic_map_alone_provides_individual_3d_ray_graphs() {
    let state = crate::raytraces::map::State::test_geographic_paths();
    let map = state.graph_paths().find(|m| m.archive.mhz == 14.).unwrap();
    let offer = geographic::offer(map.clone(), &[]).unwrap();
    let all = map.archive.legs().len();
    let def = Definition {
        options: options(Kind::Ortho),
        sources: vec![Source::from(&offer)],
    };
    assert!(def.resolve(&[offer.clone()], false).is_ok());
    for kind in [
        Kind::Geo3,
        Kind::Local3,
        Kind::Ortho,
        Kind::Curved,
        Kind::Section,
        Kind::Wedges,
        Kind::Absorption,
        Kind::Scatter,
    ] {
        let mut o = options(kind);
        o.by_mode = true;
        let graph = sample(
            o,
            None,
            vec![Work::Geographic(offer.meta.clone(), map.clone())],
        )
        .unwrap();
        let Data::Paths(p) = &graph.inputs[0].data else {
            unreachable!()
        };
        if matches!(kind, Kind::Curved | Kind::Section) {
            assert!(p.rays.len() < all);
            assert!(p
                .rays
                .iter()
                .all(
                    |r| (r.metrics.launch_az_deg.unwrap().rem_euclid(360.) - p.section.az_deg)
                        .abs()
                        < 1e-6
                ));
        } else {
            assert_eq!(p.rays.len(), all)
        }
        if kind == Kind::Geo3 {
            let mut reader = map.archive.reader().unwrap();
            for (leg, ray) in map.archive.legs().iter().zip(&p.rays) {
                reader
                    .points(leg, |i, xyz| {
                        let at = p.location(&ray.points[i]);
                        let recovered =
                            hf_raytracers::Geo::new(at.lat, at.lon).ecef(ray.points[i].height_km);
                        assert!((xyz - recovered).norm() < 0.02, "{xyz:?} {recovered:?}");
                    })
                    .unwrap();
            }
        }
        let fig = Figure::build(&graph).unwrap_or_else(|e| panic!("{kind:?} {e}"));
        if kind == Kind::Geo3 {
            let lines = &fig.panels[0].series;
            assert!(lines
                .iter()
                .any(|s| s.label.contains("Mode unavailable") && s.label.contains("Escape")));
            assert!(lines
                .iter()
                .any(|s| s.label.contains("Scalar") && s.label.contains("Ground")));
        }
    }
}

#[test]
fn selecting_one_geographic_launch_keeps_all_of_its_hops() {
    let state = crate::raytraces::map::State::test_geographic_paths();
    let map = state.graph_paths().next().unwrap();
    let offer = geographic::offer(map.clone(), &[]).unwrap();
    let id = map
        .archive
        .legs()
        .iter()
        .find(|l| l.parent.is_some())
        .unwrap()
        .launch;
    let mut o = options(Kind::Geo3);
    o.launch = Some(id);
    let loaded = geographic::load(&map, offer.meta.clone(), &o).unwrap();
    let Data::Paths(p) = &loaded.data else {
        unreachable!()
    };
    let expected: Vec<_> = map
        .archive
        .legs()
        .iter()
        .filter(|l| l.launch == id)
        .collect();
    assert_eq!(p.rays.len(), expected.len());
    for (ray, leg) in p.rays.iter().zip(expected) {
        assert_eq!(ray.points.len(), leg.count);
        assert_eq!(ray.metrics.hop, leg.metrics.hop);
        assert!(ray.label.starts_with(&format!("Launch {id} ·")));
    }
    o.launch = Some(u64::MAX);
    assert!(geographic::load(&map, offer.meta, &o).is_err());
}

#[test]
#[ignore = "requires PYTRAZERS_PYTHON with pytrazers installed"]
fn python_map_reaches_raster_ray_slice_and_graph_pickers() {
    use crate::raytraces::{map, python};
    use hf_raytracers::{Geometry, Method};
    let method = Method::External(python::register_fixture(), true);
    let ctx = egui::Context::default();
    for geometry in [Geometry::Volume, Geometry::Sweep] {
        let maps = map::State::test_paths_with_method(geometry, method);
        let raster = maps.graph_outputs().next().unwrap().0;
        assert!(raster.dataset().contains("Python · Virtual"));
        assert!(maps.grid(raster).is_some());
        let mut overlay = crate::app::MapRays::default();
        overlay.poll(&ctx, &Default::default(), &maps);
        assert_eq!(overlay.searchable().filter(|row| row.label.contains("Virtual")).count(), 2);

        let path = maps.graph_paths().find(|p| p.archive.mhz == 14.).unwrap();
        let section = Section { center: path.center, az_deg: 30., max_km: 2000. };
        let mut slices = map::slices::Slices::default();
        slices.sync(&maps, section);
        assert!(slices.entries().iter().any(|e| e.id == path.id() && e.name.contains("Virtual")));
        slices.set(path.id(), true);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while slices.loading() {
            slices.poll(&ctx, &maps, section);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        assert!(!slices.visible(section).next().unwrap().rays.is_empty());
        let offer = geographic::offer(path.clone(), &[]).unwrap();
        assert!(offer.meta.name.contains("Python · Virtual"));
        let graph = sample(options(Kind::Section), None, vec![Work::Geographic(offer.meta, path)]).unwrap();
        let Data::Paths(p) = &graph.inputs[0].data else { panic!() };
        assert!(!p.rays.is_empty());
        assert_eq!(p.solver, "Python · Virtual");
    }
}
