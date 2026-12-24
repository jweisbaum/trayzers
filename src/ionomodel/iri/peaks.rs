//! Peak and shape parameters of the IRI profile (`irifun.for`): the CCIR
//! and URSI maps (`GAMMA1`), hmF2 (BSE-1979, AMTB-2013, Shubin-2015),
//! foF1, foE, the D-region peak, B0 and B1 (Bil-2000, ABT-2009,
//! Gul-1987), the storm models and the auroral boundary.

use super::data::{section, section_part, Sec};
use super::igrf::UMR;
use super::profile::{eptr, hpol};

// ---------------------------------------------------------------- GAMMA1

/// The diurnal part of `GAMMA1` for one UT: the spatial coefficients
/// (M of them) of a map with `mm` = 2*iharm+1 time coefficients each.
pub fn gamma1_time(sfe: &[f64], iharm: usize, m: usize, hour: f64) -> Vec<f64> {
    let mm = 2 * iharm + 1;
    let hou = (15.0 * hour - 180.0) * UMR;
    let mut s = vec![0.0; iharm + 1];
    let mut c = vec![0.0; iharm + 1];
    s[1] = hou.sin();
    c[1] = hou.cos();
    for i in 2..=iharm {
        c[i] = c[1] * c[i - 1] - s[1] * s[i - 1];
        s[i] = c[1] * s[i - 1] + s[1] * c[i - 1];
    }
    (0..m)
        .map(|i| {
            let mi = i * mm;
            let mut v = sfe[mi];
            for j in 1..=iharm {
                v += sfe[mi + 2 * j - 1] * s[j] + sfe[mi + 2 * j] * c[j];
            }
            v
        })
        .collect()
}

/// The spatial part of `GAMMA1`.
pub fn gamma1_space(coef: &[f64], nq: &[usize], modip: f64, lat: f64, lon: f64) -> f64 {
    let mut sum = coef[0];
    let mut ss = (modip * UMR).sin();
    let s3 = ss;
    let mut xsinx = [0.0f64; 14];
    xsinx[0] = 1.0;
    for j in 1..=nq[0] {
        sum += coef[j] * ss;
        xsinx[j] = ss;
        ss *= s3;
    }
    xsinx[nq[0] + 1] = ss;
    let mut np = nq[0];
    let mut ss = (lat * UMR).cos();
    let s3 = ss;
    for (j, &q) in nq.iter().enumerate().skip(1) {
        let s0 = lon * j as f64 * UMR;
        let (s1, s2) = (s0.cos(), s0.sin());
        for x in xsinx.iter().take(q + 1) {
            np += 1;
            sum += coef[np] * x * ss * s1;
            np += 1;
            sum += coef[np] * x * ss * s2;
        }
        ss *= s3;
    }
    sum
}

pub const QF: [usize; 9] = [11, 11, 8, 4, 1, 0, 0, 0, 0];
pub const QM: [usize; 7] = [6, 7, 5, 2, 1, 0, 0];

/// FF0 (or XM0) of IRI_SUB: the two solar-activity maps of a month
/// blended with `r` (IG12 for foF2, R12 for M(3000)F2).
pub fn blend(map: &[f64], n: usize, r: f64) -> Vec<f64> {
    let rr2 = r / 100.0;
    let rr1 = 1.0 - rr2;
    (0..n).map(|k| map[k] * rr1 + map[k + n] * rr2).collect()
}

// ---------------------------------------------------------------- peaks

/// `HMF2ED`, BSE-1979.
pub fn hmf2ed(xmagbr: f64, r: f64, x: f64, xm3: f64) -> f64 {
    let f1 = 0.00232 * r + 0.222;
    let f2 = 1.2 - 0.0116 * (0.0239 * r).exp();
    let f3 = 0.096 * (r - 25.0) / 150.0;
    let f4 = 1.0 - r / 150.0 * (-xmagbr * xmagbr / 1600.0).exp();
    let x = x.max(1.7);
    let delm = f1 * f4 / (x - f2) + f3;
    1490.0 / (xm3 + delm) - 176.0
}

