//! AACGM-v2 geographic to magnetic conversion and magnetic local time, as
//! E-CHAIM calls them (`aacgmlib_v2.c`, `mlt_v2.c`, `astalglib.c`, the
//! coefficient files `aacgm_coeffs-13-YYYY.asc`).
//!
//! AACGM-v2: Shepherd, S. G. (2014), J. Geophys. Res. Space Physics, 119,
//! 7501-7521. The C library is Copyright (C) Simon G. Shepherd and
//! contributors, and the astronomical algorithms Copyright (C) 2006 U.S.
//! Government (Kile B. Baker), GNU GPL version 2 or later.
//!
//! Only the coefficient path is ported (no field-line tracing), for heights
//! below 2000 km, which is all E-CHAIM uses (300 km for places, 700 km for
//! the MLT reference point). Coefficients are embedded for the epochs
//! 1970 to 2025 and interpolated in time as the C does; the C stops at
//! 2025.0 (IGRF-13 with its 5-year secular variation), and here the
//! 2020-2025 rate is carried on to 2030.0.

use std::f64::consts::PI;

const AACGM_BIN: &[u8] = include_bytes!("../../../assets/echaim_aacgm.bin");

const RE: f64 = 6371.2;
const MAXALT: f64 = 2000.0;
const DTOR: f64 = PI / 180.0;
const ORDER: usize = 10;
const KMAX: usize = (ORDER + 1) * (ORDER + 1);
/// Values per epoch: 5 height terms x 3 coordinates x 121 harmonics.
const PER_EPOCH: usize = 5 * 3 * KMAX;
/// Last fractional year accepted (the C accepts up to 2025.0).
pub const LAST_YEAR: f64 = 2030.0;

/// Geographic to AACGM-v2 coefficients for one moment.
pub struct Aacgm {
    /// `[t][a][l]`: harmonic, coordinate, height-polynomial term.
    coef: Vec<[[f64; 5]; 3]>,
    /// Normalisation of each harmonic (`ffff` of `AACGM_v2_Rylm`).
    norm: [f64; KMAX],
}

fn epoch(i: usize) -> &'static [u8] {
    let start = 8 + i * PER_EPOCH * 8;
    &AACGM_BIN[start..start + PER_EPOCH * 8]
}

/// `dayno`: day of year and days in the year.
fn dayno(year: i32, month: i32, day: i32) -> (i32, i32) {
    let mut nd = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut diy = 365;
    if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
        nd[1] += 1;
        diy = 366;
    }
    let tot: i32 = nd[..(month - 1).clamp(0, 12) as usize].iter().sum();
    (tot + day, diy)
}

impl Aacgm {
    /// `AACGM_v2_SetDateTime` and `AACGM_v2_TimeInterp`. `None` outside the
    /// embedded epochs.
    pub fn at(t: [i32; 6]) -> Option<Self> {
        assert!(&AACGM_BIN[..4] == b"ECHA", "AACGM asset");
        let first = u16::from_le_bytes([AACGM_BIN[4], AACGM_BIN[5]]) as i32;
        let n = u16::from_le_bytes([AACGM_BIN[6], AACGM_BIN[7]]) as i32;
        let [year, month, day, hour, minute, second] = t;
        let (doy, ndays) = dayno(year, month, day);
        let fyear = year as f64
            + ((doy - 1) as f64 + (hour as f64 + (minute as f64 + second as f64 / 60.0) / 60.0) / 24.0) / ndays as f64;
        if fyear < first as f64 || fyear >= LAST_YEAR {
            return None;
        }
        // The epoch pair: the C's `year/5*5`, held at the last pair after it.
        let myear = (year / 5 * 5).min(first + 5 * (n - 2));
        let i0 = ((myear - first) / 5) as usize;
        let (e0, e1) = (epoch(i0), epoch(i0 + 1));
        let val = |e: &[u8], k: usize| f64::from_le_bytes(e[k * 8..k * 8 + 8].try_into().unwrap());
        let mut coef = vec![[[0.0; 5]; 3]; KMAX];
        // File order: l (height term), a (coordinate), t (harmonic).
        for l in 0..5 {
            for a in 0..3 {
                for (tt, c) in coef.iter_mut().enumerate() {
                    let k = (l * 3 + a) * KMAX + tt;
                    let (c0, c1) = (val(e0, k), val(e1, k));
                    c[a][l] = c0 + (fyear - myear as f64) * (c1 - c0) / 5.0;
                }
            }
        }
        let mut fact = [1.0f64; 2 * ORDER + 2];
        for k in 2..=2 * ORDER + 1 {
            fact[k] = k as f64 * fact[k - 1];
        }
        let mut norm = [0.0; KMAX];
        for l in 0..=ORDER {
            for m in 0..=l {
                norm[l * (l + 1) + m] = ((2 * l + 1) as f64 / (4.0 * PI) * fact[l - m] / fact[l + m]).sqrt();
            }
        }
        Some(Self { coef, norm })
    }

