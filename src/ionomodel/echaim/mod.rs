//! E-CHAIM, the Empirical Canadian High Arctic Ionospheric Model, rewritten
//! from its C code (version 3.2.4).
//!
//! Copyright (C) the E-CHAIM authors, University of New Brunswick
//! (D. R. Themens et al.; echaim@unb.ca). E-CHAIM is free software: you can
//! redistribute it and/or modify it under the terms of the GNU General Public
//! License as published by the Free Software Foundation, either version 3 of
//! the License, or (at your option) any later version. It is distributed in
//! the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the
//! implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.
//! See the GNU General Public License for more details
//! (<https://www.gnu.org/licenses/>). This module is a port of that code and
//! of its data, so it is a derivative work under the same licence (GPL-3.0-or-later);
//! it includes ports of the AACGM-v2 library (GPL-2.0-or-later, see
//! `aacgm.rs`) and of NRLMSISE-00 (`msis.rs`). The model's authors ask that
//! publications using it acknowledge: "E-CHAIM development was supported under
//! Defence Research and Development Canada contract number W7714-186507/001/SS
//! and is maintained by the Canadian High Arctic Ionospheric Network (CHAIN)
//! with operations support from the Canadian Space Agency." This is a
//! rewrite, not the authors' distribution.
//!
//! The model: Themens et al. (2017), J. Geophys. Res. Space Physics 122,
//! 9015-9031 (NmF2); Themens et al. (2018), Radio Sci. 53 (hmF2, bottomside);
//! Themens et al. (2019), J. Geophys. Res. Space Physics 124 (topside,
//! storm NmF2). Every quantity is a fixed spherical-cap expansion in AACGM-v2
//! latitude and longitude or magnetic local time, with seasonal, solar and
//! magnetic terms; NmF2, hmF2 and the storm perturbation are fitted for each
//! UT hour and interpolated between hours. The profile is a sum of
//! thicknesses below hmF2 and a NeQuick-type topside above. It covers the
//! northern hemisphere at and above 45° AACGM latitude only (50° is the
//! fitted boundary; 45° to 50° is the authors' transition zone).
//!
//! What the C reads from its index database is passed in instead
//! ([`Indices`]); from the app's [`Drivers`] they are made as
//! [`Indices::from_drivers`] says.

// Fields kept for diagnostics and the tests.
#![allow(dead_code)]

// Kept close to the C's loops and comparisons (NaN falls through as in the C).
#![allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord, clippy::excessive_precision, clippy::too_many_arguments)]

mod aacgm;
mod firi;
mod msis;
mod precip;
mod time;

use chrono::{Datelike, Timelike};

use super::{Drivers, Env, Output};
use crate::geo::LatLon;
use crate::ionoconfig::{Val, Values};

use time::{dp_tilt, frac_doy, greg_date, jd_daily, jd_doy, jd_hourly, julian_date, legendre, Sun, DEG};

const COEFS_BIN: &[u8] = include_bytes!("../../../assets/echaim_coefs.bin");

/// The C's stand-ins where its database has no index for the time.
pub const DST_SUBSTITUTE: f64 = -10.215;
pub const AP_SUBSTITUTE: f64 = 9.106;
/// AE used by the precipitation model when neither AE nor PC is known.
pub const PRECIP_AE_SUBSTITUTE: f64 = 117.7;

/// The settings of an E-CHAIM config.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// NmF2 storm perturbation model.
    pub storm: bool,
    /// Auroral precipitation (E region under the oval).
    pub precip: bool,
    /// FIRI-2018 D region.
    pub dregion: bool,
    /// NmF2 given by the user, in 10^11 m^-3, in place of the model's.
    pub nmf2_user: Option<f64>,
    /// hmF2 given by the user, km.
    pub hmf2_user: Option<f64>,
}


impl Settings {
    /// From a config's option values; `flags`, `db_update` and `data_dir`
    /// have no meaning here and are not read.
    pub fn from_values(v: &Values) -> Self {
        let on = |k: &str| matches!(v.get(k), Some(Val::Toggle(true)));
        let user = |src: &str, val: &str, d: f64| match v.get(src) {
            Some(Val::Choice(c)) if c == "user" => Some(match v.get(val) {
                Some(Val::Number(x)) => *x,
                _ => d,
            }),
            _ => None,
        };
        Self {
            storm: on("storm"),
            precip: on("precip"),
            dregion: on("dregion"),
            nmf2_user: user("nmf2_source", "nmf2_user", 3.0),
            hmf2_user: user("hmf2_source", "hmf2_user", 300.0),
        }
    }
}

/// The indices the C reads from `CHAIM_DB.db`, as values at the time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Indices {
    /// Daily F10.7 (D region and the neutral atmosphere of the precipitation part).
    pub f10: f64,
    /// F10.7 smoothed over 27 and over 81 days.
    pub f10_27: f64,
    pub f10_81: f64,
    /// Monthly IG (IG12 beyond the record).
    pub ig: f64,
    /// Time-integrated AE (bottomside, hmF1, topside, storm model).
    pub aei: f64,
    /// Time-integrated Dst and ap (storm model).
    pub dsti: f64,
    pub api: f64,
    /// ap smoothed over a day (neutral atmosphere for precipitation); the C
    /// uses 0 where it has none.
    pub ap8: f64,
    /// Hourly AE and PC for the precipitation model; NaN where not known.
    pub ae: f64,
    pub pc: f64,
}