/// `FOF1ED`: foF1 (negative beyond the zenith-angle limit, 0 at night).
pub fn fof1ed(ylati: f64, r: f64, chi: f64) -> f64 {
    if chi > 90.0 {
        return 0.0;
    }
    let dla = ylati;
    let f0 = 4.35 + dla * (0.0058 - 1.2e-4 * dla);
    let f100 = 5.348 + dla * (0.011 - 2.3e-4 * dla);
    let fs = f0 + (f100 - f0) * r / 100.0;
    let xmue = 0.093 + dla * (0.0046 - 5.4e-5 * dla) + 3.0e-4 * r;
    let mut fof1 = fs * (chi * UMR).cos().powf(xmue);
    let chi0 = 49.84733 + 0.349504 * dla;
    let chi100 = 38.96113 + 0.509932 * dla;
    let chim = chi0 + (chi100 - chi0) * r / 100.;
    if chi > chim {
        fof1 = -fof1;
    }
    fof1
}

pub fn f1_c1(absmdp: f64, hour: f64, saxnon: f64, suxnon: f64) -> f64 {
    let dela = if absmdp >= 18. { 1.0 + (-(absmdp - 30.0) / 10.0).exp() } else { 4.32 };
    let c1old = 0.09 + 0.11 / dela;
    let c1 = if suxnon == saxnon {
        2.5 * c1old
    } else {
        2.5 * c1old * ((hour - 12.) / (suxnon - saxnon) * std::f64::consts::PI).cos()
    };
    c1.max(0.0)
}

/// `f1_prob`: (without, with L-condition cases).
pub fn f1_prob(sza: f64, glat: f64, rz12: f64) -> (f64, f64) {
    let xarg = 0.5 + 0.5 * (sza * UMR).cos();
    let a = 2.98 + 0.0854 * rz12;
    let b = 0.0107 - 0.0022 * rz12;
    let c = -0.000256 + 0.0000147 * rz12;
    let gamma = a + (b + c * glat) * glat;
    let mut f1pr = xarg.powf(gamma);
    if f1pr < 1e-3 {
        f1pr = 0.0;
    }
    let mut f1prl = xarg.powf(2.36);
    if f1prl < 1e-3 {
        f1prl = 0.0;
    }
    (f1pr, f1prl)
}

/// `FOEEDI`.
pub fn foeedi(cov: f64, xhi: f64, xhim: f64, xlati: f64) -> f64 {
    let a = 1.0 + 0.0094 * (cov - 66.0);
    let sl = (xlati * UMR).cos();
    let (sm, c) = if xlati < 32.0 { (-1.93 + 1.92 * sl, 23.0 + 116.0 * sl) } else { (0.11 - 0.49 * sl, 92.0 + 35.0 * sl) };
    let xhim = if xhim >= 90. { 89.999 } else { xhim };
    let b = (xhim * UMR).cos().powf(sm);
    let sp = if xlati > 12.0 { 1.2 } else { 1.31 };
    let xhic = xhi - 3. * (1. + ((xhi - 89.98) / 3.).exp()).ln();
    let d = (xhic * UMR).cos().powf(sp);
    let mut r4foe = a * b * c * d;
    let smin = 0.121 + 0.0015 * (cov - 60.);
    let smin = smin * smin;
    if r4foe < smin {
        r4foe = smin;
    }
    r4foe.powf(0.25)
}

/// `XMDED`: density of the D-region inflection point.
pub fn xmded(xhi: f64, r: f64, yw: f64) -> f64 {
    if xhi >= 90.0 {
        return yw;
    }
    let y = 6.05e8 + 0.088e8 * r;
    let yy = (xhi * UMR).cos();
    let yyy = -0.1 / yy.powf(2.7);
    let ymd = if yyy < -40. { 0.0 } else { y * yyy.exp() };
    ymd.max(yw)
}

