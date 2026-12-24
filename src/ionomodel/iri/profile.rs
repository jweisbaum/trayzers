//! The IRI electron density profile (`XE_1` and the region functions
//! `XE1`..`XE6` of `irifun.for`), its helper functions, and the
//! topside corrections of the IRI-cor and IRI-cor2 options.

use super::igrf::UMR;

pub const ARGMAX: f64 = 87.3;

pub fn eptr(x: f64, sc: f64, hx: f64) -> f64 {
    let d1 = (x - hx) / sc;
    if d1.abs() < ARGMAX {
        (1.0 + d1.exp()).ln()
    } else if d1 > 0.0 {
        d1
    } else {
        0.0
    }
}

pub fn epst(x: f64, sc: f64, hx: f64) -> f64 {
    let d1 = (x - hx) / sc;
    if d1.abs() < ARGMAX {
        1.0 / (1.0 + (-d1).exp())
    } else if d1 > 0.0 {
        1.0
    } else {
        0.0
    }
}

pub fn epla(x: f64, sc: f64, hx: f64) -> f64 {
    let d1 = (x - hx) / sc;
    if d1.abs() < ARGMAX {
        let d0 = d1.exp();
        let d2 = 1.0 + d0;
        d0 / (d2 * d2)
    } else {
        0.0
    }
}

/// `HPOL`: day value `tw` and night value `xnw` joined by Epstein steps
/// at sunrise `sa` and sunset `su`.
pub fn hpol(hour: f64, tw: f64, xnw: f64, sa: f64, su: f64, dsa: f64, dsu: f64) -> f64 {
    if su.abs() > 25.0 {
        return if su > 0.0 { tw } else { xnw };
    }
    xnw + (tw - xnw) * epst(hour, dsa, sa) + (xnw - tw) * epst(hour, dsu, su)
}

/// `BOOKER`: piecewise-linear profile through (ah, av) with Epstein
/// transitions of thickness `d` (n-2 of them).
pub fn booker(h: f64, ah: &[f64], av: &[f64], d: &[f64]) -> f64 {
    let n = ah.len();
    let mut st_prev = (av[1] - av[0]) / (ah[1] - ah[0]);
    let mut sum = av[0] + st_prev * (h - ah[0]);
    for i in 0..n - 2 {
        let aa = eptr(h, d[i], ah[i + 1]);
        let bb = eptr(ah[i], d[i], ah[i + 1]);
        let st = (av[i + 2] - av[i + 1]) / (ah[i + 2] - ah[i + 1]);
        sum += (st - st_prev) * (aa - bb) * d[i];
        st_prev = st;
    }
    sum
}

/// `SOCO`: (declination, zenith angle, sunrise, sunset) for local day
/// `ld`, local hour `t`, at `height` km.
pub fn soco(ld: f64, t: f64, flat: f64, elon: f64, height: f64) -> (f64, f64, f64, f64) {
    let dtr = UMR;
    let humr = std::f64::consts::PI / 12.0;
    let (p1, p2, p3, p4, p6) = (0.017203534, 0.034407068, 0.051610602, 0.068814136, 0.103221204);
    let wlon = 360.0 - elon;
    let td = ld + (t + wlon / 15.0) / 24.0;
    let te = td + 0.9369;
    let dcl = 23.256 * (p1 * (te - 82.242)).sin() + 0.381 * (p2 * (te - 44.855)).sin() + 0.167 * (p3 * (te - 23.355)).sin()
        - 0.013 * (p4 * (te + 11.97)).sin()
        + 0.011 * (p6 * (te - 10.41)).sin()
        + 0.339137;
    let dc = dcl * dtr;
    let tf = te - 0.5;
    let eqt = -7.38 * (p1 * (tf - 4.)).sin() - 9.87 * (p2 * (tf + 9.)).sin() + 0.27 * (p3 * (tf - 53.)).sin()
        - 0.2 * (p4 * (tf - 17.)).cos();
    let et = eqt * dtr / 4.0;
    let fa = flat * dtr;
    let phi = humr * (t - 12.0) + et;
    let a = fa.sin() * dc.sin();
    let b = fa.cos() * dc.cos();
    let cosx = (a + b * phi.cos()).clamp(-1.0, 1.0);
    let zenith = cosx.acos() / dtr;
    let (rise, set) = sun_times(a, b, et, flat, ld, height);
    (dcl, zenith, rise, set)
}

