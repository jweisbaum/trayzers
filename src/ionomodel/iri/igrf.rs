//! The magnetic field as IRI computes it (`igrf.for`): IGRF-14 with the
//! DGRF/IGRF coefficient sets of IRI-2026, interpolated to the decimal
//! year (`FELDCOF`), evaluated by Kluge's recursion (`FELDG`); dip,
//! declination, dip latitude and modip (`igrf_dip`); the McIlwain L
//! value (`SHELLG`); the centred-dipole coordinates (`GEODIP`, with the
//! dipole terms tabulated in `RECALC`) and magnetic local time (`CLCMLT`).

use super::data::{section, Sec};

pub const UMR: f64 = std::f64::consts::PI / 180.0;
const ERA: f64 = 6371.2;
const EREQU: f64 = 6378.16;
const ERPOL: f64 = 6356.775;
const AQUAD: f64 = EREQU * EREQU;
const BQUAD: f64 = ERPOL * ERPOL;

/// Field coefficients for one decimal year.
#[derive(Clone, Debug)]
pub struct Field {
    nmax: usize,
    /// Normalised coefficients, 1-based as in `FELDCOF` (`G(1)` unused).
    g: [f64; 197],
    /// Dipole moment in Gauss.
    pub dimo: f64,
    /// g10, g11, h11 in nT (for the dipole axis used by `CLCMLT`).
    pub ghi: [f64; 3],
}

/// Years of the coefficient sets in the asset, in order.
const DTEMOD: [f64; 18] =
    [1945., 1950., 1955., 1960., 1965., 1970., 1975., 1980., 1985., 1990., 1995., 2000., 2005., 2010., 2015., 2020., 2025., 2030.];

impl Field {
    /// `FELDCOF(YEAR)`.
    pub fn new(year: f64) -> Self {
        let all = section(Sec::Igrf);
        let set = |l: usize| -> (usize, Vec<f64>) {
            if all.len() < 18 * 196 {
                return (1, vec![0.0; 195]);
            }
            let r = &all[l * 196..(l + 1) * 196];
            (r[0] as usize, r[1..].to_vec())
        };
        let numye = 17usize;
        let iyea = ((year / 5.0) as i64) * 5;
        let mut l = (iyea - 1945) / 5 + 1;
        l = l.clamp(1, numye as i64);
        let l = l as usize;
        let (dte1, dte2) = (DTEMOD[l - 1], DTEMOD[l]);
        let (nmax1, gh1) = set(l - 1);
        let (nmax2, gh2) = set(l);
        let mut gha = vec![0.0f64; 196];
        let nmax;
        if l <= numye - 1 {
            // INTERSHC
            let factor = (year - dte1) / (dte2 - dte1);
            let k;
            if nmax1 == nmax2 {
                k = nmax1 * (nmax1 + 2);
                nmax = nmax1;
            } else if nmax1 > nmax2 {
                k = nmax2 * (nmax2 + 2);
                let ll = nmax1 * (nmax1 + 2);
                for i in k..ll {
                    gha[i] = gh1[i] + factor * (-gh1[i]);
                }
                nmax = nmax1;
            } else {
                k = nmax1 * (nmax1 + 2);
                let ll = nmax2 * (nmax2 + 2);
                for i in k..ll {
                    gha[i] = factor * gh2[i];
                }
                nmax = nmax2;
            }
            for i in 0..k {
                gha[i] = gh1[i] + factor * (gh2[i] - gh1[i]);
            }
        } else {
            // EXTRASHC: the second set holds the secular variation.
            let factor = year - dte1;
            let k;
            if nmax1 == nmax2 {
                k = nmax1 * (nmax1 + 2);
                nmax = nmax1;
            } else if nmax1 > nmax2 {
                k = nmax2 * (nmax2 + 2);
                let ll = nmax1 * (nmax1 + 2);
                gha[k..ll].copy_from_slice(&gh1[k..ll]);
                nmax = nmax1;
            } else {
                k = nmax1 * (nmax1 + 2);
                let ll = nmax2 * (nmax2 + 2);
                for i in k..ll {
                    gha[i] = factor * gh2[i];
                }
                nmax = nmax2;
            }
            for i in 0..k {
                gha[i] = gh1[i] + factor * gh2[i];
            }
        }
        let mut f0 = 0.0;
        for &v in &gha[..3] {
            let f = v * 1e-5;
            f0 += f * f;
        }
        let dimo = f0.sqrt();
        let ghi = [gha[0], gha[1], gha[2]];
        // Schmidt normalisation as in FELDCOF (IS = 0); 1-based GH1.
        let mut g = [0.0f64; 197];
        let mut i = 2usize;
        let mut f0 = -1e-5f64;
        let sqrt2 = 2f64.sqrt();
        for n in 1..=nmax {
            let x = n as f64;
            f0 = f0 * x * x / (4.0 * x - 2.0);
            f0 = f0 * (2.0 * x - 1.0) / x;
            let mut f = f0 * 0.5 * sqrt2;
            g[i] = gha[i - 2] * f0;
            i += 1;
            for m in 1..=n {
                let mf = m as f64;
                f = f * (x + mf) / (x - mf + 1.0);
                f *= ((x - mf + 1.0) / (x + mf)).sqrt();
                g[i] = gha[i - 2] * f;
                g[i + 1] = gha[i - 1] * f;
                i += 2;
            }
        }
        Field { nmax, g, dimo, ghi }
    }

