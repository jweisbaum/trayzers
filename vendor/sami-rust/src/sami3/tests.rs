use super::*;
use crate::inputs::SolarWind;
fn drivers() -> Drivers {
    Drivers {
        f107_previous_day: 120.,
        f107_mean: 125.,
        ap_daily: 6.,
        kp: 2.,
        solar_wind: Some(SolarWind {
            by_gsm_nt: 2.,
            bz_gsm_nt: -4.,
            speed_km_s: 400.,
            proton_density_cm3: 5.,
        }),
    }
}
const START: Epoch = Epoch {
    year: 2026,
    day: 81,
    utc_seconds: 36000.,
};
const SMALL: Configuration = Configuration {
    along_field: 40,
    field_lines: 24,
    longitudes: 64,
    ..Configuration::REDUCED
};

#[test]
fn reference_ring() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let g = Grid::new(SMALL, ModelTime::utc(START).unwrap(), &pool).unwrap();
    let mut data = include_str!("../../tests/data/global.csv")
        .split_whitespace()
        .map(|s| s.parse::<f64>().unwrap())
        .enumerate();
    let mut check = |label: &str, x: f64, rtol: f64, atol: f64| {
        let (index, y) = data.next().unwrap();
        assert!(
            (x - y).abs() <= atol + rtol * y.abs(),
            "{label} scalar {index}: Rust {x:.15e} Fortran {y:.15e}"
        );
    };
    let (n, nf, nl) = (SMALL.along_field, SMALL.field_lines, SMALL.longitudes);
    for j in (0..nf).step_by(3) {
        for i in (0..n).step_by(4) {
            let q = j * n + i;
            for key in [
                mesh::ALTS,
                mesh::BLATS,
                mesh::PS,
                mesh::DS,
                mesh::VOL,
                mesh::AREAP,
                mesh::AREAH,
                mesh::AREAS,
            ] {
                let id = if key == mesh::AREAS { q + j } else { q };
                check("mesh", g.mesh.at(key, id), 1e-9, 1e-9);
            }
            let p = g.positions[q];
            for x in [p.latitude_deg, p.longitude_deg, g.sites[q].b] {
                check("mapping", x, 2e-8, 1e-10);
            }
            for s in 0..3 {
                for r in 0..3 {
                    check("vectors", g.sites[q].d[r][s], 2e-8, 1e-10);
                }
            }
        }
    }
    for i in 0..7 {
        for j in 0..8 {
            let (e, f) = hardy::spectrum(i, 50. + 5. * j as f64, 3. * j as f64);
            check("energy", e, 1e-10, 1e-12);
            check("flux", f, 1e-10, 1e-12);
        }
    }
    for i in 1..=3 {
        let i = i as f64;
        let w = weimer::Weimer::new(
            SolarWind {
                by_gsm_nt: i,
                bz_gsm_nt: -2. * i,
                speed_km_s: 400.,
                proton_density_cm3: 5.,
            },
            4. * i,
        )
        .unwrap();
        for j in 1..=9 {
            for k in 0..12 {
                check(
                    "W05sc",
                    w.kv(50. + 4. * j as f64, 30. * k as f64),
                    1e-8,
                    1e-9,
                );
            }
        }
    }
    let mut cells = Vec::new();
    let mut bg = Vec::new();
    for (id, p) in g.positions.iter().enumerate() {
        let h = p.altitude_km;
        let phase = grid::longitude(id / SMALL.plane(), nl) * PIE / 180.;
        bg.push(Neutral {
            density_cm3: std::array::from_fn(|s| {
                1e10 * (s + 1) as f64 * (-(h - 85.) / 150.).exp() + 10.
            }),
            temperature_k: 600. + 400_f64.min(h),
            east_cm_s: 1000. * phase.cos(),
            north_cm_s: 500. * phase.sin(),
        });
        cells.push(Plasma {
            ions_cm3: std::array::from_fn(|s| 100. * (s + 1) as f64 * (1. + 0.1 * phase.sin())),
            ion_temperature_k: [800.; 7],
            electron_temperature_k: 900.,
            parallel_velocity_cm_s: [0.; 7],
        });
    }
    let precipitation = hardy::production(&g, START, 2., &pool).unwrap();
    let f = field::Step {
        grid: &g,
        epoch: START,
        dt: 0.5,
        drivers: Drivers {
            f107_mean: 120.,
            ..drivers()
        },
        source: SolarEuv::Euvac,
        drift: &vec![Drift::default(); SMALL.len()],
        before: &bg,
        after: &bg,
        fraction: 0.,
        precipitation: &precipitation,
    };
    let mut scratch = Scratch::default();
    let (ints, _) = f
        .advance(&pool, &cells, &mut scratch, true, field::RateMode::Direct)
        .unwrap();
    let cells = scratch.field;
    for line in ints[..nf].iter().step_by(3) {
        for x in line.0 {
            check("integral", x, 1e-9, 1e-8);
        }
    }
    let dynamo = potential::dynamo(&g, &ints, &[]).unwrap();
    let mut phi = Vec::new();
    for row in dynamo.chunks_exact(nl + 2).skip(5) {
        for &v in &row[..=nl] {
            check("dynamo", v, 1e-8, 1e-8);
        }
        phi.extend_from_slice(&row[..nl]);
    }
    let (drift, drift_limit) = transport::velocities(&g, &phi, &pool).unwrap();
    let mut new = vec![Plasma::default(); cells.len()];
    transport::advect(
        &g,
        &pool,
        &cells,
        &drift,
        &vec![Plasma::default(); n],
        0.5,
        &mut new,
    )
    .unwrap();
    for k in (0..nl).step_by(21) {
        for j in (0..nf).step_by(3) {
            for i in (0..n).step_by(4) {
                let q = (k * nf + j) * n + i;
                let v = drift[q];
                for x in [v.p, v.s, v.h] {
                    check("drift", x, 2e-5, 0.003);
                }
                let cell = new[q];
                for x in cell
                    .ions_cm3
                    .into_iter()
                    .chain(cell.ion_temperature_k)
                    .chain([cell.electron_temperature_k])
                    .chain(cell.parallel_velocity_cm_s)
                {
                    check("plasma", x, 1e-8, 1e-8);
                }
            }
        }
    }
    for x in potential::combined(&g, START, drivers(), &dynamo, 0).unwrap() {
        check("combined", x, 1e-8, 1e-8);
    }
    // Use the real step driver for the second and third passes. As in
    // the independent harness, request a new potential on the second pass.
    let d = f.drivers;
    let bg = Arc::new(bg);
    let mut model = Sami3 {
        days_elapsed: 0,
        rotated: Vec::new(),
        pole: pole_mean(&g, &new, false),
        grid: Arc::new(g),
        epoch: START.advance(0.5).unwrap(),
        plasma: new,
        scratch: Scratch::default(),
        drift_limit,
        drift: Arc::new(drift),
        phi,
        dynamo,
        before: bg.clone(),
        after: bg,
        precipitation: Arc::new(precipitation),
        background_age: 0.5,
        potential_age: 60.,
        drivers: d,
        next_step: 0.5,
    };
    for _ in 2..=3 {
        assert_eq!(model.step(d, SolarEuv::Euvac, 0.5, &pool).unwrap(), 0.5);
        for k in (0..nl).step_by(21) {
            for j in (0..nf).step_by(5) {
                check(
                    "updated potential",
                    model.potential()[j * nl + k],
                    1e-7,
                    1e-7,
                );
                for i in (0..n).step_by(7) {
                    let cell = model.plasma()[(k * nf + j) * n + i];
                    for x in cell
                        .ions_cm3
                        .into_iter()
                        .chain(cell.ion_temperature_k)
                        .chain([cell.electron_temperature_k])
                        .chain(cell.parallel_velocity_cm_s)
                    {
                        check("evolved plasma", x, 1e-7, 1e-7);
                    }
                }
            }
        }
    }
    assert!(data.next().is_none());
    let mut expected = include_str!("../../tests/data/sami3_diagnostics.csv")
        .split_whitespace()
        .map(|x| x.parse::<f64>().unwrap())
        .enumerate();
    let mut compare = |name: &str, v: f64| {
        let (index, y) = expected.next().unwrap();
        assert!(
            (v - y).abs() <= 2e-6 * y.abs() + 1e-13,
            "{name} diagnostic {index}: Rust {v:.14e}, Fortran {y:.14e}"
        );
    };
    let original = model.plasma.clone();
    let mut reader = model.diagnostics(SolarEuv::Euvac).unwrap();
    assert!(reader.line(nf, 0).is_err());
    assert!(reader.line(0, nl).is_err());
    for k in [0, nl - 1] {
        for j in [0, nf / 2, nf - 1] {
            let line = reader.line(j, k).unwrap();
            assert_eq!(line.epoch, model.epoch());
            assert_eq!(line.potential_age_seconds, Some(1.));
            for x in line.cells.iter().step_by(7) {
                compare("nuen", x.nuen_s);
                compare("nuei", x.nuei_s);
            }
            for x in line.cells.iter().step_by(7) {
                for matrix in [x.nuin_s, x.nuij_s] {
                    for t in 0..7 {
                        for ion in &matrix {
                            compare("collision", ion[t]);
                        }
                    }
                }
                for array in [
                    x.collision_total_s,
                    x.production_cm3_s,
                    x.loss_s,
                    x.photoionization_s,
                    x.chemical_loss_cm3_s,
                    x.chemical_production_cm3_s,
                ] {
                    for value in array {
                        compare("source", value);
                    }
                }
            }
            let a = line.integrated;
            for v in [
                a.hipcp, a.hipcphi, a.hihcm, a.hidpv, a.hidphiv, a.hidpg, a.hidphig, a.hipc,
                a.hihc, a.hidv,
            ] {
                compare("conductance", v);
            }
            for x in line.cells.iter().step_by(7) {
                let s = x.conductivity;
                let a = x.current.unwrap();
                for v in [
                    s.parallel,
                    s.pedersen,
                    s.hall,
                    s.sigmapic,
                    s.sigmahic,
                    a.ep_statvolt_cm,
                    a.ephi_statvolt_cm,
                    a.jp_statamp_cm2,
                    a.jphi_statamp_cm2,
                ] {
                    compare("current", v);
                }
                for v in x
                    .projected_wind_cm_s
                    .into_iter()
                    .chain(x.nuin_total_s)
                    .chain(x.recombination_loss_s)
                    .chain(x.sumvsi_cm_s2)
                    .chain(x.gravity_cm_s2)
                    .chain(x.parallel_forcing_cm_s2)
                    .chain(x.wind_cm_s)
                    .chain(x.drift_cm_s)
                    .chain([
                        x.magnetic_field_gauss,
                        x.cosine_zenith,
                        x.hardy_production_cm3_s,
                        x.neutral_temperature_k,
                    ])
                    .chain(x.neutral_cm3)
                {
                    compare("field", v);
                }
            }
        }
    }
    assert!(expected.next().is_none());
    assert_eq!(model.plasma(), original);
}