/// `B0_98`, Bil-2000.
pub fn b0_98(hour: f64, sax: f64, sux: f64, nseasn: usize, r: f64, zlo: f64, zmodip: f64) -> f64 {
    const B0F: [f64; 48] = [
        201., 68., 210., 61., 192., 68., 199., 67., 240., 80., 245., 83., 233., 71., 230., 65., 108., 65., 142., 81., 110., 68., 77.,
        75., 124., 98., 164., 100., 120., 94., 96., 112., 78., 81., 94., 84., 81., 81., 65., 70., 102., 87., 127., 91., 109., 88.,
        81., 78.,
    ];
    // B0F(ILT,ISEASON,IR,ILATI): index ilt + 2*(is + 4*(ir + 2*il)), 0-based.
    let b0f = |ilt: usize, is: usize, ir: usize, il: usize| B0F[ilt + 2 * (is + 4 * (ir + 2 * il))];
    let zx = [45., 72., 90., 108., 135.];
    let dd = [3.0; 5];
    let mut jseasn = nseasn + 2;
    if jseasn > 4 {
        jseasn -= 4;
    }
    let zz = zmodip + 90.;
    let zz0 = 0.;
    let mut bfd = [[0.0; 3]; 2];
    for isl in 0..3 {
        let mut bfr = [[0.0; 2]; 2];
        for isd in 0..2 {
            bfr[isd][0] = b0f(isd, nseasn - 1, 0, isl) + (b0f(isd, nseasn - 1, 1, isl) - b0f(isd, nseasn - 1, 0, isl)) / 90. * (r - 10.);
            bfr[isd][1] = b0f(isd, jseasn - 1, 0, isl) + (b0f(isd, jseasn - 1, 1, isl) - b0f(isd, jseasn - 1, 0, isl)) / 90. * (r - 10.);
        }
        for iss in 0..2 {
            bfd[iss][isl] = hpol(hour, bfr[0][iss], bfr[1][iss], sax, sux, 1., 1.);
        }
    }
    let zx1 = bfd[1][2];
    let zx2 = bfd[1][1];
    let mut zx3 = bfd[0][0];
    if zlo > 200.0 && zlo < 320. {
        zx3 = bfd[1][0];
    }
    let zx4 = bfd[0][1];
    let zx5 = bfd[0][2];
    let g = [0., (zx2 - zx1) / 27., (zx3 - zx2) / 18., (zx4 - zx3) / 18., (zx5 - zx4) / 27., 0.];
    let mut sum = zx1;
    for i in 0..5 {
        let aa = eptr(zz, dd[i], zx[i]);
        let bb = eptr(zz0, dd[i], zx[i]);
        sum += (g[i + 1] - g[i]) * (aa - bb) * dd[i];
    }
    sum
}

/// `ROGUL`: (season parameter, ratio h0.5/hmF2).
pub fn rogul(iday: i32, xhi: f64) -> (f64, f64) {
    let dumr = std::f64::consts::PI / 182.5;
    let sx = 2. - (iday as f64 * dumr).cos();
    let xs = (xhi - 20. * sx) / 15.;
    (sx, 0.8 - 0.2 / (1. + xs.exp()))
}

/// `INVDPC_OLD`: the invariant/dip latitude mix of ESPROB.
pub fn invdpc_old(fl: f64, dimo: f64, b0: f64, dipl: f64) -> f64 {
    const B: [f64; 8] = [1.259921, -0.1984259, -0.04686632, -0.01314096, -0.00308824, 0.00082777, -0.00105877, 0.00183142];
    let a = (dimo / b0).powf(1.0 / 3.0) / fl;
    let mut asa = a * (B[0] + B[1] * a + B[2] * a.powi(2) + B[3] * a.powi(3) + B[4] * a.powi(4) + B[5] * a.powi(5) + B[6] * a.powi(6) + B[7] * a.powi(7));
    asa = asa.clamp(0.0, 1.0);
    let rinvl = asa.sqrt().acos();
    let invl = rinvl / UMR;
    let rdipl = dipl * UMR;
    let alfa = rdipl.abs().sin().powi(3);
    let beta = rinvl.cos().powi(3);
    (alfa * 1f64.copysign(dipl) * invl + beta * dipl) / (alfa + beta)
}

// ---------------------------------------------------------------- Shubin-2015

const SHU_FT1: [f64; 12] = [73.6, 72.3, 71.8, 70.9, 73.6, 73.0, 71.1, 69.4, 69.1, 70.9, 72.3, 74.6];
const SHU_FT2: [f64; 12] = [144.2, 142.9, 167.2, 125.3, 124.4, 127.9, 142.0, 165.9, 132.6, 142.0, 145.6, 143.0];

