//! NRLMSIS 2.1, default SAMI3 switches and the six atmospheric species
//! used by GTD8D. Transcribed from msis2.f90 and gtd8d.F90. The SAMI
//! nitric oxide closure and horizontal winds are applied after MSISCALC.
use super::*;
use crate::hwm93::Hwm93;
use std::{f64::consts::PI, sync::LazyLock};

const KB: f64 = 1.380649e-23;
const UNIT: f64 = 1. / 6.02214076e26;
const MEAN: f64 = 28.96546 * UNIT;
const G: f64 = 9.80665 / KB * 1000.;
const B: f64 = 122.5;
const NODES: [f64; 30] = [
    -15., -10., -5., 0., 5., 10., 15., 20., 25., 30., 35., 40., 45., 50., 55., 60., 65., 70., 75.,
    80., 85., 92.5, 102.5, 112.5, 122.5, 132.5, 142.5, 152.5, 162.5, 172.5,
];
const O_NODES: [f64; 14] = [
    35., 40., 45., 50., 55., 60., 65., 70., 75., 80., 85., 92.5, 102.5, 112.5,
];
const MISSING: f64 = 9.999e-37;
const DATA: &[u8; 131 * 512 * 8] = include_bytes!("../../reference/sami3-3.22/msis20.inp");
// Each row contains a linear fit followed by solar, Ap and UT parameters.
struct Row {
    beta: [f64; 512],
    linear: Vec<(usize, f64)>,
}
static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
    DATA.chunks_exact(512 * 8)
        .map(|bytes| {
            let beta: [f64; 512] = std::array::from_fn(|i| {
                f64::from_le_bytes(bytes[8 * i..][..8].try_into().unwrap())
            });
            let linear = beta[..384]
                .iter()
                .copied()
                .enumerate()
                .filter(|&(_, v)| v != 0.)
                .collect();
            Row { beta, linear }
        })
        .collect()
});

// Only latitude and local time vary between cells at a neutral endpoint.
struct Activity {
    delta: f64,
    seasonal: f64,
    diurnal: f64,
    ut_cos: f64,
    year_cos: f64,
    ut_offset: f64,
}