#[test]
fn history_restart_and_parallelism() {
    use crate::fism::{DailyHistory, DailySpectrum, Spectrum};
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let start = Epoch {
        day: 365,
        utc_seconds: 86399.,
        ..START
    };
    let middle = start.advance(1.).unwrap();
    let end = middle.advance(0.5).unwrap();
    let d = drivers();
    let w = Window {
        start,
        end: middle,
        drivers: d,
    };
    let next = Window {
        start: middle,
        end,
        drivers: Drivers { kp: 3., ..d },
    };
    assert!(History::new(vec![w, w], None).is_err());
    assert!(History::new(
        vec![
            w,
            Window {
                start: middle.advance(0.1).unwrap(),
                ..next
            }
        ],
        None
    )
    .is_err());
    let fism = |time: Epoch| DailySpectrum {
        year: time.year,
        day: time.day,
        spectrum: Spectrum::new(&[3e8; 105]).unwrap(),
    };
    let mut m = Sami3::from_reference(SMALL, start, d, &pool).unwrap();
    let missing = History::new(
        vec![w, next],
        Some(DailyHistory::new(vec![fism(start)]).unwrap()),
    )
    .unwrap();
    assert!(m.run_until(end, &missing, &pool).is_err());
    assert_eq!(m.epoch(), start);
    assert!(m.step(d, SolarEuv::Fism(&[1.; 104]), 1., &pool).is_err());
    assert!(m
        .step(
            Drivers {
                solar_wind: None,
                ..d
            },
            SolarEuv::Euvac,
            1.,
            &pool
        )
        .is_err());
    assert!(m.potential().is_empty());
    let h = History::new(
        vec![w, next],
        Some(DailyHistory::new(vec![fism(start), fism(middle)]).unwrap()),
    )
    .unwrap();
    let mut euvac = m.clone();
    let mut serial = m.clone();
    assert_eq!(m.run_until(middle, &h, &pool).unwrap(), 1);
    euvac.step(d, SolarEuv::Euvac, 1., &pool).unwrap();
    assert!(euvac
        .plasma()
        .iter()
        .zip(m.plasma())
        .any(|(a, b)| a.ions_cm3 != b.ions_cm3));
    assert!(m.potential().iter().any(|v| v.abs() > 0.01));
    assert!(m.drift.iter().any(|v| v.h.abs() > 1.));
    let mut checkpoint = Vec::new();
    m.write_restart(&mut checkpoint).unwrap();
    assert!(Sami3::read_restart(&checkpoint[..200], &pool).is_err());
    let mut cache = m.restart_cache();
    assert!(cache
        .read(&checkpoint[..checkpoint.len() - 1], &pool)
        .is_err());
    checkpoint.push(55);
    let mut stream = &checkpoint[..];
    let mut restart = cache.read(&mut stream, &pool).unwrap();
    assert_eq!(stream, &[55]);
    checkpoint.pop();
    assert!(Arc::ptr_eq(&m.grid, &restart.grid));
    assert_eq!(m.drift_limit.to_bits(), restart.drift_limit.to_bits());
    let mut again = Vec::new();
    restart.write_restart(&mut again).unwrap();
    assert!(checkpoint == again);
    let mut different = checkpoint.clone();
    different[124..132].copy_from_slice(&(m.magnetic_epoch() - 0.25).to_le_bytes());
    let changed = cache.read(different.as_slice(), &pool).unwrap();
    assert!(!Arc::ptr_eq(&m.grid, &changed.grid));
    assert_eq!(changed.magnetic_epoch(), m.magnetic_epoch() - 0.25);
    assert_eq!(restart.magnetic_epoch(), m.magnetic_epoch());
    for version in [1, 2] {
        checkpoint[7] = version;
        let err = Sami3::read_restart(&checkpoint[..], &pool).err().unwrap();
        assert!(err.to_string().contains("predates IGRF-14"));
    }
    checkpoint[7] = 3;
    checkpoint[124..132].copy_from_slice(&2031.0f64.to_le_bytes());
    assert!(Sami3::read_restart(&checkpoint[..], &pool).is_err());
    assert!(restart.plasma() == m.plasma());
    assert_eq!(restart.epoch(), middle);
    assert_eq!(serial.run_until(end, &h, &one).unwrap(), 2);
    assert_eq!(restart.run_until(end, &h, &pool).unwrap(), 1);
    assert_eq!(serial.epoch(), end);
    assert!(serial.plasma() == restart.plasma());
    assert_eq!(serial.potential(), restart.potential());
    assert!(serial.precipitation.iter().any(|&x| x > 0.));
    assert_eq!(m.epoch(), middle);
    let ne = serial.electron_density_cm3();
    assert!(ne.iter().all(|x| x.is_finite() && *x > 0.));
    let mut sampler = serial.sampler().unwrap();
    let p = Position {
        latitude_deg: 25.,
        longitude_deg: -60.,
        altitude_km: 300.,
    };
    let x = sampler.electron_density_cm3(p).unwrap();
    let y = sampler
        .electron_density_cm3(Position {
            longitude_deg: 300.,
            ..p
        })
        .unwrap();
    assert!(x > 0. && (x - y).abs() < 1e-7 * x);
}

