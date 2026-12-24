//! The occurrence-probability and drift models of IRI-2026: sporadic E
//! (`ESPROB`), spread F over Brazil (`spreadf_brazil`), plasma bubbles
//! (`IBPEMP`, IBP-2023) and the equatorial vertical ion drift
//! (`vfjmodelroc`, `rocdrift.for`).

use super::data::{section, Sec};
use super::igrf::UMR;

// ---------------------------------------------------------------- ESPROB

/// `SPHARM_IK` (cos and sin swapped relative to SPHARM), 1-based output.
fn spharm_ik(maxc: usize, l: usize, m: usize, colat: f64, az: f64) -> Vec<f64> {
    let mut c = vec![0.0f64; maxc + 1];
    c[1] = 1.;
    let mut k = 2usize;
    let x = colat.cos();
    c[k] = x;
    k += 1;
    for i in 2..=l {
        c[k] = ((2 * i - 1) as f64 * x * c[k - 1] - (i - 1) as f64 * c[k - 2]) / i as f64;
        k += 1;
    }
    let y = colat.sin();
    for mt in 1..=m {
        let caz = (mt as f64 * az).cos();
        let saz = (mt as f64 * az).sin();
        c[k] = y.powi(mt as i32);
        k += 1;
        if mt != l {
            c[k] = c[k - 1] * x * (2 * mt + 1) as f64;
            k += 1;
            if mt + 1 != l {
                for i in (2 + mt)..=l {
                    c[k] = ((2 * i - 1) as f64 * x * c[k - 1] - (i + mt - 1) as f64 * c[k - 2]) / (i - mt) as f64;
                    k += 1;
                }
            }
        }
        let n = l - mt + 1;
        for _ in 0..n {
            c[k] = c[k - n] * saz;
            c[k - n] *= caz;
            k += 1;
        }
    }
    c
}

/// `seas`: (season pair, start day, end day, day, harmonic kind).
fn seas(ddd: i32) -> ([usize; 2], i32, i32, i32, u8) {
    if (80..172).contains(&ddd) {
        ([1, 2], 80, 172, ddd, 0)
    } else if (172..266).contains(&ddd) {
        ([2, 3], 172, 266, ddd, 1)
    } else if (266..355).contains(&ddd) {
        ([3, 4], 266, 355, ddd, 0)
    } else {
        ([4, 1], 355, 365 + 80, if ddd >= 354 { ddd } else { ddd + 365 }, 1)
    }
}

#[derive(Clone, Debug)]
pub struct Esprob {
    d: Vec<f64>,
}

impl Esprob {
    pub fn new() -> Self {
        Esprob { d: section(Sec::Esprob) }
    }