    /// The recursion of `FELDG`/`FELDI`: fills `h` (1-based) from `xi`.
    fn feldi(&self, xi: [f64; 3], h: &mut [f64; 197]) {
        let nmax = self.nmax;
        let g = &self.g;
        let ihmax = nmax * nmax + 1;
        let last = ihmax + nmax + nmax;
        let imax = nmax + nmax - 1;
        h[ihmax..=last].copy_from_slice(&g[ihmax..=last]);
        for k in [1i64, 3] {
            let mut i = imax as i64;
            let mut ih = ihmax as i64;
            loop {
                let il = ih - i;
                let f = 2.0 / (i - k + 2) as f64;
                let x = xi[0] * f;
                let y = xi[1] * f;
                let z = xi[2] * (f + f);
                i -= 2;
                let (il, ih_u) = (il as usize, ih as usize);
                if i - 1 >= 0 {
                    if i - 1 > 0 {
                        let mut m = 3usize;
                        while m as i64 <= i {
                            h[il + m + 1] = g[il + m + 1] + z * h[ih_u + m + 1] + x * (h[ih_u + m + 3] - h[ih_u + m - 1])
                                - y * (h[ih_u + m + 2] + h[ih_u + m - 2]);
                            h[il + m] = g[il + m] + z * h[ih_u + m] + x * (h[ih_u + m + 2] - h[ih_u + m - 2])
                                + y * (h[ih_u + m + 3] + h[ih_u + m - 1]);
                            m += 2;
                        }
                    }
                    h[il + 2] = g[il + 2] + z * h[ih_u + 2] + x * h[ih_u + 4] - y * (h[ih_u + 3] + h[ih_u]);
                    h[il + 1] = g[il + 1] + z * h[ih_u + 1] + y * h[ih_u + 4] + x * (h[ih_u + 3] - h[ih_u]);
                }
                h[il] = g[il] + z * h[ih_u] + 2.0 * (x * h[ih_u + 1] + y * h[ih_u + 2]);
                ih = il as i64;
                if i < k {
                    break;
                }
            }
        }
    }

    /// `FELDG`: (north, east, down, total) in Gauss at a geodetic point.
    pub fn feldg(&self, glat: f64, glon: f64, alt: f64) -> (f64, f64, f64, f64) {
        let rlat = glat * UMR;
        let ct = rlat.sin();
        let st = rlat.cos();
        let d = (AQUAD - (AQUAD - BQUAD) * ct * ct).sqrt();
        let rlon = glon * UMR;
        let cp = rlon.cos();
        let sp = rlon.sin();
        let zzz = (alt + BQUAD / d) * ct / ERA;
        let rho = (alt + AQUAD / d) * st / ERA;
        let xxx = rho * cp;
        let yyy = rho * sp;
        let rq = 1.0 / (xxx * xxx + yyy * yyy + zzz * zzz);
        let xi = [xxx * rq, yyy * rq, zzz * rq];
        let mut h = [0.0f64; 197];
        self.feldi(xi, &mut h);
        let s = 0.5 * h[1] + 2.0 * (h[2] * xi[2] + h[3] * xi[0] + h[4] * xi[1]);
        let t = (rq + rq) * rq.sqrt();
        let bx = t * (h[3] - s * xxx);
        let by = t * (h[4] - s * yyy);
        let bz = t * (h[2] - s * zzz);
        let babs = (bx * bx + by * by + bz * bz).sqrt();
        let beast = by * cp - bx * sp;
        let brho = by * sp + bx * cp;
        let bnorth = bz * st - brho * ct;
        let bdown = -bz * ct - brho * st;
        (bnorth, beast, bdown, babs)
    }