#[test]
fn cached_rates_match_fresh_solves_and_full_cfl_scan() {
    use field::RateMode;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .unwrap();
    let fism = std::array::from_fn::<_, 105, _>(|i| 1e8 * (i + 1) as f64);
    for (active_ions, source) in [
        ([true; 7], SolarEuv::Euvac),
        (
            [true, true, false, true, false, true, false],
            SolarEuv::Fism(&fism),
        ),
    ] {
        let c = Configuration {
            active_ions,
            wind: WindModel::Calm,
            ..SMALL
        };
        let model = Sami3::from_reference(c, START, drivers(), &pool).unwrap();
        let precipitation = hardy::production(&model.grid, START, 2., &pool).unwrap();
        assert!(precipitation.iter().any(|x| *x > 0.));
        let mut step = field::Step {
            grid: &model.grid,
            epoch: START,
            dt: 8.,
            drivers: drivers(),
            source,
            drift: &model.drift,
            before: &model.before,
            after: &model.after,
            fraction: 0.375,
            precipitation: &precipitation,
        };
        let mut cached = Scratch::default();
        let mut direct = Scratch::default();
        let (v, drift_limit) = transport::velocities(
            &model.grid,
            &vec![0.; (c.field_lines - 1) * c.longitudes],
            &pool,
        )
        .unwrap();
        for dt in [8., 6.4, 3.2] {
            step.dt = dt;
            let first = dt == 8.;
            let mode = if first {
                RateMode::Record
            } else {
                RateMode::Reuse
            };
            let (a, limit) = step
                .advance(&pool, &model.plasma, &mut cached, first, mode)
                .unwrap();
            let (b, expected) = step
                .advance(&pool, &model.plasma, &mut direct, first, RateMode::Direct)
                .unwrap();
            assert_eq!(
                a.len(),
                if first {
                    c.field_lines * c.longitudes
                } else {
                    0
                }
            );
            for (x, y) in a.iter().zip(b) {
                assert_eq!(x.0.map(f64::to_bits), y.0.map(f64::to_bits));
            }
            assert_eq!(limit, expected);
            let scan = transport::courant(&model.grid, &pool, &v, &direct.field).unwrap();
            assert_eq!(transport::bound(limit.min(drift_limit)).unwrap(), scan);
            for (x, y) in cached.field.iter().zip(&direct.field) {
                assert_eq!(x.ions_cm3.map(f64::to_bits), y.ions_cm3.map(f64::to_bits));
                assert_eq!(
                    x.ion_temperature_k.map(f64::to_bits),
                    y.ion_temperature_k.map(f64::to_bits)
                );
                assert_eq!(
                    x.parallel_velocity_cm_s.map(f64::to_bits),
                    y.parallel_velocity_cm_s.map(f64::to_bits)
                );
                assert_eq!(
                    x.electron_temperature_k.to_bits(),
                    y.electron_temperature_k.to_bits()
                );
            }
        }
    }
}

