//! NRLMSISE-00 neutral atmosphere, as E-CHAIM's precipitation part runs it
//! (`nrlmsise00.c`, `nrlmsise-00_data.c`, `runNRLMSISE.c`): switch 0 off
//! (cgs units), all others on, daily ap only.
//!
//! NRLMSISE-00 was developed by M. Picone, A. Hedin and D. Drob (Naval
//! Research Laboratory); the C version is by Dominik Brodowski (release
//! 20041227), distributed with E-CHAIM. Only `gtd7` is ported.

const MSIS_BIN: &[u8] = include_bytes!("../../../assets/echaim_msis.bin");

pub struct Params {
    pt: Vec<f64>,
    pd: Vec<f64>,
    ps: Vec<f64>,
    pdl: Vec<f64>,
    ptm: Vec<f64>,
    pdm: Vec<f64>,
    ptl: Vec<f64>,
    pma: Vec<f64>,
    pavgm: Vec<f64>,
}

impl Params {
    pub fn embedded() -> Self {
        assert!(&MSIS_BIN[..4] == b"ECHM", "MSIS asset");
        let mut at = 4;
        let mut take = |n: usize| -> Vec<f64> {
            let v = MSIS_BIN[at..at + n * 8].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
            at += n * 8;
            v
        };
        let pt = take(150);
        let pd = take(1350);
        let ps = take(150);
        let pdl = take(50);
        let ptm = take(10);
        let pdm = take(80);
        let ptl = take(400);
        let mut pma = take(1000);
        let _sam = take(100);
        let pavgm = take(10);
        // `glob7s` sets the parameter-set marker where it is 0.
        for k in 0..10 {
            if pma[k * 100 + 99] == 0.0 {
                pma[k * 100 + 99] = 2.0;
            }
        }
        Self { pt, pd, ps, pdl, ptm, pdm, ptl, pma, pavgm }
    }
    fn pd(&self, i: usize) -> &[f64] {
        &self.pd[i * 150..(i + 1) * 150]
    }
    fn pdl(&self, i: usize, j: usize) -> f64 {
        self.pdl[i * 25 + j]
    }
    fn pdm(&self, i: usize, j: usize) -> f64 {
        self.pdm[i * 10 + j]
    }
    fn ptl(&self, i: usize) -> &[f64] {
        &self.ptl[i * 100..(i + 1) * 100]
    }
    fn pma(&self, i: usize) -> &[f64] {
        &self.pma[i * 100..(i + 1) * 100]
    }
}

/// Inputs of one call.
#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub doy: i64,
    pub sec: f64,
    pub alt: f64,
    pub g_lat: f64,
    pub g_long: f64,
    pub lst: f64,
    pub f107a: f64,
    pub f107: f64,
    pub ap: f64,
}

/// Densities (cm^-3; d[5] total mass g cm^-3) and temperatures (exospheric, at the height).
#[derive(Clone, Copy, Debug, Default)]
pub struct Output {
    pub d: [f64; 9],
    pub t: [f64; 2],
}

/// The state the C keeps in file-level statics during one call.
struct Ctx<'a> {
    p: &'a Params,
    gsurf: f64,
    re: f64,
    dm28: f64,
    meso_tn1: [f64; 5],
    meso_tn2: [f64; 4],
    meso_tn3: [f64; 5],
    meso_tgn1: [f64; 2],
    meso_tgn2: [f64; 2],
    meso_tgn3: [f64; 2],
    dfa: f64,
    plg: [[f64; 9]; 4],
    ctloc: f64,
    stloc: f64,
    c2tloc: f64,
    s2tloc: f64,
    s3tloc: f64,
    c3tloc: f64,
    apdf: f64,
    /// Results of `globe7` and `glob7s` by parameter set: they depend on
    /// everything but the height, so a column computes each once.
    memo: Vec<(usize, bool, f64)>,
}

// Switches: sw[0] = 0 (cgs units), every other 1 (so sw == swc == 1).
const SW: f64 = 1.0;

fn ccor(alt: f64, r: f64, h1: f64, zh: f64) -> f64 {
    let e = (alt - zh) / h1;
    if e > 70.0 {
        return 1.0;
    }
    if e < -70.0 {
        return r.exp();
    }
    (r / (1.0 + e.exp())).exp()
}

fn ccor2(alt: f64, r: f64, h1: f64, zh: f64, h2: f64) -> f64 {
    let e1 = (alt - zh) / h1;
    let e2 = (alt - zh) / h2;
    if e1 > 70.0 || e2 > 70.0 {
        return 1.0;
    }
    if e1 < -70.0 && e2 < -70.0 {
        return r.exp();
    }
    (r / (1.0 + 0.5 * (e1.exp() + e2.exp()))).exp()
}

fn dnet(dd: f64, dm: f64, zhm: f64, xmm: f64, xm: f64) -> f64 {
    let a = zhm / (xmm - xm);
    let mut dd = dd;
    if !(dm > 0.0 && dd > 0.0) {
        if dd == 0.0 && dm == 0.0 {
            dd = 1.0;
        }
        if dm == 0.0 {
            return dd;
        }
        if dd == 0.0 {
            return dm;
        }
    }
    let ylog = a * (dm / dd).ln();
    if ylog < -10.0 {
        return dd;
    }
    if ylog > 10.0 {
        return dm;
    }
    dd * (1.0 + ylog.exp()).powf(1.0 / a)
}

fn splini(xa: &[f64], ya: &[f64], y2a: &[f64], n: usize, x: f64) -> f64 {
    let mut yi = 0.0;
    let mut klo = 0;
    let mut khi = 1;
    while x > xa[klo] && khi < n {
        let mut xx = x;
        if khi < n - 1 {
            xx = if x < xa[khi] { x } else { xa[khi] };
        }
        let h = xa[khi] - xa[klo];
        let a = (xa[khi] - xx) / h;
        let b = (xx - xa[klo]) / h;
        let a2 = a * a;
        let b2 = b * b;
        yi += ((1.0 - a2) * ya[klo] / 2.0
            + b2 * ya[khi] / 2.0
            + ((-(1.0 + a2 * a2) / 4.0 + a2 / 2.0) * y2a[klo] + (b2 * b2 / 4.0 - b2 / 2.0) * y2a[khi]) * h * h / 6.0)
            * h;
        klo += 1;
        khi += 1;
    }
    yi
}