    /// `igrf_dip`: (declination, dip, dip latitude, modip) in degrees.
    pub fn dip(&self, lat: f64, lon: f64, h: f64) -> (f64, f64, f64, f64) {
        let (bn, be, bd, babs) = self.feldg(lat, lon, h);
        let decarg = (be / (be * be + bn * bn).sqrt()).clamp(-1.0, 1.0);
        let dec = decarg.asin();
        let bdba = (bd / babs).clamp(-1.0, 1.0);
        let dip = bdba.asin();
        let dipdiv = (dip / (dip * dip + (lat * UMR).cos()).sqrt()).clamp(-1.0, 1.0);
        let smodip = dipdiv.asin();
        let dipl = (bd / 2.0 / (bn * bn + be * be).sqrt()).atan() / UMR;
        (dec / UMR, dip / UMR, dipl, smodip / UMR)
    }

    /// `igrf_sub`: (L value, dip latitude, field strength in Gauss).
    pub fn l_value(&self, lat: f64, lon: f64, h: f64) -> (f64, f64, f64) {
        let (bn, be, bd, babs) = self.feldg(lat, lon, h);
        let fl = self.shellg(lat, lon, h);
        let dipl = (bd / 2.0 / (bn * bn + be * be).sqrt()).atan() / UMR;
        (fl, dipl, babs)
    }

    /// `STOER`: field-line derivatives at the point `p[0..3]` of the
    /// dipole-aligned frame; fills `p[3..7]`, returns (B², R).
    fn stoer(&self, p: &mut [f64; 8], h: &mut [f64; 197]) -> (f64, f64) {
        let zm = p[2];
        let fli = p[0] * p[0] + p[1] * p[1] + 1e-15;
        let r = 0.5 * (fli + (fli * fli + (zm + zm) * (zm + zm)).sqrt());
        let rq = r * r;
        let wr = r.sqrt();
        let xm = p[0] * wr;
        let ym = p[1] * wr;
        let xi = [xm * U[0][0] + ym * U[0][1] + zm * U[0][2], xm * U[1][0] + ym * U[1][1] + zm * U[1][2], xm * U[2][0] + zm * U[2][2]];
        self.feldi(xi, h);
        let q = h[1] / rq;
        let dx = h[3] + h[3] + q * xi[0];
        let dy = h[4] + h[4] + q * xi[1];
        let dz = h[2] + h[2] + q * xi[2];
        let dxm = U[0][0] * dx + U[1][0] * dy + U[2][0] * dz;
        let dym = U[0][1] * dx + U[1][1] * dy;
        let dzm = U[0][2] * dx + U[1][2] * dy + U[2][2] * dz;
        let dr = (xm * dxm + ym * dym + zm * dzm) / r;
        p[3] = (wr * dxm - 0.5 * p[0] * dr) / (r * dzm);
        p[4] = (wr * dym - 0.5 * p[1] * dr) / (r * dzm);
        let dsq = rq * (dxm * dxm + dym * dym + dzm * dzm);
        let bq = dsq * rq * rq;
        p[5] = (dsq / (rq + 3.0 * zm * zm)).sqrt();
        p[6] = p[5] * (rq + zm * zm) / (rq * dzm);
        (bq, r)
    }