impl Indices {
    /// What the app can give: F10.7 and its 81-day mean, IG12 and 3-hourly ap.
    ///
    /// - Use the 81-day value when 27 days of observations are unavailable.
    /// - AE is never known, so the time-integrated AE is the C's own synthetic
    ///   AE for a time past its AE and PC records: its PC-based AE model run
    ///   with PC = 0 (F10.7, season, dipole tilt), at least 15.
    /// - Use integrated hourly Dst when available, otherwise the C default of -10.215.
    /// - Integrated ap: the C's database recursion api = 0.75 api + 0.25 ap over
    ///   the 3-hourly values (weights renormalised when fewer than 48 are
    ///   given); 9.106, the C's stand-in, when there are none.
    /// - Daily ap for the neutral atmosphere: mean of the last nine 3-hourly
    ///   values (the database centres its nine on the time); 0, as the C, when none.
    /// - Hourly AE and PC: none, so the precipitation model runs at AE = 117.7, as the C does.
    pub fn from_drivers(d: &Drivers) -> Self {
        let jd = julian_from(d);
        let aei = synthetic_ae(jd, d.f107_81, 0.0, &Coefs::embedded().ae).max(15.0);
        let ap = &d.ap_3h;
        let (api, ap8) = if ap.is_empty() {
            (AP_SUBSTITUTE, 0.0)
        } else {
            let n = ap.len().min(64);
            let (mut s, mut w, mut f) = (0.0, 0.0, 0.25);
            for a in ap.iter().rev().take(n) {
                s += f * a;
                w += f;
                f *= 0.75;
            }
            let api = if n >= 48 { s } else { s / w };
            let k = ap.len().min(9);
            (api, ap[ap.len() - k..].iter().sum::<f64>() / k as f64)
        };
        Self {
            f10: d.f107,
            f10_27: d.f107_27.unwrap_or(d.f107_81),
            f10_81: d.f107_81,
            ig: d.ig12,
            aei,
            dsti: d.dsti.unwrap_or(DST_SUBSTITUTE),
            api,
            ap8,
            ae: f64::NAN,
            pc: f64::NAN,
        }
    }
}

fn time_parts(d: &Drivers) -> [i32; 6] {
    let t = d.time;
    [t.year(), t.month() as i32, t.day() as i32, t.hour() as i32, t.minute() as i32, t.second() as i32]
}

fn julian_from(d: &Drivers) -> f64 {
    let [y, m, dd, h, mi, s] = time_parts(d);
    julian_date(y, m, dd, h, mi, s)
}

/// The fitted coefficients of `COEFS_DB.db`.
struct Coefs {
    nmf2: Vec<f64>,
    hmf2: Vec<f64>,
    pert: Vec<f64>,
    ne: Vec<f64>,
    hf1: Vec<f64>,
    he: Vec<f64>,
    h0: Vec<f64>,
    hmf1: Vec<f64>,
    ae: Vec<f64>,
}

const NN: usize = 568;
const NH: usize = 184;
const NP: usize = 361;

impl Coefs {
    fn embedded() -> Self {
        assert!(&COEFS_BIN[..4] == b"ECHC", "E-CHAIM coefficient asset");
        let mut at = 4;
        let mut take = |n: usize| -> Vec<f64> {
            let v = COEFS_BIN[at..at + n * 8]
                .chunks_exact(8)
                .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
                .collect();
            at += n * 8;
            v
        };
        Self {
            nmf2: take(24 * NN),
            hmf2: take(24 * NH),
            pert: take(24 * NP),
            ne: take(742),
            hf1: take(264),
            he: take(264),
            h0: take(264),
            hmf1: take(126),
            ae: take(7),
        }
    }
}

/// The C's synthetic (time-integrated) AE from PC (`parametersAE` and the `AE` coefficients).
fn synthetic_ae(jd: f64, f10_81: f64, pc: f64, c: &[f64]) -> f64 {
    let doy = frac_doy(jd);
    let w = 2.0 * std::f64::consts::PI;
    let p = [
        f10_81 * (doy * w / (365.25 * 0.5)).sin(),
        f10_81 * (doy * w / (365.25 * 0.5)).cos(),
        f10_81 * (doy * w / 365.25).sin(),
        f10_81 * (doy * w / 365.25).cos(),
        dp_tilt(jd),
        pc.abs(),
    ];
    p.iter().zip(&c[1..]).fold(0.0, |s, (a, b)| s + a * b) + c[0]
}

/// Seasonal terms at one moment.
#[derive(Clone, Copy, Debug)]
struct Season {
    sd: [f64; 5],
    cd: [f64; 5],
    s2: f64,
    sin_tilt: f64,
    cos_tilt: f64,
    tilt: f64,
}

impl Season {
    fn new(doy: f64, carr: &[f64], tilt: f64) -> Self {
        let mut sd = [0.0; 5];
        let mut cd = [0.0; 5];
        for (k, c) in carr.iter().enumerate() {
            let a = (2.0 * std::f64::consts::PI * doy) / (365.25 * c);
            sd[k] = a.sin();
            cd[k] = a.cos();
        }
        let s = (std::f64::consts::PI * (doy / 365.25)).sin();
        Self { sd, cd, s2: s * s, sin_tilt: tilt.sin(), cos_tilt: tilt.cos(), tilt }
    }
}