/// The sunrise/sunset part of `SOCO` for a given a, b and equation of time.
pub fn sun_times(a: f64, b: f64, et: f64, flat: f64, ld: f64, height: f64) -> (f64, f64) {
    let h = height * 1000.0;
    let chih = 90.83 + 0.0347 * h.sqrt();
    let ch = (chih * UMR).cos();
    sun_times_ch(a, b, et, flat, ld, ch)
}

pub fn sun_times_ch(a: f64, b: f64, et: f64, flat: f64, ld: f64, ch: f64) -> (f64, f64) {
    let humr = std::f64::consts::PI / 12.0;
    let cosphi = (ch - a) / b;
    let mut secphi = 999999.0;
    if cosphi != 0.0 {
        secphi = 1.0 / cosphi;
    }
    if secphi > -1.0 && secphi <= 0.0 {
        return (99.0, 99.0);
    }
    if secphi > 0.0 && secphi < 1.0 {
        return (-99.0, -99.0);
    }
    let cosx = cosphi.clamp(-1.0, 1.0);
    let phi = cosx.acos() / humr;
    let et = et / humr;
    let mut rise = 12.0 - phi - et;
    let mut set = 12.0 + phi - et;
    if rise < 0.0 {
        rise += 24.0;
    }
    if set >= 24.0 {
        set -= 24.0;
    }
    if rise > set {
        let sunx = 99.0f64.copysign(flat);
        if ld > 91.0 && ld < 273.0 {
            return (sunx, sunx);
        }
        return (-sunx, -sunx);
    }
    (rise, set)
}

/// `REGFA1`: regula falsi for f(x) = fw between x11 and x22; None when
/// the end values do not bracket fw (SCHALT).
pub fn regfa1(x11: f64, x22: f64, fx11: f64, fx22: f64, eps: f64, fw: f64, f: &dyn Fn(f64) -> f64) -> Option<f64> {
    let mut ep = eps;
    let (mut x1, mut x2) = (x11, x22);
    let mut f1 = fx11 - fw;
    let mut f2 = fx22 - fw;
    let mut k = false;
    let mut ng = 2.0f64;
    let mut lfd = 0;
    if f1 * f2 > 0.0 {
        return None;
    }
    let mut l1 = false;
    let mut x = (x1 * f2 - x2 * f1) / (f2 - f1);
    for _ in 0..2000 {
        if !x.is_finite() {
            return Some(x);
        }
        let fx = f(x) - fw;
        lfd += 1;
        if lfd > 20 {
            ep *= 10.0;
            lfd = 0;
        }
        let links = f1 * fx > 0.0;
        k = !k;
        if links {
            x1 = x;
            f1 = fx;
        } else {
            x2 = x;
            f2 = fx;
        }
        if (x2 - x1).abs() <= ep {
            return Some(x);
        }
        if k {
            l1 = links;
            let mut dx = (x2 - x1) / ng;
            if !links {
                dx *= ng - 1.0;
            }
            x = x1 + dx;
            continue;
        }
        if links != l1 {
            ng *= 2.0;
        }
        x = (x1 * f2 - x2 * f1) / (f2 - f1);
    }
    Some(x)
}