    /// `SHELLG`: the McIlwain L value at a geodetic point.
    pub fn shellg(&self, glat: f64, glon: f64, alt: f64) -> f64 {
        const RMIN: f64 = 0.05;
        const RMAX: f64 = 1.01;
        let mut h = [0.0f64; 197];
        let mut beq = 1e10;
        let rlat = glat * UMR;
        let ct = rlat.sin();
        let st = rlat.cos();
        let d = (AQUAD - (AQUAD - BQUAD) * ct * ct).sqrt();
        let mut x = [(alt + AQUAD / d) * st / ERA, 0.0, (alt + BQUAD / d) * ct / ERA];
        let rlon = glon * UMR;
        x[1] = x[0] * rlon.sin();
        x[0] *= rlon.cos();
        let rq = 1.0 / (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]);
        let r3h = (rq * rq.sqrt()).sqrt();
        // P(1..8, N) is pts[N-1][0..8]; grown as needed.
        let mut pts: Vec<[f64; 8]> = vec![[0.0; 8]; 3];
        pts[1][0] = (x[0] * U[0][0] + x[1] * U[1][0] + x[2] * U[2][0]) * r3h;
        pts[1][1] = (x[0] * U[0][1] + x[1] * U[1][1]) * r3h;
        pts[1][2] = (x[0] * U[0][2] + x[1] * U[1][2] + x[2] * U[2][2]) * rq;
        let mut step = -0.20f64.copysign(pts[1][2]);
        let (bq2, r2) = self.stoer(&mut pts[1], &mut h);
        let b0 = bq2.sqrt();
        pts[2][0] = pts[1][0] + 0.5 * step * pts[1][3];
        pts[2][1] = pts[1][1] + 0.5 * step * pts[1][4];
        pts[2][2] = pts[1][2] + 0.5 * step;
        let _ = self.stoer(&mut pts[2], &mut h);
        pts[0][0] = pts[1][0] - step * (2.0 * pts[1][3] - pts[2][3]);
        pts[0][1] = pts[1][1] - step * (2.0 * pts[1][4] - pts[2][4]);
        pts[0][2] = pts[1][2] - step;
        let (bq1, _r1) = self.stoer(&mut pts[0], &mut h);
        pts[2][0] = pts[1][0] + step * (20.0 * pts[2][3] - 3.0 * pts[1][3] + pts[0][3]) / 18.0;
        pts[2][1] = pts[1][1] + step * (20.0 * pts[2][4] - 3.0 * pts[1][4] + pts[0][4]) / 18.0;
        pts[2][2] = pts[1][2] + step;
        let (mut bq3, _r3) = self.stoer(&mut pts[2], &mut h);
        if bq3 > bq1 {
            step = -step;
            bq3 = bq1;
            for i in 0..7 {
                let zz = pts[0][i];
                pts[0][i] = pts[2][i];
                pts[2][i] = zz;
            }
        }
        let mut iequ = 0usize;
        if bq1 < beq {
            beq = bq1;
            iequ = 1;
        }
        if bq2 < beq {
            beq = bq2;
            iequ = 2;
        }
        if bq3 < beq {
            beq = bq3;
            iequ = 3;
        }
        let _ = iequ;
        let step12 = step / 12.0;
        let step2 = step + step;
        let steq = 0.03f64.copysign(step);
        let mut fi = 0.0f64;
        let mut oradik = 0.0f64;
        let mut oterm = 0.0f64;
        let mut radik = 0.0f64;
        let mut stp = r2 * steq;
        let mut z = pts[1][2] + stp;
        stp /= 0.75;
        pts[0][7] = step2 * (pts[0][0] * pts[0][3] + pts[0][1] * pts[0][4]);
        pts[1][7] = step2 * (pts[1][0] * pts[1][3] + pts[1][1] * pts[1][4]);
        let mut n = 3usize;
        let mut finished = false;
        while n <= 3333 {
            // P(.,N) is pts[n-1]; it exists (pushed at the end of the previous step).
            let (a, b, c) = (pts[n - 3], pts[n - 2], pts[n - 1]);
            let mut pn = c;
            pn[0] = b[0] + step12 * (5.0 * c[3] + 8.0 * b[3] - a[3]);
            pn[1] = b[1] + step12 * (5.0 * c[4] + 8.0 * b[4] - a[4]);
            pn[7] = step2 * (pn[0] * c[3] + pn[1] * c[4]);
            pts[n - 1] = pn;
            let c0 = b[0] * b[0] + b[1] * b[1];
            let c1 = b[7];
            let c2 = (pn[7] - a[7]) * 0.25;
            let c3 = (pn[7] + a[7] - c1 - c1) / 6.0;
            let d0 = b[5];
            let d1 = (pn[5] - a[5]) * 0.5;
            let d2 = (pn[5] + a[5] - d0 - d0) * 0.5;
            let e0 = b[6];
            let e1 = (pn[6] - a[6]) * 0.5;
            let e2 = (pn[6] + a[6] - e0 - e0) * 0.5;
            loop {
                let t = (z - b[2]) / step;
                if t > 1.0 {
                    break;
                }
                let hli = 0.5 * (((c3 * t + c2) * t + c1) * t + c0);
                let zq = z * z;
                let r = hli + (hli * hli + zq).sqrt();
                if r <= RMIN {
                    // ICODE = 3
                    let t = -b[2] / step;
                    return 1.0 / ((((c3 * t + c2) * t + c1) * t + c0).abs() + 1e-15);
                }
                let rq = r * r;
                let ff = (1.0 + 3.0 * zq / rq).sqrt();
                radik = b0 - ((d2 * t + d1) * t + d0) * r * rq * ff;
                if r - RMAX > 0.0 {
                    radik -= 12.0 * (r - RMAX) * (r - RMAX);
                }
                if radik + radik <= oradik {
                    finished = true;
                    break;
                }
                let term = radik.sqrt() * ff * ((e2 * t + e1) * t + e0) / (rq + zq);
                fi += stp * (oterm + term);
                oradik = radik;
                oterm = term;
                stp = r * steq;
                z += stp;
            }
            if finished {
                break;
            }
            let mut pnext = [0.0f64; 8];
            pnext[0] = pn[0] + step12 * (23.0 * pn[3] - 16.0 * b[3] + 5.0 * a[3]);
            pnext[1] = pn[1] + step12 * (23.0 * pn[4] - 16.0 * b[4] + 5.0 * a[4]);
            pnext[2] = pn[2] + step;
            let (bq, _) = self.stoer(&mut pnext, &mut h);
            if bq < beq {
                beq = bq;
            }
            pts.push(pnext);
            n += 1;
        }
        if oradik >= 1e-15 {
            fi += stp / 0.75 * oterm * oradik / (oradik - radik);
        }
        let fi = 0.5 * fi.abs() / b0.sqrt() + 1e-12;
        let dimob0 = self.dimo / b0;
        let xx = 3.0 * fi.ln() - dimob0.ln();
        let gg = if xx > 23.0 {
            xx - 3.0460681e0
        } else if xx > 11.7 {
            (((((2.8212095e-8 * xx - 3.8049276e-6) * xx + 2.170224e-4) * xx - 6.7310339e-3) * xx + 1.2038224e-1) * xx
                - 1.8461796e-1)
                * xx
                + 2.0007187e0
        } else if xx > 3.0 {
            ((((((((6.3271665e-10 * xx - 3.958306e-8) * xx + 9.9766148e-07) * xx - 1.2531932e-5) * xx + 7.9451313e-5) * xx
                - 3.2077032e-4)
                * xx
                + 2.1680398e-3)
                * xx
                + 1.2817956e-2)
                * xx
                + 4.3510529e-1)
                * xx
                + 6.222355e-1
        } else if xx > -3.0 {
            ((((((((2.6047023e-10 * xx + 2.3028767e-9) * xx - 2.1997983e-8) * xx - 5.3977642e-7) * xx - 3.3408822e-6) * xx
                + 3.8379917e-5)
                * xx
                + 1.1784234e-3)
                * xx
                + 1.4492441e-2)
                * xx
                + 4.3352788e-1)
                * xx
                + 6.228644e-1
        } else if xx > -22.0 {
            ((((((((-8.1537735e-14 * xx + 8.3232531e-13) * xx + 1.0066362e-9) * xx + 8.1048663e-8) * xx + 3.2916354e-6)
                * xx
                + 8.2711096e-5)
                * xx
                + 1.3714667e-3)
                * xx
                + 1.5017245e-2)
                * xx
                + 4.3432642e-1)
                * xx
                + 6.2337691e-1
        } else {
            3.33338e-1 * xx + 3.0062102e-1
        };
        (((1.0 + gg.exp()) * dimob0).ln() / 3.0).exp()
    }
}

