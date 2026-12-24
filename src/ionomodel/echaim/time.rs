//! E-CHAIM's own calendar, sun position and dipole tilt (`date.c`,
//! `otherIndices.c`), kept operation for operation so that hour and day
//! boundaries fall where the C code puts them.

// The equation-of-time table has a -6.28 that is not 2 pi.
#![allow(clippy::approx_constant)]

use std::f64::consts::PI;

const D2R: f64 = 0.017453292519943295769;

/// `julianDate`. The C rounds some terms through single precision (`floorf`).
pub fn julian_date(y: i32, m: i32, d: i32, h: i32, mi: i32, s: i32) -> f64 {
    let (mut y, mut m) = (y, m);
    if m < 3 {
        y -= 1;
        m += 12;
    }
    let a = ((y / 100) as f32).floor() as i32;
    let mut jd = ((y as f64 * 0.25) as f32).floor() as f64
        + 365.0 * (y as f64 - 1860.0)
        + ((30.6001 * (m + 1) as f64) as f32).floor() as f64
        + d as f64
        - 105.5;
    if jd > -100830.5 {
        jd = jd + 2.0 - a as f64 + ((a as f64 * 0.25) as f32).floor() as f64;
    }
    jd += h as f64 / 24.0 + mi as f64 / 1440.0 + s as f64 / 86400.0;
    jd + 2400000.0
}

/// `gregDate`: year, month, day, hour, minute, second.
pub fn greg_date(jd: f64) -> [i32; 6] {
    let q = jd + 0.5;
    let z = q as i32;
    let w = ((z as f64 - 1867216.25) / 36524.25) as i32;
    let x = (w as f64 / 4.0) as i32;
    let a = (z as f64 + 1.0 + w as f64 - x as f64) as i32;
    let b = (a as f64 + 1524.0) as i32;
    let c = ((b as f64 - 122.1) / 365.25) as i32;
    let d = (365.25 * c as f64) as i32;
    let e = ((b - d) as f64 / 30.6001) as i32;
    let f = (30.6001 * e as f64) as i32;
    let day = ((b - d - f) as f64 + (q - z as f64)) as i32;
    // As the C: January comes out as month 13 of the year before (the test
    // should be e < 13.5); everything downstream (day of year 366..396) keeps it.
    let m = if ((e - 1) as f64) < 13.5 { e - 1 } else { e - 13 };
    let y = if m <= 2 { c - 4715 } else { c - 4716 };
    let jj = q - (q as i32) as f64;
    let hr = ((jj * 24.0) as f32).floor() as i32;
    let min = (jj * 1440.0 - hr as f64 * 60.0).round() as i32;
    let sec = (jj * 86400.0 - hr as f64 * 3600.0 - min as f64 * 60.0).round() as i32;
    [y, m, day, hr, min, sec]
}

pub fn jd_daily(jd: f64) -> f64 {
    let r = greg_date(jd);
    julian_date(r[0], r[1], r[2], 0, 0, 0)
}

pub fn jd_hourly(jd: f64) -> f64 {
    let r = greg_date(jd);
    julian_date(r[0], r[1], r[2], r[3], 0, 0)
}

/// `jdDOY`: day of year, 1 on 1 January.
pub fn jd_doy(jd: f64) -> f64 {
    let r = greg_date(jd);
    jd_daily(jd) - julian_date(r[0], 1, 1, 0, 0, 0) + 1.0
}

/// Fractional days since 1 January 00 UT, as the parameter routines use it.
pub fn frac_doy(jd: f64) -> f64 {
    let r = greg_date(jd);
    jd - julian_date(r[0], 1, 1, 0, 0, 0)
}