pub(super) struct Endpoint {
    t: Epoch,
    d: Drivers,
    season: [(f64, f64); 2],
    solar: [f64; 5],
    declination: (f64, f64),
    equation: f64,
    activity: Vec<Activity>,
}
impl Endpoint {
    pub(super) fn new(t: Epoch, d: Drivers) -> Self {
        let day = t.day as f64 + t.utc_seconds / 86400.;
        let year = 2. * PI / 365. * day;
        let ut = PI / 12. * t.utc_seconds / 3600.;
        let da = d.f107_mean - 150.;
        let df = d.f107_previous_day - d.f107_mean;
        let ap = d.ap_daily - 4.;
        let te = day + 0.9369;
        let dec = (23.256 * (0.017203534 * (te - 82.242)).sin()
            + 0.381 * (0.034407068 * (te - 44.855)).sin()
            + 0.167 * (0.051610602 * (te - 23.355)).sin()
            - 0.013 * (0.068814136 * (te + 11.97)).sin()
            + 0.011 * (0.103221204 * (te - 10.410)).sin()
            + 0.339137)
            .to_radians();
        let tf = te - 0.5;
        let eq = -7.38 * (0.017203534 * (tf - 4.)).sin() - 9.87 * (0.034407068 * (tf + 9.)).sin()
            + 0.27 * (0.051610602 * (tf - 53.)).sin()
            - 0.2 * (0.068814136 * (tf - 17.)).cos();
        let activity = ROWS
            .iter()
            .map(|row| {
                let p = &row.beta[389..];
                let q = &row.beta[443..];
                Activity {
                    delta: if p[1] == 0. {
                        0.
                    } else {
                        ap + (p[0] - 1.) * (ap + ((-ap * p[1]).exp() - 1.) / p[1])
                    },
                    seasonal: (year - p[8]).cos(),
                    diurnal: (ut - p[25]).cos(),
                    ut_cos: (ut - q[0]).cos(),
                    year_cos: (year - q[1]).cos(),
                    ut_offset: ut - q[2],
                }
            })
            .collect();
        Self {
            t,
            d,
            season: [year.sin_cos(), (2. * year).sin_cos()],
            solar: [da, da * da, df, df * df, df * da],
            declination: (dec.sin(), dec.cos()),
            equation: eq.to_radians() / 4.,
            activity,
        }
    }
}
struct Basis<'a> {
    f: [f64; 384],
    p: [[f64; 7]; 4],
    activity: &'a [Activity],
    lst: f64,
    lon: f64,
}
impl<'a> Basis<'a> {
    fn new(endpoint: &'a Endpoint, point: Position) -> Self {
        let t = endpoint.t;
        let lon = point.longitude_deg.to_radians();
        let lst_h = (t.utc_seconds / 3600. + point.longitude_deg / 15. + 24.) % 24.;
        let lst = PI / 12. * lst_h;
        let (s, c) = point.latitude_deg.to_radians().sin_cos();
        let mut p = [[0.; 7]; 4];
        p[0][0] = 1.;
        for m in 0..=3 {
            if m > 0 {
                p[m][m] = (2 * m - 1) as f64 * c * p[m - 1][m - 1];
            }
            p[m][m + 1] = (2 * m + 1) as f64 * s * p[m][m];
            for n in m + 2..=6 {
                p[m][n] = ((2 * n - 1) as f64 * s * p[m][n - 1] - (n + m - 1) as f64 * p[m][n - 2])
                    / (n - m) as f64;
            }
        }
        let mut f = [0.; 384];
        f[..7].copy_from_slice(&p[0]);
        let mut i = 7;
        let season = endpoint.season;
        for (sin, cos) in season {
            for v in p[0] {
                f[i] = v * cos;
                f[i + 1] = v * sin;
                i += 2;
            }
        }
        for (angle, limit) in [(lst, 3), (lon, 2)] {
            for m in 1..=limit {
                let (a, b) = (angle * m as f64).sin_cos();
                for &v in &p[m][m..] {
                    f[i] = v * b;
                    f[i + 1] = v * a;
                    i += 2;
                }
                for (sin, cos) in season {
                    for &v in &p[m][m..] {
                        f[i..i + 4].copy_from_slice(&[
                            v * b * cos,
                            v * a * cos,
                            v * b * sin,
                            v * a * sin,
                        ]);
                        i += 4;
                    }
                }
            }
        }
        debug_assert_eq!(i, 295);
        let da = endpoint.solar[0];
        f[295..300].copy_from_slice(&endpoint.solar);
        let (sin_dec, cos_dec) = endpoint.declination;
        let phi = PI / 12. * (lst_h - 12.) + endpoint.equation;
        let z = (s * sin_dec + c * cos_dec * phi.cos())
            .clamp(-1., 1.)
            .acos()
            .to_degrees();
        f[300] = -0.5 * ((z - 98.) / 6.).tanh();
        f[301] = -0.5 * ((z - 101.5) / 20.).tanh();
        for (i, v) in [
            f[300],
            f[301],
            p[0][2],
            p[0][4],
            season[0].1,
            season[0].0,
            season[1].1,
            season[1].0,
        ]
        .into_iter()
        .enumerate()
        {
            f[302 + i] = da * v;
        }
        Self {
            f,
            p,
            activity: &endpoint.activity,
            lst,
            lon,
        }
    }
    fn linear(&self, row: usize) -> f64 {
        ROWS[row].linear.iter().map(|&(i, v)| v * self.f[i]).sum()
    }
    fn solar(&self, row: usize, factor: f64) -> f64 {
        let p = &ROWS[row].beta;
        let df = (p[297] * self.f[297] + p[298] * self.f[298]) * factor;
        let a = p[384] * self.f[295] + df;
        let b = p[385] * self.f[295] + df;
        let c = p[386] * self.f[295];
        let mut value = 0.;
        for i in [9, 10, 13, 14, 17, 18] {
            value += p[i] * self.f[i] * a;
        }
        for &(i, v) in &ROWS[row].linear {
            if (35..245).contains(&i) {
                value += v * self.f[i] * if i < 185 { b } else { c };
            }
        }
        value
    }
    fn geomag(&self, row: usize) -> f64 {
        let p = &ROWS[row].beta[389..];
        if p[1] == 0. {
            return 0.;
        }
        let activity = &self.activity[row];
        let term = |i: usize, m: usize, n: usize| {
            p[i] * self.p[m][n] + p[i + 1] * self.p[m][n + 2] + p[i + 2] * self.p[m][n + 4]
        };
        let y = activity.seasonal;
        (term(2, 0, 0)
            + term(5, 0, 1) * y
            + term(9, 1, 1) * (self.lst - p[12]).cos()
            + (1. + p[13] * self.p[0][1]) * term(14, 1, 2) * (self.lon - p[17]).cos()
            + term(18, 1, 1) * (self.lon - p[21]).cos() * y
            + term(22, 0, 1) * activity.diurnal)
            * activity.delta
    }
    fn ut_term(&self, row: usize) -> f64 {
        let p = &ROWS[row].beta[443..];
        let [x, _, y, _, z] = self.p[0][1..=5].try_into().unwrap();
        let activity = &self.activity[row];
        activity.ut_cos
            * (1. + p[3] * x * activity.year_cos)
            * (1. + p[4] * self.f[295])
            * (1. + p[5] * x)
            * (p[6] * x + p[7] * y + p[8] * z)
            + (activity.ut_offset + 2. * self.lon).cos()
                * (p[9] * self.p[2][3] + p[10] * self.p[2][5])
                * (1. + p[11] * self.f[295])
    }
}