    /// `ESPROB`: sporadic-E occurrence probability (0..1).
    #[allow(clippy::too_many_arguments)]
    pub fn prob(&self, solar: bool, magnetic: bool, invdip: f64, mlon: f64, mlt: f64, ddd: i32, pf107: f64, kp: f64) -> f64 {
        if self.d.len() < 52704 {
            return f64::NAN;
        }
        let (d, rest) = self.d.split_at(24 * 4 * 289);
        let (asol, rest) = rest.split_at(24 * 4 * 81);
        let (bsol, rest) = rest.split_at(24 * 4 * 81);
        let (amag, bmag) = rest.split_at(24 * 4 * 49);
        let pf107 = pf107.clamp(65.0, 250.0);
        let rmlt = mlt * UMR * 15.0;
        let rcolat = (90.0 - invdip) * UMR;
        let ces = spharm_ik(289, 16, 16, rcolat, rmlt);
        let cessol = if solar { spharm_ik(81, 8, 8, rcolat, rmlt) } else { Vec::new() };
        let cesmag = if magnetic { spharm_ik(49, 6, 6, rcolat, rmlt) } else { Vec::new() };
        let mlon1 = ((mlon / 15.0) as i32) * 15;
        let mlon2 = (mlon1 + 15) % 360;
        let mloni = [(mlon1 / 15) as usize + 1, (mlon2 / 15) as usize + 1];
        let (sez, ddda, dddb, dddd, fun) = seas(ddd);
        let idx = |ml: usize, ms: usize, i: usize| (ml - 1) + 24 * ((ms - 1) + 4 * (i - 1));
        let mut esla = [0.0; 2];
        for k in 0..2 {
            let ms = sez[k];
            let mut espa = [0.0; 2];
            for j in 0..2 {
                let ml = mloni[j];
                let mut e = 0.0;
                for i in 1..=289 {
                    e += ces[i] * d[idx(ml, ms, i)];
                }
                let mut ess = 0.0;
                if solar {
                    for i in 1..=81 {
                        ess += cessol[i] * (asol[idx(ml, ms, i)] * pf107 + bsol[idx(ml, ms, i)]);
                    }
                }
                let mut esm = 0.0;
                if magnetic {
                    for i in 1..=49 {
                        esm += cesmag[i] * (amag[idx(ml, ms, i)] * kp + bmag[idx(ml, ms, i)]);
                    }
                }
                espa[j] = 10f64.powf(e) + ess + esm;
            }
            esla[k] = (espa[1] - espa[0]) / 15.0 * (mlon - mlon1 as f64) + espa[0];
        }
        let arg = std::f64::consts::PI / 2.0 * (dddd - ddda) as f64 / (dddb - ddda) as f64;
        let esp = if fun == 0 { (esla[1] - esla[0]) * arg.sin() + esla[0] } else { (esla[0] - esla[1]) * arg.cos() + esla[1] };
        esp.clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------- spread F

fn bspl4t(i: usize, t1: f64) -> f64 {
    const TT: [f64; 79] = [
        16.00, 16.50, 17.00, 17.50, 18.00, 18.50, 19.00, 19.50, 20.00, 20.50, 21.00, 22.00, 23.00, 24.00, 25.00, 26.00, 27.00, 27.50,
        28.00, 28.50, 29.00, 29.50, 30.00, 30.50, 31.00, 32.00, 40.00, 40.50, 41.00, 41.50, 42.00, 42.50, 43.00, 43.50, 44.00, 44.50,
        45.00, 46.00, 47.00, 48.00, 49.00, 50.00, 51.00, 51.50, 52.00, 52.50, 53.00, 53.50, 54.00, 54.50, 55.00, 56.00, 64.00, 64.50,
        65.00, 65.50, 66.00, 66.50, 67.00, 67.50, 68.00, 68.50, 69.00, 70.00, 71.00, 72.00, 73.00, 74.00, 75.00, 75.50, 76.00, 76.50,
        77.00, 77.50, 78.00, 78.50, 79.00, 80.00, 88.00,
    ];
    bspline(&TT, i, t1, 24.0, 4)
}

/// The B-spline recursions of the spread-F model: order `ord` (4 or 2)
/// at knot `i`, wrapping `t` by `period` below the first knot.
fn bspline(ts: &[f64], i: usize, t1: f64, period: f64, ord: usize) -> f64 {
    let mut t = t1;
    if t < ts[i] {
        t += period;
    }
    let mut b = [[0.0f64; 5]; 6];
    for j in 0..ord {
        b[j][1] = if t >= ts[i + j] && t < ts[i + j + 1] { 1.0 } else { 0.0 };
    }
    for j in 2..=ord {
        for k in 0..=(ord - j) {
            let ik = i + k;
            b[k][j] = (t - ts[ik]) / (ts[ik + j - 1] - ts[ik]) * b[k][j - 1];
            b[k][j] += (ts[ik + j] - t) / (ts[ik + j] - ts[ik + 1]) * b[k + 1][j - 1];
        }
    }
    b[0][ord]
}

fn bspl2s(i: usize, t1: f64) -> f64 {
    const TS: [f64; 37] = [
        15., 46., 74., 105., 135., 166., 196., 227., 258., 288., 319., 349., 380., 411., 439., 470., 500., 531., 561., 592., 623.,
        653., 684., 714., 745., 776., 804., 835., 865., 896., 926., 957., 988., 1018., 1049., 1079., 1110.,
    ];
    bspline(&TS, i, t1, 365.0, 2)
}

fn bspl2l(i: usize, t1: f64) -> f64 {
    const TS: [f64; 7] = [94., 112.5, 454., 472.5, 814., 832.5, 1174.];
    bspline(&TS, i, t1, 360.0, 2)
}

fn bspl2f(i: usize, t1: f64, kf: usize) -> f64 {
    const N1: [f64; 12] = [78., 77., 75., 79., 80., 77., 78., 80., 76., 81., 78., 78.];
    const N2: [f64; 12] = [144., 140., 139., 142., 139., 146., 142., 139., 150., 151., 150., 157.];
    const N3: [f64; 12] = [214., 211., 201., 208., 213., 220., 203., 209., 213., 215., 236., 221.];
    let mut ts = [0.0f64; 10];
    ts[0] = N1[kf - 1];
    ts[1] = N2[kf - 1];
    ts[2] = N3[kf - 1];
    for j in 3..10 {
        ts[j] = ts[j - 2] + 367.0;
    }
    bspline(&ts, i, t1, 367.0, 2)
}

#[derive(Clone, Debug)]
pub struct SpreadF {
    coef: Vec<f64>,
}

impl SpreadF {
    pub fn new() -> Self {
        SpreadF { coef: section(Sec::Spreadf) }
    }

    /// One value of `spreadf_brazil`: the occurrence probability at the
    /// half-hour step `ispf` (1..25, LT 18.0 to 30.0).
    pub fn prob(&self, idoy: i32, month: usize, f107: f64, geolat: f64, ispf: usize) -> f64 {
        if self.coef.len() < 1368 {
            return f64::NAN;
        }
        let sosf = |l: usize, i: usize, j: usize, k: usize| -> f64 {
            if !(5..=23).contains(&i) {
                return 0.0;
            }
            let kc = ((i - 5) * 3 + (j - 1)) * 12 + (k - 1);
            self.coef[(l - 1) * 684 + kc]
        };
        let daynr = idoy as f64;
        let slt = 17.5 + 0.5 * ispf as f64;
        let mut osft = 0.0;
        let bl = [bspl2l(1, geolat), bspl2l(2, geolat)];
        let bf = [bspl2f(1, f107, month), bspl2f(2, f107, month), bspl2f(3, f107, month)];
        for i in 1..=23 {
            let bt = bspl4t(i, slt);
            if bt == 0.0 {
                continue;
            }
            let mut il = i + 3;
            if il > 23 {
                il -= 23;
            }
            for j in 1..=12 {
                let bs = bspl2s(j, daynr);
                let mut jl = j + 2;
                if jl > 12 {
                    jl -= 12;
                }
                for m in 1..=3 {
                    let mut ml = m + 1;
                    if ml > 3 {
                        ml -= 3;
                    }
                    for l in 1..=2 {
                        osft += bt * bs * bl[l - 1] * bf[m - 1] * sosf(l, il, ml, jl);
                    }
                }
            }
        }
        osft.clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------- drift

const DRIFT_GLON: [f64; 25] = [
    -180., -165., -150., -135., -120., -105., -90., -75., -60., -45., -30., -15., 0., 15., 30., 45., 60., 75., 90., 105., 120., 135.,
    150., 165., 180.,
];
const DRIFT_TL: [f64; 59] = [
    0.00, 0.50, 1.00, 1.50, 2.00, 2.50, 3.00, 3.50, 4.00, 4.50, 5.00, 5.50, 6.00, 6.50, 7.00, 7.50, 8.00, 8.50, 9.00, 9.50, 10.00,
    10.50, 11.00, 11.50, 12.00, 12.50, 13.00, 13.50, 14.00, 14.50, 15.00, 15.50, 16.00, 16.50, 17.00, 17.25, 17.50, 17.75, 18.00,
    18.25, 18.50, 18.75, 19.00, 19.25, 19.50, 19.75, 20.00, 20.25, 20.50, 20.75, 21.00, 21.25, 21.50, 21.75, 22.00, 22.50, 23.00,
    23.50, 24.00,
];

/// `fjlocate` for increasing tables: 0 below, n at or above the end.
fn fjlocate(x: f64, xa: &[f64]) -> usize {
    let na = xa.len();
    if x < xa[0] {
        return 0;
    }
    if x >= xa[na - 1] {
        return na;
    }
    let (mut klo, mut khi) = (1usize, na);
    while khi - klo > 1 {
        let k = (khi + klo) / 2;
        if xa[k - 1] > x {
            khi = k;
        } else {
            klo = k;
        }
    }
    klo
}

/// The drift table of one season and flux level (`vfjmodelrocinit`).
#[derive(Clone, Debug)]
pub struct Drift {
    table: Vec<f64>,
}

impl Drift {
    pub fn new(f107: f64, idoy: i32) -> Self {
        let doy = idoy as f64;
        let seas = [59., 120., 243., 304.];
        let mut jseas = 1;
        if doy > seas[0] && doy <= seas[1] {
            jseas = 2;
        } else if doy > seas[1] && doy <= seas[2] {
            jseas = 3;
        } else if doy > seas[2] && doy <= seas[3] {
            jseas = 4;
        }
        let sfl = |i: usize| 100.0 + 10.0 * (i as f64 - 1.0);
        let jsfl = if f107 < sfl(2) {
            1
        } else if f107 >= sfl(11) {
            11
        } else {
            (1..=10).find(|&i| sfl(i) <= f107 && f107 < sfl(i + 1)).unwrap_or(11)
        };
        let all = section(Sec::Drift);
        let off = 59 * 25 * ((jseas - 1) + 4 * (jsfl - 1));
        let table = if all.len() >= off + 59 * 25 { all[off..off + 59 * 25].to_vec() } else { Vec::new() };
        Drift { table }
    }

    /// `vfjmodelroc`: vertical drift in m/s at local time and longitude.
    pub fn drift(&self, ttl: f64, gglon: f64) -> f64 {
        if self.table.is_empty() {
            return f64::NAN;
        }
        let y = if gglon > 180. { gglon - 360. } else { gglon };
        let mut x = ttl;
        if x < 0. {
            x += 24.;
        }
        if x > 24. {
            x -= 24.;
        }
        let kx = fjlocate(x, &DRIFT_TL).clamp(1, 58);
        let hx = DRIFT_TL[kx] - DRIFT_TL[kx - 1];
        let ax = (DRIFT_TL[kx] - x) / hx;
        let bx = (x - DRIFT_TL[kx - 1]) / hx;
        let ky = fjlocate(y, &DRIFT_GLON).clamp(1, 24);
        let hy = DRIFT_GLON[ky] - DRIFT_GLON[ky - 1];
        let ay = (DRIFT_GLON[ky] - y) / hy;
        let by = (y - DRIFT_GLON[ky - 1]) / hy;
        let d = |i: usize, j: usize| self.table[(i - 1) + 59 * (j - 1)];
        ax * ay * d(kx, ky) + bx * ay * d(kx + 1, ky) + ax * by * d(kx, ky + 1) + bx * by * d(kx + 1, ky + 1)
    }
}

// ---------------------------------------------------------------- IBP

/// erf to double precision: power series below 2.5, continued fraction
/// for erfc above.
pub fn erf(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 2.5 {
        let x2 = x * x;
        let mut term = x;
        let mut sum = x;
        let mut n = 0.0;
        loop {
            n += 1.0;
            term *= -x2 / n;
            let add = term / (2.0 * n + 1.0);
            sum += add;
            if add.abs() < 1e-17 * sum.abs() || n > 200.0 {
                break;
            }
        }
        return sum * 2.0 / std::f64::consts::PI.sqrt();
    }
    // erfc(ax) = exp(-ax^2)/sqrt(pi) * 1/(ax + 1/2/(ax + 1/(ax + 3/2/(ax + ...))))
    let mut f = ax;
    for k in (1..60).rev() {
        f = ax + (k as f64 / 2.0) / f;
    }
    let erfc = (-ax * ax).exp() / std::f64::consts::PI.sqrt() / f;
    (1.0 - erfc).copysign(x)
}

#[derive(Clone, Debug)]
pub struct Ibp {
    c: Vec<f64>,
}

fn ibpfou(cof: &[f64], the: f64, per: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let bas = the * (2.0 * pi / per);
    let ba2 = 2.0 * bas;
    cof[0] + cof[1] * bas.sin() + cof[2] * bas.cos() + cof[3] * ba2.sin() + cof[4] * ba2.cos()
}

impl Ibp {
    pub fn new() -> Self {
        Ibp { c: section(Sec::Ibp) }
    }

    /// `IBPEMP`: bubble occurrence probability.
    pub fn prob(&self, month: usize, doy: i32, ltin: f64, lonin: f64, f107: f64) -> f64 {
        if self.c.len() < 4390 {
            return f64::NAN;
        }
        let pi = std::f64::consts::PI;
        let (par, rest) = self.c.split_at(5);
        let (gcf, rest) = rest.split_at(5);
        let (shc, dns) = rest.split_at(60);
        let mut lon = lonin.trunc();
        if lon == 180.0 {
            lon = -180.0;
        }
        let mon = month;
        let lt = (ltin + 12.0) % 24.0 - 12.0;
        let gosc = ibpfou(gcf, doy as f64, 365.0);
        let ilon = ((lon + 180.0) as i64 + 1).clamp(1, 360) as usize;
        let lam0 = (dns[(ilon - 1) + 360 * (mon - 1)] * (par[0] + f107 * par[1] + gosc)).max(0.0);
        let shft = ibpfou(&shc[5 * (mon - 1)..5 * mon], lon, 360.0);
        let expl = par[2];
        let mu = par[3] + shft;
        let sig = par[4];
        let lam1 = lam0;
        let lam2 = 1.0 / expl;
        let omul = -1.0 / (2.0 * pi * sig * sig).sqrt();
        let imul = -1.0 / (2.0 * sig * sig);
        let x0 = mu - lam2 / (2.0 * imul);
        let y0 = lam2 * (mu - lt - lam2 / (4.0 * imul));
        let imsq = (-imul).sqrt();
        let out2 = pi.sqrt() * omul * y0.exp() / imsq;
        let arg = (lt - x0) * imsq;
        let intg = (0.5 + 0.5 * erf(arg)) * out2;
        1.0 - (lam1 * intg).exp()
    }
}