/// `spline` of `mathlib.c` (natural cubic spline, Burden & Faires), for one abscissa.
fn spline(input: &[f64; 5], x: &[f64; 5], xout: f64) -> f64 {
    let l1 = 5;
    let mut h = [0.0; 5];
    let mut l = [0.0; 5];
    let mut u = [0.0; 5];
    let mut z = [0.0; 5];
    let mut c = [0.0; 5];
    let mut b = [0.0; 5];
    let mut d = [0.0; 5];
    let mut alpha = [0.0; 5];
    for i in 0..l1 - 1 {
        h[i] = x[i + 1] - x[i];
    }
    for i in 1..l1 - 1 {
        alpha[i] = 3.0 * (input[i + 1] - input[i]) / h[i] - 3.0 * (input[i] - input[i - 1]) / h[i - 1];
    }
    l[0] = 1.0;
    for i in 1..l1 - 1 {
        l[i] = 2.0 * (x[i + 1] - x[i - 1]) - h[i - 1] * u[i - 1];
        u[i] = h[i] / l[i];
        z[i] = (alpha[i] - h[i - 1] * z[i - 1]) / l[i];
    }
    for j in (0..l1 - 1).rev() {
        c[j] = z[j] - u[j] * c[j + 1];
        b[j] = (input[j + 1] - input[j]) / h[j] - h[j] * (c[j + 1] + 2.0 * c[j]) / 3.0;
        d[j] = (c[j + 1] - c[j]) / (3.0 * h[j]);
    }
    let mut j = 1;
    while j < l1 {
        if xout > x[j - 1] && xout < x[j] {
            break;
        }
        j += 1;
    }
    let dx = xout - x[j - 1];
    let mut out = input[j - 1] + b[j - 1] * dx + c[j - 1] * (dx * dx) + d[j - 1] * (dx * dx * dx);
    for k in 0..l1 {
        if xout == x[k] {
            out = input[k];
        }
    }
    out
}

const NDAY: [f64; 74] = [
    1.0, 6.0, 11.0, 16.0, 21.0, 26.0, 31.0, 36.0, 41.0, 46.0, 51.0, 56.0, 61.0, 66.0, 71.0, 76.0, 81.0, 86.0, 91.0,
    96.0, 101.0, 106.0, 111.0, 116.0, 121.0, 126.0, 131.0, 136.0, 141.0, 146.0, 151.0, 156.0, 161.0, 166.0, 171.0,
    176.0, 181.0, 186.0, 191.0, 196.0, 201.0, 206.0, 211.0, 216.0, 221.0, 226.0, 231.0, 236.0, 241.0, 246.0, 251.0,
    256.0, 261.0, 266.0, 271.0, 276.0, 281.0, 286.0, 291.0, 296.0, 301.0, 306.0, 311.0, 316.0, 321.0, 326.0, 331.0,
    336.0, 341.0, 346.0, 351.0, 356.0, 361.0, 366.0,
];
const EQT: [f64; 74] = [
    -3.23, -5.49, -7.60, -9.48, -11.09, -12.39, -13.34, -13.95, -14.23, -14.19, -13.85, -13.22, -12.35, -11.26,
    -10.01, -8.64, -7.18, -5.67, -4.16, -2.69, -1.29, -0.02, 1.10, 2.05, 2.80, 3.33, 3.63, 3.68, 3.49, 3.09, 2.48,
    1.71, 0.79, -0.24, -1.33, -2.41, -3.45, -4.39, -5.20, -5.84, -6.28, -6.49, -6.44, -6.15, -5.60, -4.82, -3.81,
    -2.60, -1.19, 0.36, 2.03, 3.76, 5.54, 7.31, 9.04, 10.69, 12.20, 13.53, 14.65, 15.52, 16.12, 16.41, 16.36, 15.95,
    15.19, 14.09, 12.67, 10.93, 8.93, 6.70, 4.32, 1.86, -0.62, -3.23,
];
const DEC: [f64; 74] = [
    -23.06, -22.57, -21.91, -21.06, -20.05, -18.88, -17.57, -16.13, -14.57, -12.91, -11.16, -9.34, -7.46, -5.54,
    -3.59, -1.62, 0.36, 2.33, 4.28, 6.19, 8.06, 9.88, 11.62, 13.29, 14.87, 16.34, 17.70, 18.94, 20.04, 21.00, 21.81,
    22.47, 22.95, 23.28, 23.43, 23.40, 23.21, 22.85, 22.32, 21.63, 20.79, 19.80, 18.67, 17.42, 16.05, 14.57, 13.00,
    11.33, 9.60, 7.80, 5.95, 4.06, 2.13, 0.19, -1.75, -3.69, -5.62, -7.51, -9.36, -11.16, -12.88, -14.53, -16.07,
    -17.50, -18.81, -19.98, -20.99, -21.85, -22.52, -23.02, -23.33, -23.44, -23.35, -23.06,
];

