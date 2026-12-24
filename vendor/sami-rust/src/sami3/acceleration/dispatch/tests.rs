use super::*;
use crate::{
    inputs::{Drivers, Epoch},
    sami3::{
        acceleration::Accelerator, Configuration, Convection, GeographicGrid, Interpolation,
        Quadrature, Sami3, WindModel,
    },
};

#[test]
fn multi_row_dispatch_covers_the_tail_within_portable_limits() {
    for n in [1, WIDTH, 65, 65_535 * WIDTH, 65_535 * WIDTH + 1, WORDS] {
        let (x, y) = groups(n);
        assert!((1..=65_535).contains(&x) && (1..=65_535).contains(&y));
        let total = (x * y) as usize * WIDTH;
        assert!(total >= n && total - n < y as usize * WIDTH);
    }
}

#[test]
fn tiny_tiles_split_profiles_and_sector_planes_before_reduction() {
    // 17 words force three separate uploads of both six geographic
    // samples and twelve sector points. The probe verifies the combined
    // result after all smoothing axes and the gapped TEC reduction.
    fn check(driver: impl Driver) {
        let mut pipeline = Box::new(Pipeline::<_, 17>::new(driver));
        probe(pipeline.as_mut()).unwrap();
        pipeline.recycle();
    }
    let required = std::env::var_os("SAMI3_REQUIRE_GPU").is_some();
    match crate::sami3::acceleration::device::open()
        .and_then(crate::sami3::acceleration::direct::Direct::new)
    {
        Ok(driver) => check(driver),
        Err(e) => assert!(!required, "{e}"),
    }
    #[cfg(feature = "gpu")]
    match crate::sami3::acceleration::device::open()
        .and_then(crate::sami3::acceleration::cube::Cube::new)
    {
        Ok(driver) => check(driver),
        Err(e) => assert!(!required, "{e}"),
    }
}

fn test_sector() -> Job {
    Job {
        plasma: Arc::new(vec![1.; 6]),
        tables: Arc::new(Tables {
            sector: true,
            ids: [vec![3, 2, 2, 2, 0], vec![1; 12]].concat(),
            weights: vec![1.; 48],
            first_gap: Vec::new(),
        }),
        passes: 1,
        reduction: None,
    }
}

#[test]
fn only_host_verified_workers_can_return_their_registration() {
    for accepted in [false, true] {
        let (tx, rx) = mpsc::channel();
        let mut worker = Worker {
            tx,
            name: "test".into(),
            reusable: true,
        };
        let worker_thread = std::thread::spawn(move || {
            let Ok(Message::Run(job, send)) = rx.recv() else {
                panic!("expected a job");
            };
            send.send(Ok(vec![1.; job.output_len()])).unwrap();
            matches!(rx.recv(), Ok(Message::Recycle))
        });
        assert_eq!(worker.run(&test_sector()).unwrap(), [1.; 12]);
        if accepted {
            worker.accept();
        }
        drop(worker);
        assert_eq!(worker_thread.join().unwrap(), accepted);
    }
}

#[test]
fn malformed_sectors_and_reductions_fail_before_dispatch() {
    let mut job = test_sector();
    job.preflight().unwrap();
    Arc::get_mut(&mut job.tables).unwrap().ids[2] = 3;
    assert!(job.preflight().is_err());
    job.tables = Arc::new(Tables {
        sector: false,
        ids: vec![0; 85],
        weights: vec![0.; 48],
        first_gap: vec![0; 4],
    });
    assert!(job.preflight().is_err());
    job.passes = 0;
    for (args, valid) in [
        (vec![], false),
        (vec![3, 1, 0, 3, 1, 2], true),
        (vec![3, 2, 0, 3, 1, 2, 1], false),
        (vec![3, 1, 0, 4, 1, 1], false),
        (vec![3, 1, 0, 3, 1, 3], false),
        (vec![3, 0, 0, 0, 0], true),
    ] {
        job.reduction = Some(Arc::new(Reduction {
            args,
            dz: vec![0., 10., 10.],
        }));
        assert_eq!(job.preflight().is_ok(), valid);
    }
}