const CARR5: [f64; 5] = [0.2, 0.25, 1.0 / 3.0, 0.5, 1.0];
const CARR3: [f64; 3] = [1.0 / 3.0, 0.5, 1.0];
const CARR4: [f64; 4] = [0.25, 1.0 / 3.0, 0.5, 1.0];

/// Associated Legendre values P(n, m) at cos((90 - mlat) * 4), n, m <= 5.
struct Leg([[f64; 6]; 6]);

impl Leg {
    fn new(mlat: f64) -> Self {
        let x = ((90.0 - mlat) * (std::f64::consts::PI / 45.0)).cos();
        let mut p = [[0.0; 6]; 6];
        for (n, row) in p.iter_mut().enumerate() {
            for (m, v) in row.iter_mut().enumerate().take(n + 1) {
                *v = legendre(x, n as i32, m as i32);
            }
        }
        Self(p)
    }
}

/// sin and cos of j times an angle in degrees, j = 0..5.
fn harmonics(deg: f64) -> [(f64, f64); 6] {
    let mut h = [(0.0, 1.0); 6];
    for (j, v) in h.iter_mut().enumerate() {
        let a = j as f64 * DEG * deg;
        *v = (a.sin(), a.cos());
    }
    h
}

fn dot(p: &[f64], c: &[f64]) -> f64 {
    p.iter().zip(c).fold(0.0, |s, (a, b)| s + a * b)
}

/// `parametersNmF2`.
#[allow(clippy::too_many_arguments)]
fn params_nmf2(out: &mut Vec<f64>, leg: &Leg, ml: &[(f64, f64); 6], t: &Season, ind: &Indices, sza: f64) {
    out.clear();
    let f81 = ind.f10_81;
    let f2 = f81.powf(1.0 / 1.9);
    for i in 0..5 {
        for j in 0..=i.min(3) {
            let (sm, cm) = ml[j];
            let le = leg.0[i][j];
            for k in 0..5 {
                let (sd, cd) = (t.sd[k], t.cd[k]);
                if j == 0 {
                    out.extend([sd * cm * f81 * le, cd * cm * f81 * le, sd * cm * f2 * le, cd * cm * f2 * le]);
                } else {
                    out.extend([
                        sd * sm * f81 * le,
                        cd * sm * f81 * le,
                        sd * cm * f81 * le,
                        cd * cm * f81 * le,
                        sd * sm * f2 * le,
                        cd * sm * f2 * le,
                        sd * cm * f2 * le,
                        cd * cm * f2 * le,
                    ]);
                }
            }
            if j == 0 {
                out.extend([f81 * t.s2 * le, f2 * t.s2 * le, f81 * t.sin_tilt * le, f2 * t.sin_tilt * le]);
            } else {
                out.extend([
                    sm * t.s2 * f81 * le,
                    cm * t.s2 * f81 * le,
                    sm * t.s2 * f2 * le,
                    cm * t.s2 * f2 * le,
                    sm * t.sin_tilt * f81 * le,
                    cm * t.sin_tilt * f81 * le,
                    sm * t.sin_tilt * f2 * le,
                    cm * t.sin_tilt * f2 * le,
                ]);
            }
        }
    }
    solar_tail(out, ind, 1.0 + (DEG * sza).cos(), 1.0 + (DEG * sza).sin(), t);
}

/// The 15 solar and tilt terms closing the NmF2, hmF2 and topside expansions.
fn solar_tail(out: &mut Vec<f64>, ind: &Indices, cos_slz: f64, sin_slz: f64, t: &Season) {
    let (f27, ig) = (ind.f10_27, ind.ig);
    out.extend([
        f27 * cos_slz,
        f27 * f27 * cos_slz,
        f27.sqrt() * cos_slz,
        f27.sqrt() * sin_slz,
        f27 * sin_slz,
        ig * sin_slz,
        ig * cos_slz,
        ig,
        ig * ig,
        sin_slz,
        cos_slz,
        cos_slz * t.cos_tilt,
        t.sin_tilt,
        t.cos_tilt,
        cos_slz * t.sin_tilt,
    ]);
}

/// `parametersHmF2`.
fn params_hmf2(out: &mut Vec<f64>, leg: &Leg, ml: &[(f64, f64); 6], t: &Season, ind: &Indices, sza: f64) {
    out.clear();
    let f1 = ind.f10_81.powf(0.275);
    for i in 0..4 {
        for j in 0..=i.min(2) {
            let (sm, cm) = ml[j];
            let le = leg.0[i][j];
            for k in 0..5 {
                let (sd, cd) = (t.sd[k], t.cd[k]);
                if j == 0 {
                    out.extend([sd * f1 * le, cd * f1 * le]);
                } else {
                    out.extend([sd * sm * f1 * le, cd * sm * f1 * le, sd * cm * f1 * le, cd * cm * f1 * le]);
                }
            }
            if j == 0 {
                out.extend([f1 * t.s2 * le, f1 * t.sin_tilt * le]);
            } else {
                out.extend([
                    sm * t.s2 * f1 * le,
                    cm * t.s2 * f1 * le,
                    f1 * t.sin_tilt * sm * le,
                    f1 * t.sin_tilt * cm * le,
                ]);
            }
        }
    }
    solar_tail(out, ind, (DEG * sza).cos(), (DEG * sza).sin(), t);
}