#[test]
fn retry_uses_original_input_and_commits_only_on_success() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let mut m = Sami3::from_reference(SMALL, START, drivers(), &pool).unwrap();
    m.step(drivers(), SolarEuv::Euvac, 1., &pool).unwrap();
    // Force an ordinary-step retry through a single longitudinal face.
    let q = SMALL.points_per_line() * 3 + 5;
    let length = m.grid.mesh.at(mesh::XDELH, q + 3);
    let old = m.plasma.clone();
    let t = m.epoch;
    Arc::make_mut(&mut m.drift)[q].h = length / 0.005;
    m.drift_limit = 0.005;
    m.next_step = 8.;
    assert!(m.step(drivers(), SolarEuv::Euvac, 8., &pool).is_err());
    assert!(m.plasma == old);
    assert_eq!(m.epoch, t);
    Arc::make_mut(&mut m.drift)[q].h = length * 2.;
    m.drift_limit = 0.5;
    let mut fresh = m.clone();
    let short = m
        .step_with_courant(drivers(), SolarEuv::Euvac, 8., Courant::Recompute, &pool)
        .unwrap();
    assert_eq!(short.field_solves, 2);
    assert_eq!(short.seconds, 0.75);
    let reference = fresh
        .step_with_courant(drivers(), SolarEuv::Euvac, 0.75, Courant::NextStep, &pool)
        .unwrap();
    assert_eq!(reference.courant_seconds, short.courant_seconds);
    assert!(fresh.plasma == m.plasma);
    assert_eq!(
        m.courant_limiter(&pool).unwrap().seconds,
        short.courant_seconds
    );
}

#[test]
fn limiting_cells_match_step_and_all_drift_directions() {
    use mesh::{DELS, XDELH, XDELP, XDELS};
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .unwrap();
    let mut m = Sami3::from_reference(SMALL, START, drivers(), &pool).unwrap();
    let step = m
        .step_with_courant(drivers(), SolarEuv::Euvac, 8., Courant::NextStep, &pool)
        .unwrap();
    assert_eq!(
        m.courant_limiter(&pool).unwrap().seconds,
        step.courant_seconds
    );
    for plasma in &mut m.plasma {
        plasma.parallel_velocity_cm_s = [0.; 7];
    }
    let q = SMALL.along_field * 3 + 5;
    let z = q + 3;
    let i = SMALL.plane() * (SMALL.longitudes - 1) + q;
    for (motion, key, loc) in [
        (Motion::Parallel(6), DELS, q),
        (Motion::Vexbs, XDELS, q),
        (Motion::Vexbp, XDELP, z),
        (Motion::Vexbh, XDELH, z),
    ] {
        m.plasma[i].parallel_velocity_cm_s = [0.; 7];
        let drift = Arc::make_mut(&mut m.drift);
        drift.fill(Drift::default());
        let length_cm = m.grid.mesh.at(key, loc);
        let speed = -2. * length_cm;
        match motion {
            Motion::Parallel(ion) => m.plasma[i].parallel_velocity_cm_s[ion] = speed,
            Motion::Vexbs => drift[i].s = speed,
            Motion::Vexbp => drift[i].p = speed,
            Motion::Vexbh => drift[i].h = speed,
        }
        let seconds = transport::courant(&m.grid, &pool, &m.drift, &m.plasma).unwrap();
        assert_eq!(seconds, 0.75);
        assert_eq!(
            m.courant_limiter(&pool).unwrap(),
            CourantLimiter {
                index: i,
                motion,
                length_cm,
                velocity_cm_s: speed,
                seconds
            }
        );
    }
}

#[test]
fn cyclic_longitude_conserves_density() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let c = SMALL;
    let grid = Grid::new(c, ModelTime::utc(START).unwrap(), &pool).unwrap();
    let mut v = vec![Drift::default(); c.len()];
    let mut p = vec![
        Plasma {
            ions_cm3: [1e3; 7],
            ion_temperature_k: [500.; 7],
            electron_temperature_k: 500.,
            parallel_velocity_cm_s: [0.; 7]
        };
        c.len()
    ];
    let q = 4 * c.along_field + 10;
    let last = q + c.len() - c.plane();
    v[q].h = 1.0e4;
    let mut advected = vec![Plasma::default(); c.len()];
    transport::advect(
        &grid,
        &pool,
        &p,
        &v,
        &vec![Plasma::default(); c.along_field],
        1.,
        &mut advected,
    )
    .unwrap();
    assert!(advected[q].ions_cm3[0] > p[q].ions_cm3[0]);
    assert!(advected[last].ions_cm3[0] < p[last].ions_cm3[0]);
    assert!((advected[q].ions_cm3[0] + advected[last].ions_cm3[0] - 2e3).abs() < 1e-10);
    p[q].parallel_velocity_cm_s[0] = 1e16;
    assert!(transport::courant(&grid, &pool, &v, &p).is_err());
}

#[test]
fn geopack_tilt() {
    let mut expected = include_str!("../../tests/data/tilt.csv")
        .split_whitespace()
        .map(|x| x.parse::<f64>().unwrap());
    for year in (1900..=2029).step_by(3) {
        for i in 1..=6 {
            let t = Epoch {
                year,
                day: i * 57,
                utc_seconds: (3 * 3600 + 7 * 60) as f64 * i as f64,
            };
            let x = weimer::tilt(t).unwrap();
            let y = expected.next().unwrap();
            assert!((x - y).abs() < 1e-8, "{t:?} {x:.15e} vs {y:.15e}");
        }
    }
    // This epoch triggers the SUN_08 solar longitude wrap.
    assert!((weimer::tilt(START).unwrap() - expected.next().unwrap()).abs() < 1e-10);
    assert!(expected.next().is_none());
}

#[test]
fn omni_centered_averages_cross_midnight() {
    let start = Epoch {
        day: 365,
        utc_seconds: 85500.,
        ..START
    };
    let mut samples = (0..46)
        .map(|i| {
            let mut d = drivers();
            d.solar_wind.as_mut().unwrap().by_gsm_nt = (i * i) as f64;
            if i >= 30 {
                d.kp = 5.;
            }
            (start.advance(60. * i as f64).unwrap(), d)
        })
        .collect::<Vec<_>>();
    let h = History::from_omni_minutes(&samples, None).unwrap();
    assert!(h.at(start).is_err());
    let (d, _, dt) = h.at(samples[15].0).unwrap();
    assert_eq!(dt, 900.);
    assert_eq!(d.solar_wind.unwrap().by_gsm_nt, 305.);
    let (d, _, dt) = h.at(samples[43].0).unwrap();
    assert_eq!(dt, 120.);
    assert_eq!(d.solar_wind.unwrap().by_gsm_nt, 980.);
    assert_eq!(d.kp, 5.);
    assert!(h.at(samples[45].0).is_err());
    assert!(History::from_omni_minutes(&samples[1..], None).is_err());
    assert!(History::from_omni_minutes(&samples[..30], None).is_err());
    samples[12].1.solar_wind.as_mut().unwrap().bz_gsm_nt = 9999.;
    assert!(History::from_omni_minutes(&samples, None).is_err());
    samples.remove(12);
    assert!(History::from_omni_minutes(&samples, None).is_err());
}