fn geopotential(p: Position) -> f64 {
    let a = 6378137_f64;
    let f = 1. / 298.257223563;
    let w2 = 7.292115e-5_f64.powi(2);
    let gm = 398600.4418e9;
    let e2: f64 = 2. * f - f * f;
    let el = a * e2.sqrt();
    let ep = e2.sqrt() / (1. - f);
    let q = |x: f64| ((1. + 3. / (x * x)) * x.atan() - 3. / x) / 2.;
    let u0 = -gm * ep.atan() / el - w2 * a * a / 3.;
    let h = p.altitude_km * 1000.;
    let s = p.latitude_deg.to_radians().sin().powi(2);
    let v = a / (1. - e2 * s).sqrt();
    let x2 = (v + h).powi(2) * (1. - s);
    let z2 = (v * (1. - e2) + h).powi(2) * s;
    let r = x2 + z2 - el * el;
    let u2 = r / 2. + (r * r / 4. + el * el * z2).sqrt();
    let eu = el / u2.sqrt();
    let u = -gm / el * eu.atan() - w2 * (a * a * q(eu) * (z2 / u2 - 1. / 3.) / q(ep)) / 2.;
    let centrifugal = if x2 <= 4e14 {
        x2
    } else {
        1.44e14 * ((x2 - 4e14) / 1.44e14).tanh() + 4e14
    };
    (u - w2 / 2. * centrifugal - u0) / 9.80665 / 1000.
}
fn dilog(x: f64) -> f64 {
    let series = |x: f64| {
        let xx = x * x;
        (4. * xx * (23. / 16. + x / 36. + xx / 576. + xx * x / 3600.)
            + 4. * x
            + 3. * (1. - xx) * (1. - x).ln())
            / (1. + 4. * x + xx)
    };
    if x > 0.5 {
        PI * PI / 6. - x.ln() * (1. - x).ln() - series(1. - x)
    } else {
        series(x)
    }
}
// Nonzero B-spline weights of orders four through six, ending at span i.
struct Spline {
    i: usize,
    weights: [[f64; 6]; 3],
}
impl Spline {
    fn new(z: f64, nodes: &[f64], order: usize) -> Self {
        let i = nodes.partition_point(|&x| x <= z) - 1;
        let mut weights = [[0.; 6]; 3];
        let mut b = [0.; 6];
        b[5] = 1.;
        for k in 2..=order {
            for l in 6 - k..=5 {
                let j = i + l - 5;
                let w = |j: usize| (z - nodes[j]) / (nodes[j + k - 1] - nodes[j]);
                b[l] = w(j) * b[l]
                    + if l < 5 {
                        (1. - w(j + 1)) * b[l + 1]
                    } else {
                        0.
                    };
            }
            if k >= 4 {
                weights[k - 4] = b;
            }
        }
        Self { i, weights }
    }
    fn value(&self, cf: &[f64], k: usize) -> f64 {
        dot(&cf[self.i + 1 - k..=self.i], &self.weights[k - 4][6 - k..])
    }
}
fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