    /// `AACGM_v2_Rylm`.
    fn rylm(&self, colat: f64, lon: f64, y: &mut [f64; KMAX]) {
        let (ct, st) = (colat.cos(), colat.sin());
        let (cl, sl) = (lon.cos(), lon.sin());
        let d1 = -st;
        let q_fac = (d1 * cl, d1 * sl);
        y[0] = 1.0;
        y[2] = ct;
        for l in 2..=ORDER {
            let (ia, ib, ic) = ((l - 2) * (l - 1), (l - 1) * l, l * (l + 1));
            y[ic] = (ct * (2 * l - 1) as f64 * y[ib] - (l - 1) as f64 * y[ia]) / l as f64;
        }
        let mut q = q_fac;
        y[3] = q.0;
        y[1] = -q.1;
        for l in 2..=ORDER {
            let d1 = (l * 2) as f64 - 1.0;
            let z2 = (d1 * q_fac.0, d1 * q_fac.1);
            q = (z2.0 * q.0 - z2.1 * q.1, z2.0 * q.1 + z2.1 * q.0);
            y[l * (l + 2)] = q.0;
            y[l * l] = -q.1;
        }
        for l in 2..=ORDER {
            let l2 = l * l;
            let tl = 2 * l;
            let fac = (tl - 1) as f64;
            y[l2 + tl - 1] = fac * ct * y[l2 - 1];
            y[l2 + 1] = fac * ct * y[l2 - tl + 1];
        }
        for m in 1..=ORDER - 2 {
            for l in m + 2..=ORDER {
                let ca = (2 * l - 1) as f64 / (l - m) as f64;
                let cb = (l + m - 1) as f64 / (l - m) as f64;
                let l2 = l * l;
                let (mut ic, mut ib, mut ia) = (l2 + l + m, l2 - l + m, l2 + 2 + m - 3 * l);
                y[ic] = ca * ct * y[ib] - cb * y[ia];
                ic -= 2 * m;
                ib -= 2 * m;
                ia -= 2 * m;
                y[ic] = ca * ct * y[ib] - cb * y[ia];
            }
        }
        for l in 0..=ORDER {
            for m in 0..=l {
                y[l * (l + 1) + m] *= self.norm[l * (l + 1) + m];
            }
            for m in 1..=l {
                let k = l * (l + 1) - m;
                y[k] *= self.norm[l * (l + 1) + m] * if m % 2 == 1 { -1.0 } else { 1.0 };
            }
        }
    }