#[test]
fn interpolation_plans_refresh_only_for_new_geometry() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .unwrap();
    let c = Configuration {
        wind: WindModel::Calm,
        along_field: 32,
        field_lines: 16,
        ..SMALL
    };
    let mut m = Sami3::from_reference(c, START, drivers(), &pool).unwrap();
    let grid = GeographicGrid::new(
        (-80., 40., 5),
        (-180., 60., 7),
        vec![85., 100., 350., 500., 2000., 20000.],
    )
    .unwrap();
    let plan = m.sector_plan(9, 5, &pool).unwrap();
    let before = plan.evaluate(&m, 0, &pool).unwrap();
    let methods = [Interpolation::AtAltitude, Interpolation::AlongLatitude];
    let plans = methods.map(|method| grid.plan(&m, &pool, method).unwrap());
    assert!(!Arc::ptr_eq(&plans[0], &plans[1]));
    m.step(drivers(), SolarEuv::Euvac, 0.5, &pool).unwrap();
    let after = plan.evaluate(&m, 0, &pool).unwrap();
    assert!(before
        .points()
        .iter()
        .zip(after.points())
        .any(|(a, b)| a.density_cm3 != b.density_cm3));
    for (method, cache) in methods.into_iter().zip(&plans) {
        assert!(Arc::ptr_eq(cache, &grid.plan(&m, &pool, method).unwrap()));
        let profiles = cache.profiles(&m, &pool).unwrap();
        let mut sampler = m.sampler().unwrap().with_interpolation(method);
        for (i, p) in profiles.iter().enumerate() {
            let direct = sampler
                .profile(
                    grid.latitudes_deg()[i / 7],
                    grid.longitudes_deg()[i % 7],
                    grid.altitudes_km(),
                )
                .unwrap();
            assert_eq!(p.densities_cm3(), direct.densities_cm3());
        }
    }
    let mut rotating = Sami3::from_reference(
        Configuration {
            corotation: true,
            ..c
        },
        START,
        drivers(),
        &pool,
    )
    .unwrap();
    assert!(plans[0].profiles(&rotating, &pool).is_err());
    assert!(plan.evaluate(&rotating, 0, &pool).is_err());
    let fixed = grid.plan(&rotating, &pool, methods[0]).unwrap();
    let sectors = rotating.sector_plan(8, 4, &pool).unwrap();
    rotating
        .step(drivers(), SolarEuv::Euvac, 0.5, &pool)
        .unwrap();
    assert!(!fixed.matches(&rotating));
    assert!(sectors.evaluate(&rotating, 0, &pool).is_err());
    let fresh = grid.plan(&rotating, &pool, methods[0]).unwrap();
    assert!(!Arc::ptr_eq(&fresh, &fixed));
    assert!(fresh.matches(&rotating));
}

#[test]
fn timestamped_iri_and_constant_density_sampling() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let config = Configuration {
        along_field: 32,
        field_lines: 16,
        ..SMALL
    };
    let plasma = InitialPlasma {
        ions_cm3: [1., 2., 3., 4., 5., 6., 7.],
        ion_temperature_k: [600.; 7],
        electron_temperature_k: 700.,
    };
    let missing = Sami3::from_iri(config, START, drivers(), &pool, |_, _| {
        Err(InvalidState("no IRI coverage"))
    });
    assert!(matches!(missing, Err(InvalidState("no IRI coverage"))));
    let stale = Sami3::from_iri(config, START, drivers(), &pool, |t, _| {
        Ok(IriSample {
            epoch: t.advance(1.)?,
            plasma,
        })
    });
    assert!(matches!(
        stale,
        Err(InvalidState(
            "IRI plasma epoch does not match SAMI3 initialization"
        ))
    ));
    let mut m = Sami3::from_iri(config, START, drivers(), &pool, |epoch, _| {
        Ok(IriSample { epoch, plasma })
    })
    .unwrap();
    assert!(m
        .plasma()
        .iter()
        .all(|p| p.ions_cm3 == plasma.ions_cm3 && p.parallel_velocity_cm_s == [0.; 7]));
    let mut sampler = m.sampler().unwrap();
    for lon in [-175., 0., 140., 360.] {
        let position = Position {
            latitude_deg: 25.,
            longitude_deg: lon,
            altitude_km: 400.,
        };
        assert!((sampler.electron_density_cm3(position).unwrap() - 28.).abs() < 1e-12);
    }

    // A longitude gradient makes a stale sampler epoch observable.
    for (q, cell) in m.plasma.iter_mut().enumerate() {
        cell.ions_cm3[0] += (q / config.plane()) as f64;
    }
    let position = Position {
        latitude_deg: 25.,
        longitude_deg: 140.,
        altitude_km: 400.,
    };
    let year = 2026. + (80. + 10. / 24.) / 365.;
    assert_eq!(m.magnetic_epoch(), year);
    let mapped = crate::apex::Apex::new(year)
        .unwrap()
        .geographic_to_apex(position, 57.)
        .unwrap();
    let sector =
        mapped.quasi_longitude_deg.rem_euclid(360.) * config.longitudes as f64 / 360. - 0.5;
    assert!((0. ..config.longitudes as f64 - 1.).contains(&sector));
    let actual = m.sampler().unwrap().electron_density_cm3(position).unwrap();
    assert!((actual - (28. + sector)).abs() < 1e-10);
}