fn faulty(reply: impl FnOnce(&Job) -> Option<GpuResult<Vec<f32>>> + Send + 'static) -> Accelerator {
    let (tx, rx) = mpsc::channel::<Message>();
    std::thread::spawn(move || {
        let Message::Run(job, send) = rx.recv().unwrap() else {
            panic!("expected a job")
        };
        if let Some(response) = reply(&job) {
            let _ = send.send(response);
        }
    });
    Accelerator {
        preference: Backend::Wgpu,
        active: Backend::Wgpu,
        worker: Some(Worker {
            tx,
            name: "test".into(),
            reusable: true,
        }),
        ..Accelerator::default()
    }
}

#[test]
fn replay_a_whole_product_after_loss_corruption_or_interrupted_readback() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let model = model(&pool);
    let plan = GeographicGrid::new(
        (-20., 20., 3),
        (-30., 30., 3),
        vec![100., 180., 300., 450., 700., 1000.],
    )
    .unwrap()
    .plan(&model, &pool, Interpolation::AtAltitude)
    .unwrap();
    let strict = plan.profiles(&model, &pool).unwrap();
    let plasma = model.plasma().to_vec();
    for mut engine in [
        faulty(|_| Some(Err("device lost".into()))),
        faulty(|_| None),
        faulty(|_| Some(Ok(vec![1.]))),
        faulty(|job| Some(Ok(vec![-1.; job.output_len()]))),
        faulty(|job| Some(Ok(vec![f32::NAN; job.output_len()]))),
    ] {
        let profiles = engine.batch(&model, &pool).profiles(&plan).unwrap();
        assert_eq!(engine.backend(), Backend::Cpu);
        assert_eq!(engine.last_backend(), Backend::Cpu);
        assert_eq!(engine.notes().len(), 1);
        assert_eq!(profiles.len(), strict.len());
        for (a, b) in profiles.iter().zip(&strict) {
            assert_eq!(a.densities_cm3(), b.densities_cm3());
        }
    }
    // Plausible finite readback with the wrong missing-data decisions.
    let mut engine = faulty(|job| Some(Ok(vec![-1.; job.output_len()])));
    let results = engine
        .batch(&model, &pool)
        .products(&plan, [3, 5], Quadrature::Sami3, (180., 700.))
        .unwrap();
    assert_eq!(engine.backend(), Backend::Cpu);
    for (a, b) in results.iter().zip(&strict) {
        assert_eq!(a.tec, b.tec_at([3, 5], Quadrature::Sami3));
        assert_eq!(a.peak, b.f2_peak(180., 700.));
    }
    // No TEC prefix is available to detect a false gap for a peaks-only job.
    assert!(strict
        .iter()
        .any(|p| p.densities_cm3()[1..5].iter().all(Option::is_some)));
    for corrupt in [-1., 0.] {
        let mut engine = faulty(move |job| Some(Ok(vec![corrupt; job.output_len()])));
        let peaks = engine
            .batch(&model, &pool)
            .products(&plan, [], Quadrature::Trapezoidal, (180., 700.))
            .unwrap();
        assert_eq!(engine.backend(), Backend::Cpu);
        for (result, profile) in peaks.iter().zip(&strict) {
            assert_eq!(result.peak, profile.f2_peak(180., 700.));
        }
    }
    let sector = model.sector_plan(7, 9, &pool).unwrap();
    let mut engine = faulty(|job| Some(Ok(vec![f32::INFINITY; job.output_len()])));
    let actual = engine.batch(&model, &pool).sector(&sector, 8).unwrap();
    let expected = sector.evaluate(&model, 8, &pool).unwrap();
    for (a, b) in actual.points().iter().zip(expected.points()) {
        assert_eq!(a.density_cm3.to_bits(), b.density_cm3.to_bits());
    }
    assert_eq!(engine.backend(), Backend::Cpu);
    assert!(model.plasma() == plasma);
}