/// Weights of the 24 hourly values in the 3-harmonic least-squares
/// Fourier fit of `fun_hmF2UT`, evaluated at UT `t`.
fn shubin_ut_weights(t: f64) -> [f64; 24] {
    // The Gram-Schmidt fit of Koeff_UT over 24 equally spaced hours with
    // the basis 1, cos(mt), sin(mt), m = 1..3, is the discrete Fourier fit.
    let dtr = std::f64::consts::PI / 12.0;
    let mut w = [0.0; 24];
    for (i, wi) in w.iter_mut().enumerate() {
        let mut s = 1.0;
        for m in 1..=3 {
            s += 2.0 * (m as f64 * (t - i as f64) * dtr).cos();
        }
        *wi = s / 24.0;
    }
    w
}

/// Combined coefficients (149) of one month of Shubin-2015 for a UT and
/// an 81-day F10.7.
fn shubin_month(month: usize, ut: f64, f107a: f64) -> Vec<f64> {
    let rec = 149;
    let all = section_part(Sec::Shubin, (month - 1) * 48 * rec, 48 * rec);
    let w = shubin_ut_weights(ut);
    let cov1 = SHU_FT1[month - 1];
    let cov2 = SHU_FT2[month - 1];
    // hmF2 = a log(cov) + b with a, b from the two levels: linear in them.
    let al = (f107a / cov1).ln() / (cov2 / cov1).ln();
    let mut c = vec![0.0; rec];
    for i in 0..24 {
        let lo = &all[i * rec..(i + 1) * rec];
        let hi = &all[(i + 24) * rec..(i + 25) * rec];
        for k in 0..rec {
            c[k] += w[i] * ((1.0 - al) * lo[k] + al * hi[k]);
        }
    }
    c
}

/// Shubin-2015 prepared for one time (`model_hmF2`).
#[derive(Clone, Debug)]
pub struct Shubin {
    c: Vec<f64>,
}

impl Shubin {
    pub fn new(day: u32, month: u32, ut: f64, f107_81: f64) -> Self {
        let m = month as usize;
        let c0 = shubin_month(m, ut, f107_81);
        let c = if day == 15 {
            c0
        } else if day < 15 {
            let mr = if m == 1 { 12 } else { m - 1 };
            let cm = shubin_month(mr, ut, f107_81);
            let f = -(day as f64 - 15.0) / 30.0;
            c0.iter().zip(&cm).map(|(a, b)| a + f * (b - a)).collect()
        } else {
            let ma = m % 12 + 1;
            let cp = shubin_month(ma, ut, f107_81);
            let f = (day as f64 - 15.0) / 30.0;
            c0.iter().zip(&cp).map(|(a, b)| a + f * (b - a)).collect()
        };
        Shubin { c }
    }

    pub fn hmf2(&self, modip: f64, lon: f64) -> f64 {
        let umr = UMR;
        let teta = 90.0 - modip;
        // Legendre(8, 12) with Schmidt normalisation as in the original.
        let (mm, nn) = (8usize, 12usize);
        let mut p = [[0.0f64; 13]; 9];
        let z = (umr * teta).cos();
        p[0][0] = 1.;
        p[0][1] = z;
        p[1][1] = (umr * teta).sin();
        for j in 2..=mm {
            p[j][j] = (2 * j - 1) as f64 * p[j - 1][j - 1] * p[1][1];
        }
        for m in 0..=mm {
            for n in 1..=nn {
                if m > n {
                    p[m][n] = 0.0;
                    continue;
                }
                if n + 1 > nn {
                    break;
                }
                if n + 1 == m {
                    continue;
                }
                if m + 1 > n {
                    p[m][n + 1] = (2 * n + 1) as f64 * z * p[m][n] / (n + 1 - m) as f64;
                } else {
                    p[m][n + 1] = ((2 * n + 1) as f64 * z * p[m][n] - (n + m) as f64 * p[m][n - 1]) / (n + 1 - m) as f64;
                }
            }
        }
        for n in 1..=nn {
            for m in 1..=mm {
                if m > n {
                    p[m][n] = 0.0;
                    break;
                }
                let mut s = 1.0f64;
                for l in (n - m + 1)..=(n + m) {
                    s *= l as f64;
                }
                p[m][n] *= (2.0 / s).sqrt();
            }
        }
        let mut k = 0;
        let mut h = 0.0;
        for m in 0..=mm {
            if m == 0 {
                for n in 0..=nn {
                    h += self.c[k] * p[0][n];
                    k += 1;
                }
            } else {
                let (cm, sm) = ((m as f64 * lon * umr).cos(), (m as f64 * lon * umr).sin());
                for n in m..=nn {
                    h += self.c[k] * p[m][n] * cm + self.c[k + 1] * p[m][n] * sm;
                    k += 2;
                }
            }
        }
        h
    }
}