/// `parametersBot` (`hmf1 == false`, degree 5) and `parametersHmF1` (degree 3, more zenith terms).
fn params_bot(out: &mut Vec<f64>, leg: &Leg, mt: &[(f64, f64); 6], t: &Season, ind: &Indices, sza: f64, mlat: f64, hmf1: bool) {
    out.clear();
    let f81 = ind.f10_81;
    let nmax = if hmf1 { 4 } else { 6 };
    for i in 0..nmax {
        for j in 0..=i {
            let (sm, cm) = mt[j];
            let le = leg.0[i][j];
            for k in 0..3 {
                let (sd, cd) = (t.sd[k], t.cd[k]);
                if j == 0 {
                    out.extend([sd * f81 * le, cd * f81 * le]);
                } else {
                    out.extend([sd * sm * f81 * le, cd * sm * f81 * le, sd * cm * f81 * le, cd * cm * f81 * le]);
                }
            }
            if j == 0 {
                out.push(f81 * t.s2 * le);
            } else {
                out.extend([sm * t.s2 * f81 * le, cm * t.s2 * f81 * le]);
            }
        }
    }
    let cos_slz = 1.0 + (DEG * sza).cos();
    let sin_slz = 1.0 + (DEG * sza).sin();
    out.extend([
        sin_slz,
        cos_slz,
        t.sin_tilt,
        t.cos_tilt,
        cos_slz * t.cos_tilt,
        cos_slz * t.sin_tilt,
        sin_slz * t.cos_tilt,
        sin_slz * t.sin_tilt,
        sza,
    ]);
    if hmf1 {
        out.extend([sza * sza, sza.powf(3.0)]);
    }
    out.extend([ind.aei * (DEG * mlat).cos(), ind.aei * (DEG * mlat).sin()]);
}

/// `parametersTop`.
#[allow(clippy::too_many_arguments)]
fn params_top(out: &mut Vec<f64>, leg: &Leg, mt: &[(f64, f64); 6], t: &Season, ind: &Indices, sza: f64, modip: f64, inclen: f64) {
    out.clear();
    let (f81, ae) = (ind.f10_81, ind.aei);
    for i in 0..6 {
        for j in 0..=i {
            let (sm, cm) = mt[j];
            let le = leg.0[i][j];
            for k in 0..4 {
                let (sd, cd) = (t.sd[k], t.cd[k]);
                if j == 0 {
                    out.extend([sd * f81 * le, cd * f81 * le, sd * ae * le, cd * ae * le]);
                } else {
                    out.extend([
                        sd * sm * f81 * le,
                        cd * sm * f81 * le,
                        sd * cm * f81 * le,
                        cd * cm * f81 * le,
                        sd * sm * ae * le,
                        cd * sm * ae * le,
                        sd * cm * ae * le,
                        cd * cm * ae * le,
                    ]);
                }
            }
            if j == 0 {
                out.extend([f81 * t.s2 * le, f81 * t.sin_tilt * le, ae * t.s2 * le, ae * t.sin_tilt * le]);
            } else {
                out.extend([
                    sm * t.s2 * f81 * le,
                    cm * t.s2 * f81 * le,
                    sm * t.sin_tilt * f81 * le,
                    cm * t.sin_tilt * f81 * le,
                    sm * t.s2 * ae * le,
                    cm * t.s2 * ae * le,
                    sm * t.sin_tilt * ae * le,
                    cm * t.sin_tilt * ae * le,
                ]);
            }
        }
    }
    solar_tail(out, ind, 1.0 + (DEG * sza).cos(), 1.0 + (DEG * sza).sin(), t);
    out.extend([
        1.0 + ((DEG * sza) / 2.0).cos(),
        1.0 + ((DEG * sza) / 2.0).sin(),
        ((DEG * modip) / 2.0).sin(),
        ((DEG * modip) / 2.0).cos(),
        ((DEG * inclen) / 2.0).sin(),
        ((DEG * inclen) / 2.0).cos(),
    ]);
}

/// `parametersPert`.
fn params_pert(out: &mut Vec<f64>, leg: &Leg, ml: &[(f64, f64); 6], tilt: f64, ind: &Indices) {
    out.clear();
    let (st, ct) = (tilt.sin(), tilt.cos());
    let f0 = ind.f10_81.sqrt();
    let f1 = (-(ind.api / 30.0)).exp();
    let f2 = (ind.aei / 700.0).exp();
    let f3 = (ind.dsti / 300.0).exp();
    for i in 0..6 {
        for j in 0..=i.min(3) {
            let le = leg.0[i][j];
            if j == 0 {
                out.extend([
                    f1 * st * f0 * le,
                    f1 * st * le,
                    f2 * st * f0 * le,
                    f2 * st * le,
                    f1 * ct * f0 * le,
                    f1 * ct * le,
                    f2 * ct * f0 * le,
                    f2 * ct * le,
                    f3 * st * f0 * le,
                    f3 * st * le,
                    f3 * ct * f0 * le,
                    f3 * ct * le,
                ]);
            } else {
                let (sm, cm) = ml[j];
                out.extend([
                    sm * st * f1 * f0 * le,
                    cm * st * f1 * f0 * le,
                    sm * st * f1 * le,
                    cm * st * f1 * le,
                    sm * st * f2 * f0 * le,
                    cm * st * f2 * f0 * le,
                    sm * st * f2 * le,
                    cm * st * f2 * le,
                    sm * ct * f1 * f0 * le,
                    cm * ct * f1 * f0 * le,
                    sm * ct * f1 * le,
                    cm * ct * f1 * le,
                    sm * ct * f2 * f0 * le,
                    cm * ct * f2 * f0 * le,
                    sm * ct * f2 * le,
                    cm * ct * f2 * le,
                    sm * st * f3 * f0 * le,
                    cm * st * f3 * f0 * le,
                    sm * st * f3 * le,
                    cm * st * f3 * le,
                    sm * ct * f3 * f0 * le,
                    cm * ct * f3 * f0 * le,
                    sm * ct * f3 * le,
                    cm * ct * f3 * le,
                ]);
            }
        }
    }
}