struct Profile {
    cf: [f64; 24],
    beta: [f64; 24],
    gamma: [f64; 24],
    tex: f64,
    tb: f64,
    sigma: f64,
    b: f64,
    cvs: f64,
    cws: f64,
    cvb: f64,
    cwb: f64,
    ta: f64,
    tf: f64,
    dl_a: f64,
    va: f64,
    wa: f64,
    vf: f64,
    v0: f64,
}
impl Profile {
    fn new(g: &Basis) -> Self {
        let mut cf: [f64; 24] = std::array::from_fn(|i| {
            let p = &ROWS[i].beta;
            let mut v = g.linear(i);
            if i == 23 || p[384..387].iter().any(|&x| x != 0.) {
                v += g.solar(i, 1. / p[0]);
            }
            if i >= 21 {
                v += g.geomag(i)
            }
            if i == 23 {
                v += g.ut_term(i)
            }
            v
        });
        let (tb, tg, tex) = (cf[21], cf[22], cf[23]);
        let sigma = tg / (tex - tb);
        let a = 1. / tb;
        let d = -tg / (tb * tb);
        let e = -d * (sigma + 2. * tg / tb);
        cf[21] = a - 10. * d + 100. / 3. * e;
        cf[22] = a - 50. / 3. * e;
        cf[23] = a + 10. * d + 100. / 3. * e;
        let tf = 1. / dot(&cf[14..], &[1. / 6., 2. / 3., 1. / 6.]);
        let ta = 1.
            / dot(
                &cf[17..],
                &[0.257142857142857, 0.653968253968254, 0.088888888888889],
            );
        let dl_a = -dot(
            &cf[17..],
            &[-0.102857142857, 0.0495238095238, 0.053333333333],
        ) * ta;
        let mut beta = [0.; 24];
        let mut gamma = [0.; 24];
        let (mut v, mut w) = (0., 0.);
        for i in 0..24 {
            v += cf[i] * ((NODES[i + 4] - NODES[i]) / 4.);
            w += v * ((NODES[i + 5] - NODES[i]) / 5.);
            beta[i] = v;
            gamma[i] = w;
        }
        let b = 1. - tb / tex;
        let s5 = [1. / 24., 11. / 24., 11. / 24., 1. / 24.];
        let cvs = -dot(&beta[20..], &s5);
        let cws = -dot(
            &gamma[19..],
            &[
                0.008771929824561,
                0.216228070175439,
                0.55,
                0.216666666666667,
                0.008333333333333,
            ],
        );
        let cvb = -(1. - b).ln() / (sigma * tex);
        let cwb = -dilog(b) / (sigma * sigma * tex);
        let vf = dot(&beta[13..], &s5) + cvs;
        let va = dot(
            &beta[16..],
            &[
                0.085714285714286,
                0.587590187590188,
                0.313020313020313,
                0.013675213675214,
            ],
        ) + cvs;
        let wa = dot(
            &gamma[15..],
            &[
                0.023376623376623,
                0.378732378732379,
                0.500743700743701,
                0.095538448479625,
                0.001608848667672,
            ],
        ) + cvs * (85. - B)
            + cws;
        let v0 = dot(&beta, &s5[1..]) + cvs;
        Self {
            cf,
            beta,
            gamma,
            tex,
            tb,
            sigma,
            b,
            cvs,
            cws,
            cvb,
            cwb,
            ta,
            tf,
            dl_a,
            va,
            wa,
            vf,
            v0,
        }
    }
    fn state(&self, z: f64) -> [f64; 3] {
        let dz = z - B;
        if z < B {
            let s = Spline::new(z, &NODES, 6);
            return [
                1. / s.value(&self.cf, 4),
                s.value(&self.beta, 5) + self.cvs,
                s.value(&self.gamma, 6) + self.cvs * dz + self.cws,
            ];
        }
        let e = (-self.sigma * dz).exp();
        let t = self.tex - (self.tex - self.tb) * e;
        let v = (dz + (t / self.tex).ln() / self.sigma) / self.tex + self.cvb;
        let w = (0.5 * dz * dz + dilog(self.b * e) / (self.sigma * self.sigma)) / self.tex
            + self.cvb * dz
            + self.cwb;
        [t, v, w]
    }
    fn log_total(&self, t: f64, v: f64) -> f64 {
        11.515614 - MEAN * G * (v - self.v0) - (KB * t).ln()
    }
}