/// The subsolar point of `zenSun` for a day of year and UT hour, kept so that
/// the zenith angle at any place is a few operations.
#[derive(Clone, Copy, Debug)]
pub struct Sun {
    /// Colatitude of the subsolar point and its longitude, radians.
    t1: f64,
    p1: f64,
}

impl Sun {
    /// `zenSun(doy, hr, …)` up to the place.
    pub fn new(doy: f64, hr: f64) -> Self {
        let dd = (doy + hr / 24.0 - 1.0) % 365.24 + 1.0;
        let n = NDAY.len();
        let mut k = 0usize;
        while k < n - 1 {
            if dd - NDAY[k] < 0.0 {
                break;
            }
            k += 1;
        }
        let k = k as i32 - 1;
        let mut c = 0;
        if k <= 1 {
            c = 0;
        }
        if k >= n as i32 - 2 {
            c = 1;
        }
        if k > 1 && k < n as i32 - 2 {
            c = 2;
        }
        let start = match c {
            0 => k.max(0) as usize,
            1 => 73 - 4,
            _ => (k - 2) as usize,
        };
        let mut e = [0.0; 5];
        let mut de = [0.0; 5];
        let mut x = [0.0; 5];
        e.copy_from_slice(&EQT[start..start + 5]);
        de.copy_from_slice(&DEC[start..start + 5]);
        x.copy_from_slice(&NDAY[start..start + 5]);
        let eqtime = spline(&e, &x, dd) / 60.0;
        let latsun = spline(&de, &x, dd);
        let lonsun = -15.0 * (hr - 12.0 + eqtime);
        Self { t1: (90.0 - latsun) * (PI / 180.0), p1: lonsun * (PI / 180.0) }
    }

    /// For the time `jd`, as the C calls it: `zenSun(jdDOY(jd), (jd - jdDaily(jd)) * 24, …)`.
    pub fn at(jd: f64) -> Self {
        Self::new(jd_doy(jd), (jd - jd_daily(jd)) * 24.0)
    }

    /// Solar zenith angle in degrees at a geographic place.
    pub fn zenith(&self, lat: f64, lon: f64) -> f64 {
        let t0 = (90.0 - lat) * (PI / 180.0);
        let p0 = lon * (PI / 180.0);
        let zz = t0.cos() * self.t1.cos() + t0.sin() * self.t1.sin() * (self.p1 - p0).cos();
        zz.acos() * (180.0 / PI)
    }
}

/// `sun` of `otherIndices.c`: right ascension, declination, GST (radians).
fn sun(yr: i32, doy: i32, hr: i32, min: i32, s: i32) -> [f64; 3] {
    let fday = (hr as f64 * 3600.0 + min as f64 * 60.0 + s as f64) / 86400.0;
    let dj = (365 * (yr - 1900) + (yr - 1901) / 4 + doy) as f64 - 0.5 + fday;
    let t = dj / 36525.0;
    let v1 = (279.696678 + 0.9856473354 * dj) % 360.0;
    let gst = ((279.690983 + 0.9856473354 * dj + 360.0 * fday + 180.0) % 360.0) * (PI / 180.0);
    let g = ((358.475845 + 0.985600267 * dj) % 360.0) * (PI / 180.0);
    let mut slong = (v1 + (1.91946 - 0.004789 * t) * g.sin() + 0.020094 * (2.0 * g).sin()) * (PI / 180.0);
    if slong > 2.0 * PI {
        slong -= 2.0 * PI;
    } else if slong < 0.0 {
        slong += 2.0 * PI;
    }
    let obliq = (23.45229 - 0.0130125 * t) * (PI / 180.0);
    let sob = obliq.sin();
    let slp = slong - 0.00009924;
    let sind = sob * slp.sin();
    let cosd = (1.0 - sind * sind).sqrt();
    let sc = sind / cosd;
    let sdec = sc.atan();
    let srasn = PI - ((obliq.cos() / sob) * sc).atan2(-slp.cos() / cosd);
    [srasn, sdec, gst]
}