/// `botFunc`: the bottomside shape, 1 at hmF2.
pub fn bot_func(alt: f64, hmf2: f64, hmf1: f64, hme: f64, ho: f64, hf1: f64, he: f64) -> f64 {
    let altf2 = alt - hmf2;
    let f1f2 = hmf1 - hmf2;
    let ef2 = hme - hmf2;
    let hf1 = if hmf1 > hmf2 { 0.0 } else { hf1 };
    let v0 = (altf2 - (ef2 - 15.0)) / 2.5;
    let v1 = 1.0 / (1.0 + (-v0).exp());
    let mut v2 = hf1 / ((altf2 - f1f2) / (f1f2 / 2.5).abs()).cosh().powi(2);
    let mut v3 = he / ((altf2 - ef2) / 30.0).cosh().powi(2);
    let ho = if ho < 0.0 || ho.is_nan() { 0.0 } else { ho };
    if v2 < 0.0 || v2.is_nan() {
        v2 = 0.0;
    }
    if v3 < 0.0 || v3.is_nan() {
        v3 = 0.0;
    }
    let mut sh = (ho + v2 + v3) * v1;
    if sh < 0.0 {
        sh = 0.0;
    }
    (altf2 / sh).cosh().powf(-2.0)
}

/// `topFunc`: the topside shape, 1 at hmF2.
pub fn top_func(alt: f64, hmf2: f64, htop: f64) -> f64 {
    let v0 = htop * (1.0 + (20.0 * 0.18 * (alt - hmf2)) / (20.0 * htop + 0.18 * (alt - hmf2)));
    let e = ((alt - hmf2) / v0).exp();
    4.0 * e / (1.0 + e).powi(2)
}

/// The E-region peak height of the profile function (fixed in the C).
pub const HME: f64 = 102.0;

/// E-CHAIM made ready for one time.
pub struct Model {
    peaks: crate::ionoconfig::peaks::Peaks,
    dst_fallback: bool,
    s: Settings,
    pub ind: Indices,
    jd: f64,
    /// Hour slots and weights of the UT interpolation.
    til: usize,
    tiu: usize,
    wl: f64,
    wu: f64,
    sun: [Sun; 3],
    /// Seasons at the lower and upper half-hours, for NmF2 and hmF2 (5 periods).
    s_lo: Season,
    s_up: Season,
    /// Season at the time: bottomside and hmF1 (3 periods), topside (4 periods, whole days).
    s_bot: Season,
    s_top: Season,
    coefs: Coefs,
    aacgm: Option<aacgm::Aacgm>,
    mlon_ref: f64,
    firi: Option<firi::Firi>,
    precip: Option<precip::Precip>,
    /// Why nothing is computed, when nothing is.
    pub refused: Option<String>,
    /// Day of year, seconds of day and year for the D region and precipitation parts.
    doy: f64,
    t: [i32; 6],
}

/// What the model gives at one place.
#[derive(Clone, Debug)]
pub struct Profile {
    pub lat: f64,
    pub lon: f64,
    pub mlat: f64,
    pub mlon: f64,
    pub mlt: f64,
    /// Quiet NmF2 (m^-3) and the storm perturbation log10 factor (NaN when off).
    pub nmf2_quiet: f64,
    pub pert: f64,
    /// NmF2 and hmF2 the profile hangs on (storm and user values applied).
    pub nmf2: f64,
    pub hmf2: f64,
    /// Model hmF2, hmF1 (NaN when the sun is more than 102° from the zenith).
    pub hmf2_model: f64,
    pub hmf1: f64,
    /// Thickness parameters, km: F1, E, F2 bottomside, topside.
    pub hf1: f64,
    pub he: f64,
    pub h0: f64,
    pub htop: f64,
    pub sza: f64,
    firi: Option<firi::Point>,
    precip: Option<precip::Point>,
}

impl Model {
    pub fn new(s: &Settings, d: &Drivers, _env: &Env) -> Self {
        let mut model = Self::with_indices(s, time_parts(d), Indices::from_drivers(d));
        model.peaks = d.peaks.clone();
        model.dst_fallback = d.dsti.is_none();
        model
    }