/// `TAL`: coefficients of the E-valley polynomial; None if the valley
/// cannot be modelled (AUS6). `sdelta` is the signed depth.
pub fn tal(shabr: f64, sdelta: f64, shbr: f64, sdtdh0: f64) -> (Option<[f64; 4]>, f64) {
    let mut sdelta = sdelta;
    if shbr <= 0.0 {
        return (None, sdelta);
    }
    let mut z1 = -sdelta / (100.0 * shabr * shabr);
    if sdelta <= 0.0 {
        sdelta = -sdelta;
        z1 = (1.0 - sdelta / 100.0).ln() / (shabr * shabr);
    }
    let z3 = sdtdh0 / (2.0 * shbr);
    let z4 = shabr - shbr;
    let mut spt = [0.0; 4];
    spt[3] = 2.0 * (z1 * (shbr - 2.0 * shabr) * shbr + z3 * z4 * shabr) / (shabr * shbr * z4 * z4 * z4);
    spt[2] = z1 * (2.0 * shbr - 3.0 * shabr) / (shabr * z4 * z4) - (2. * shabr + shbr) * spt[3];
    spt[1] = -2.0 * z1 / shabr - 2.0 * shabr * spt[2] - 3.0 * shabr * shabr * spt[3];
    spt[0] = z1 - shabr * (spt[1] + shabr * (spt[2] + shabr * spt[3]));
    let b = 4. * spt[2] / (5. * spt[3]) + shabr;
    let c = -2. * spt[0] / (5. * spt[3] * shabr);
    let z2 = b * b / 4. - c;
    let mut aus6 = false;
    if z2 >= 0.0 {
        let z3 = z2.sqrt();
        let z1 = b / 2.;
        let mut z2 = -z1 + z3;
        if z2 > 0.0 && z2 < shbr {
            aus6 = true;
        }
        if z3.abs() > 1e-15 {
            z2 = -z1 - z3;
            if z2 > 0.0 && z2 < shbr {
                aus6 = true;
            }
        } else {
            z2 = c / z2;
            if z2 > 0.0 && z2 < shbr {
                aus6 = true;
            }
        }
    }
    (if aus6 { None } else { Some(spt) }, sdelta)
}

/// `TOPQ`: the NeQuick topside.
pub fn topq(h: f64, no: f64, hmax: f64, ho: f64) -> f64 {
    let g = 0.125;
    let rfac = 100.0;
    let dh = h - hmax;
    let g1 = g * dh;
    let z = dh / (ho * (1.0 + rfac * g1 / (rfac * ho + g1)));
    if z > 40.0 {
        return 0.0;
    }
    let ee = z.exp();
    let ep = if ee > 1.0e7 { 4.0 / ee } else { 4.0 * ee / ((1.0 + ee) * (1.0 + ee)) };
    no * ep
}

/// The data of `tops_cor2`.
const TC2_PA: [f64; 72] = [
    0., 0., -2.4, -2.4, 0., 0., 0., 0., -1.6, -1.6, 0., 0., 0., 0., -2.2, -2.2, 0., 0., 0., 0., 0.0185, 0.0185, 0., 0., 0., 0.,
    0.018, 0.018, 0., 0., 0., 0., 0.0175, 0.0175, 0., 0., 0., 0., -1.1, -1.1, 0., 0., 0., 0., -0.7, -0.7, 0., 0., 0., 0., -1.4,
    -1.4, 0., 0., 0., 0., 0.007, 0.007, 0., 0., 0., 0., 0.005, 0.005, 0., 0., 0., 0., 0.01, 0.01, 0., 0.,
];
const TC2_HA: [f64; 72] = [
    0., 200., 600., 900., 1400., 1700., 0., 550., 700., 1100., 1400., 1700., 0., 200., 600., 950., 1600., 1700., 0., 300., 650.,
    750., 1300., 1700., 0., 450., 750., 850., 1400., 1700., 0., 300., 650., 750., 1500., 1700., 0., 400., 500., 900., 1200., 1700.,
    0., 400., 500., 900., 1200., 1700., 0., 350., 550., 800., 1200., 1700., 0., 400., 500., 750., 900., 1700., 0., 400., 550.,
    750., 900., 1700., 0., 400., 550., 750., 900., 1700.,
];
pub const TC2_XMOD: [f64; 7] = [-90., -60., -25., 0., 25., 60., 90.];