/// The rotation to the frame aligned with the 1960s dipole used by SHELLG.
const U: [[f64; 3]; 3] =
    [[0.3511737, 0.9335804, 0.0714471], [-0.9148385, 0.3583680, -0.1861260], [-0.1993679, 0.0000000, 0.9799247]];

/// Dipole terms (g10, g11, h11) at the 5-year epochs 1900..2025 of
/// `RECALC`; each row is (start values, end values) of the interval.
const RECALC: [[f64; 6]; 25] = [
    [31543., -2298., 5922., 31464., -2298., 5909.],
    [31464., -2298., 5909., 31354., -2297., 5898.],
    [31354., -2297., 5898., 31212., -2306., 5875.],
    [31212., -2306., 5875., 31060., -2317., 5845.],
    [31060., -2317., 5845., 30926., -2318., 5817.],
    [30926., -2318., 5817., 30805., -2316., 5808.],
    [30805., -2316., 5808., 30715., -2306., 5812.],
    [30715., -2306., 5812., 30654., -2292., 5821.],
    [30654., -2292., 5821., 30594., -2285., 5810.],
    [30594., -2285., 5810., 30554., -2250., 5815.],
    [30554., -2250., 5815., 30500., -2215., 5820.],
    [30500., -2215., 5820., 30421., -2169., 5791.],
    [30421., -2169., 5791., 30334., -2119., 5776.],
    [30334., -2119., 5776., 30220., -2068., 5737.],
    [30220., -2068., 5737., 30100., -2013., 5675.],
    [30100., -2013., 5675., 29992., -1956., 5604.],
    [29992., -1956., 5604., 29873., -1905., 5500.],
    [29873., -1905., 5500., 29775., -1848., 5406.],
    [29775., -1848., 5406., 29692., -1784., 5306.],
    [29692., -1784., 5306., 29619.4, -1728.2, 5186.1],
    [29619.4, -1728.2, 5186.1, 29554.63, -1669.05, 5077.99],
    [29554.63, -1669.05, 5077.99, 29496.57, -1586.42, 4944.26],
    [29496.57, -1586.42, 4944.26, 29441.46, -1501.77, 4795.99],
    [29441.46, -1501.77, 4795.99, 29403.4, -1451.4, 4653.3],
    [29403.41, -1451.37, 4653.35, 29350.0, -1410.3, 4545.5],
];