    /// For a time (year, month, day, hour, minute, second UT) and indices.
    pub fn with_indices(s: &Settings, t: [i32; 6], ind: Indices) -> Self {
        let jd = julian_date(t[0], t[1], t[2], t[3], t[4], t[5]);
        let jd_lo = jd_hourly(jd + 0.5 / 24.0) - 0.5 / 24.0;
        let jd_up = jd_hourly(jd + 0.5 / 24.0) + 0.5 / 24.0;
        let h = (jd - jd_daily(jd)) * 24.0 + 1e-8;
        let til = if (h + 0.5).floor() - 1.0 < 0.0 { 23 } else { ((h + 0.5).floor() - 1.0) as usize };
        let tiu = if til + 1 > 23 { 0 } else { til + 1 };
        let wl = (1.0 - (h - ((h - 0.5).floor() + 0.5))).abs();
        let wu = 1.0 - wl;
        let tl = greg_date(jd);
        let aacgm = aacgm::Aacgm::at(tl);
        let mlon_ref = aacgm.as_ref().and_then(|a| a.mlt_reference(tl)).unwrap_or(f64::NAN);
        let mut refused = None;
        if aacgm.is_none() {
            refused = Some(format!(
                "the AACGM-v2 coefficients cover 1970 to {:.0} only",
                aacgm::LAST_YEAR
            ));
        } else if !(ind.f10_81 > 0.0 && ind.f10_27 > 0.0 && ind.ig.is_finite()) {
            refused = Some("no solar indices".into());
        }
        let tilt = dp_tilt(jd);
        let doy = frac_doy(jd);
        Self {
            peaks: Default::default(),
            dst_fallback: false,
            s: s.clone(),
            ind,
            jd,
            til,
            tiu,
            wl,
            wu,
            sun: [Sun::at(jd_lo), Sun::at(jd_up), Sun::at(jd)],
            s_lo: Season::new(frac_doy(jd_lo), &CARR5, dp_tilt(jd_lo)),
            s_up: Season::new(frac_doy(jd_up), &CARR5, dp_tilt(jd_up)),
            s_bot: Season::new(doy, &CARR3, tilt),
            s_top: Season::new(jd_doy(jd) - 1.0, &CARR4, tilt),
            coefs: Coefs::embedded(),
            aacgm,
            mlon_ref,
            firi: s.dregion.then(firi::Firi::embedded),
            precip: s.precip.then(precip::Precip::embedded),
            refused,
            doy: jd_doy(jd),
            t: tl,
        }
    }

    /// The model at a place; `None` below 45° AACGM latitude, where the C
    /// returns NaN, and where nothing is computed.
    pub fn profile(&self, p: LatLon) -> Option<Profile> {
        if self.refused.is_some() || !(p.lat >= 20.0 && p.lat <= 90.0) {
            // AACGM 45° N never comes below 30° N geographic.
            return None;
        }
        let (lat, lon) = (p.lat, p.lon);
        let (mlat, mlon) = self.aacgm.as_ref()?.geo_to_aacgm(lat, lon, 300.0)?;
        if !(mlat >= 45.0) {
            return None;
        }
        let mlt = aacgm::mlt(mlon, self.mlon_ref);
        let c = &self.coefs;
        let ind = &self.ind;
        let leg = Leg::new(mlat);
        let ml = harmonics(mlon);
        let mt = harmonics(mlt * 15.0);
        let sza_lo = self.sun[0].zenith(lat, lon);
        let sza_up = self.sun[1].zenith(lat, lon);
        let sza = self.sun[2].zenith(lat, lon);
        let (til, tiu, wl, wu) = (self.til, self.tiu, self.wl, self.wu);
        let mut buf = Vec::with_capacity(741);
        let mut buf2 = Vec::with_capacity(567);

        // NmF2 and hmF2, each hour slot with its own half-hour, weighted.
        params_nmf2(&mut buf, &leg, &ml, &self.s_lo, ind, sza_lo);
        params_nmf2(&mut buf2, &leg, &ml, &self.s_up, ind, sza_up);
        let cl = &c.nmf2[til * NN..(til + 1) * NN];
        let cu = &c.nmf2[tiu * NN..(tiu + 1) * NN];
        let nl = 10f64.powf(dot(&buf, &cl[1..]) + cl[0]);
        let nu = 10f64.powf(dot(&buf2, &cu[1..]) + cu[0]);
        let nmf2_quiet = (nl * wl + nu * wu) / (wl + wu);
        params_hmf2(&mut buf, &leg, &ml, &self.s_lo, ind, sza_lo);
        params_hmf2(&mut buf2, &leg, &ml, &self.s_up, ind, sza_up);
        let cl = &c.hmf2[til * NH..(til + 1) * NH];
        let cu = &c.hmf2[tiu * NH..(tiu + 1) * NH];
        let hl = dot(&buf, &cl[1..]) + cl[0];
        let hu = dot(&buf2, &cu[1..]) + cu[0];
        let hmf2_model = (hl * wl + hu * wu) / (wl + wu);

        // Bottomside thicknesses.
        params_bot(&mut buf, &leg, &mt, &self.s_bot, ind, sza, mlat, false);
        let mut hf1 = dot(&buf, &c.hf1[1..]) + c.hf1[0];
        let mut he = dot(&buf, &c.he[1..]) + c.he[0];
        let h0 = dot(&buf, &c.h0[1..]) + c.h0[0];
        if he < 0.0 {
            he = 0.0;
        }
        if hf1 < 0.0 {
            hf1 = 0.0;
        }
        if sza > 102.0 {
            hf1 = 0.0;
        }
        params_bot(&mut buf, &leg, &mt, &self.s_bot, ind, sza, mlat, true);
        let mut hmf1 = dot(&buf, &c.hmf1[1..]) + c.hmf1[0];
        if sza > 102.0 {
            hmf1 = f64::NAN;
        }

        // Topside.
        let inclen = (2.0 * (DEG * mlat).tan()).atan() / DEG;
        let modip = ((inclen * DEG) / (DEG * lat).cos().sqrt()).atan() / DEG;
        params_top(&mut buf, &leg, &mt, &self.s_top, ind, sza, modip, inclen);
        let htop = dot(&buf, &c.ne[1..]) + c.ne[0];

        // Storm perturbation.
        let pert = if self.s.storm {
            params_pert(&mut buf, &leg, &ml, self.s_lo.tilt, ind);
            params_pert(&mut buf2, &leg, &ml, self.s_up.tilt, ind);
            let cl = &c.pert[til * NP..(til + 1) * NP];
            let cu = &c.pert[tiu * NP..(tiu + 1) * NP];
            ((dot(&buf, &cl[1..]) + cl[0]) * wl + (dot(&buf2, &cu[1..]) + cu[0]) * wu) / (wl + wu)
        } else {
            f64::NAN
        };

        let mut nmf2 = if self.s.storm { nmf2_quiet * 10f64.powf(pert) } else { nmf2_quiet };
        if let Some(u) = self.s.nmf2_user {
            nmf2 = u * 1e11;
        }
        use crate::ionoconfig::peaks::Peak;
        nmf2 = self.peaks.sample(Peak::NmF2, p).unwrap_or(nmf2);
        let hmf2 = self.peaks.sample(Peak::HmF2, p).or(self.s.hmf2_user).unwrap_or(hmf2_model);

        let firi = self.firi.as_ref().map(|f| f.point(ind.f10, self.doy, sza, lat));
        let precip = self.precip.as_ref().and_then(|pr| {
            pr.point(precip::Place {
                lat,
                lon,
                mlat,
                mlt,
                t: self.t,
                doy: self.doy,
                ind: *ind,
            })
        });
        Some(Profile {
            lat,
            lon,
            mlat,
            mlon,
            mlt,
            nmf2_quiet,
            pert,
            nmf2,
            hmf2,
            hmf2_model,
            hmf1,
            hf1,
            he,
            h0,
            htop,
            sza,
            firi,
            precip,
        })
    }