/// AP01(J2,K,L3) of `tops_cor2` at height `xh`: index j2 + 3*(k + 2*l3).
pub fn tops_cor2_ap(xh: f64) -> [f64; 12] {
    let thh = [30.0; 4];
    let mut ap = [0.0; 12];
    for l3 in 0..2 {
        for k in 0..2 {
            for j2 in 0..3 {
                let base = 6 * (j2 + 3 * (k + 2 * l3));
                ap[j2 + 3 * (k + 2 * l3)] = booker(xh, &TC2_HA[base..base + 6], &TC2_PA[base..base + 6], &thh);
            }
        }
    }
    ap
}

/// Weights w such that BOOKER(vmod, 7, XMOD, BV, THHB) = sum w_i BV_i
/// (BOOKER is linear in the anchor values).
pub fn tops_cor2_weights(vmod: f64) -> [f64; 7] {
    let mut w = [0.0; 7];
    for i in 0..7 {
        let mut bv = [0.0; 7];
        bv[i] = 1.0;
        w[i] = booker(vmod, &TC2_XMOD, &bv, &[0.1; 5]);
    }
    w
}

/// A01 of `tops_cor2` from the AP01 values and modip weights:
/// [(day A0, day A1), (night A0, night A1)].
pub fn tops_cor2_a01(ap: &[f64; 12], w: &[f64; 7]) -> [[f64; 2]; 2] {
    let mut a = [[0.0; 2]; 2];
    for (l4, row) in a.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().enumerate() {
            // PB(1..7,K,L4) = 0, 0, ap(1), ap(2), ap(3), 0, 0
            let ix = |j2: usize| ap[j2 + 3 * (k + 2 * l4)];
            *v = w[2] * ix(0) + w[3] * ix(1) + w[4] * ix(2);
        }
    }
    a
}

/// The parameters of one profile (the COMMON blocks of IRI_SUB).
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub hmf2: f64,
    pub nmf2: f64,
    /// HMF1 as XE_1 sees it (HZ when there is no F1 layer).
    pub hmf1: f64,
    pub f1reg: bool,
    pub b0: f64,
    pub b1: f64,
    pub c1: f64,
    pub hz: f64,
    pub t: f64,
    pub hst: f64,
    pub hme: f64,
    pub nme: f64,
    pub hef: f64,
    pub enight: bool,
    pub e: [f64; 4],
    pub hmd: f64,
    pub nmd: f64,
    pub hdx: f64,
    /// Lower end of the D region's shape (HMD + F(3) of IRI_SUB), km.
    pub hdl: f64,
    pub d1: f64,
    pub xkk: f64,
    pub fp30: f64,
    pub fp3u: f64,
    pub fp1: f64,
    pub fp2: f64,
    pub beta: f64,
    pub eta: f64,
    pub delta: f64,
    pub zeta: f64,
    pub b2top: f64,
    pub itopn: u8,
    /// eptr(x0, beta, 394.5) and eptr(x0, 100, 300) of XE1, set by
    /// [`Profile::set_topside`].
    pub ex0: [f64; 2],
}

impl Profile {
    /// Sets beta, eta, zeta, delta of the IRI-2001 topside.
    pub fn set_topside(&mut self, beta: f64, eta: f64, zeta: f64, delta: f64) {
        self.beta = beta;
        self.eta = eta;
        self.zeta = zeta;
        self.delta = delta;
        let x0 = 300. - delta;
        self.ex0 = [eptr(x0, beta, 394.5), eptr(x0, 100., 300.0)];
    }