/// The centred dipole of `RECALC` for a year (day 0 as `GEODIP` uses it).
#[derive(Clone, Copy, Debug)]
pub struct Dipole {
    st0: f64,
    ct0: f64,
    sl0: f64,
    cl0: f64,
}

impl Dipole {
    pub fn new(year: i32) -> Self {
        let iy = year.clamp(1900, 2030);
        let (g10, g11, h11) = if iy < 2025 {
            let k = ((iy - 1900) / 5) as usize;
            let r = RECALC[k];
            let f2 = (iy as f64 - (1900 + 5 * k as i32) as f64) / 5.0;
            let f1 = 1.0 - f2;
            (r[0] * f1 + r[3] * f2, r[1] * f1 + r[4] * f2, r[2] * f1 + r[5] * f2)
        } else {
            let dt = iy as f64 - 2025.0;
            (29350.0 - 12.6 * dt, -1410.3 + 10.0 * dt, 4545.5 - 21.5 * dt)
        };
        let sq = g11 * g11 + h11 * h11;
        let sqq = sq.sqrt();
        let sqr = (g10 * g10 + sq).sqrt();
        Dipole { sl0: -h11 / sqq, cl0: -g11 / sqq, st0: sqq / sqr, ct0: g10 / sqr }
    }

    /// `GEODIP` (geographic to dipole): (magnetic latitude, longitude 0..360).
    pub fn geo_to_mag(&self, lat: f64, lon: f64) -> (f64, f64) {
        let col = (90.0 - lat) * UMR;
        let rlo = lon * UMR;
        let (x, y, z) = (col.sin() * rlo.cos(), col.sin() * rlo.sin(), col.cos());
        let (ctcl, ctsl, stcl, stsl) = (self.ct0 * self.cl0, self.ct0 * self.sl0, self.st0 * self.cl0, self.st0 * self.sl0);
        let xm = x * ctcl + y * ctsl - z * self.st0;
        let ym = y * self.cl0 - x * self.sl0;
        let zm = x * stcl + y * stsl + z * self.ct0;
        let sq = xm * xm + ym * ym;
        let (th, pf) = if sq == 0.0 {
            (if zm < 0.0 { std::f64::consts::PI } else { 0.0 }, 0.0)
        } else {
            let mut phi = ym.atan2(xm);
            if phi < 0.0 {
                phi += 2.0 * std::f64::consts::PI;
            }
            (sq.sqrt().atan2(zm), phi)
        };
        (90.0 - th / UMR, pf / UMR)
    }
}