// ---------------------------------------------------------------- AMTB/ABT

/// The normalising constants CONST(N,M) of the SH routines, N = 0..8.
const SH_CONST: [f64; 45] = [
    1., 1., 1., 1., 1.73205, 0.866025, 1., 2.44949, 1.93649, 0.7905691, 1., 3.16228, 3.35410, 2.09165, 0.739510, 1., 3.87298,
    5.12348, 4.18330, 2.21853, 0.701561, 1., 4.58258, 7.24569, 7.24569, 4.96078, 2.32681, 0.671693, 1., 5.29150, 9.72111, 11.4564,
    9.49918, 5.69951, 2.42182, 0.647260, 1., 6., 12.5499, 16.9926, 16.4531, 11.8645, 6.40755, 2.50683, 0.626707,
];

/// `LEGFUN` (series in (1-cos)/2), returning P only.
fn legfun(m: usize, fnn: f64, cnst: f64, colat: f64) -> f64 {
    let dfarg = UMR;
    let fnn2 = fnn * (fnn + 1.);
    let (x, _c) = if colat < 60. {
        let x = (dfarg * colat / 2.).sin().powi(2);
        (x, 1. - 2. * x)
    } else {
        let c = (colat * dfarg).cos();
        ((1. - c) / 2., c)
    };
    let s = (colat * dfarg).sin();
    let mut al = if m > 1 { cnst * s.powi(m as i32 - 1) } else { cnst };
    let mut pnm = al;
    let mut j = 0usize;
    loop {
        j += 1;
        let jpm = (j + m) as f64;
        let b = al * ((jpm - 1.) - fnn2 / jpm);
        let a = (b * x) / j as f64;
        pnm += a;
        al = a;
        if (b.abs() < 1e-7 && a.abs() < 1e-7) || j >= 60 || b.abs() >= 1e13 || a.abs() >= 1e13 {
            break;
        }
    }
    if m == 0 {
        pnm
    } else {
        pnm * s
    }
}

/// A spherical-harmonic model of AMTB-2013 (hmF2) or ABT-2009 (B0, B1)
/// prepared for one month (time basis folded in) and R12.
#[derive(Clone, Debug)]
pub struct ShModel {
    kmax: usize,
    /// (g, h) for each (n, m), n = 0..kmax, m = 0..n, in that order.
    gh: Vec<(f64, f64)>,
}

impl ShModel {
    /// `t` is the decimal month, `rz` the R12.
    pub fn new(sec: Sec, t: f64, rz: f64) -> Self {
        let kdim = if sec == Sec::Amtb { 8 } else { 6 };
        let all = section(sec);
        let per = (kdim + 1) * (kdim + 1) * 5;
        if all.len() < 4 * per {
            return ShModel { kmax: 0, gh: vec![(f64::NAN, f64::NAN)] };
        }
        let at = |arr: usize, n: usize, m: usize, j: usize| all[arr * per + n + (kdim + 1) * (m + (kdim + 1) * j)];
        // TBFIT with IBF = 2 on (1, 12): TZERO = 1, THINT = 5.5.
        let del = (t - 1.0) / 5.5;
        let (st, ct) = (del.sin(), del.cos());
        let mut delt = [1.0, st, ct, 0.0, 0.0];
        delt[3] = delt[1] * ct + delt[2] * st;
        delt[4] = delt[2] * ct - delt[1] * st;
        let mut gh = Vec::new();
        for n in 0..=kdim {
            for m in 0..=n {
                let mut g = 0.0;
                let mut h = 0.0;
                for (j, d) in delt.iter().enumerate() {
                    g += (at(0, n, m, j) + at(1, n, m, j) * rz) * d;
                    h += (at(2, n, m, j) + at(3, n, m, j) * rz) * d;
                }
                gh.push((g, h));
            }
        }
        ShModel { kmax: kdim, gh }
    }