    /// The Julian date the model runs at.
    pub fn jd(&self) -> f64 {
        self.jd
    }

    /// The precipitation part's ionisation over recombination, cm^-6, at a height (exact).
    pub fn precip_q(&self, f: &Profile, h: f64) -> f64 {
        match (&self.precip, &f.precip) {
            (Some(pr), Some(pp)) => pr.q_over_alpha(pp, h),
            _ => 0.0,
        }
    }

    /// The D-region addition, m^-3.
    pub fn firi_density(&self, f: &Profile, h: f64) -> f64 {
        match (&self.firi, &f.firi) {
            (Some(fi), Some(fp)) => fi.density(fp, h),
            _ => 0.0,
        }
    }

    /// `densityProfile` at one height, m^-3.
    pub fn density_at(&self, f: &Profile, h: f64) -> f64 {
        self.combine(f, h, |m, f, h| m.precip_q(f, h))
    }

    /// The E-CHAIM profile function with D region and precipitation as the C
    /// adds them; `q` gives the precipitation term (cm^-6).
    fn combine(&self, f: &Profile, h: f64, q: impl Fn(&Self, &Profile, f64) -> f64) -> f64 {
        let mut n = if h <= f.hmf2 {
            f.nmf2 * bot_func(h, f.hmf2, f.hmf1, HME, f.h0, f.hf1, f.he)
        } else {
            f.nmf2 * top_func(h, f.hmf2, f.htop)
        };
        if self.s.dregion {
            n += self.firi_density(f, h);
        }
        if self.s.precip {
            n = ((n / 1e6).powi(2) + q(self, f, h)).sqrt() * 1e6;
        }
        n
    }

    /// Vertical electron content from 60 to 2000 km, el m^-2, and the E-region
    /// (90 to 150 km) peak density on a 1 km grid, m^-3. With precipitation
    /// on, its term is taken from heights 4 km apart (80 to 200 km) and 25 km
    /// apart (to 400 km), interpolated in log between them, and computed
    /// exactly about the peak.
    pub fn tec_and_e_peak(&self, f: &Profile) -> (f64, f64) {
        let qtab = match (&self.precip, &f.precip) {
            (Some(pr), Some(pp)) => Some(pr.table(pp)),
            _ => None,
        };
        let q = |_: &Self, _: &Profile, h: f64| qtab.as_ref().map_or(0.0, |t| t.at(h));
        let dens = |h: f64| self.combine(f, h, q);
        // Simpson's rule: 1 km steps to 200 km, 5 km to 600 km, 20 km to 2000 km.
        let mut tec = 0.0;
        let (mut peak, mut hpeak) = (f64::NEG_INFINITY, 90.0);
        for (a, b, step) in [(60.0, 200.0, 1.0), (200.0, 600.0, 5.0), (600.0, 2000.0, 20.0)] {
            let n = ((b - a) / step) as usize;
            let mut s = 0.0;
            for i in 0..=n {
                let h = a + i as f64 * step;
                let v = dens(h);
                if (90.0..=150.0).contains(&h) && v > peak {
                    peak = v;
                    hpeak = h;
                }
                let w = if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
                s += w * v;
            }
            tec += s * step / 3.0 * 1e3;
        }
        // The peak on the 1 km grid again with the precipitation term computed
        // exactly about the height the table puts it at.
        if qtab.is_some() {
            peak = f64::NEG_INFINITY;
            for h in [hpeak - 2.0, hpeak - 1.0, hpeak, hpeak + 1.0, hpeak + 2.0] {
                if (90.0..=150.0).contains(&h) {
                    peak = peak.max(self.density_at(f, h));
                }
            }
        }
        (tec, peak)
    }
}

