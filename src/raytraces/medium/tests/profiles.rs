use super::*;
use hf_raytracers::{Backend, Engine, Geometry, Launch, Method, Settings, Station};

#[test]
fn wam_grid_preserves_offset_coordinates_and_irregular_knots() {
    let (s, d, env, ground) = inputs();
    let ctl = Control::default();
    let mut data = wam_fixture(&d);
    for (k, l) in data.levels.iter_mut().enumerate() {
        l.lon0 = 17.5;
        l.lat0 = -72.;
        l.dlat = 36.;
        for (i, n) in l.values.iter_mut().enumerate() {
            *n = 1e9 * (1 + i + 40 * k) as f32;
        }
    }
    let input = Input::WamIpe(Arc::new(data));
    let Input::WamIpe(data) = &input else {
        unreachable!()
    };
    let slice = prepare(
        &s,
        Source::WamIpe(data),
        &d,
        &env,
        ground.clone(),
        SoilSource::LandSea,
        &ctl,
    )
    .unwrap();
    let volume = prepare_map(&input, &d, &env, ground, SoilSource::LandSea, 1, &ctl).unwrap();
    for field in [slice, volume] {
        let Some(DensitySource::Grid(grid)) = field.device_density() else {
            panic!("expected a native volume")
        };
        assert_eq!(grid.native_shape(), (5, 8, 11));
        assert_eq!(&grid.heights_km()[2..], data.heights.as_slice());
        for (&h, l) in data.heights.iter().zip(&data.levels) {
            for (i, &n) in l.values.iter().enumerate() {
                let at = Geo::new(
                    l.lat0 + l.dlat * (i / l.nlon) as f64,
                    l.lon0 + l.dlon * (i % l.nlon) as f64,
                );
                assert!(
                    (grid.ne(at.ecef(h)) / n as f64 - 1.).abs() < 1e-9,
                    "{at:?} {h}"
                );
            }
        }
    }
}

#[test]
fn sami_keeps_original_nodes_and_closes_the_longitude_seam() {
    let (_, d, env, _) = inputs();
    let mut c = config(ModelType::Sami3);
    let heights = vec![90., 273.5, 1070., 2000.];
    let levels = heights
        .iter()
        .map(|_| crate::realtime::LatLonGrid {
            lat0: -90.,
            dlat: 90.,
            nlat: 3,
            lon0: -180.,
            dlon: 90.,
            nlon: 5,
            values: vec![
                10.,
                11.,
                12.,
                13.,
                10.,
                f32::NAN,
                21.,
                22.,
                23.,
                20.,
                30.,
                31.,
                32.,
                33.,
                30.,
            ],
        })
        .collect();
    c.sami3 = Some(Arc::new(ionomodel::sami3::Snapshot {
        wam_initial: None,
        used: Default::default(),
        field_steps: [0; 3],
        profile_backend: Default::default(),
        values: c.values.clone(),
        valid_at: d.time,
        completed_at: d.time,
        heights: heights.clone(),
        levels,
    }));
    let (v, _) = sami_density(&c, &d, &env, &Control::default()).unwrap();
    assert_eq!(v.native_shape(), (3, 4, 18 + heights.len()));
    assert_eq!(&v.heights_km()[18..], heights.as_slice());
    for h in heights {
        for i in 0..=4 {
            let at = Geo::new(0., -180. + 90. * i as f64);
            let n = (20 + i % 4) as f64 * 1e6;
            assert!((v.ne(at.ecef(h)) / n - 1.).abs() < 1e-8);
        }
    }
}

