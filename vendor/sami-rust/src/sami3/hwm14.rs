//! NRL HWM14 quiet model and DWM07 disturbance winds. The binary data
//! are the little-endian stream and Fortran records shipped with SAMI3.
use super::*;
use std::{
    f64::consts::{PI, TAU},
    sync::LazyLock,
};

const Q: &[u8; 193608] = include_bytes!("../../reference/sami3-3.22/hwm123114.bin");
const D: &[u8; 4848] = include_bytes!("../../reference/sami3-3.22/dwm07b104i.inp");
const GD: &[u8; 1500] = include_bytes!("../../reference/sami3-3.22/gd2qd.inp");
const RAD: f64 = PI / 180.;
fn u32_at(data: &[u8], i: usize) -> usize {
    u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize
}
fn f64_at(data: &[u8], i: usize) -> f64 {
    f64::from_le_bytes(data[i..i + 8].try_into().unwrap())
}
fn f32_at(i: usize) -> f64 {
    f32::from_le_bytes(D[i..i + 4].try_into().unwrap()) as f64
}

struct Tables {
    knots: [f64; 37],
    quiet: Vec<[f64; 800]>,
    upper: [[f64; 5]; 2],
    geo: [[f64; 3]; 61],
    disturbance: [([usize; 3], f64); 300],
    width: f64,
}
static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let header = |buf: &[u8], start: usize, n: usize| {
        (0..n)
            .map(|i| u32_at(buf, start + 4 * i))
            .collect::<Vec<_>>()
    };
    assert_eq!(header(Q, 0, 8), [800, 2, 4, 3, 8, 9, 33, 3]);
    assert_eq!(header(GD, 4, 3), [8, 4, 61]);
    assert_eq!(header(D, 4, 3), [300, 3, 10]);
    Tables {
        knots: std::array::from_fn(|i| f64_at(Q, 32 + i * 8)),
        quiet: (0..30)
            .map(|level| {
                let offset = 328 + level * 6440;
                assert_eq!(header(Q, offset, 10), [2, 8, 2, 2, 8, 3, 2, 8, 0, 800]);
                std::array::from_fn(|i| f64_at(Q, offset + 40 + i * 8))
            })
            .collect(),
        upper: std::array::from_fn(|j| {
            std::array::from_fn(|i| f64_at(Q, Q.len() - 80 + 8 * (j * 5 + i)))
        }),
        geo: std::array::from_fn(|i| std::array::from_fn(|j| f64_at(GD, 32 + 8 * (i + j * 61)))),
        disturbance: std::array::from_fn(|i| {
            (
                std::array::from_fn(|j| u32_at(D, 24 + 4 * (3 * i + j))),
                f32_at(3632 + i * 4),
            )
        }),
        width: f32_at(4840),
    }
});

// ALFBASIS normalized associated Legendre functions and vector harmonics.
type Matrix = [[f64; 5]; 11];
struct Basis {
    p: Matrix,
    v: Matrix,
    w: Matrix,
}
impl Basis {
    fn new(lat: f64, degree: usize, order: usize) -> Self {
        let (y, x) = ((90. - lat) * RAD).sin_cos();
        let [mut p, mut v, mut w] = [[[0.; 5]; 11]; 3];
        p[0][0] = std::f64::consts::FRAC_1_SQRT_2;
        for j in 1..=order {
            let m = j as f64;
            w[j][j] = ((2. * m + 1.) / (2. * m * m * (m + 1.))).sqrt() * p[j - 1][j - 1];
            p[j][j] = y * (m * (m + 1.)).sqrt() * w[j][j];
            for i in j + 1..=degree {
                let n = i as f64;
                let a = ((2. * n - 1.) * (2. * n + 1.) * (n - 1.) / ((n - m) * (n + m) * (n + 1.)))
                    .sqrt();
                let b = ((2. * n + 1.) * (n + m - 1.) * (n - m - 1.) * (n - 2.) * (n - 1.)
                    / ((n - m) * (n + m) * (2. * n - 3.) * n * (n + 1.)))
                    .sqrt();
                let d = ((n - m) * (n + m) * (2. * n + 1.) * (n - 1.) / ((2. * n - 1.) * (n + 1.)))
                    .sqrt();
                w[i][j] = a * x * w[i - 1][j] - b * w[i - 2][j];
                p[i][j] = y * (n * (n + 1.)).sqrt() * w[i][j];
                v[i][j] = n * x * w[i][j] - d * w[i - 1][j];
            }
            for row in &mut w[j..=degree] {
                row[j] *= m;
            }
            v[j][j] = x * w[j][j];
        }
        for i in 1..=degree {
            let n = i as f64;
            p[i][0] = ((2. * n - 1.) * (2. * n + 1.)).sqrt() / n * x * p[i - 1][0];
            if i > 1 {
                p[i][0] -=
                    ((2. * n + 1.) * (n - 1.).powi(2) / (2. * n - 3.)).sqrt() / n * p[i - 2][0];
            }
            v[i][0] = -p[i][1];
        }
        Self { p, v, w }
    }