fn splint(xa: &[f64], ya: &[f64], y2a: &[f64], n: usize, x: f64) -> f64 {
    let mut klo = 0;
    let mut khi = n - 1;
    while khi - klo > 1 {
        let k = (khi + klo) / 2;
        if xa[k] > x {
            khi = k;
        } else {
            klo = k;
        }
    }
    let h = xa[khi] - xa[klo];
    let a = (xa[khi] - x) / h;
    let b = (x - xa[klo]) / h;
    a * ya[klo] + b * ya[khi] + ((a * a * a - a) * y2a[klo] + (b * b * b - b) * y2a[khi]) * h * h / 6.0
}

fn spline(x: &[f64], y: &[f64], n: usize, yp1: f64, ypn: f64, y2: &mut [f64]) {
    let mut u = [0.0; 10];
    if yp1 > 0.99e30 {
        y2[0] = 0.0;
        u[0] = 0.0;
    } else {
        y2[0] = -0.5;
        u[0] = (3.0 / (x[1] - x[0])) * ((y[1] - y[0]) / (x[1] - x[0]) - yp1);
    }
    for i in 1..n - 1 {
        let sig = (x[i] - x[i - 1]) / (x[i + 1] - x[i - 1]);
        let p = sig * y2[i - 1] + 2.0;
        y2[i] = (sig - 1.0) / p;
        u[i] = (6.0 * ((y[i + 1] - y[i]) / (x[i + 1] - x[i]) - (y[i] - y[i - 1]) / (x[i] - x[i - 1]))
            / (x[i + 1] - x[i - 1])
            - sig * u[i - 1])
            / p;
    }
    let (qn, un) = if ypn > 0.99e30 {
        (0.0, 0.0)
    } else {
        (0.5, (3.0 / (x[n - 1] - x[n - 2])) * (ypn - (y[n - 1] - y[n - 2]) / (x[n - 1] - x[n - 2])))
    };
    y2[n - 1] = (un - qn * u[n - 2]) / (qn * y2[n - 2] + 1.0);
    for k in (0..n - 1).rev() {
        y2[k] = y2[k] * y2[k + 1] + u[k];
    }
}

impl<'a> Ctx<'a> {
    fn zeta(&self, zz: f64, zl: f64) -> f64 {
        (zz - zl) * (self.re + zl) / (self.re + zz)
    }

    fn scalh(&self, alt: f64, xm: f64, temp: f64) -> f64 {
        let g = self.gsurf / (1.0 + alt / self.re).powi(2);
        831.4 * temp / (g * xm)
    }