// Starting row of each ten-parameter (oxygen: eighteen-parameter) set
// in the original binary stream. Ar and anomalous O are not SAMI inputs.
const N2: usize = 25;
const O2: usize = 35;
const O: usize = 45;
const HE: usize = 63;
const H: usize = 73;
const N: usize = 93;
fn hr(z: f64) -> f64 {
    0.5 * (1. + ((z - 100.) / 30.).tanh())
}
fn density(g: &Basis, p: &Profile, row: usize, z: f64, [t, v, w]: [f64; 3]) -> f64 {
    let (amu, mixing) = match row {
        N2 => (28.0134, 0.780848_f64),
        O2 => (31.9988, 0.209390),
        O => (31.9988 / 2., 0.),
        HE => (4., 0.0000052),
        H => (1., 0.),
        N => (28.0134 / 2., 0.),
        _ => unreachable!(),
    };
    if row == N && z < 90. {
        return MISSING;
    }
    let val = |i: usize| ROWS[row + i].beta[0];
    let mut r = if row == N2 { 0. } else { g.linear(row + 7) };
    if matches!(row, O | H | HE) {
        r += g.solar(row + 7, if row == HE { 1. } else { 0. });
    }
    if matches!(row, O | H | HE | O2) {
        r += g.geomag(row + 7);
    }
    if matches!(row, O | H | HE) {
        r += g.ut_term(row + 7);
    }
    let c = match row {
        H | O => g.linear(row + 4),
        N => val(4),
        _ => 0.,
    };
    let zc = if row == H { g.linear(row + 5) } else { val(5) };
    let chem = |h: f64| {
        if mixing > 0. {
            0.
        } else {
            c * (-(h - zc) / val(6)).exp()
        }
    };
    let rr = |h: f64| ((h - val(8)) / (hr(h) * val(9))).tanh();
    let correction = -chem(z) + r * (1. + rr(z));
    if mixing > 0. && z < 70. {
        return (p.log_total(t, v) + mixing.ln() + correction).exp() * 1e-6;
    }
    let mid = if row == N2 { g.linear(row + 1) } else { val(1) };
    let knots = [
        mid - 2. * val(2),
        mid - val(2),
        mid,
        mid + val(3),
        mid + 2. * val(3),
    ];
    // The order-six spline needs five nodes below each evaluation point.
    if !knots[0].is_finite() || knots[0] < NODES[5] {
        return f64::NAN;
    }
    let mass = amu * UNIT;
    let half = (MEAN + mass) * 0.5;
    let delta = 1_f64.tanh() * (mass - MEAN) * 0.5;
    let masses = [MEAN, half - delta, half, half + delta, mass];
    let slopes: [f64; 4] =
        std::array::from_fn(|i| (masses[i + 1] - masses[i]) / (knots[i + 1] - knots[i]));
    let mut x = [0.; 5];
    let mut sum = 0.;
    let mut prev = 0.;
    for i in 0..5 {
        let next = if i == 4 { 0. } else { slopes[i] };
        sum -= p.state(knots[i])[2] * (next - prev);
        x[i] = sum;
        prev = next;
    }
    let integral = |h: f64, v: f64, w: f64, reference: bool| {
        if h <= knots[0] {
            return (MEAN, MEAN * v - if reference { x[4] } else { 0. });
        }
        if h >= knots[4] {
            return (mass, mass * v - x[4]);
        }
        let i = knots.partition_point(|&z| z <= h) - 1;
        let m = masses[i] + slopes[i] * (h - knots[i]);
        (m, m * v - (slopes[i] * w + x[i]))
    };
    let (ln_ref, t_ref, m_ref, i_ref) = if mixing > 0. {
        (
            p.log_total(p.tf, p.vf) + mixing.ln(),
            p.tf,
            MEAN,
            MEAN * p.vf,
        )
    } else if row == N {
        let (m, i) = integral(B, 0., 0., true);
        (
            g.linear(row) + g.solar(row, 0.) + g.geomag(row) + g.ut_term(row),
            p.tb,
            m,
            i,
        )
    } else {
        let (m, i) = integral(85., p.va, p.wa, true);
        (g.linear(row), p.ta, m, i)
    };
    if row == O && z < 85. {
        let mut cf = [0.; 10];
        for (i, value) in cf[..8].iter_mut().enumerate() {
            *value = g.linear(row + 10 + i);
        }
        let rate = r * (1. + rr(85.));
        let bc0 = ln_ref - chem(85.) + rate - cf[7] * 0.257142857142857;
        let deriv = (1. + 0.5 * (1. - (-0.5_f64).tanh())) / hr(85.);
        let bc1 = -m_ref * G / p.ta - p.dl_a
            + chem(85.) / val(6)
            + rate * (1. - rr(85.)) / val(9) * deriv
            + cf[7] * 0.102857142686844;
        cf[8] = 1.75 * bc0 - 2.916666573405061 * bc1;
        cf[9] = -1.624999900076852 * bc0 + 21.458332647194382 * bc1;
        return Spline::new(z, &O_NODES, 4).value(&cf, 4).exp() * 1e-6;
    }
    let ih = integral(z, v, w, false).1 - i_ref;
    (ln_ref - ih * G + correction).exp() * t_ref / t * 1e-6
}