    /// The SCHNEVPD* synthesis with L = -1 at (latitude, longitude).
    pub fn eval(&self, flat: f64, flon: f64) -> f64 {
        let colat = 90. - flat;
        let mut z = self.gh[0].0;
        let (cl, sl) = ((flon * UMR).cos(), (flon * UMR).sin());
        let mut cml = vec![0.0; self.kmax + 1];
        let mut sml = vec![0.0; self.kmax + 1];
        let mut k = 1;
        for n in 1..=self.kmax {
            if n == 1 {
                cml[1] = cl;
                sml[1] = sl;
            } else {
                sml[n] = sl * cml[n - 1] + cl * sml[n - 1];
                cml[n] = cl * cml[n - 1] - sl * sml[n - 1];
            }
            for m in 0..=n {
                let p = legfun(m, n as f64, SH_CONST[n * (n + 1) / 2 + m], colat);
                let (g, h) = self.gh[k];
                k += 1;
                let bt = if m == 0 { g } else { g * cml[m] + h * sml[m] };
                z += bt * p;
            }
        }
        z
    }
}

// ---------------------------------------------------------------- storms

/// `ckp`: Kp from an integer ap.
pub fn ckp(ap: i32) -> f64 {
    const APA: [f64; 28] = [
        0., 2., 3., 4., 5., 6., 7., 9., 12., 15., 18., 22., 27., 32., 39., 48., 56., 67., 80., 94., 111., 132., 154., 179., 207., 236.,
        300., 400.,
    ];
    let kp = |i: usize| (i as f64 - 1.0) / 3.0; // kp_array(i), i >= 2
    if ap == 0 {
        return 0.0;
    }
    if ap == 1 {
        return kp(2) / 2.;
    }
    if ap < 8 && ap > 1 {
        return kp(ap as usize);
    }
    let xl_ap = (ap as f64).ln();
    let mut i = 8usize;
    loop {
        let alap = APA[i - 1].ln();
        if xl_ap > alap {
            i += 1;
            if i <= 28 {
                continue;
            }
        }
        break;
    }
    // As in the original, i can pass 28 for ap > 400 (reading past the
    // table); keep it at the last segment.
    let i = i.min(28);
    let (a1, a0) = (APA[i - 1].ln(), APA[i - 2].ln());
    let slope = (kp(i) - kp(i - 1)) / (a1 - a0);
    kp(i) + slope * (xl_ap - a1)
}

/// The tables of the storm models.
#[derive(Clone, Debug)]
pub struct StormTables {
    cormag: Vec<f64>,
    storme: Vec<f64>,
    aurora: Vec<f64>,
}

impl StormTables {
    pub fn new() -> Self {
        StormTables { cormag: section(Sec::Cormag), storme: section(Sec::Storme), aurora: section(Sec::Aurora) }
    }

    /// `CONVER`: corrected geomagnetic latitude.
    pub fn conver(&self, rga: f64, rgo: f64) -> f64 {
        let rla = rga + 90.;
        let rlo = if rgo == 360. { 0. } else { rgo };
        let la1 = (rla / 2.) as usize + 1;
        let la2 = (la1 + 1).min(91);
        let lo1 = (rlo / 18.) as usize + 1;
        let lo2 = lo1 % 20 + 1;
        let cm = |lo: usize, la: usize| self.cormag.get((lo - 1) + 20 * (la - 1)).copied().unwrap_or(f64::NAN);
        let (gm1, gm2, gm3, gm4) = (cm(lo1, la1), cm(lo1, la2), cm(lo2, la1), cm(lo2, la2));
        let x = rla / 2.0 - (rla / 2.0).trunc();
        let y = rlo / 18.0 - (rlo / 18.0).trunc();
        let gmla = gm1 * (1. - x) * (1. - y) + gm2 * (1. - y) * x + gm3 * y * (1. - x) + gm4 * x * y;
        90. - gmla
    }