    // GD2QD. The two gradients rotate magnetic wind components into
    // geographic north/east without a division at either geographic pole.
    fn magnetic(&self, lon: f64) -> (f64, f64, [[f64; 2]; 2]) {
        let mut xyz = [[0.; 3]; 3];
        let mut coeff = TABLES.geo.iter();
        let mut term = |sh: f64, dt: f64, dp: f64| {
            let c = coeff.next().unwrap();
            for (axis, &k) in xyz.iter_mut().zip(c) {
                axis[0] += k * sh;
                axis[1] += k * dt;
                axis[2] += k * dp;
            }
        };
        for m in 0..=4 {
            let (s, c) = (m as f64 * lon * RAD).sin_cos();
            for n in m..=8 {
                let norm = ((n * (n + 1)) as f64).sqrt();
                let (p, v, w) = (self.p[n][m], self.v[n][m] * norm, self.w[n][m] * norm);
                term(p * c, v * c, -w * s);
                if m > 0 {
                    term(p * s, v * s, w * c);
                }
            }
        }
        let [[x, xt, xp], [y, yt, yp], [z, zt, zp]] = xyz;
        let qlon = y.atan2(x);
        let (s, c) = qlon.sin_cos();
        let r = x * c + y * s;
        let transform = |a: f64, b: f64, h: f64| [b * c - a * s, -h * r + (a * c + b * s) * z];
        (
            z.atan2(r) / RAD,
            qlon / RAD,
            [transform(xp, yp, zp), transform(xt, yt, zt)],
        )
    }
}

// Cubic vertical interpolation with HWM's two exponential top levels.
fn vertical(z: f64) -> (usize, [f64; 4]) {
    let t = &*TABLES;
    let knots = &t.knots;
    let iz = knots.partition_point(|&v| v <= z).saturating_sub(4).min(26);
    let spline = |start: usize| {
        let mut b = [0.; 4];
        for (j, x) in b.iter_mut().enumerate() {
            let i = start + j;
            *x = f64::from(z >= knots[i] && z < knots[i + 1]);
        }
        for d in 1..4 {
            for j in 0..4 - d {
                let i = start + j;
                let a = if b[j] == 0. {
                    0.
                } else {
                    (z - knots[i]) * b[j] / (knots[i + d] - knots[i])
                };
                let v = if b[j + 1] == 0. {
                    0.
                } else {
                    (knots[i + d + 1] - z) * b[j + 1] / (knots[i + d + 1] - knots[i + 1])
                };
                b[j] = a + v;
            }
        }
        b[0]
    };
    let mut w = std::array::from_fn(|i| spline(iz + i));
    if iz == 26 {
        let top = if z > knots[31] {
            [0., 0., 0., (-(z - knots[31]) / 60.).exp(), 1.]
        } else {
            [w[2], w[3], spline(30), 0., 0.]
        };
        for j in 0..2 {
            w[j + 2] = top.iter().zip(t.upper[j]).map(|(a, b)| a * b).sum();
        }
    }
    (iz, w)
}

fn quiet(t: Epoch, pos: Position, b: &Basis) -> [f64; 2] {
    let (level, w) = vertical(pos.altitude_km);
    let theta = (90. - pos.latitude_deg) * RAD;
    let season = (t.day as f64 + t.utc_seconds / 86400.) * TAU / 365.25;
    let hours = (t.utc_seconds / 3600. + pos.longitude_deg / 15. + 48.) % 24.;
    let mut index = 0;
    // Combine adjacent levels before applying the parity transform.
    let mut next = || {
        let i = index;
        index += 1;
        w.iter()
            .enumerate()
            .map(|(j, &a)| a * TABLES.quiet[level + j][i])
            .sum::<f64>()
    };
    let mut north = 0.;
    let mut east = 0.;
    for k in 0..=2 {
        let (s, c) = (season * k as f64).sin_cos();
        for n in 1..=8 {
            let a = (n as f64 * theta).sin();
            if k == 0 {
                east -= a * next();
                north -= a * next();
            } else {
                east += a * (-c * next() + s * next());
                north += a * (-c * next() + s * next());
            }
        }
    }
    for (max_m, angle) in [(2, pos.longitude_deg * RAD), (3, hours * TAU / 24.)] {
        for m in 1..=max_m {
            let (s, c) = (angle * m as f64).sin_cos();
            for k in 0..=2 {
                let (ss, cs) = (season * k as f64).sin_cos();
                for n in m..=8 {
                    let (v, h) = (b.v[n][m], b.w[n][m]);
                    for &factor in &[cs, ss][..if k == 0 { 1 } else { 2 }] {
                        let [a, d, e, f] = std::array::from_fn(|_| next());
                        east += factor * (-v * c * a + v * s * d - h * s * e - h * c * f);
                        north += factor * (-v * c * e + v * s * f + h * s * a + h * c * d);
                    }
                }
            }
        }
    }
    debug_assert_eq!(index, 800);
    [north, east]
}