    /// `XE1`, the topside, with the corrections tcor1 and tcor2.
    pub fn xe1(&self, h: f64, tcor1: f64, tcor2: f64) -> f64 {
        if self.itopn == 2 {
            return topq(h, self.nmf2, self.hmf2, self.b2top);
        }
        let dxdh = (1000. - self.hmf2) / 700.;
        let x0 = 300. - self.delta;
        let xmx0 = (h - self.hmf2) / dxdh;
        let x = xmx0 + x0;
        let eptr1 = eptr(x, self.beta, 394.5) - self.ex0[0];
        let eptr2 = eptr(x, 100., 300.0) - self.ex0[1];
        let y = (self.beta * self.eta * eptr1 + self.zeta * (100. * eptr2 - xmx0)) * dxdh;
        let yc = (-y + tcor1 + tcor2).clamp(-ARGMAX, ARGMAX);
        self.nmf2 * yc.exp()
    }

    /// `XE2`, the F2 bottomside.
    pub fn xe2(&self, h: f64) -> f64 {
        let mut x = (self.hmf2 - h) / self.b0;
        if x <= 0.0 {
            x = 0.0;
        }
        let z = x.powf(self.b1).min(ARGMAX);
        self.nmf2 * (-z).exp() / x.cosh()
    }

    /// `XE3_1`, the F1 layer.
    pub fn xe3(&self, h: f64) -> f64 {
        let mut h1bar = h;
        if self.f1reg {
            h1bar = self.hmf1 * (1.0 - ((self.hmf1 - h) / self.hmf1).powf(1.0 + self.c1));
        }
        self.xe2(h1bar)
    }

    /// `XE4_1`, the intermediate region.
    pub fn xe4(&self, h: f64) -> f64 {
        if self.hst < 0.0 {
            return self.nme + self.t * (h - self.hef);
        }
        let haha = if self.hst == self.hef {
            h
        } else {
            let d = self.hz - self.hst;
            let t = d * d / (self.hst - self.hef);
            if self.hst > self.hef {
                self.hz + 0.5 * t - (t * (0.25 * t + self.hz - h)).sqrt()
            } else {
                self.hz + 0.5 * t + (t * (0.25 * t + self.hz - h)).sqrt()
            }
        };
        let mut h2bar = haha;
        if self.f1reg {
            h2bar = self.hmf1 * (1.0 - ((self.hmf1 - haha) / self.hmf1).powf(1.0 + self.c1));
        }
        self.xe2(h2bar)
    }

    /// `XE5`, the E valley.
    pub fn xe5(&self, h: f64) -> f64 {
        let t3 = h - self.hme;
        let e = &self.e;
        let t1 = t3 * t3 * (e[0] + t3 * (e[1] + t3 * (e[2] + t3 * e[3])));
        if self.enight {
            self.nme * t1.exp()
        } else {
            self.nme * (1.0 + t1)
        }
    }

    /// `XE6`, the D and lower E region.
    pub fn xe6(&self, h: f64) -> f64 {
        if h > self.hdx {
            let z = self.hme - h;
            return self.nme * (-self.d1 * z.powf(self.xkk)).exp();
        }
        let z = h - self.hmd;
        let fp3 = if z > 0.0 { self.fp30 } else { self.fp3u };
        self.nmd * (z * (self.fp1 + z * (self.fp2 + z * fp3))).exp()
    }

    /// `XE_1` with the topside corrections given.
    pub fn xe(&self, h: f64, tcor1: f64, tcor2: f64) -> f64 {
        let hmf1 = if self.f1reg { self.hmf1 } else { self.hmf2 };
        if h >= self.hmf2 {
            self.xe1(h, tcor1, tcor2)
        } else if h >= hmf1 {
            self.xe2(h)
        } else if h >= self.hz {
            self.xe3(h)
        } else if h >= self.hef {
            self.xe4(h)
        } else if h >= self.hme {
            self.xe5(h)
        } else {
            self.xe6(h)
        }
    }
}