#[test]
fn reference_refinement_and_convection() {
    use super::column::*;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let c = Configuration {
        segments: 4,
        extra_points: 2,
        gams: 0.16,
        gamp: 2.2,
        hall: false,
        dynamo: false,
        convection: Convection::VollandStern,
        drift_scale: 0.75,
        maximum_drift_cm_s: 2.5e5,
        drift_cutoff_km: 160.,
        critical_radius_re: 6.,
        ..SMALL
    };
    let mut g = Grid::new(c, ModelTime::utc(START).unwrap(), &pool).unwrap();
    let mut data = include_str!("../../tests/data/branches.csv")
        .split_whitespace()
        .map(|x| x.parse::<f64>().unwrap())
        .enumerate();
    let mut check = |label: &str, value: f64, rtol: f64, atol: f64| {
        let (i, y) = data.next().unwrap();
        assert!(
            (y - value).abs() <= atol + rtol * y.abs(),
            "{label} {i}: {value} vs {y}"
        );
    };
    let n = c.points_per_line();
    assert_eq!(n, 48);
    for j in (0..c.field_lines).step_by(3) {
        for i in 0..n {
            for key in [mesh::ALTS, mesh::BLATS, mesh::DS, mesh::VOL] {
                check("refined grid", g.mesh.at(key, n * j + i), 1e-8, 1e-7);
            }
        }
    }
    let mut d = drivers();
    d.solar_wind = None;
    for step in 1..=5 {
        g.config.corotation = step >= 4;
        if step == 5 {
            g.config.convection = Convection::None;
        }
        let hour = 40 + step * 8;
        let t = Epoch {
            utc_seconds: ((hour % 24) * 3600) as f64,
            ..START
        };
        let dyn_phi = potential::dynamo(&g, &[], &[]).unwrap();
        let phi = potential::combined(&g, t, d, &dyn_phi, hour / 24).unwrap();
        for &v in &phi {
            check("storm potential", v, 1e-9, 1e-8);
        }
        let mut k = Column::new(n, 1, 1);
        k.m[LCR] = f64::from(g.config.corotation);
        k.m[NDAY] = t.day as f64;
        for i in 0..n {
            let p = g.positions[4 * n + i];
            k.m[k.o[GLATS] + i] = p.latitude_deg;
            k.m[k.o[GLONS] + i] = p.longitude_deg;
        }
        k.zenith(t.utc_seconds / 3600., 1., 1., 1.);
        for i in 0..n {
            check("zenith", k.m[k.o[CX] + i], 1e-9, 1e-8);
        }
        let (v, _) = transport::velocities(&g, &phi, &pool).unwrap();
        for k in (0..c.longitudes).step_by(17) {
            for j in (1..c.field_lines).step_by(4) {
                for i in (0..n).step_by(5) {
                    let vel = v[k * c.plane() + j * n + i];
                    for x in [vel.p, vel.s, vel.h] {
                        check("scaled drift", x, 1e-8, 1e-5);
                    }
                }
            }
        }
    }
    assert!(data.next().is_none());
}

#[test]
fn branch_restart_and_ion_selection() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let mut d = drivers();
    d.solar_wind = None;
    let t = Epoch {
        day: 365,
        utc_seconds: 86399.5,
        ..START
    };
    let mut c = Configuration {
        along_field: 32,
        field_lines: 16,
        segments: 6,
        extra_points: 1,
        wind: WindModel::Hwm14,
        convection: Convection::VollandStern,
        corotation: true,
        hall: false,
        dynamo: false,
        neutral_density_scale: [0.95, 1.1, 1., 0.98, 0.97, 1.05, 1.02],
        neutral_temperature_scale: 1.05,
        wind_scale: 0.8,
        vertical_wind_cm_s: 175.,
        active_ions: [true, true, false, true, false, true, false],
        hardy_scale: 0.,
        euvac_scale: 0.8,
        velocity_smoothing_passes: 2,
        storm_start_hour: 20.,
        storm_end_hour: 28.,
        drift_scale: 0.8,
        potential_interval_seconds: 0.5,
        maximum_drift_cm_s: 3e5,
        maximum_temperature_k: 8500.,
        density_floor_cm3: 1e-5,
        ..SMALL
    };
    let mut m = Sami3::from_reference(c, t, d, &pool).unwrap();
    let initial = m.positions()[0].longitude_deg;
    assert_eq!(m.step(d, SolarEuv::Euvac, 0.5, &pool).unwrap(), 0.5);
    assert_eq!(m.days_elapsed, 1);
    assert!((initial - m.positions()[0].longitude_deg - 0.5 / 240.).abs() < 1e-9);
    let mut checkpoint = Vec::new();
    m.write_restart(&mut checkpoint).unwrap();
    let mut reloaded = Sami3::read_restart(&checkpoint[..], &pool).unwrap();
    assert_eq!(reloaded.configuration(), c);
    assert_eq!(reloaded.days_elapsed, 1);
    assert_eq!(reloaded.magnetic_epoch(), ModelTime::utc(t).unwrap().year);
    assert_eq!(reloaded.positions(), m.positions());
    assert!(reloaded.drivers.solar_wind.is_none());
    d.kp = 7.;
    let h = History::new(
        vec![Window {
            start: m.epoch(),
            end: m.epoch().advance(1.).unwrap(),
            drivers: d,
        }],
        None,
    )
    .unwrap();
    let end = m.epoch().advance(0.5).unwrap();
    for model in [&mut m, &mut reloaded] {
        model.run_until(end, &h, &pool).unwrap();
        assert!(model.precipitation.iter().all(|&v| v == 0.));
        assert!(model.plasma().iter().all(|p| p.valid(&c)));
    }
    assert!(m.plasma() == reloaded.plasma());
    assert_eq!(m.potential(), reloaded.potential());
    c.set_ion_range(2, 2).unwrap();
    c.wind = WindModel::Calm;
    c.convection = Convection::None;
    c.corotation = false;
    c.vertical_wind_cm_s = 0.;
    c.extra_points = 0;
    c.velocity_smoothing_passes = 0;
    let mut oxygen = Sami3::from_reference(c, t, d, &pool).unwrap();
    oxygen.step(d, SolarEuv::Euvac, 0.5, &pool).unwrap();
    assert!(oxygen.potential().iter().all(|&x| x == 0.));
    for (p, ne) in oxygen.plasma().iter().zip(oxygen.electron_density_cm3()) {
        assert_eq!(p.ions_cm3[1], ne);
    }
    c.dynamo = true;
    c.active_ions = [true; 7];
    c.wind = WindModel::Hwm93;
    c.hardy_scale = 0.5;
    let mut dyn_only = Sami3::from_reference(c, t, d, &pool).unwrap();
    dyn_only.step(d, SolarEuv::Euvac, 0.5, &pool).unwrap();
    assert!(dyn_only.potential().iter().any(|x| x.abs() > 1e-6));
}