#[test]
#[ignore = "requires a physical compute adapter and runs SAMI3"]
fn gpu_native_slice_densities() {
    let (mut s, d, env, ground) = inputs();
    let ctl = Control::default();
    s.center = LatLon::new(68., -100.);
    let tx = Station::at(Geo::new(s.center.lat, s.center.lon));
    let launches: Vec<_> = (0..=20)
        .map(|i| Launch::new(s.az_deg, 6. + i as f64 * 2.))
        .collect();
    for model in [
        Some(ModelType::Iri2026),
        Some(ModelType::NeQuick2),
        Some(ModelType::EChaim),
        None,
        Some(ModelType::Sami3),
    ] {
        let input = match model {
            Some(kind) => {
                let mut c = config(kind);
                if kind == ModelType::Sami3 {
                    let snap =
                        ionomodel::sami3::generate(c.values.clone(), d.time, &Default::default())
                            .unwrap();
                    c.sami3 = Some(Arc::new(snap));
                }
                Input::Config(c)
            }
            None => {
                // Optionally exercise an actual NOMADS ipe10 download with
                // its original filename. The offline fixture uses the same API.
                let density = match crate::identity::var_os("TEST_IPE10") {
                    Some(path) => {
                        let path = std::path::PathBuf::from(path);
                        let name = path.file_stem().unwrap().to_str().unwrap();
                        let valid = wamipe::parse_stamp(name.rsplit('.').next().unwrap()).unwrap();
                        wamipe::Density::decode(&std::fs::read(&path).unwrap(), valid, name.into())
                            .unwrap()
                    }
                    None => wam_fixture(&d),
                };
                Input::WamIpe(Arc::new(density))
            }
        };
        let source = match &input {
            Input::Config(c) => Source::Config(c),
            Input::WamIpe(w) => Source::WamIpe(w),
        };
        let section = prepare(
            &s,
            source,
            &d,
            &env,
            ground.clone(),
            SoilSource::LandSea,
            &ctl,
        )
        .unwrap();
        let volume = prepare_map(
            &input,
            &d,
            &env,
            ground.clone(),
            SoilSource::LandSea,
            5,
            &ctl,
        )
        .unwrap();
        if model.is_none() && crate::identity::var_os("TEST_IPE10").is_some() {
            let wide = Engine::new(
                &volume,
                Settings {
                    method: Method::C,
                    geometry: Geometry::Volume,
                    mhz: 14.,
                    paths: true,
                    max_hops: 2,
                    ..Default::default()
                },
            )
            .unwrap()
            .with_acceleration(Backend::Auto);
            let all: Vec<_> = (0..48)
                .flat_map(|i| (0..90).map(move |j| Launch::new(i as f64 * 7.5, j as f64 + 0.5)))
                .collect();
            let now = std::time::Instant::now();
            let survey = wide
                .survey(&Station::at(Geo::new(38., -92.)), &all, &ctl)
                .unwrap();
            let stats = wide.acceleration_stats();
            eprintln!("WAM-IPE 4320 launches {:?} {stats:?}", now.elapsed());
            assert_eq!(survey.traces.len(), 4320);
            assert_eq!(stats.cpu_legs, 0);
            assert!(stats.gpu_legs >= 4320);
        }
        let cases = [
            (&section, Geometry::Section, Method::K),
            (&volume, Geometry::Volume, Method::C),
            (&volume, Geometry::Volume, Method::K),
        ];
        for (air, geometry, method) in cases {
            let settings = Settings {
                geometry,
                method,
                paths: geometry != Geometry::Sweep,
                mhz: 14.,
                max_hops: 1,
                ..Default::default()
            };
            let cpu = Engine::new(air, settings.clone())
                .unwrap()
                .survey(&tx, &launches, &ctl)
                .unwrap();
            for backend in [Backend::CubeCl, Backend::Wgpu] {
                let engine = Engine::new(air, settings.clone())
                    .unwrap()
                    .with_acceleration(backend)
                    .with_gpu_threshold(8);
                let gpu = engine.survey(&tx, &launches, &ctl).unwrap();
                let stats = engine.acceleration_stats();
                eprintln!("{method:?} {geometry:?} {} {stats:?}", air.note);
                assert!(
                    stats.gpu_legs > 0
                        && match backend {
                            Backend::CubeCl => stats.cubecl_batches > 0,
                            Backend::Wgpu => stats.wgpu_batches > 0,
                            _ => false,
                        }
                );
                assert_eq!(stats.cpu_legs, 0);
                let mut worst = 0f64;
                let mut delay = 0f64;
                for (a, b) in gpu.traces.iter().zip(&cpu.traces) {
                    assert_eq!(a.stops, b.stops, "{:?}", a.launch);
                    assert_eq!(a.hits.len(), b.hits.len());
                    for (x, y) in a.hits.iter().zip(&b.hits) {
                        worst = worst.max(x.at.distance(y.at));
                        delay = delay.max((x.delay_ms() - y.delay_ms()).abs());
                    }
                }
                eprintln!("Worst endpoint {worst:.3} km, delay {delay:.5} ms");
                assert!(worst < 8. && delay < 0.03);
            }
        }
    }
}

#[test]
#[ignore = "requires a physical compute adapter"]
fn iri_homing_uses_tilted_section_and_verifies_returns() {
    let (mut s, d, env, ground) = inputs();
    s.center = LatLon::new(38., -92.);
    s.az_deg = 62.;
    let ctl = Control::default();
    let c = config(ModelType::Iri2026);
    let mut field = prepare(
        &s,
        Source::Config(&c),
        &d,
        &env,
        ground,
        SoilSource::LandSea,
        &ctl,
    )
    .unwrap();
    field.tabulate_field(&s);
    let tx = Station::at(Geo::new(s.center.lat, s.center.lon));
    let target = tx.at.destination(s.az_deg, 1600.);
    let search = hf_raytracers::Search {
        long_path: false,
        ..Default::default()
    };
    for method in [Method::C, Method::D, Method::I] {
        let settings = Settings {
            geometry: Geometry::Section,
            paths: true,
            method,
            mhz: 14.,
            max_hops: 1,
            ..Default::default()
        };
        let engine = crate::raytraces::ray_engine(&field, settings.clone()).unwrap();
        // Resolve both the high and low roots independently. The default
        // host tolerance can miss the upper return near penetration.
        let cpu = Engine::new(
            &field,
            Settings {
                tolerance: 1e-9,
                ..settings
            },
        )
        .unwrap();
        let result = engine.connect(&tx, target, search, &ctl).unwrap();
        let stats = engine.acceleration_stats();
        eprintln!(
            "IRI {method:?} {} connections {stats:?}",
            result.paths.len()
        );
        assert!(stats.homing_launches > 0 && stats.gpu_legs > 0, "{stats:?}");
        assert!(!result.paths.is_empty(), "{method:?}");
        assert_eq!(stats.cpu_legs, 0);
        assert!(stats.gpu_connections > 0);
        let reference = cpu.connect(&tx, target, search, &ctl).unwrap();
        for path in result.paths {
            assert!(path.hit.at.distance(target) <= search.miss_km);
            // Compare independently homed paths, since a small launch
            // perturbation can move the landing quite far near cutoff.
            assert!(
                reference.paths.iter().any(|other| {
                    other.hit.history == path.hit.history
                        && (other.hit.launch.el_deg - path.hit.launch.el_deg).abs() < 0.01
                        && (other.hit.group_km - path.hit.group_km).abs() < 0.75
                }),
                "{method:?} no matching CPU connection for {:?}",
                path.hit.launch
            );
        }
    }
}