    /// `STORM`: foF2 storm/quiet ratio for 13 integer ap values.
    pub fn storm(&self, ap: &[i32; 13], rga: f64, rgo: f64, ut: i32, doy: i32) -> f64 {
        const C3: [f64; 20] = [
            0., 0., 0., 0., 0., -9.44e-12, 0., 3.04e-12, 0., 9.32e-12, -1.07e-11, 0., 0., 0., 1.09e-11, 0., 0., 0., 0., -1.01e-11,
        ];
        const C2: [f64; 20] = [
            1.16e-08, 0., 0., -1.46e-08, 0., 9.86e-08, 2.25e-08, -1.67e-08, -1.62e-08, -9.42e-08, 1.17e-07, 4.32e-08, 3.97e-08,
            3.13e-08, -8.04e-08, 3.91e-08, 2.58e-08, 3.45e-08, 4.76e-08, 1.13e-07,
        ];
        const C1: [f64; 20] = [
            -9.17e-05, -1.37e-05, 0., 7.14e-05, 0., -3.21e-04, -1.66e-04, -4.10e-05, 1.36e-04, 2.29e-04, -3.89e-04, -3.08e-04,
            -2.81e-04, -1.90e-04, 4.76e-05, -2.80e-04, -2.07e-04, -2.91e-04, -3.30e-04, -4.04e-04,
        ];
        const C0: [f64; 20] = [
            1.0136, 1.0478, 1.00, 1.0258, 1.00, 1.077, 1.0543, 1.0103, 9.9927e-01, 9.6876e-01, 1.0971, 1.0971, 1.0777, 1.1134,
            1.0237, 1.0703, 1.0248, 1.0945, 1.1622, 1.1393,
        ];
        const FAP: [f64; 36] = [
            0., 0., 0.037037037, 0.074074074, 0.111111111, 0.148148148, 0.185185185, 0.222222222, 0.259259259, 0.296296296,
            0.333333333, 0.37037037, 0.407407407, 0.444444444, 0.481481481, 0.518518519, 0.555555556, 0.592592593, 0.62962963,
            0.666666667, 0.703703704, 0.740740741, 0.777777778, 0.814814815, 0.851851852, 0.888888889, 0.925925926, 0.962962963,
            1., 0.66666667, 0.33333334, 0., 0.333333, 0.666666, 1., 0.7,
        ];
        // code(8,6) column-major
        const CODE: [usize; 48] = [
            3, 4, 5, 4, 3, 2, 1, 2, 3, 2, 1, 2, 3, 4, 5, 4, 8, 7, 6, 7, 8, 9, 10, 9, 13, 12, 11, 12, 13, 14, 15, 14, 18, 17, 16, 17,
            18, 19, 20, 19, 18, 17, 16, 17, 18, 19, 20, 19,
        ];
        let rgma = self.conver(rga, rgo);
        let a = |k: usize| ap[k - 1] as f64;
        let mut ape = [0i32; 40];
        ape[1] = ap[0];
        ape[2] = ap[0];
        ape[3] = ((a(1) * 2. + a(2)) / 3.0) as i32;
        ape[37] = ((a(12) + a(13) * 2.) / 3.0) as i32;
        ape[38] = ap[12];
        ape[39] = ap[12];
        for k in 2..=12 {
            let i = k * 3 - 2;
            ape[i] = ((a(k - 1) + a(k) * 2.) / 3.0) as i32;
            ape[i + 1] = ap[k - 1];
            ape[i + 2] = ((a(k) * 2. + a(k + 1)) / 3.0) as i32;
        }
        let ut = if ut == 24 { 0 } else { ut };
        if !(0..=24).contains(&ut) {
            return f64::NAN;
        }
        let k = (ut as usize % 3) + 1;
        let mut rap = 0.0;
        for j in 1..=36 {
            rap += FAP[j - 1] * ape[k + j] as f64;
        }
        if rap <= 200. {
            return 1.0;
        }
        if !(1..=366).contains(&doy) || !(-90.0..=90.0).contains(&rgma) {
            return f64::NAN;
        }
        let mut dayno = doy;
        if rgma < 0.0 {
            dayno = doy + 172;
            if dayno > 365 {
                dayno -= 365;
            }
        }
        let rs = if dayno >= 82 { (dayno as f64 - 82.) / 45.6 + 1. } else { (dayno as f64 + 283.) / 45.6 + 1. };
        let s1 = rs as usize;
        let facs = rs - s1 as f64;
        let mut s2 = s1 + 1;
        if s2 == 9 {
            s2 = 1;
        }
        let rgma = rgma.abs();
        let mut rl = (rgma + 10.) / 20. + 1.;
        if rl == 6.0 {
            rl = 5.9;
        }
        let l1 = rl as usize;
        let facl = rl - l1 as f64;
        let l2 = l1 + 1;
        let code = |s: usize, l: usize| CODE[(s - 1) + 8 * (l - 1)] - 1;
        let poly = |n: usize, r: f64| C3[n] * r.powi(3) + C2[n] * r.powi(2) + C1[n] * r + C0[n];
        let r = if rap < 300. { 300. } else { rap };
        let cf1 = poly(code(s1, l1), r);
        let cf2 = poly(code(s1, l2), r);
        let cf3 = poly(code(s2, l1), r);
        let cf4 = poly(code(s2, l2), r);
        let cf = cf1 * (1. - facs) * (1. - facl) + cf2 * (1. - facs) * facl + cf3 * facs * (1. - facl) + cf4 * facs * facl;
        if rap < 300. {
            (cf - 1.0) * rap / 100. - 2. * cf + 3.
        } else {
            cf
        }
    }