#[test]
fn archive_namelist_and_forcing() {
    let original = include_str!("../../reference/sami3-3.22/sami3-3.22.namelist");
    let plan = Namelist::parse(original).unwrap();
    assert_eq!(plan.configuration, Configuration::REFERENCE);
    assert_eq!((plan.start.year, plan.start.day), (2019, 357));
    assert_eq!(plan.omni_dates, Some([(12, 23), (12, 31)]));
    assert_eq!(plan.duration_seconds, 900.);
    assert!(plan.history(&[], None).is_err());
    let w = drivers().solar_wind.unwrap();
    let samples = [(plan.start, w)];
    let history = plan.history(&samples, None).unwrap();
    let (d, source, duration) = history.at(plan.start).unwrap();
    assert_eq!(d.f107_previous_day, 69.5);
    assert_eq!(d.f107_mean, 68.3457);
    assert_eq!(d.ap_daily, 5.);
    assert_eq!(d.kp, 1.);
    assert_eq!(duration, 900.);
    assert!(matches!(source, SolarEuv::Euvac));
    for bad in [
        "lvs=.true.",
        "lhwm14=.true.",
        "nseg=3",
        "nextra=9999",
        "nion1=0",
        "blat_min=1.",
        "xhardy=-1.",
        "stn=nan",
        "tphi=0.",
        "decay_time=0.",
        "storm_tf=37.",
        "unknown=0.",
    ] {
        let name = bad.split('=').next().unwrap();
        let mut replaced = false;
        let mut modified = String::new();
        for line in original.lines() {
            if line.split('=').next().unwrap().trim() == name {
                modified.push_str(bad);
                replaced = true;
            } else {
                if line == "&end" && !replaced {
                    modified.push_str(bad);
                    modified.push(' ');
                }
                modified.push_str(line);
            }
            modified.push('\n');
        }
        assert!(Namelist::parse(&modified).is_err(), "{bad}");
    }
}

#[test]
fn namelist_schedule_and_conditional_inputs() {
    let input = "&GO IYEAR=2010 NDAY=365,1 F10P7=2*120. FBAR=2*1.2D2 AP=5,9 KP=2,3
        HRINIT=23.999861111111112 HRMAX=2.77777777777778D-4 DTHR=1.38888888888889D-4
        NZ0=32 NF=16 NLT=64 LWEIMER=.false. LMADALA=.false. XHARDY=0
        LHWm14=.true. SNN=7*0.98 NION1=2 NION2=5 NSEG=4 NEXTRA=1 /";
    let mut plan = Namelist::parse(input).unwrap();
    plan.start.utc_seconds = 86399.5;
    plan.duration_seconds = 1.;
    plan.output_interval_seconds = 0.5;
    assert_eq!(plan.configuration.wind, WindModel::Hwm14);
    assert_eq!(
        plan.configuration.active_ions,
        [false, true, true, true, true, false, false]
    );
    let mid = plan.start.advance(0.5).unwrap();
    let history = plan.history(&[], None).unwrap();
    assert_eq!(history.at(mid).unwrap().0.ap_daily, 9.);
    plan.fism = true;
    assert!(plan.history(&[], None).is_err());
    plan.fism = false;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    plan.restart = true;
    assert!(plan.run(None, &[], None, &pool, |_| Ok(())).is_err());
    plan.restart = false;
    let mut epochs = Vec::new();
    let d = history.at(plan.start).unwrap().0;
    let initial = Sami3::from_reference(plan.configuration, plan.start, d, &pool).unwrap();
    let m = plan
        .run(Some(initial.clone()), &[], None, &pool, |m| {
            epochs.push(m.epoch());
            Ok(())
        })
        .unwrap();
    assert_eq!(epochs, [plan.start, mid, mid.advance(0.5).unwrap()]);
    assert_eq!(m.epoch(), epochs[2]);
    assert!(m.plasma().iter().all(|p| p.valid(&plan.configuration)));

    // At midnight the just-finished step still used yesterday's spectrum
    // and Ap. The following step must use the new day for both.
    use crate::fism::{DailyHistory, DailySpectrum, Spectrum};
    let daily = |t: Epoch, flux| DailySpectrum {
        year: t.year,
        day: t.day,
        spectrum: Spectrum::new(&[flux; 105]).unwrap(),
    };
    let spectra = DailyHistory::new(vec![daily(plan.start, 1e8), daily(mid, 2e8)]).unwrap();
    plan.fism = true;
    let mut samples = Vec::new();
    plan.run_with_output(
        Some(initial),
        &[],
        Some(spectra),
        &pool,
        |m, source| -> Result<()> {
            let SolarEuv::Fism(bands) = source else {
                panic!("expected FISM")
            };
            samples.push((m.epoch(), m.drivers.ap_daily, bands[0]));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        samples,
        [
            (epochs[0], 5., 1e8),
            (epochs[1], 5., 1e8),
            (epochs[2], 9., 2e8)
        ]
    );
}

#[test]
fn every_ion_can_run_independently() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let mut d = drivers();
    d.solar_wind = None;
    let c = Configuration {
        along_field: 32,
        field_lines: 16,
        convection: Convection::None,
        dynamo: false,
        ..SMALL
    };
    let mut base = Sami3::from_reference(c, START, d, &pool).unwrap();
    // Reuse the geometry and background. Only the mask and initial plasma
    // differ in these seven independent trials.
    for j in 0..7 {
        let cfg = &mut Arc::get_mut(&mut base.grid).unwrap().config;
        cfg.set_ion_range(j + 1, j + 1).unwrap();
        let mut m = base.clone();
        for cell in &mut m.plasma {
            for s in 0..7 {
                if s != j {
                    cell.ions_cm3[s] = 0.;
                }
            }
        }
        m.pole = pole_mean(&m.grid, &m.plasma, true);
        m.step(d, SolarEuv::Euvac, 0.5, &pool)
            .unwrap_or_else(|e| panic!("ion {}: {e}", j + 1));
        assert!(m.plasma().iter().all(|p| p.valid(&m.grid.config)));
    }
}

#[test]
fn scaling_controls_and_rejected_configuration() {
    let mut hwm = crate::hwm93::Hwm93::new();
    let p = Position {
        latitude_deg: 38.,
        longitude_deg: 212.,
        altitude_km: 175.,
    };
    let base = msis::evaluate(
        Some(&mut hwm),
        &msis::Endpoint::new(START, drivers()),
        p,
        &SMALL,
    )
    .unwrap();
    let c = Configuration {
        wind_scale: 0.25,
        neutral_temperature_scale: 0.8,
        neutral_density_scale: [1.5, 2., 0.5, 0.3, 0.7, 1.2, 0.8],
        ..SMALL
    };
    let scaled = msis::evaluate(
        Some(&mut hwm),
        &msis::Endpoint::new(START, drivers()),
        p,
        &c,
    )
    .unwrap();
    assert_eq!(scaled.temperature_k, base.temperature_k * 0.8);
    assert_eq!(scaled.east_cm_s, base.east_cm_s * 0.25);
    assert_eq!(scaled.north_cm_s, base.north_cm_s * 0.25);
    for s in [0, 1, 3, 4, 5, 6] {
        let expected = base.density_cm3[s] * c.neutral_density_scale[s];
        assert!((scaled.density_cm3[s] - expected).abs() < expected * 1e-12);
    }
    let no = 0.4 * (-3700. / scaled.temperature_k).exp() * scaled.density_cm3[3]
        + 5e-7 * scaled.density_cm3[1];
    assert_eq!(scaled.density_cm3[2], 0.5 * no);
    for bad in [
        Configuration {
            active_ions: [false; 7],
            ..SMALL
        },
        Configuration {
            extra_points: usize::MAX,
            ..SMALL
        },
        Configuration {
            drift_scale: f64::NAN,
            ..SMALL
        },
        Configuration {
            neutral_density_scale: [-1.; 7],
            ..SMALL
        },
        Configuration {
            minimum_altitude_km: 120.,
            ..SMALL
        },
    ] {
        assert!(bad.validate().is_err());
    }
}