    /// `AACGM_v2_Convert(…, G2A)`: geodetic latitude, longitude (degrees) and
    /// height (km) to AACGM-v2 latitude and longitude. `None` where the C
    /// reports an error (the coefficients leave the unit sphere, near the
    /// magnetic equator at low heights).
    pub fn geo_to_aacgm(&self, lat: f64, lon: f64, height: f64) -> Option<(f64, f64)> {
        if !(lat.abs() <= 90.0) {
            return None;
        }
        // `geod2geoc` (WGS-84).
        let a = 6378.1370;
        let f = 1.0 / 298.257223563;
        let b = a * (1.0 - f);
        let (a2, b2) = (a * a, b * b);
        let theta = (90.0 - lat) * DTOR;
        let (st, ct) = (theta.sin(), theta.cos());
        let one = a2 * st * st;
        let two = b2 * ct * ct;
        let three = one + two;
        let rho = three.sqrt();
        let r = (height * (height + 2.0 * rho) + (a2 * one + b2 * two) / three).sqrt();
        let cd = (height + rho) / r;
        let sd = (a2 - b2) / rho * ct * st / r;
        let rtp = [r / RE, (ct * cd - st * sd).acos(), lon * DTOR];
        let in_lat = 90.0 - rtp[1] / DTOR;
        let in_lon = rtp[2] / DTOR;
        let height = (rtp[0] - 1.0) * RE;
        if height > MAXALT {
            return None;
        }
        // `convert_geo_coord_v2`.
        let av = height / MAXALT;
        let (av2, av3) = (av * av, av * av * av);
        let av4 = av * av3;
        let mut ylm = [0.0; KMAX];
        self.rylm((90.0 - in_lat) * DTOR, in_lon * DTOR, &mut ylm);
        let mut xyz = [0.0f64; 3];
        for (k, c) in self.coef.iter().enumerate() {
            for (s, ca) in xyz.iter_mut().zip(c) {
                let cint = ca[0] + ca[1] * av + ca[2] * av2 + ca[3] * av3 + ca[4] * av4;
                *s += cint * ylm[k];
            }
        }
        let [x, y, z] = xyz;
        let fac = x * x + y * y;
        if !(fac <= 1.0) {
            return None;
        }
        let zt = (1.0 - fac).sqrt();
        let z = if z < 0.0 { -zt } else { zt };
        let colat = z.acos();
        let lon_out = if x.abs() < 1e-8 && y.abs() < 1e-8 { 0.0 } else { y.atan2(x) };
        Some((90.0 - colat / DTOR, lon_out / DTOR))
    }

    /// The AACGM-v2 longitude of the subsolar point at 700 km (`MLTConvert_v2`),
    /// which magnetic local time is reckoned from.
    pub fn mlt_reference(&self, t: [i32; 6]) -> Option<f64> {
        let [yr, mo, dy, hr, mt, sc] = t;
        let dd = dy as f64 + (hr as f64 + mt as f64 / 60.0 + sc as f64 / 3600.0) / 24.0;
        let jd = astalg_jde(yr, mo, dd);
        let eqt = equation_of_time(jd);
        let dec = solar_declination(jd);
        let ut = hr as f64 * 3600.0 + mt as f64 * 60.0 + sc as f64;
        let at = ut + eqt * 60.0;
        let slon = (43200.0 - at) * 15.0 / 3600.0;
        self.geo_to_aacgm(dec, slon, 700.0).map(|p| p.1)
    }
}

/// `MLTConvert_v2` once the reference longitude is known.
pub fn mlt(mlon: f64, mlon_ref: f64) -> f64 {
    let mut m = 12.0 + (mlon - mlon_ref) / 15.0;
    while m > 24.0 {
        m -= 24.0;
    }
    while m < 0.0 {
        m += 24.0;
    }
    m
}

// --- `astalglib.c` (Meeus) -------------------------------------------------

const J2000: f64 = 2451545.0;

/// The `dmod` macro: integer remainder plus the fraction.
fn dmod(a: f64, b: f64) -> f64 {
    let ai = a as i64;
    ((ai % b as i64) as f64) + (a - ai as f64)
}

fn astalg_jde(year: i32, month: i32, day: f64) -> f64 {
    let (mut year, mut month) = (year, month);
    if month <= 2 {
        year -= 1;
        month += 12;
    }
    let a = year / 100;
    let b = (2 - a + a / 4) as f64;
    ((365.25 * (year + 4716) as f64) as i64) as f64 + ((30.6001 * (month + 1) as f64) as i64) as f64 + day + b - 1524.5
}

fn mean_solar_longitude(jd: f64) -> f64 {
    const C: [f64; 6] = [280.4664567, 360007.6982779, 0.03032028, 2.00276381406e-5, -6.53594771242e-5, -0.50e-6];
    let tau = (jd - J2000) / 365250.0;
    let mut sl = 0.0;
    for c in C.iter().rev() {
        sl = tau * sl + c;
    }
    let mut sl = dmod(sl, 360.0);
    if sl < 0.0 {
        sl += 360.0;
    }
    sl
}