/// `dpTilt`: dipole tilt angle in radians. The C fixes the year at 2000.
pub fn dp_tilt(jd: f64) -> f64 {
    let g = greg_date(jd);
    let yr = 2000;
    let (hr, min, s) = (g[3], g[4], g[5]);
    let doy = jd_doy(jd) as i32;
    const G0: [f64; 25] = [
        31543.0, 31464.0, 31354.0, 31212.0, 31060.0, 30926.0, 30805.0, 30715.0, 30654.0, 30594.0, 30554.0, 30500.0,
        30421.0, 30334.0, 30220.0, 30100.0, 29992.0, 29873.0, 29775.0, 29692.0, 29619.4, 29554.63, 29496.57,
        29441.46, 29404.8,
    ];
    const G1: [f64; 25] = [
        2298.0, 2298.0, 2297.0, 2306.0, 2317.0, 2318.0, 2316.0, 2306.0, 2292.0, 2285.0, 2250.0, 2215.0, 2169.0,
        2119.0, 2068.0, 2013.0, 1956.0, 1905.0, 1848.0, 1784.0, 1728.2, 1669.05, 1586.42, 1501.77, 1450.9,
    ];
    const H: [f64; 25] = [
        5922.0, 5909.0, 5898.0, 5875.0, 5845.0, 5817.0, 5808.0, 5812.0, 5821.0, 5810.0, 5815.0, 5820.0, 5791.0,
        5776.0, 5737.0, 5675.0, 5604.0, 5500.0, 5406.0, 5306.0, 5186.1, 5077.99, 4944.26, 4795.99, 4652.5,
    ];
    let k = ((yr - 1905) / 5) as usize;
    let f2 = (yr as f64 + (doy - 1) as f64 / 365.25 - (k as f64 * 5.0 + 1905.0)) / 5.0;
    let f1 = 1.0 - f2;
    let g10 = f1 * G0[k + 1] + f2 * G0[k + 2];
    let g11 = f1 * -G1[k + 1] + f2 * -G1[k + 2];
    let h11 = f1 * H[k + 1] + f2 * H[k + 2];
    let sq = g11 * g11 + h11 * h11;
    let sqq = sq.sqrt();
    let sqr = (g10 * g10 + sq).sqrt();
    let sl0 = -h11 / sqq;
    let cl0 = -g11 / sqq;
    let st0 = sqq / sqr;
    let ct0 = g10 / sqr;
    let stcl = st0 * cl0;
    let stsl = st0 * sl0;
    let r = sun(yr, doy, hr, min, s);
    let ss = [r[0].cos() * r[1].cos(), r[0].sin() * r[1].cos(), r[1].sin()];
    let (cgst, sgst) = (r[2].cos(), r[2].sin());
    let dip = [stcl * cgst - stsl * sgst, stcl * sgst + stsl * cgst, ct0];
    (dip[0] * ss[0] + dip[1] * ss[1] + dip[2] * ss[2]).asin()
}

/// `legendre` of `mathlib.c` (MATLAB's convention, with the Condon-Shortley
/// phase), for degree `n` and order `m >= 0`.
pub fn legendre(x: f64, n: i32, m: i32) -> f64 {
    if x.abs() > 1.0 {
        return f64::NAN;
    }
    if m.abs() > n {
        return 0.0;
    }
    let fact = |k: i32| (2..=k).fold(1.0, |a, i| a * i as f64);
    let mut cl = (-1.0f64).powi(m) * fact(2 * n) / (2.0f64.powi(n) * fact(n) * fact(n - m));
    let mut px = (n - m) as f64;
    let x2 = x * x;
    let mut p = cl;
    let mut i = n - 1;
    while i >= 0 {
        if px < 2.0 {
            break;
        }
        let fi = i as f64;
        cl *= ((-(fi + fi + 2.0 - n as f64 - m as f64)) * (fi + fi + 1.0 - n as f64 - m as f64))
            / (2.0 * (fi + fi + 1.0) * (n - i) as f64);
        p = p * x2 + cl;
        px -= 2.0;
        i -= 1;
    }
    if px == 1.0 {
        p *= x;
    }
    if m == 0 {
        return p;
    }
    let x2 = 1.0 - x2;
    for _ in 1..=(m / 2) {
        p *= x2;
    }
    if m % 2 != 0 {
        p *= x2.sqrt();
    }
    p
}

pub const DEG: f64 = D2R;