fn atmosphere(endpoint: &Endpoint, point: Position, c: &Configuration) -> (f64, [f64; 7]) {
    let g = Basis::new(endpoint, point);
    let p = Profile::new(&g);
    let z = geopotential(point);
    let state = p.state(z);
    let mut n = [H, O, 0, O2, HE, N2, N].map(|row| {
        if row == 0 {
            return 0.;
        }
        if row == H && z < 75. {
            let at = |altitude_km| {
                let h = geopotential(Position {
                    altitude_km,
                    ..point
                });
                density(&g, &p, H, h, p.state(h))
            };
            let (a, b) = (at(76.5), at(77.5));
            return (b.ln() + (point.altitude_km - 76.5) * (b / a).ln()).exp();
        }
        density(&g, &p, row, z, state)
    });
    for (x, k) in n.iter_mut().zip(c.neutral_density_scale) {
        *x *= k;
    }
    let temperature = state[0] * c.neutral_temperature_scale;
    n[3] += 1e-30;
    n[5] += 1e-30;
    n[2] = c.neutral_density_scale[2] * (0.4 * (-3700. / temperature).exp() * n[3] + 5e-7 * n[1]);
    (temperature, n)
}
pub(super) fn evaluate(
    winds: Option<&mut Hwm93>,
    endpoint: &Endpoint,
    point: Position,
    c: &Configuration,
) -> Result<Neutral> {
    let (t, d) = (endpoint.t, endpoint.d);
    let (temperature_k, density_cm3) = atmosphere(endpoint, point, c);
    let [north, east] = match c.wind {
        WindModel::Calm => [0.; 2],
        WindModel::Hwm14 => hwm14::evaluate(t, d.ap_daily, point),
        WindModel::Hwm93 => winds
            .ok_or(InvalidState("missing HWM93 workspace"))?
            .evaluate_local(
                t.year,
                t.day,
                t.utc_seconds,
                point.altitude_km,
                point.latitude_deg,
                point.longitude_deg,
                (t.utc_seconds / 3600. + point.longitude_deg / 15.).rem_euclid(24.),
                d.f107_mean,
                d.f107_previous_day,
                d.ap_daily,
            ),
    };
    let [north, east] = [north, east].map(|v| v * 100. * c.wind_scale);
    if !temperature_k.is_finite()
        || temperature_k <= 0.
        || density_cm3.iter().any(|x| !x.is_finite() || *x < 0.)
        || !east.is_finite()
        || !north.is_finite()
    {
        return Err(InvalidState("invalid SAMI3 MSIS or HWM93 result"));
    }
    Ok(Neutral {
        temperature_k,
        density_cm3,
        east_cm_s: east,
        north_cm_s: north,
    })
}
#[test]
fn reference_atmosphere() {
    let mut values = include_str!("../../tests/data/msis.csv")
        .split_whitespace()
        .map(|x| x.parse::<f64>().unwrap());
    for i in 1..=4 {
        let time = Epoch {
            year: 2010,
            day: 80 * i,
            utc_seconds: 15732. * i as f64,
        };
        let d = Drivers {
            f107_mean: 60. + 30. * i as f64,
            f107_previous_day: 55. + 35. * i as f64,
            ap_daily: 8. * i as f64,
            kp: 2.,
            solar_wind: None,
        };
        let endpoint = Endpoint::new(time, d);
        for k in 0..5 {
            for h in [
                66., 75., 77., 82., 87., 92., 100., 115., 124., 130., 175., 250., 400., 700.,
                3000., 6000000.,
            ] {
                let point = Position {
                    latitude_deg: -89. + 44. * k as f64,
                    longitude_deg: 75. * k as f64,
                    altitude_km: h,
                };
                let (t, n) = atmosphere(&endpoint, point, &Configuration::REFERENCE);
                for (j, x) in [t, n[0], n[1], n[3], n[4], n[5], n[6]]
                    .into_iter()
                    .enumerate()
                {
                    let y = values.next().unwrap();
                    assert!(
                        (x - y).abs() < 1e-8 * y.abs() + 2e-30,
                        "i={i} k={k} h={h} field {j}: {x:.15e} vs {y:.15e}"
                    );
                }
            }
        }
    }
    assert!(values.next().is_none());
}