    /// `STORME_AP`: foE storm/quiet ratio (squared density ratio as in
    /// the original's use: foEs = foE * ratio); -5 when undefined.
    pub fn storme_ap(&self, jdoy: i32, xmlat: f64, ap: f64) -> f64 {
        const IDBD: [i32; 5] = [79, 171, 264, 354, 366];
        let nmlg = 37usize;
        let xmlg = |i: usize| -90.0 + 5.0 * (i as f64 - 1.0);
        let mut idxs = 0;
        if jdoy <= IDBD[0] {
            idxs = 1;
        }
        for is in 2..=5 {
            if jdoy > IDBD[is - 2] && jdoy <= IDBD[is - 1] {
                idxs = is;
            }
        }
        if idxs == 0 {
            return -5.0;
        }
        let deld = 2.5;
        let mut idxl = 0;
        if xmlat >= xmlg(1) && xmlat <= xmlg(1) + deld {
            idxl = 1;
        }
        if xmlat > xmlg(nmlg) - deld && xmlat <= xmlg(nmlg) {
            idxl = nmlg;
        }
        for il in 2..nmlg {
            if xmlat > xmlg(il) - deld && xmlat <= xmlg(il) + deld {
                idxl = il;
            }
        }
        if idxl == 0 || self.storme.len() < 555 {
            return -5.0;
        }
        let c = |arr: usize| self.storme[arr * 185 + (idxl - 1) + 37 * (idxs - 1)];
        let sqr = c(0) * ap.powf(c(1)) + c(2);
        sqr.max(1.0)
    }

    /// `auroral_boundary`: CGM latitude of the equatorward boundary at MLT
    /// `xmlt` for Kp `xkp`; -99.99 when xmlt < 0.
    pub fn auroral_boundary(&self, xkp: f64, xmlt: f64) -> f64 {
        if self.aurora.len() < 480 {
            return f64::NAN;
        }
        let xkp = xkp.min(9.0);
        let kp1 = xkp as usize + 1;
        let xkp1 = (xkp as usize) as f64;
        let kp2 = (kp1 + 1).min(10);
        if xmlt < 0.0 {
            return -99.99;
        }
        let z = |i: usize, k: usize| self.aurora[(i - 1) + 48 * (k - 1)];
        let mut i1 = (xmlt / 0.5) as usize + 1;
        if i1 >= 48 {
            i1 = 1;
        }
        let i2 = i1 + 1;
        let mlt = |i: usize| (i as f64 - 1.0) * 0.5;
        let s1 = (z(i2, kp1) - z(i1, kp1)) / (mlt(i2) - mlt(i1));
        let zm1 = z(i1, kp1) + (xmlt - mlt(i1)) * s1;
        let s2 = (z(i2, kp2) - z(i1, kp2)) / (mlt(i2) - mlt(i1));
        let zm2 = z(i1, kp2) + (xmlt - mlt(i1)) * s2;
        zm1 + (xkp - xkp1) * (zm2 - zm1)
    }
}