    #[allow(clippy::too_many_arguments)]
    fn densm(&self, alt: f64, d0: f64, xm: f64, tz: &mut f64) -> f64 {
        let zn3 = [32.5, 20.0, 15.0, 10.0, 0.0];
        let zn2 = [72.5, 55.0, 45.0, 32.5];
        let rgas = 831.4;
        let mut xs = [0.0; 10];
        let mut ys = [0.0; 10];
        let mut y2out = [0.0; 10];
        let mut densm_tmp = d0;
        if alt > zn2[0] {
            return if xm == 0.0 { *tz } else { d0 };
        }
        let z = if alt > zn2[3] { alt } else { zn2[3] };
        let mn = 4;
        let (z1, z2) = (zn2[0], zn2[mn - 1]);
        let (t1, t2) = (self.meso_tn2[0], self.meso_tn2[mn - 1]);
        let zg = self.zeta(z, z1);
        let zgdif = self.zeta(z2, z1);
        for k in 0..mn {
            xs[k] = self.zeta(zn2[k], z1) / zgdif;
            ys[k] = 1.0 / self.meso_tn2[k];
        }
        let yd1 = -self.meso_tgn2[0] / (t1 * t1) * zgdif;
        let yd2 = -self.meso_tgn2[1] / (t2 * t2) * zgdif * ((self.re + z2) / (self.re + z1)).powi(2);
        spline(&xs, &ys, mn, yd1, yd2, &mut y2out);
        let x = zg / zgdif;
        let y = splint(&xs, &ys, &y2out, mn, x);
        *tz = 1.0 / y;
        if xm != 0.0 {
            let glb = self.gsurf / (1.0 + z1 / self.re).powi(2);
            let gamm = xm * glb * zgdif / rgas;
            let yi = splini(&xs, &ys, &y2out, mn, x);
            let expl = (gamm * yi).min(50.0);
            densm_tmp = densm_tmp * (t1 / *tz) * (-expl).exp();
        }
        if alt > zn3[0] {
            return if xm == 0.0 { *tz } else { densm_tmp };
        }
        let z = alt;
        let mn = 5;
        let (z1, z2) = (zn3[0], zn3[mn - 1]);
        let (t1, t2) = (self.meso_tn3[0], self.meso_tn3[mn - 1]);
        let zg = self.zeta(z, z1);
        let zgdif = self.zeta(z2, z1);
        for k in 0..mn {
            xs[k] = self.zeta(zn3[k], z1) / zgdif;
            ys[k] = 1.0 / self.meso_tn3[k];
        }
        let yd1 = -self.meso_tgn3[0] / (t1 * t1) * zgdif;
        let yd2 = -self.meso_tgn3[1] / (t2 * t2) * zgdif * ((self.re + z2) / (self.re + z1)).powi(2);
        spline(&xs, &ys, mn, yd1, yd2, &mut y2out);
        let x = zg / zgdif;
        let y = splint(&xs, &ys, &y2out, mn, x);
        *tz = 1.0 / y;
        if xm != 0.0 {
            let glb = self.gsurf / (1.0 + z1 / self.re).powi(2);
            let gamm = xm * glb * zgdif / rgas;
            let yi = splini(&xs, &ys, &y2out, mn, x);
            let expl = (gamm * yi).min(50.0);
            densm_tmp = densm_tmp * (t1 / *tz) * (-expl).exp();
        }
        if xm == 0.0 {
            *tz
        } else {
            densm_tmp
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn densu(&mut self, alt: f64, dlb: f64, tinf: f64, tlb: f64, xm: f64, alpha: f64, tz: &mut f64, zlb: f64, s2: f64, zn1: &[f64; 5]) -> f64 {
        let rgas = 831.4;
        let mut xs = [0.0; 5];
        let mut ys = [0.0; 5];
        let mut y2out = [0.0; 5];
        let za = zn1[0];
        let z = if alt > za { alt } else { za };
        let zg2 = self.zeta(z, zlb);
        let tt = tinf - (tinf - tlb) * (-s2 * zg2).exp();
        let ta = tt;
        *tz = tt;
        let mut densu_temp = *tz;
        let (mut x, mut z1, mut t1, mut zgdif) = (0.0, 0.0, 0.0, 0.0);
        let mn = 5;
        if alt < za {
            let dta = (tinf - ta) * s2 * ((self.re + zlb) / (self.re + za)).powi(2);
            self.meso_tgn1[0] = dta;
            self.meso_tn1[0] = ta;
            let z = if alt > zn1[mn - 1] { alt } else { zn1[mn - 1] };
            z1 = zn1[0];
            let z2 = zn1[mn - 1];
            t1 = self.meso_tn1[0];
            let t2 = self.meso_tn1[mn - 1];
            let zg = self.zeta(z, z1);
            zgdif = self.zeta(z2, z1);
            for k in 0..mn {
                xs[k] = self.zeta(zn1[k], z1) / zgdif;
                ys[k] = 1.0 / self.meso_tn1[k];
            }
            let yd1 = -self.meso_tgn1[0] / (t1 * t1) * zgdif;
            let yd2 = -self.meso_tgn1[1] / (t2 * t2) * zgdif * ((self.re + z2) / (self.re + z1)).powi(2);
            spline(&xs, &ys, mn, yd1, yd2, &mut y2out);
            x = zg / zgdif;
            let y = splint(&xs, &ys, &y2out, mn, x);
            *tz = 1.0 / y;
            densu_temp = *tz;
        }
        if xm == 0.0 {
            return densu_temp;
        }
        let glb = self.gsurf / (1.0 + zlb / self.re).powi(2);
        let gamma = xm * glb / (s2 * rgas * tinf);
        let mut expl = (-s2 * gamma * zg2).exp();
        if expl > 50.0 {
            expl = 50.0;
        }
        if tt <= 0.0 {
            expl = 50.0;
        }
        let densa = dlb * (tlb / tt).powf(1.0 + alpha + gamma) * expl;
        densu_temp = densa;
        if alt >= za {
            return densu_temp;
        }
        let glb = self.gsurf / (1.0 + z1 / self.re).powi(2);
        let gamm = xm * glb * zgdif / rgas;
        let yi = splini(&xs, &ys, &y2out, mn, x);
        let mut expl = gamm * yi;
        if expl > 50.0 {
            expl = 50.0;
        }
        if *tz <= 0.0 {
            expl = 50.0;
        }
        densu_temp * (t1 / *tz).powf(1.0 + alpha) * (-expl).exp()
    }

    fn globe7(&mut self, p: &[f64], input: &Input) -> f64 {
        let key = p.as_ptr() as usize;
        if let Some(&(_, _, v)) = self.memo.iter().find(|m| m.0 == key && m.1) {
            return v;
        }
        let v = self.globe7_raw(p, input);
        self.memo.push((key, true, v));
        v
    }

    fn glob7s(&mut self, p: &[f64], input: &Input) -> f64 {
        let key = p.as_ptr() as usize;
        if let Some(&(_, _, v)) = self.memo.iter().find(|m| m.0 == key && !m.1) {
            return v;
        }
        let v = self.glob7s_raw(p, input);
        self.memo.push((key, false, v));
        v
    }

    fn globe7_raw(&mut self, p: &[f64], input: &Input) -> f64 {
        let mut t = [0.0f64; 15];
        let sr = 7.2722e-5;
        let dgtr = 1.74533e-2;
        let dr = 1.72142e-2;
        let hr = 0.2618;
        let tloc = input.lst;
        let c = (input.g_lat * dgtr).sin();
        let s = (input.g_lat * dgtr).cos();
        let c2 = c * c;
        let c4 = c2 * c2;
        let s2 = s * s;
        let plg = &mut self.plg;
        plg[0][1] = c;
        plg[0][2] = 0.5 * (3.0 * c2 - 1.0);
        plg[0][3] = 0.5 * (5.0 * c * c2 - 3.0 * c);
        plg[0][4] = (35.0 * c4 - 30.0 * c2 + 3.0) / 8.0;
        plg[0][5] = (63.0 * c2 * c2 * c - 70.0 * c2 * c + 15.0 * c) / 8.0;
        plg[0][6] = (11.0 * c * plg[0][5] - 5.0 * plg[0][4]) / 6.0;
        plg[1][1] = s;
        plg[1][2] = 3.0 * c * s;
        plg[1][3] = 1.5 * (5.0 * c2 - 1.0) * s;
        plg[1][4] = 2.5 * (7.0 * c2 * c - 3.0 * c) * s;
        plg[1][5] = 1.875 * (21.0 * c4 - 14.0 * c2 + 1.0) * s;
        plg[1][6] = (11.0 * c * plg[1][5] - 6.0 * plg[1][4]) / 5.0;
        plg[2][2] = 3.0 * s2;
        plg[2][3] = 15.0 * s2 * c;
        plg[2][4] = 7.5 * (7.0 * c2 - 1.0) * s2;
        plg[2][5] = 3.0 * c * plg[2][4] - 2.0 * plg[2][3];
        plg[2][6] = (11.0 * c * plg[2][5] - 7.0 * plg[2][4]) / 4.0;
        plg[2][7] = (13.0 * c * plg[2][6] - 8.0 * plg[2][5]) / 5.0;
        plg[3][3] = 15.0 * s2 * s;
        plg[3][4] = 105.0 * s2 * s * c;
        plg[3][5] = (9.0 * c * plg[3][4] - 7.0 * plg[3][3]) / 2.0;
        plg[3][6] = (11.0 * c * plg[3][5] - 8.0 * plg[3][4]) / 3.0;
        let plg = self.plg;
        self.stloc = (hr * tloc).sin();
        self.ctloc = (hr * tloc).cos();
        self.s2tloc = (2.0 * hr * tloc).sin();
        self.c2tloc = (2.0 * hr * tloc).cos();
        self.s3tloc = (3.0 * hr * tloc).sin();
        self.c3tloc = (3.0 * hr * tloc).cos();
        let doy = input.doy as f64;
        let cd32 = (dr * (doy - p[31])).cos();
        let cd18 = (2.0 * dr * (doy - p[17])).cos();
        let cd14 = (dr * (doy - p[13])).cos();
        let cd39 = (2.0 * dr * (doy - p[38])).cos();
        let df = input.f107 - input.f107a;
        self.dfa = input.f107a - 150.0;
        let dfa = self.dfa;
        t[0] = p[19] * df * (1.0 + p[59] * dfa) + p[20] * df * df + p[21] * dfa + p[29] * dfa.powi(2);
        let f1 = 1.0 + (p[47] * dfa + p[19] * df + p[20] * df * df) * SW;
        let f2 = 1.0 + (p[49] * dfa + p[19] * df + p[20] * df * df) * SW;
        t[1] = (p[1] * plg[0][2] + p[2] * plg[0][4] + p[22] * plg[0][6]) + (p[14] * plg[0][2]) * dfa * SW + p[26] * plg[0][1];
        t[2] = p[18] * cd32;
        t[3] = (p[15] + p[16] * plg[0][2]) * cd18;
        t[4] = f1 * (p[9] * plg[0][1] + p[10] * plg[0][3]) * cd14;
        t[5] = p[37] * plg[0][1] * cd39;
        {
            let t71 = (p[11] * plg[1][2]) * cd14 * SW;
            let t72 = (p[12] * plg[1][2]) * cd14 * SW;
            t[6] = f2
                * ((p[3] * plg[1][1] + p[4] * plg[1][3] + p[27] * plg[1][5] + t71) * self.ctloc
                    + (p[6] * plg[1][1] + p[7] * plg[1][3] + p[28] * plg[1][5] + t72) * self.stloc);
        }
        {
            let t81 = (p[23] * plg[2][3] + p[35] * plg[2][5]) * cd14 * SW;
            let t82 = (p[33] * plg[2][3] + p[36] * plg[2][5]) * cd14 * SW;
            t[7] = f2
                * ((p[5] * plg[2][2] + p[41] * plg[2][4] + t81) * self.c2tloc
                    + (p[8] * plg[2][2] + p[42] * plg[2][4] + t82) * self.s2tloc);
        }
        t[13] = f2
            * ((p[39] * plg[3][3] + (p[93] * plg[3][4] + p[46] * plg[3][6]) * cd14 * SW) * self.s3tloc
                + (p[40] * plg[3][3] + (p[94] * plg[3][4] + p[48] * plg[3][6]) * cd14 * SW) * self.c3tloc);
        // Daily ap (switch 9 = 1).
        {
            let apd = input.ap - 4.0;
            let mut p44 = p[43];
            let p45 = p[44];
            if p44 < 0.0 {
                p44 = 1.0e-5;
            }
            self.apdf = apd + (p45 - 1.0) * (apd + ((-p44 * apd).exp() - 1.0) / p44);
            t[8] = self.apdf
                * (p[32]
                    + p[45] * plg[0][2]
                    + p[34] * plg[0][4]
                    + (p[100] * plg[0][1] + p[101] * plg[0][3] + p[102] * plg[0][5]) * cd14 * SW
                    + (p[121] * plg[1][1] + p[122] * plg[1][3] + p[123] * plg[1][5]) * SW * (hr * (tloc - p[124])).cos());
        }
        if input.g_long > -1000.0 {
            t[10] = (1.0 + p[80] * dfa * SW)
                * ((p[64] * plg[1][2]
                    + p[65] * plg[1][4]
                    + p[66] * plg[1][6]
                    + p[103] * plg[1][1]
                    + p[104] * plg[1][3]
                    + p[105] * plg[1][5]
                    + SW * (p[109] * plg[1][1] + p[110] * plg[1][3] + p[111] * plg[1][5]) * cd14)
                    * (dgtr * input.g_long).cos()
                    + (p[90] * plg[1][2]
                        + p[91] * plg[1][4]
                        + p[92] * plg[1][6]
                        + p[106] * plg[1][1]
                        + p[107] * plg[1][3]
                        + p[108] * plg[1][5]
                        + SW * (p[112] * plg[1][1] + p[113] * plg[1][3] + p[114] * plg[1][5]) * cd14)
                        * (dgtr * input.g_long).sin());
            t[11] = (1.0 + p[95] * plg[0][1])
                * (1.0 + p[81] * dfa * SW)
                * (1.0 + p[119] * plg[0][1] * SW * cd14)
                * ((p[68] * plg[0][1] + p[69] * plg[0][3] + p[70] * plg[0][5]) * (sr * (input.sec - p[71])).cos());
            t[11] += SW
                * (p[76] * plg[2][3] + p[77] * plg[2][5] + p[78] * plg[2][7])
                * (sr * (input.sec - p[79]) + 2.0 * dgtr * input.g_long).cos()
                * (1.0 + p[137] * dfa * SW);
            t[12] = self.apdf * SW * (1.0 + p[120] * plg[0][1])
                * ((p[60] * plg[1][2] + p[61] * plg[1][4] + p[62] * plg[1][6]) * (dgtr * (input.g_long - p[63])).cos())
                + self.apdf * SW * SW * (p[115] * plg[1][1] + p[116] * plg[1][3] + p[117] * plg[1][5]) * cd14 * (dgtr * (input.g_long - p[118])).cos()
                + self.apdf * SW * (p[83] * plg[0][1] + p[84] * plg[0][3] + p[85] * plg[0][5]) * (sr * (input.sec - p[75])).cos();
        }
        let mut tinf = p[30];
        for v in t.iter().take(14) {
            tinf += SW * v;
        }
        tinf
    }

    fn glob7s_raw(&self, p: &[f64], input: &Input) -> f64 {
        let dr = 1.72142e-2;
        let dgtr = 1.74533e-2;
        let mut t = [0.0f64; 14];
        let plg = &self.plg;
        let doy = input.doy as f64;
        let cd32 = (dr * (doy - p[31])).cos();
        let cd18 = (2.0 * dr * (doy - p[17])).cos();
        let cd14 = (dr * (doy - p[13])).cos();
        let cd39 = (2.0 * dr * (doy - p[38])).cos();
        t[0] = p[21] * self.dfa;
        t[1] = p[1] * plg[0][2] + p[2] * plg[0][4] + p[22] * plg[0][6] + p[26] * plg[0][1] + p[14] * plg[0][3] + p[59] * plg[0][5];
        t[2] = (p[18] + p[47] * plg[0][2] + p[29] * plg[0][4]) * cd32;
        t[3] = (p[15] + p[16] * plg[0][2] + p[30] * plg[0][4]) * cd18;
        t[4] = (p[9] * plg[0][1] + p[10] * plg[0][3] + p[20] * plg[0][5]) * cd14;
        t[5] = (p[37] * plg[0][1]) * cd39;
        {
            let t71 = p[11] * plg[1][2] * cd14 * SW;
            let t72 = p[12] * plg[1][2] * cd14 * SW;
            t[6] = (p[3] * plg[1][1] + p[4] * plg[1][3] + t71) * self.ctloc + (p[6] * plg[1][1] + p[7] * plg[1][3] + t72) * self.stloc;
        }
        {
            let t81 = (p[23] * plg[2][3] + p[35] * plg[2][5]) * cd14 * SW;
            let t82 = (p[33] * plg[2][3] + p[36] * plg[2][5]) * cd14 * SW;
            t[7] = (p[5] * plg[2][2] + p[41] * plg[2][4] + t81) * self.c2tloc + (p[8] * plg[2][2] + p[42] * plg[2][4] + t82) * self.s2tloc;
        }
        t[13] = p[39] * plg[3][3] * self.s3tloc + p[40] * plg[3][3] * self.c3tloc;
        t[8] = self.apdf * (p[32] + p[45] * plg[0][2] * SW);
        if input.g_long > -1000.0 {
            t[10] = (1.0
                + plg[0][1] * (p[80] * SW * (dr * (doy - p[81])).cos() + p[85] * SW * (2.0 * dr * (doy - p[86])).cos())
                + p[83] * SW * (dr * (doy - p[84])).cos()
                + p[87] * SW * (2.0 * dr * (doy - p[88])).cos())
                * ((p[64] * plg[1][2] + p[65] * plg[1][4] + p[66] * plg[1][6] + p[74] * plg[1][1] + p[75] * plg[1][3] + p[76] * plg[1][5])
                    * (dgtr * input.g_long).cos()
                    + (p[90] * plg[1][2] + p[91] * plg[1][4] + p[92] * plg[1][6] + p[77] * plg[1][1] + p[78] * plg[1][3] + p[79] * plg[1][5])
                        * (dgtr * input.g_long).sin());
        }
        let mut tt = 0.0;
        for v in t.iter() {
            tt += SW * v;
        }
        tt
    }

    fn gts7(&mut self, input: &Input, out: &mut Output) {
        let p = self.p;
        let mut zn1 = [120.0, 110.0, 100.0, 90.0, 72.5];
        let mn1_last = 4;
        let dgtr = 1.74533e-2;
        let dr = 1.72142e-2;
        let alpha = [-0.38, 0.0, 0.0, 0.0, 0.17, 0.0, -0.38, 0.0, 0.0];
        let altl = [200.0, 300.0, 160.0, 250.0, 240.0, 450.0, 320.0, 450.0];
        let za = p.pdl(1, 15);
        zn1[0] = za;
        out.d = [0.0; 9];
        let tinf = if input.alt > zn1[0] { p.ptm[0] * p.pt[0] * (1.0 + SW * self.globe7(&p.pt, input)) } else { p.ptm[0] * p.pt[0] };
        out.t[0] = tinf;
        let g0 = if input.alt > zn1[mn1_last] { p.ptm[3] * p.ps[0] * (1.0 + SW * self.globe7(&p.ps, input)) } else { p.ptm[3] * p.ps[0] };
        let tlb = p.ptm[1] * (1.0 + SW * self.globe7(p.pd(3), input)) * p.pd(3)[0];
        let s = g0 / (tinf - tlb);
        if input.alt < 300.0 {
            self.meso_tn1[1] = p.ptm[6] * p.ptl(0)[0] / (1.0 - SW * self.glob7s(p.ptl(0), input));
            self.meso_tn1[2] = p.ptm[2] * p.ptl(1)[0] / (1.0 - SW * self.glob7s(p.ptl(1), input));
            self.meso_tn1[3] = p.ptm[7] * p.ptl(2)[0] / (1.0 - SW * self.glob7s(p.ptl(2), input));
            self.meso_tn1[4] = p.ptm[4] * p.ptl(3)[0] / (1.0 - SW * SW * self.glob7s(p.ptl(3), input));
            self.meso_tgn1[1] = p.ptm[8] * p.pma(8)[0] * (1.0 + SW * SW * self.glob7s(p.pma(8), input)) * self.meso_tn1[4] * self.meso_tn1[4]
                / (p.ptm[4] * p.ptl(3)[0]).powi(2);
        } else {
            self.meso_tn1[1] = p.ptm[6] * p.ptl(0)[0];
            self.meso_tn1[2] = p.ptm[2] * p.ptl(1)[0];
            self.meso_tn1[3] = p.ptm[7] * p.ptl(2)[0];
            self.meso_tn1[4] = p.ptm[4] * p.ptl(3)[0];
            self.meso_tgn1[1] = p.ptm[8] * p.pma(8)[0] * self.meso_tn1[4] * self.meso_tn1[4] / (p.ptm[4] * p.ptl(3)[0]).powi(2);
        }
        let g28 = SW * self.globe7(p.pd(2), input);
        let zhf = p.pdl(1, 24) * (1.0 + SW * p.pdl(0, 24) * (dgtr * input.g_lat).sin() * (dr * (input.doy as f64 - p.pt[13])).cos());
        out.t[0] = tinf;
        let xmm = p.pdm(2, 4);
        let z = input.alt;
        let ptm5 = p.ptm[5];
        let mut t1 = 0.0;

        let db28 = p.pdm(2, 0) * g28.exp() * p.pd(2)[0];
        out.d[2] = self.densu(z, db28, tinf, tlb, 28.0, alpha[2], &mut t1, ptm5, s, &zn1);
        let zh28 = p.pdm(2, 2) * zhf;
        let zhm28 = p.pdm(2, 3) * p.pdl(1, 5);
        let xmd = 28.0 - xmm;
        let mut tz = 0.0;
        let b28 = self.densu(zh28, db28, tinf, tlb, xmd, alpha[2] - 1.0, &mut tz, ptm5, s, &zn1);
        if z <= altl[2] {
            self.dm28 = self.densu(z, b28, tinf, tlb, xmm, alpha[2], &mut tz, ptm5, s, &zn1);
            out.d[2] = dnet(out.d[2], self.dm28, zhm28, xmm, 28.0);
        }

        let g4 = SW * self.globe7(p.pd(0), input);
        let db04 = p.pdm(0, 0) * g4.exp() * p.pd(0)[0];
        out.d[0] = self.densu(z, db04, tinf, tlb, 4.0, alpha[0], &mut t1, ptm5, s, &zn1);
        if z < altl[0] {
            let zh04 = p.pdm(0, 2);
            let b04 = self.densu(zh04, db04, tinf, tlb, 4.0 - xmm, alpha[0] - 1.0, &mut t1, ptm5, s, &zn1);
            let dm04 = self.densu(z, b04, tinf, tlb, xmm, 0.0, &mut t1, ptm5, s, &zn1);
            out.d[0] = dnet(out.d[0], dm04, zhm28, xmm, 4.0);
            let rl = (b28 * p.pdm(0, 1) / b04).ln();
            let zc04 = p.pdm(0, 4) * p.pdl(1, 0);
            let hc04 = p.pdm(0, 5) * p.pdl(1, 1);
            out.d[0] *= ccor(z, rl, hc04, zc04);
        }

        let g16 = SW * self.globe7(p.pd(1), input);
        let db16 = p.pdm(1, 0) * g16.exp() * p.pd(1)[0];
        out.d[1] = self.densu(z, db16, tinf, tlb, 16.0, alpha[1], &mut t1, ptm5, s, &zn1);
        if z <= altl[1] {
            let zh16 = p.pdm(1, 2);
            let b16 = self.densu(zh16, db16, tinf, tlb, 16.0 - xmm, alpha[1] - 1.0, &mut t1, ptm5, s, &zn1);
            let dm16 = self.densu(z, b16, tinf, tlb, xmm, 0.0, &mut t1, ptm5, s, &zn1);
            out.d[1] = dnet(out.d[1], dm16, zhm28, xmm, 16.0);
            let rl = p.pdm(1, 1) * p.pdl(1, 16) * (1.0 + SW * p.pdl(0, 23) * (input.f107a - 150.0));
            let hc16 = p.pdm(1, 5) * p.pdl(1, 3);
            let zc16 = p.pdm(1, 4) * p.pdl(1, 2);
            let hc216 = p.pdm(1, 5) * p.pdl(1, 4);
            out.d[1] *= ccor2(z, rl, hc16, zc16, hc216);
            let hcc16 = p.pdm(1, 7) * p.pdl(1, 13);
            let zcc16 = p.pdm(1, 6) * p.pdl(1, 12);
            let rc16 = p.pdm(1, 3) * p.pdl(1, 14);
            out.d[1] *= ccor(z, rc16, hcc16, zcc16);
        }

        let g32 = SW * self.globe7(p.pd(4), input);
        let db32 = p.pdm(3, 0) * g32.exp() * p.pd(4)[0];
        out.d[3] = self.densu(z, db32, tinf, tlb, 32.0, alpha[3], &mut t1, ptm5, s, &zn1);
        {
            if z <= altl[3] {
                let zh32 = p.pdm(3, 2);
                let b32 = self.densu(zh32, db32, tinf, tlb, 32.0 - xmm, alpha[3] - 1.0, &mut t1, ptm5, s, &zn1);
                let dm32 = self.densu(z, b32, tinf, tlb, xmm, 0.0, &mut t1, ptm5, s, &zn1);
                out.d[3] = dnet(out.d[3], dm32, zhm28, xmm, 32.0);
                let rl = (b28 * p.pdm(3, 1) / b32).ln();
                let hc32 = p.pdm(3, 5) * p.pdl(1, 7);
                let zc32 = p.pdm(3, 4) * p.pdl(1, 6);
                out.d[3] *= ccor(z, rl, hc32, zc32);
            }
            let hcc32 = p.pdm(3, 7) * p.pdl(1, 22);
            let hcc232 = p.pdm(3, 7) * p.pdl(0, 22);
            let zcc32 = p.pdm(3, 6) * p.pdl(1, 21);
            let rc32 = p.pdm(3, 3) * p.pdl(1, 23) * (1.0 + SW * p.pdl(0, 23) * (input.f107a - 150.0));
            out.d[3] *= ccor2(z, rc32, hcc32, zcc32, hcc232);
        }

        let g40 = SW * self.globe7(p.pd(5), input);
        let db40 = p.pdm(4, 0) * g40.exp() * p.pd(5)[0];
        out.d[4] = self.densu(z, db40, tinf, tlb, 40.0, alpha[4], &mut t1, ptm5, s, &zn1);
        if z <= altl[4] {
            let zh40 = p.pdm(4, 2);
            let b40 = self.densu(zh40, db40, tinf, tlb, 40.0 - xmm, alpha[4] - 1.0, &mut t1, ptm5, s, &zn1);
            let dm40 = self.densu(z, b40, tinf, tlb, xmm, 0.0, &mut t1, ptm5, s, &zn1);
            out.d[4] = dnet(out.d[4], dm40, zhm28, xmm, 40.0);
            let rl = (b28 * p.pdm(4, 1) / b40).ln();
            let hc40 = p.pdm(4, 5) * p.pdl(1, 9);
            let zc40 = p.pdm(4, 4) * p.pdl(1, 8);
            out.d[4] *= ccor(z, rl, hc40, zc40);
        }

        let g1 = SW * self.globe7(p.pd(6), input);
        let db01 = p.pdm(5, 0) * g1.exp() * p.pd(6)[0];
        out.d[6] = self.densu(z, db01, tinf, tlb, 1.0, alpha[6], &mut t1, ptm5, s, &zn1);
        if z <= altl[6] {
            let zh01 = p.pdm(5, 2);
            let b01 = self.densu(zh01, db01, tinf, tlb, 1.0 - xmm, alpha[6] - 1.0, &mut t1, ptm5, s, &zn1);
            let dm01 = self.densu(z, b01, tinf, tlb, xmm, 0.0, &mut t1, ptm5, s, &zn1);
            out.d[6] = dnet(out.d[6], dm01, zhm28, xmm, 1.0);
            let rl = (b28 * p.pdm(5, 1) * (p.pdl(1, 17) * p.pdl(1, 17)).sqrt() / b01).ln();
            let hc01 = p.pdm(5, 5) * p.pdl(1, 11);
            let zc01 = p.pdm(5, 4) * p.pdl(1, 10);
            out.d[6] *= ccor(z, rl, hc01, zc01);
            let hcc01 = p.pdm(5, 7) * p.pdl(1, 19);
            let zcc01 = p.pdm(5, 6) * p.pdl(1, 18);
            let rc01 = p.pdm(5, 3) * p.pdl(1, 20);
            out.d[6] *= ccor(z, rc01, hcc01, zcc01);
        }

        let g14 = SW * self.globe7(p.pd(7), input);
        let db14 = p.pdm(6, 0) * g14.exp() * p.pd(7)[0];
        out.d[7] = self.densu(z, db14, tinf, tlb, 14.0, alpha[7], &mut t1, ptm5, s, &zn1);
        if z <= altl[7] {
            let zh14 = p.pdm(6, 2);
            let b14 = self.densu(zh14, db14, tinf, tlb, 14.0 - xmm, alpha[7] - 1.0, &mut t1, ptm5, s, &zn1);
            let dm14 = self.densu(z, b14, tinf, tlb, xmm, 0.0, &mut t1, ptm5, s, &zn1);
            out.d[7] = dnet(out.d[7], dm14, zhm28, xmm, 14.0);
            let rl = (b28 * p.pdm(6, 1) * (p.pdl(0, 2) * p.pdl(0, 2)).sqrt() / b14).ln();
            let hc14 = p.pdm(6, 5) * p.pdl(0, 1);
            let zc14 = p.pdm(6, 4) * p.pdl(0, 0);
            out.d[7] *= ccor(z, rl, hc14, zc14);
            let hcc14 = p.pdm(6, 7) * p.pdl(0, 4);
            let zcc14 = p.pdm(6, 6) * p.pdl(0, 3);
            let rc14 = p.pdm(6, 3) * p.pdl(0, 5);
            out.d[7] *= ccor(z, rc14, hcc14, zcc14);
        }

        let g16h = SW * self.globe7(p.pd(8), input);
        let db16h = p.pdm(7, 0) * g16h.exp() * p.pd(8)[0];
        let tho = p.pdm(7, 9) * p.pdl(0, 6);
        let dd = self.densu(z, db16h, tho, tho, 16.0, alpha[8], &mut t1, ptm5, s, &zn1);
        let zsht = p.pdm(7, 5);
        let zmho = p.pdm(7, 4);
        let zsho = self.scalh(zmho, 16.0, tho);
        out.d[8] = dd * (-zsht / zsho * ((-(z - zmho) / zsht).exp() - 1.0)).exp();
        out.d[5] = 1.66e-24
            * (4.0 * out.d[0] + 16.0 * out.d[1] + 28.0 * out.d[2] + 32.0 * out.d[3] + 40.0 * out.d[4] + out.d[6] + 14.0 * out.d[7]);
        let z = (input.alt * input.alt).sqrt();
        let mut tz2 = 0.0;
        self.densu(z, 1.0, tinf, tlb, 0.0, 0.0, &mut tz2, ptm5, s, &zn1);
        out.t[1] = tz2;
    }
}

/// `gtd7` with E-CHAIM's switches.
pub fn gtd7(p: &Params, input: &Input) -> Output {
    Column::new(p, input).at(input.alt)
}

/// `gtd7` at several heights for one place and time.
pub struct Column<'a> {
    cx: Ctx<'a>,
    input: Input,
}

impl<'a> Column<'a> {
    pub fn new(p: &'a Params, input: &Input) -> Self {
        let cx = Ctx {
        p,
        gsurf: 0.0,
        re: 0.0,
        dm28: 0.0,
        meso_tn1: [0.0; 5],
        meso_tn2: [0.0; 4],
        meso_tn3: [0.0; 5],
        meso_tgn1: [0.0; 2],
        meso_tgn2: [0.0; 2],
        meso_tgn3: [0.0; 2],
        dfa: 0.0,
        plg: [[0.0; 9]; 4],
        ctloc: 0.0,
        stloc: 0.0,
        c2tloc: 0.0,
        s2tloc: 0.0,
        s3tloc: 0.0,
        c3tloc: 0.0,
        apdf: 0.0,
        memo: Vec::with_capacity(32),
    };
        Self { cx, input: *input }
    }