/// `SUN`: (GST, ecliptic longitude, right ascension, declination), radians.
pub fn sun(iyear: i32, iday: i32, ihour: i32, min: i32, isec: i32) -> (f64, f64, f64, f64) {
    if !(1901..=2099).contains(&iyear) {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let fday = (ihour * 3600 + min * 60 + isec) as f64 / 86400.0;
    let dj = (365 * (iyear - 1900) + (iyear - 1901) / 4 + iday) as f64 - 0.5 + fday;
    let t = dj / 36525.0;
    let vl = (279.696678 + 0.9856473354 * dj).rem_euclid(360.0);
    let gst = (279.690983 + 0.9856473354 * dj + 360.0 * fday + 180.0).rem_euclid(360.0) * UMR;
    let g = (358.475845 + 0.985600267 * dj).rem_euclid(360.0) * UMR;
    let mut slong = (vl + (1.91946 - 0.004789 * t) * g.sin() + 0.020094 * (2.0 * g).sin()) * UMR;
    if slong > 6.2831853 {
        slong -= 6.2831853;
    }
    if slong < 0.0 {
        slong += 6.2831853;
    }
    let obliq = (23.45229 - 0.0130125 * t) * UMR;
    let sob = obliq.sin();
    let slp = slong - 9.924e-5;
    let sin1 = sob * slp.sin();
    let cos1 = (1.0 - sin1 * sin1).sqrt();
    let sc = sin1 / cos1;
    let sdec = sc.atan();
    let srasn = 3.141592654 - (obliq.cos() / sob * sc).atan2(-slp.cos() / cos1);
    (gst, slong, srasn, sdec)
}

/// `CLCMLT` with `DPMTRX`, prepared for one time: magnetic local time of
/// any point from the dipole axis of the field and the sun's direction.
#[derive(Clone, Copy, Debug)]
pub struct MltFrame {
    xm: [f64; 3],
    ym: [f64; 3],
    lams: f64,
}

impl MltFrame {
    pub fn new(field: &Field, iyear: i32, daynr: i32, uthr: f64) -> Self {
        let (mxi, myi, mzi) = (-field.ghi[1], -field.ghi[2], -field.ghi[0]);
        let m = (mxi * mxi + myi * myi + mzi * mzi).sqrt();
        let zm = [mxi / m, myi / m, mzi / m];
        let zm12 = (zm[0] * zm[0] + zm[1] * zm[1]).sqrt();
        let ym = [-zm[1] / zm12, zm[0] / zm12, 0.0];
        let xm = [ym[1] * zm[2] - ym[2] * zm[1], ym[2] * zm[0] - ym[0] * zm[2], ym[0] * zm[1] - ym[1] * zm[0]];
        // Single-precision truncation of the time as in CLCMLT.
        let ut = uthr as f32;
        let ihour = ut as i32;
        let min = ((ut - ihour as f32) * 60.0) as i32;
        let isec = ((ut - ihour as f32 - min as f32 / 60.0) * 3600.0) as i32;
        let (gst, _, srasn, sdec) = sun(iyear, daynr + 1, ihour, min, isec);
        let cal = srasn.cos();
        let sa = [sdec.cos() * cal, sdec.cos() * srasn.sin(), sdec.sin()];
        let (s, c) = (gst.sin(), gst.cos());
        let sg = [c * sa[0] + s * sa[1], c * sa[1] - s * sa[0], sa[2]];
        let sm = [
            xm[0] * sg[0] + xm[1] * sg[1] + xm[2] * sg[2],
            ym[0] * sg[0] + ym[1] * sg[1] + ym[2] * sg[2],
        ];
        MltFrame { xm, ym, lams: sm[1].atan2(sm[0]) }
    }

    pub fn mlt(&self, glat: f64, glon: f64) -> f64 {
        let xg = (glat * UMR).cos() * (glon * UMR).cos();
        let yg = (glat * UMR).cos() * (glon * UMR).sin();
        let zg = (glat * UMR).sin();
        let xm = self.xm[0] * xg + self.xm[1] * yg + self.xm[2] * zg;
        let ym = self.ym[0] * xg + self.ym[1] * yg + self.ym[2] * zg;
        let lam = ym.atan2(xm);
        let mut dellam = lam - self.lams;
        if dellam < 0.0 {
            dellam += 2.0 * std::f64::consts::PI;
        }
        (dellam / std::f64::consts::PI * 12.0 + 12.0).rem_euclid(24.0)
    }
}
