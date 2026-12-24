//! Check the actual TRANSPRT column at successive times against the archive.
//! Start each solve at the recorded input to separate a local numerical
//! difference from amplification over many coupled integration steps.
use super::{column::*, field, Configuration};
use std::{
    fs::File,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::PathBuf,
};

fn values(src: &mut impl Read, dest: &mut [f64]) {
    for x in dest {
        let mut bytes = [0; 8];
        src.read_exact(&mut bytes).unwrap();
        *x = f64::from_le_bytes(bytes);
        assert!(x.is_finite());
    }
}

fn load(src: &mut impl Read, k: &mut Column, n: usize, fields: &[(usize, usize)]) {
    for &(key, count) in fields {
        let start = k.o[key];
        values(src, &mut k.m[start..start + count * n]);
    }
}

#[test]
fn replay_field_line() {
    let trace = std::env::var_os("SAMI3_LINE_TRACE");
    let fixture = trace.is_none();
    let path = trace.map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/sami3_line.bin")
    });
    let mut src = BufReader::new(File::open(path).unwrap());
    let mut output = std::env::var_os("SAMI3_LINE_METRICS")
        .map(|file| BufWriter::new(File::create_new(file).unwrap()));
    if let Some(w) = &mut output {
        writeln!(w,"step,start_seconds,dt,field,count,reference_rms,rmse,normalized_rmse,max_abs_error,z,altitude_km,worst_rust,worst_fortran").unwrap();
    }
    let mut header = [0.; 5];
    values(&mut src, &mut header);
    let [magic, nz, shell, longitude, day] = header;
    assert_eq!(magic, 20261220.);
    if fixture {
        assert_eq!([nz, shell, longitude, day], [304., 56., 48., 134.]);
    }
    assert!(matches!(nz, 40. | 64. | 304.));
    let n = nz as usize;
    let c = Configuration {
        along_field: n,
        ..Configuration::REFERENCE
    };
    let mut k = field::configured_column(Column::solver(n), c, 0., day as u32);
    values(&mut src, &mut k.m[FLUX_EUVAC..FLUX_EUVAC + 37]);
    let bands = k.bands();
    load(
        &mut src,
        &mut k,
        n,
        &[
            (DS, 1),
            (D2S, 1),
            (D22S, 1),
            (DELS, 1),
            (BRS, 1),
            (PS, 1),
            (BLATS, 1),
            (ALTS, 1),
            (COSCHICRIT, 1),
            (GLATS, 1),
            (GLONS, 1),
            (BMS, 1),
            (DVEC, 9),
        ],
    );
    let mut glow = Column::new(n, 1, 1);
    glow.m[ARG] = 1.;
    glow.m[glow.o[ALTS]..][..n].copy_from_slice(&k.m[k.o[ALTS]..][..n]);
    let night = field::nightglow_line(&mut glow, n);
    let mut expected = vec![0.; n];
    let mut steps = 0;
    let mut previous = 0.;
    let mut worst = 0_f64;
    // The compact fixture spans the first solve, 15 minutes, two intermediate steps and 30 minutes.
    let saved_steps = [1., 172., 196., 213., 400.];
    let ions = ["H+", "O+", "NO+", "O2+", "He+", "N2+", "N+"];
    while !src.fill_buf().unwrap().is_empty() {
        let mut time = [0.; 3];
        values(&mut src, &mut time);
        let [step, seconds, dt] = time;
        assert!(dt > 0. && step > previous);
        if fixture {
            assert_eq!(Some(&step), saved_steps.get(steps));
        }
        k.m[DT] = dt;
        load(
            &mut src,
            &mut k,
            n,
            &[
                (DENN, 7),
                (TN, 1),
                (U, 1),
                (V, 1),
                (W, 1),
                (TPN, 1),
                (TPS, 1),
                (VEXBP, 1),
                (CX, 1),
                (DENI, 7),
                (TI, 7),
                (VSI, 7),
                (TE, 1),
            ],
        );
        k.transprt(1., 1., night, &bands, true, false, field::Rates::Direct);
        assert_eq!(k.m[ARG + 15], 0.);
        for (name, key, count) in [
            ("density", DENI, 7),
            ("Ti", TI, 7),
            ("vsi", VSI, 7),
            ("Te", TE, 1),
        ] {
            for (j, ion) in ions.iter().take(count).enumerate() {
                let label = if count == 1 {
                    name.to_string()
                } else {
                    format!("{name}_{ion}")
                };
                values(&mut src, &mut expected);
                let actual = &k.m[k.o[key] + j * n..][..n];
                let (mut power, mut error, mut high, mut index) = (0., 0., 0., 0);
                for (i, (&x, &y)) in actual.iter().zip(&expected).enumerate() {
                    assert!(x.is_finite());
                    let d = (x - y).abs();
                    if d > high {
                        high = d;
                        index = i;
                    }
                    power += y * y;
                    error += d * d;
                }
                let rms = (power / nz).sqrt();
                let rmse = (error / nz).sqrt();
                let relative = if rms == 0. && rmse == 0. {
                    0.
                } else {
                    rmse / rms
                };
                if let Some(w) = &mut output {
                    writeln!(w,"{step},{seconds},{dt},{label},{n},{rms},{rmse},{relative},{high},{index},{},{},{}",
                        k.m[k.o[ALTS]+index],actual[index],expected[index]).unwrap();
                }
                assert!(relative.is_finite(), "{label} at step {step}");
                worst = worst.max(relative);
            }
        }
        previous = step;
        steps += 1;
    }
    if let Some(mut w) = output {
        w.flush().unwrap();
    }
    assert!(steps > 0);
    if fixture {
        assert_eq!(steps, saved_steps.len());
    }
    println!("shell {shell} longitude {longitude}, {steps} solves of {n} cells, largest relative RMS error {worst:e}");
    assert!(worst < 1e-8, "single-step TRANSPRT comparison failed");
}