    pub fn at(&mut self, alt: f64) -> Output {
        let input = &Input { alt, ..self.input };
        gtd7_in(&mut self.cx, input)
    }
}

fn gtd7_in(cx: &mut Ctx, input: &Input) -> Output {
    let p = cx.p;
    let zn2 = [72.5, 55.0, 45.0, 32.5];
    let zn3_0 = 32.5;
    // `glatf`
    let dgtr = 1.74533e-2;
    let c2 = (2.0 * dgtr * input.g_lat).cos();
    cx.gsurf = 980.616 * (1.0 - 0.0026373 * c2);
    cx.re = 2.0 * cx.gsurf / (3.085462e-6 + 2.27e-9 * c2) * 1.0e-5;
    let xmm = p.pdm(2, 4);
    let altt = if input.alt > zn2[0] { input.alt } else { zn2[0] };
    let mut inp = *input;
    inp.alt = altt;
    let mut sout = Output::default();
    cx.gts7(&inp, &mut sout);
    let dm28m = cx.dm28;
    let mut out = Output { d: [0.0; 9], t: sout.t };
    if input.alt >= zn2[0] {
        out.d = sout.d;
        return out;
    }
    // Lower mesosphere and below.
    cx.meso_tgn2[0] = cx.meso_tgn1[1];
    cx.meso_tn2[0] = cx.meso_tn1[4];
    cx.meso_tn2[1] = p.pma(0)[0] * p.pavgm[0] / (1.0 - SW * cx.glob7s(p.pma(0), input));
    cx.meso_tn2[2] = p.pma(1)[0] * p.pavgm[1] / (1.0 - SW * cx.glob7s(p.pma(1), input));
    cx.meso_tn2[3] = p.pma(2)[0] * p.pavgm[2] / (1.0 - SW * SW * cx.glob7s(p.pma(2), input));
    cx.meso_tgn2[1] = p.pavgm[8] * p.pma(9)[0] * (1.0 + SW * SW * cx.glob7s(p.pma(9), input)) * cx.meso_tn2[3] * cx.meso_tn2[3]
        / (p.pma(2)[0] * p.pavgm[2]).powi(2);
    cx.meso_tn3[0] = cx.meso_tn2[3];
    if input.alt < zn3_0 {
        cx.meso_tgn3[0] = cx.meso_tgn2[1];
        cx.meso_tn3[1] = p.pma(3)[0] * p.pavgm[3] / (1.0 - SW * cx.glob7s(p.pma(3), input));
        cx.meso_tn3[2] = p.pma(4)[0] * p.pavgm[4] / (1.0 - SW * cx.glob7s(p.pma(4), input));
        cx.meso_tn3[3] = p.pma(5)[0] * p.pavgm[5] / (1.0 - SW * cx.glob7s(p.pma(5), input));
        cx.meso_tn3[4] = p.pma(6)[0] * p.pavgm[6] / (1.0 - SW * cx.glob7s(p.pma(6), input));
        cx.meso_tgn3[1] = p.pma(7)[0] * p.pavgm[7] * (1.0 + SW * cx.glob7s(p.pma(7), input)) * cx.meso_tn3[4] * cx.meso_tn3[4]
            / (p.pma(6)[0] * p.pavgm[6]).powi(2);
    }
    let zmix = 62.5;
    let mut dmc = 0.0;
    if input.alt > zmix {
        dmc = 1.0 - (zn2[0] - input.alt) / (zn2[0] - zmix);
    }
    let dz28 = sout.d[2];
    let mut tz = 0.0;
    let dmr = sout.d[2] / dm28m - 1.0;
    out.d[2] = cx.densm(input.alt, dm28m, xmm, &mut tz);
    out.d[2] *= 1.0 + dmr * dmc;
    let dmr = sout.d[0] / (dz28 * p.pdm(0, 1)) - 1.0;
    out.d[0] = out.d[2] * p.pdm(0, 1) * (1.0 + dmr * dmc);
    out.d[1] = 0.0;
    out.d[8] = 0.0;
    let dmr = sout.d[3] / (dz28 * p.pdm(3, 1)) - 1.0;
    out.d[3] = out.d[2] * p.pdm(3, 1) * (1.0 + dmr * dmc);
    let dmr = sout.d[4] / (dz28 * p.pdm(4, 1)) - 1.0;
    out.d[4] = out.d[2] * p.pdm(4, 1) * (1.0 + dmr * dmc);
    out.d[6] = 0.0;
    out.d[7] = 0.0;
    out.d[5] = 1.66e-24
        * (4.0 * out.d[0] + 16.0 * out.d[1] + 28.0 * out.d[2] + 32.0 * out.d[3] + 40.0 * out.d[4] + out.d[6] + 14.0 * out.d[7]);
    let _ = cx.densm(input.alt, 1.0, 0.0, &mut tz);
    out.t[1] = tz;
    out
}