#[test]
fn igrf14_against_iaga_synthesis() {
    let mut count = 0;
    for line in include_str!("../../tests/data/igrf14.csv").lines() {
        let mut values = line.split_whitespace().map(|s| s.parse::<f64>().unwrap());
        let [year, latitude_deg, longitude_deg, altitude_km] =
            std::array::from_fn(|_| values.next().unwrap());
        let mut mag = magnetic::Magnetic::at_epoch(ModelTime::new(year).unwrap());
        let field = mag.field(Position {
            latitude_deg,
            longitude_deg,
            altitude_km,
        });
        for (i, gauss) in field.into_iter().enumerate() {
            let expected = values.next().unwrap();
            let nt = gauss * 1e5;
            // IGRF14SYN and FELDG round the WGS84 axes and radians differently.
            assert!(
                (nt - expected).abs() < 0.05,
                "IGRF-14 at {year}, {latitude_deg} deg component {i}: {nt} vs {expected} nT"
            );
            count += 1;
        }
        assert!(values.next().is_none());
    }
    assert_eq!(count, 180);
}

#[test]
fn igrf14_calendar_and_limits() {
    let t = Epoch {
        year: 2024,
        day: 184,
        utc_seconds: 0.,
    };
    assert_eq!(ModelTime::utc(t).unwrap().year, 2024.5);
    let end = Epoch {
        year: 2030,
        day: 1,
        utc_seconds: 0.,
    };
    assert_eq!(ModelTime::utc(end).unwrap().year, 2030.);
    assert!(ModelTime::utc(end.advance(0.1).unwrap()).is_err());
    assert!(weimer::tilt(Epoch {
        year: 1899,
        ..START
    })
    .is_err());
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let invalid = Sami3::from_reference(SMALL, end.advance(1.).unwrap(), drivers(), &pool);
    assert!(invalid.err().unwrap().0.contains("IGRF-14"));
}

#[test]
fn coincident_output_and_physics_events_do_not_trigger_extra_steps() {
    // The second quarter-hour of the 304 x 124 x 96 disturbed benchmark.
    let t = 1795.6075465380452;
    let utc = 1800. - t;
    let internal = 4.392453461954005;
    assert!(t + internal < 1800.);
    assert_eq!(t + bounded_step(8., utc, internal), 1800.);
    assert_eq!(t + bounded_step(internal, utc, 60.), 1800.);
    assert_eq!(bounded_step(3., utc, internal), 3.);
    assert_eq!(bounded_step(8., utc, 3.), 3.);
    assert_eq!(bounded_step(8., utc, internal - 1e-7), internal - 1e-7);
    assert_eq!(bounded_step(3., 0.125, 1.), 0.125);
    assert_eq!(Courant::NextStep.proposal(4., 4.7, 8.), 4.);
    assert_eq!(Courant::NextStep.proposal(4., 5., 8.), 4.8);
    assert_eq!(Courant::Recompute.proposal(4., 4.7, 8.), 4.7);
    for policy in [Courant::Recompute, Courant::NextStep] {
        assert_eq!(policy.proposal(4., 2.3, 8.), 2.3);
        assert_eq!(policy.proposal(8., 10., 8.), 8.);
    }
}

#[cfg(feature = "wgpu")]
#[test]
#[ignore = "requires a physical compute adapter"]
fn gpu_field_steps_track_reference_and_retries() {
    use acceleration::{Accelerator, Backend};
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let original = Sami3::from_reference(SMALL, START, drivers(), &pool).unwrap();
    for backend in [Backend::CubeCl, Backend::Wgpu] {
        if backend == Backend::CubeCl && !cfg!(feature = "gpu") {
            continue;
        }
        let mut gpu = original.clone();
        let mut cpu = original.clone();
        let mut acc = Accelerator::new(backend);
        let mut worst = [0f64; 4];
        for i in 0..4 {
            if i == 2 {
                cpu.drift_limit = 0.5;
                gpu.drift_limit = 0.5;
            }
            let g = acc
                .step(&mut gpu, drivers(), SolarEuv::Euvac, 8., &pool)
                .unwrap();
            eprintln!(
                "{backend:?} step {i}: {g:?}, actual {:?}, {:?}",
                acc.last_backend(),
                acc.notes()
            );
            assert_eq!(acc.last_backend(), backend);
            let c = cpu
                .step_with_courant(drivers(), SolarEuv::Euvac, 8., Courant::Recompute, &pool)
                .unwrap();
            assert_eq!(
                (g.seconds, g.field_solves, g.updated_potential),
                (c.seconds, c.field_solves, c.updated_potential)
            );
            if i == 2 {
                assert!(g.field_solves > 1);
            }
            for (a, b) in cpu.plasma().iter().zip(gpu.plasma()) {
                for s in 0..7 {
                    let error = |x: f64, y: f64, scale: f64| (x - y).abs() / x.abs().max(scale);
                    for (v, diff) in worst.iter_mut().zip([
                        error(a.ions_cm3[s], b.ions_cm3[s], 1e-4),
                        error(a.ion_temperature_k[s], b.ion_temperature_k[s], 1.),
                        error(a.electron_temperature_k, b.electron_temperature_k, 1.),
                        error(
                            a.parallel_velocity_cm_s[s],
                            b.parallel_velocity_cm_s[s],
                            1000.,
                        ),
                    ]) {
                        *v = v.max(diff);
                    }
                }
            }
            eprintln!("{backend:?} max scaled errors {worst:?}");
            assert!(worst.iter().all(|&x| x < 1e-3));
        }
    }
}