fn mean_solar_anomaly(jd: f64) -> f64 {
    let tau = (jd - J2000) / 36525.0;
    let mut sma = dmod(357.5291130 + 35999.05029 * tau - 0.0001537 * (tau * tau), 360.0);
    if sma < 0.0 {
        sma += 360.0;
    }
    sma
}

fn lunar_ascending_node(jd: f64) -> f64 {
    let tau = (jd - J2000) / 36525.0;
    let mut omega = dmod(((tau / 4.50e5 + 2.0708e-3) * tau - 1.934136261e3) * tau + 125.04452, 360.0);
    if omega < 0.0 {
        omega += 360.0;
    }
    omega
}

fn mean_lunar_longitude(jd: f64) -> f64 {
    let tau = (jd - J2000) / 36525.0;
    let mut l = dmod(218.3165 + 481267.8813 * tau, 360.0);
    if l < 0.0 {
        l += 360.0;
    }
    l
}

fn mean_obliquity(jd: f64) -> f64 {
    const C: [f64; 4] = [23.439291111111, -0.0130041666667, -1.638888889e-7, 5.036111111e-7];
    let tau = (jd - J2000) / 36525.0;
    (((C[3] * tau) + C[2]) * tau + C[1]) * tau + C[0]
}

fn apparent_obliquity(jd: f64) -> f64 {
    mean_obliquity(jd) + 0.00256 * (DTOR * lunar_ascending_node(jd)).cos()
}

fn geometric_solar_longitude(jd: f64) -> f64 {
    let tau = (jd - J2000) / 36525.0;
    let mut sml = mean_solar_longitude(jd);
    let sma = DTOR * mean_solar_anomaly(jd);
    let gc = (1.914602 - 0.004817 * tau - 0.000014 * (tau * tau)) * sma.sin()
        + (0.019993 - 0.000101 * tau) * (2.0 * sma).sin()
        + 0.000289 * (3.0 * sma).sin();
    sml += gc;
    let mut sml = dmod(sml, 360.0);
    if sml < 0.0 {
        sml += 360.0;
    }
    sml
}

fn apparent_solar_longitude(jd: f64) -> f64 {
    geometric_solar_longitude(jd) - 0.00569 - 0.00478 * (DTOR * lunar_ascending_node(jd)).sin()
}

fn solar_right_ascension(jd: f64) -> f64 {
    let slong = DTOR * apparent_solar_longitude(jd);
    let eps = DTOR * apparent_obliquity(jd);
    (eps.cos() * slong.sin()).atan2(slong.cos()) / DTOR
}

fn nutation_corr(jd: f64) -> (f64, f64) {
    let slong = DTOR * mean_solar_longitude(jd);
    let lunlong = DTOR * mean_lunar_longitude(jd);
    let omega = DTOR * lunar_ascending_node(jd);
    let dpsi = (-17.20 * omega.sin() - 1.32 * (2.0 * slong).sin() - 0.23 * (2.0 * lunlong).sin()
        + 0.21 * (2.0 * omega).sin())
        / 3600.0;
    let deps = (9.20 * omega.cos() + 0.57 * (2.0 * slong).cos() + 0.10 * (2.0 * lunlong).cos()
        - 0.09 * (2.0 * omega).cos())
        / 3600.0;
    (dpsi, deps)
}

fn equation_of_time(jd: f64) -> f64 {
    let sml = mean_solar_longitude(jd);
    let sra = solar_right_ascension(jd);
    let obliq = mean_obliquity(jd);
    let (dpsi, deps) = nutation_corr(jd);
    let eqt = sml - 0.0057183 - sra + dpsi * (DTOR * (obliq + deps)).cos();
    let mut eqt = 4.0 * dmod(eqt, 360.0);
    if eqt > 20.0 {
        eqt -= 24.0 * 60.0;
    }
    if eqt < -20.0 {
        eqt += 24.0 * 60.0;
    }
    eqt
}

fn solar_declination(jd: f64) -> f64 {
    let sindec = (DTOR * apparent_obliquity(jd)).sin() * (DTOR * apparent_solar_longitude(jd)).sin();
    sindec.asin() / DTOR
}