/// The maps an E-CHAIM config yields.
pub fn outputs(s: &Settings) -> Vec<Output> {
    let mut v = vec![
        Output::new("fof2", "foF2", "MHz", 1.0, 12.0, "F2 critical frequency from the profile's NmF2. NaN below 45° AACGM latitude, which E-CHAIM does not cover."),
        Output::new("nmf2", "NmF2", "10^11 m^-3", 0.0, 15.0, "F2 peak density: E-CHAIM's NmF2 model (with the storm factor when it is on), or the value given."),
        Output::new("hmf2", "hmF2", "km", 200.0, 450.0, "F2 peak height: E-CHAIM's hmF2 model, or the value given."),
        Output::new("hmf1", "hmF1", "km", 150.0, 250.0, "F1 peak height of the bottomside function; none when the sun is more than 102° from the zenith."),
    ];
    if s.storm {
        v.push(Output::new("storm_ratio", "NmF2 storm factor", "", 0.5, 1.5, "Ratio of storm to quiet NmF2 from the storm model (AE, Dst, ap; Dst and AE are stand-ins, see the note)."));
    }
    v.extend([
        Output::new("hbot", "F2 bottomside thickness H0", "km", 10.0, 80.0, "Thickness of the F2 term of the bottomside function."),
        Output::new("htop", "Topside thickness", "km", 20.0, 120.0, "Scale thickness of the topside function at the F2 peak."),
        Output::new("hf1", "F1 layer thickness", "km", 0.0, 40.0, "Thickness of the F1 term of the bottomside function; zero at night."),
        Output::new("he", "E layer thickness", "km", 0.0, 40.0, "Thickness of the E term of the bottomside function (E peak fixed at 102 km)."),
    ]);
    if s.precip {
        v.push(Output::new("nme_precip", "E-region peak density with precipitation", "10^11 m^-3", 0.0, 3.0, "Largest density of the profile between 90 and 150 km, including the ionisation by auroral electrons (AE fixed at 117.7)."));
    }
    if s.dregion {
        v.push(Output::new("ne90", "Density at 90 km", "10^9 m^-3", 0.0, 5.0, "Electron density at 90 km including the FIRI-2018 D region."));
    }
    v.extend([
        Output::new("tec", "Vertical TEC to 2000 km", "TECU", 0.0, 30.0, "Electron content of the profile from 60 to 2000 km."),
        Output::new("aacgm_lat", "AACGM latitude", "°", 45.0, 90.0, "AACGM-v2 magnetic latitude at 300 km, which E-CHAIM is laid out on; NaN below 45°."),
    ]);
    v
}

impl super::Model for Model {
    fn eval(&self, p: LatLon) -> Vec<f32> {
        let n = outputs(&self.s).len();
        let Some(f) = self.profile(p) else {
            return vec![f32::NAN; n];
        };
        let (tec, epeak) = self.tec_and_e_peak(&f);
        let mut v = vec![(f.nmf2 / 1.24e10).sqrt(), f.nmf2 / 1e11, f.hmf2, f.hmf1];
        if self.s.storm {
            v.push(10f64.powf(f.pert));
        }
        v.extend([f.h0, f.htop, f.hf1, f.he]);
        if self.s.precip {
            v.push(epeak / 1e11);
        }
        if self.s.dregion {
            v.push(self.density_at(&f, 90.0) / 1e9);
        }
        v.extend([tec / 1e16, f.mlat]);
        v.into_iter().map(|x| x as f32).collect()
    }

    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        match self.profile(p) {
            Some(f) => self.density_at(&f, h_km),
            None => f64::NAN,
        }
    }

    fn bands(&self, pt: LatLon) -> super::Bands {
        use super::{plasma_mhz, Band};
        let Some(f) = self.profile(pt) else { return [None; 4] };
        let e = Band::new(HME, HME - f.he, HME + f.he, plasma_mhz(self.density_at(&f, HME)));
        let f1 = if f.hmf1.is_finite() && f.hmf1 < f.hmf2 {
            Band::new(f.hmf1, f.hmf1 - f.hf1, f.hmf1 + f.hf1, plasma_mhz(self.density_at(&f, f.hmf1)))
        } else {
            None
        };
        let f2 = Band::new(f.hmf2, f.hmf2 - f.h0, f.hmf2 + f.htop, plasma_mhz(f.nmf2));
        [None, e, f1, f2]
    }

    fn note(&self) -> String {
        if let Some(why) = &self.refused {
            return format!("Not computed: {why}.");
        }
        let i = &self.ind;
        format!(
            "F10.7 means (27 and 81 days) {:.1} and {:.1}, IG {:.1}, \
             synthetic integrated AE {:.0} (PC = 0), integrated ap {:.1}, integrated Dst {:.1}{}.",
            i.f10_27, i.f10_81, i.ig, i.aei, i.api, i.dsti,
            if self.dst_fallback { " (stand-in)" } else { "" }
        )
    }
}

#[cfg(test)]
mod tests;