fn kp_and_spline(ap: f64) -> (f64, [f64; 3]) {
    let grid = [
        0., 2., 3., 4., 5., 6., 7., 9., 12., 15., 18., 22., 27., 32., 39., 48., 56., 67., 80., 94.,
        111., 132., 154., 179., 207., 236., 300., 400.,
    ];
    let i = grid.partition_point(|&a| a < ap).clamp(1, 27);
    let kp = (((i - 1) as f64 + (ap - grid[i - 1]) / (grid[i] - grid[i - 1])) / 3.).clamp(0., 8.);
    let knots = [-10., -8., 0., 2., 5., 8., 18., 20.];
    let mut b: [f64; 7] = std::array::from_fn(|i| f64::from(kp >= knots[i] && kp < knots[i + 1]));
    for j in 2..=3 {
        for i in 0..8 - j {
            b[i] = b[i] * (kp - knots[i]) / (knots[i + j - 1] - knots[i])
                + b[i + 1] * (knots[i + j] - kp) / (knots[i + j] - knots[i + 1]);
        }
    }
    (kp, [b[0] + b[1], b[2], b[3] + b[4]])
}

fn disturbance(t: Epoch, ap: f64, pos: Position, b: &Basis) -> [f64; 2] {
    let (lat, lon, rotate) = b.magnetic(pos.longitude_deg);
    let ut = t.utc_seconds / 3600.;
    let sun_lat = -(((t.day as f64 + ut / 24. - 80.) * RAD).sin() * 0.39781868).asin() / RAD;
    let sun_lon = Basis::new(sun_lat, 8, 4).magnetic(-ut * 15.).1;
    let mlt = (lon - sun_lon) * RAD;
    let (kp, terms) = kp_and_spline(ap);
    let (s, c) = mlt.sin_cos();
    let boundary =
        65.7633 - 4.60256 * c - 3.53915 * s + kp * (-1.99971 - 0.752193 * c + 0.972388 * s);
    let weight = 1. / (1. + (-(lat.abs() - boundary) / TABLES.width).exp());
    let basis = Basis::new(lat, 10, 3);
    let mut harmonics = [[0.; 2]; 128];
    let mut j = 0;
    for n in 1..=10 {
        for m in 0..=n.min(3) {
            let (s, c) = (mlt * m as f64).sin_cos();
            let (v, w) = (basis.v[n][m], basis.w[n][m]);
            if m == 0 {
                harmonics[j] = [-v, -w];
                harmonics[j + 1] = [w, -v];
                j += 2;
            } else {
                harmonics[j..j + 4].copy_from_slice(&[
                    [-v * c, -w * s],
                    [v * s, -w * c],
                    [w * s, -v * c],
                    [w * c, v * s],
                ]);
                j += 4;
            }
        }
    }
    let mut wind = [0.; 2];
    for &([h, k, l], a) in &TABLES.disturbance {
        let basis = if h == 999 { [1.; 2] } else { harmonics[h] };
        let scale = a * if k == 999 { 1. } else { terms[k] } * if l == 999 { 1. } else { weight };
        for i in 0..2 {
            wind[i] += basis[i] * scale;
        }
    }
    let decay = 1. + (-(pos.altitude_km - 125.) / TABLES.width).exp();
    rotate.map(|[a, b]| (a * wind[0] + b * wind[1]) / decay)
}

/// Northward and eastward components in m/s. SAMI supplies daily Ap
/// for both activity slots of the legacy HWM14 interface.
pub(super) fn evaluate(t: Epoch, ap: f64, pos: Position) -> [f64; 2] {
    let b = Basis::new(pos.latitude_deg, 8, 4);
    let [qn, qe] = quiet(t, pos, &b);
    let [dn, de] = disturbance(t, ap, pos, &b);
    [qn + dn, qe + de]
}

#[test]
fn original_hwm14() {
    let mut worst = 0_f64;
    for line in include_str!("../../tests/data/hwm14.csv").lines() {
        let r: Vec<f64> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let t = Epoch {
            year: 2010,
            day: r[0] as u32,
            utc_seconds: r[1],
        };
        let p = Position {
            latitude_deg: r[2],
            longitude_deg: r[3],
            altitude_km: r[4],
        };
        for (actual, reference) in evaluate(t, r[5], p).iter().zip(&r[6..]) {
            worst = worst.max((actual - reference).abs());
            assert!((actual - reference).abs() < 0.001, "{line} got {actual}");
        }
    }
    eprintln!("HWM14 maximum absolute difference {worst} m/s");
}