fn model(pool: &rayon::ThreadPool) -> Sami3 {
    Sami3::from_reference(
        Configuration {
            along_field: 32,
            field_lines: 16,
            longitudes: 64,
            wind: WindModel::Calm,
            convection: Convection::None,
            ..Configuration::REDUCED
        },
        Epoch {
            year: 2019,
            day: 134,
            utc_seconds: 0.,
        },
        Drivers {
            f107_mean: 99.,
            f107_previous_day: 100.,
            ap_daily: 10.,
            kp: 2.,
            solar_wind: None,
        },
        pool,
    )
    .unwrap()
}

#[test]
fn ambiguous_f32_peaks_keep_last_tie_boundary_and_missing_rules() {
    use crate::sami3::{
        sample::{Cut, Stencil},
        GeographicPlan,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let mut model = model(&pool);
    let rows = [
        [1., 4., 4., 2., 1.],
        [1., 4.00000001, 4., 2., 1.],
        [4., 4.00000001, 1., 2., 1.],
        [4.00000001, 4., 1., 2., 1.],
        [1., 2., 1., 4., 4.],
        [1., 2., -1., 4., 1.],
    ];
    let mut plan = GeographicPlan::at_sites(
        &model,
        &[(0., 0.); 6],
        &[180., 230., 315., 435., 700.],
        Interpolation::AlongLatitude,
        &pool,
    )
    .unwrap();
    for (q, n) in rows.into_iter().flatten().enumerate() {
        model.plasma[q].ions_cm3 = [0.; 7];
        model.plasma[q].ions_cm3[0] = if n < 0. { 1. } else { n };
        plan.samples[q] = (n >= 0.).then_some(Stencil {
            west: 0,
            east: 0,
            fraction: 0.,
            cut: Cut::Vertex(q),
        });
    }
    let reference = plan.profiles(&model, &pool).unwrap();
    assert_eq!(reference[0].f2_peak(180., 700.).unwrap().hmf2_km, 315.);
    assert!(reference[2].f2_peak(180., 700.).is_some());
    assert!(reference[3..]
        .iter()
        .all(|p| p.f2_peak(180., 700.).is_none()));
    for backend in [Backend::CubeCl, Backend::Wgpu] {
        let mut device = Accelerator::new(backend);
        let initial = device.backend();
        let result = device
            .batch(&model, &pool)
            .products(&plan, [1, 2, 4], Quadrature::Trapezoidal, (180., 700.))
            .unwrap();
        assert_eq!(device.last_backend(), initial, "{:?}", device.notes());
        if std::env::var_os("SAMI3_REQUIRE_GPU").is_some() {
            assert_ne!(initial, Backend::Cpu);
        }
        for (p, r) in reference.iter().zip(&result) {
            assert_eq!(p.f2_peak(180., 700.), r.peak);
            assert_eq!(
                p.tec_at([1, 2, 4], Quadrature::Trapezoidal)
                    .map(|v| v.is_some()),
                r.tec.map(|v| v.is_some())
            );
        }
    }
}

#[test]
fn field_replay_on_device_failure_or_finite_corruption() {
    use crate::sami3::SolarEuv;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let initial = model(&pool);
    let mut reference = initial.clone();
    let drivers = initial.drivers;
    let dt = reference.step(drivers, SolarEuv::Euvac, 8., &pool).unwrap();
    for corrupt in [false, true] {
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut saw_sweep = false;
            while let Ok(Message::Field(job, reply)) = rx.recv() {
                if !corrupt {
                    assert!(job.dimensions().is_ok());
                    reply.send(Err("device lost".into())).unwrap();
                    return;
                }
                // Multiple tiles can already be in flight when validation
                // rejects the first solution. A failed shader can return
                // finite zeros that look valid after the density floor.
                saw_sweep |= job.dimensions().is_ok();
                if reply.send(Ok(vec![0.; job.output_len()])).is_err() {
                    break;
                }
            }
            assert!(saw_sweep);
        });
        let mut acc = Accelerator {
            preference: Backend::Wgpu,
            active: Backend::Wgpu,
            worker: Some(Worker {
                tx,
                name: "test".into(),
                reusable: true,
            }),
            ..Accelerator::default()
        };
        let mut m = initial.clone();
        let step = acc
            .step(&mut m, drivers, SolarEuv::Euvac, 8., &pool)
            .unwrap();
        worker.join().unwrap();
        assert_eq!(acc.last_backend(), Backend::Cpu);
        assert!(!acc.notes().is_empty());
        assert_eq!(step.seconds, dt);
        assert_eq!(m.epoch(), reference.epoch());
        assert_eq!(m.potential(), reference.potential());
        assert!(m.plasma() == reference.plasma());
    }
}

#[test]
fn field_tiles_share_constants_and_read_only_the_compact_result() {
    use std::cell::Cell;

    #[derive(Default)]
    struct Recording {
        uploads: Cell<usize>,
        launches: Vec<(Op, usize, usize, usize)>,
        reads: Vec<usize>,
    }

    impl Driver for Recording {
        type Buffer = usize;
        fn indices(&self, data: &[u32]) -> usize {
            self.uploads.set(self.uploads.get() + 1);
            data.len()
        }
        fn values(&self, data: &[f32]) -> usize {
            self.uploads.set(self.uploads.get() + 1);
            data.len()
        }
        fn empty(&self, n: usize) -> usize {
            n
        }
        fn launch(
            &mut self,
            op: Op,
            threads: usize,
            input: &usize,
            ids: &usize,
            weights: Option<&usize>,
            out: &usize,
        ) -> GpuResult<()> {
            assert_eq!(*ids, 65);
            assert_eq!(weights, Some(&59));
            self.launches.push((op, threads, *input, *out));
            Ok(())
        }
        fn begin_read(&mut self, buffer: &usize, n: usize) -> GpuResult<Readback> {
            assert_eq!(*buffer, n / 19 * 33);
            self.reads.push(n);
            Ok(Box::new(move || Ok(vec![0.; n])))
        }
    }

    let mut pipe = Pipeline::<_, WORDS>::new(Recording::default());
    let job = |cells, dt: f32| {
        let mut ids = vec![0; 65];
        ids[63] = 64;
        let mut coeff = vec![0.; 59];
        coeff[56] = 1. / dt;
        FieldJob {
            input: vec![0.; cells * fields::INPUT],
            table: Arc::new(FieldTable { ids, coeff }),
        }
    };
    assert!(pipe.field(job(63, 8.)).is_err());
    assert!(pipe.field(job(0, 8.)).is_err());
    assert_eq!(pipe.driver.uploads.get(), 0);
    let first = pipe.field(job(128, 8.)).unwrap();
    let tail = pipe.field(job(64, 8.)).unwrap();
    assert_eq!(pipe.driver.uploads.get(), 4);
    assert_eq!(first().unwrap().len(), 128 * 19);
    assert_eq!(tail().unwrap().len(), 64 * 19);
    assert!(matches!(
        pipe.driver.launches.as_slice(),
        [
            (Op::FieldSources, 128, 11776, 6400),
            (Op::IonSweeps, 14, 6400, 4224),
            (Op::FieldSources, 64, 5888, 3200),
            (Op::IonSweeps, 7, 3200, 2112)
        ]
    ));
    assert_eq!(pipe.driver.reads, [128 * 19, 64 * 19]);
    let retry = pipe.field(job(64, 4.)).unwrap();
    retry().unwrap();
    assert_eq!(pipe.driver.uploads.get(), 7);
    pipe.clear();
    assert!(pipe.field_table.is_none() && pipe.scratch.iter().all(Option::is_none));
}
