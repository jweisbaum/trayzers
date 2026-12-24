//! NEDM2020, the Neustrelitz Electron Density Model of DLR: the parts of it
//! whose formulas and coefficients are published.
//!
//! NEDM2020 (Hoque, Jakowski and Prol 2022, J. Space Weather Space Clim. 12,
//! 1) adds an E layer, one Chapman F layer and a plasmasphere. The F layer
//! is tied to three separate models (NTCM-GL for the electron content, NPDM
//! for the peak density, NPHM for the peak height) and the plasmasphere is a
//! fourth (NPSM). No source code is public, so this is written from the
//! papers, and only from numbers that could be read in them:
//!
//! * **NPHM**, the peak height hmF2: complete. Hoque and Jakowski 2012,
//!   Ann. Geophys. 30, 797, equations 7 to 15 and table 1.
//! * **E layer** (Ching and Chiu 1973 as printed in the NEDM2020 paper,
//!   equations 6 to 12): complete.
//! * **NTCM** electron content: the formula is here (it is the one printed
//!   in the European GNSS "NTCM-G Ionospheric Model Description", 2022) and
//!   is checked against that document's test vectors with its own
//!   coefficients. NEDM uses a different set of twelve coefficients, the
//!   NTCM-GL set fitted for F10.7 (Jakowski, Hoque and Mayer 2011), which
//!   could not be read anywhere open: the map is produced only when that set
//!   is handed in with [`Model::with_ntcm_gl`].
//! * **NPDM** (peak density, Hoque and Jakowski 2011): not here, the paper
//!   could not be read.
//! * **NPSM** (plasmasphere, Jakowski and Hoque 2018): not here. The paper
//!   prints the formulas but neither its forty coefficients nor its fixed
//!   phases, crest positions and widths.
//!
//! Without the peak density and the plasmasphere there is no F layer
//! profile, so [`Model::density`] answers NaN and there are no foF2, NmF2,
//! scale height or integrated electron content maps.
//!
//! The geomagnetic latitude is that of a centred dipole with its north pole
//! at 79.74 N, 71.78 W, the pole of the NTCM-G description. The Neustrelitz
//! papers themselves name no pole; DLR's own service reproduces the peak
//! heights computed with this one to eight figures.

// Parts kept for when the unpublished coefficient sets can be read.
#![allow(dead_code, clippy::doc_lazy_continuation)]

use crate::geo::LatLon;
use chrono::{Datelike, Timelike};
use std::f64::consts::PI;

pub use super::Drivers;

/// Where the solar flux comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F107Source {
    /// `Drivers::f107`, the daily value for the date.
    Auto,
    /// `Settings::f107_user`.
    User,
}

/// The model's settings, one field per documented option.
#[derive(Clone, Debug)]
pub struct Settings {
    pub f107_source: F107Source,
    /// Solar flux in sfu, used when `f107_source` is `User`.
    pub f107_user: f64,
    /// Top of the electron content integral, km. Kept for the day the
    /// profile can be built; nothing here integrates a profile yet.
    pub tec_top: f64,
    /// Bottom of the electron content integral, km. As `tec_top`.
    pub tec_bottom: f64,
    /// Step of the electron content integral, km. As `tec_top`.
    pub tec_step: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { f107_source: F107Source::Auto, f107_user: 100.0, tec_top: 20000.0, tec_bottom: 65.0, tec_step: 10.0 }
    }
}

/// One gridded output parameter.
#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub lo: f32,
    pub hi: f32,
    pub hint: &'static str,
}

/// North pole of the centred dipole, degrees (NTCM-G description, table 2).
pub const POLE_LAT: f64 = 79.74;
pub const POLE_LON: f64 = -71.78;

/// NPHM coefficients c1..c13, the "IRO + ionosonde" set of table 1 of Hoque
/// and Jakowski (2012), which the paper uses throughout.
pub const NPHM_C: [f64; 13] = [
    0.09246, 0.19113, 0.02297, 0.05666, -0.01687, -0.01590, 0.01194, -0.01781, -0.00618, -0.14070,
    0.46728, 348.66432, -184.15337,
];

/// The twelve coefficients of NTCM-G, table 3 of the European GNSS model
/// description. They are fitted for Galileo's effective ionisation level,
/// NOT for F10.7, and are not the set NEDM uses: they are here to check the
/// shared formula against the official test vectors.
pub const NTCM_G_K: [f64; 12] = [
    0.92519, 0.16951, 0.00443, 0.06626, 0.00899, 0.21289, -0.15414, -0.38439, 1.14023, 1.20556,
    1.41808, 0.13985,
];

/// E layer peak height and scale height, km (NEDM2020 paper, section 2.4).
pub const HM_E: f64 = 110.0;
pub const H_E: f64 = 10.0;

/// The smallest solar flux the model answers for: the E layer's sunspot
/// number formula starts at 67 and DLR's service refuses anything lower.
pub const F107_MIN: f64 = 67.0;

/// Solar declination in radians for a day of the year (NTCM-G equation 28,
/// the form the Neustrelitz models share).
pub fn declination(doy: f64) -> f64 {
    (23.44 * (0.9856 * (doy - 80.7)).to_radians().sin()).to_radians()
}

/// Local time in hours, 0 up to 24, from universal time and east longitude.
pub fn local_time(ut_hours: f64, lon_deg: f64) -> f64 {
    (ut_hours + lon_deg / 15.0).rem_euclid(24.0)
}

/// Dipole latitude in degrees.
pub fn dipole_lat(p: LatLon) -> f64 {
    let (sp, cp) = POLE_LAT.to_radians().sin_cos();
    let (sl, cl) = p.lat.to_radians().sin_cos();
    (sl * sp + cl * cp * (p.lon - POLE_LON).to_radians().cos()).clamp(-1.0, 1.0).asin().to_degrees()
}

/// NPHM: height of the F2 peak in km.
pub fn nphm_hmf2(p: LatLon, doy: f64, ut_hours: f64, f107: f64) -> f64 {
    let c = &NPHM_C;
    let lt = local_time(ut_hours, p.lon);
    let d = declination(doy);
    let phi = p.lat.to_radians();
    let cos_pd = (phi - d).cos();
    let chi1 = cos_pd - 2.0 * phi / PI * d.sin(); // cos chi*
    let chi2 = cos_pd + 0.4; // cos chi**
    let (vd, vsd, vtd) = (2.0 * PI * lt / 24.0, 2.0 * PI * lt / 12.0, 2.0 * PI * lt / 8.0);
    let f1 = 1.0
        + c[0] * chi2
        + (c[1] * vd.cos() + c[2] * vd.sin() + c[3] * vsd.cos() + c[4] * vsd.sin() + c[5] * vtd.cos() + c[6] * vtd.sin())
            * chi1;
    let f2 = 1.0 + c[7] * (2.0 * PI * (doy - 181.0) / 365.25).cos() + c[8] * (4.0 * PI * (doy - 49.0) / 365.25).cos();
    let pm = dipole_lat(p);
    let f3 = 1.0
        + c[9] * (-pm * pm / (2.0 * 40.0 * 40.0)).exp()
        + c[10] * (-pm * pm / (2.0 * 20.0 * 20.0)).exp() * (-(lt - 14.0).powi(2) / (2.0 * 4.0 * 4.0)).exp();
    let f4 = c[11] + c[12] * (-f107 / (10.8 * 10.8)).exp();
    f1 * f2 * f3 * f4
}

/// The NTCM family's vertical electron content in TECU for a set of twelve
/// coefficients and a solar activity value (F10.7 for NTCM-GL, the effective
/// ionisation level for NTCM-G).
pub fn ntcm_vtec(k: &[f64; 12], p: LatLon, doy: f64, ut_hours: f64, activity: f64) -> f64 {
    let lt = local_time(ut_hours, p.lon);
    let d = declination(doy);
    let phi = p.lat.to_radians();
    let cos_pd = (phi - d).cos();
    let chi3 = cos_pd + 0.4; // cos chi***
    let chi2 = cos_pd - 2.0 / PI * phi * d.sin(); // cos chi**
    let (vd, vsd, vtd) = (2.0 * PI * (lt - 14.0) / 24.0, 2.0 * PI * lt / 12.0, 2.0 * PI * lt / 8.0);
    let f1 = chi3 + chi2 * (k[0] * vd.cos() + k[1] * vsd.cos() + k[2] * vsd.sin() + k[3] * vtd.cos() + k[4] * vtd.sin());
    let f2 = 1.0 + k[5] * (2.0 * PI * (doy - 18.0) / 365.25).cos() + k[6] * (4.0 * PI * (doy - 6.0) / 365.25).cos();
    let pm = dipole_lat(p);
    let f3 = 1.0 + k[7] * pm.to_radians().cos();
    let f4 = 1.0
        + k[8] * (-(pm - 16.0).powi(2) / (2.0 * 12.0 * 12.0)).exp()
        + k[9] * (-(pm + 10.0).powi(2) / (2.0 * 13.0 * 13.0)).exp();
    let f5 = k[10] + k[11] * activity;
    f1 * f2 * f3 * f4 * f5
}

/// Critical frequency in MHz of a density in electrons per cubic metre.
pub fn plasma_mhz(n: f64) -> f64 {
    if n >= 0.0 {
        (n / 1.24e10).sqrt()
    } else {
        f64::NAN
    }
}

pub struct Model {
    f107: f64,
    doy: f64,
    ut: f64,
    decl: f64,
    /// sqrt(1 + 1.15 R/100) of the E layer, fixed for the map.
    e_solar: f64,
    impc_e_layer: bool,
    ntcm_gl: Option<[f64; 12]>,
}

impl Model {
    pub fn new(s: &Settings, d: &Drivers) -> Self {
        let raw = match s.f107_source {
            F107Source::Auto => d.f107,
            F107Source::User => s.f107_user,
        };
        // NaN stays NaN and every output follows it.
        let f107 = if raw < F107_MIN { F107_MIN } else { raw };
        let doy = d.time.ordinal() as f64;
        let ut = d.time.hour() as f64 + d.time.minute() as f64 / 60.0 + d.time.second() as f64 / 3600.0;
        // Equation 12: the sunspot number the E layer wants, from the flux.
        let fd = f107 - 67.0;
        let r = 1.61 * fd - (0.0733 * fd).powi(2) + (0.0240 * fd).powi(3);
        let e_solar = (1.0 + 1.15 * r / 100.0).max(0.0).sqrt();
        Model { f107, doy, ut, decl: declination(doy), e_solar, impc_e_layer: false, ntcm_gl: None }
    }

    /// Reproduce the E layer of DLR's IMPC service instead of the paper's.
    /// The paper's sunlight factor is exp{2[sign(cos chi) sqrt|cos chi| - 1]};
    /// the service's numbers follow sin(cos chi) in place of sign(cos chi),
    /// which makes its E layer 27 % weaker under an overhead sun and about
    /// twice as strong at night.
    pub fn with_impc_e_layer(mut self, on: bool) -> Self {
        self.impc_e_layer = on;
        self
    }

    /// Hand in the twelve NTCM-GL coefficients c1..c12 of Jakowski, Hoque
    /// and Mayer (2011), table 1, in the order of [`NTCM_G_K`]. With them the
    /// model also maps NTCM's total electron content.
    pub fn with_ntcm_gl(mut self, c: [f64; 12]) -> Self {
        self.ntcm_gl = Some(c);
        self
    }

    /// The solar flux in use, sfu.
    pub fn f107(&self) -> f64 {
        self.f107
    }

    pub fn outputs(&self) -> Vec<Output> {
        let mut v = vec![
            Output { key: "hmF2", label: "hmF2", unit: "km", lo: 200.0, hi: 450.0, hint: "Height of the F2 peak from the Neustrelitz peak height model (NPHM)." },
            Output { key: "foE", label: "foE", unit: "MHz", lo: 0.0, hi: 4.5, hint: "Critical frequency of the model's E layer, a Chapman layer at 110 km." },
            Output { key: "NmE", label: "NmE", unit: "m^-3", lo: 0.0, hi: 2.5e11, hint: "Peak density of the model's E layer." },
        ];
        if self.ntcm_gl.is_some() {
            v.push(Output { key: "ntcm_tec", label: "NTCM total TEC", unit: "TECU", lo: 0.0, hi: 100.0, hint: "Vertical electron content from the ground to GNSS height from the Neustrelitz TEC model (NTCM-GL)." });
        }
        v
    }

    pub fn eval(&self, p: LatLon) -> Vec<f32> {
        let ok = p.lat.is_finite() && p.lon.is_finite() && p.lat.abs() <= 90.0 && self.f107.is_finite();
        let nan = f64::NAN;
        let (hm, nme) = if ok { (self.hmf2(p), self.nm_e(p)) } else { (nan, nan) };
        let mut v = vec![hm as f32, plasma_mhz(nme) as f32, nme as f32];
        if let Some(c) = &self.ntcm_gl {
            v.push(if ok { ntcm_vtec(c, p, self.doy, self.ut, self.f107) as f32 } else { f32::NAN });
        }
        v
    }

    /// Total electron density. NaN everywhere: the F layer and the
    /// plasmasphere cannot be built without the unpublished coefficients,
    /// and an E layer alone is not the model's density.
    pub fn density(&self, _p: LatLon, _h_km: f64) -> f64 {
        f64::NAN
    }

    /// Height of the F2 peak, km.
    pub fn hmf2(&self, p: LatLon) -> f64 {
        nphm_hmf2(p, self.doy, self.ut, self.f107)
    }

    /// Peak density of the E layer, electrons per cubic metre (equations 6
    /// and 8 to 12; the density unit of Ching and Chiu is 10^11 m^-3).
    pub fn nm_e(&self, p: LatLon) -> f64 {
        let lt = local_time(self.ut, p.lon);
        let (phi, lam, d) = (p.lat.to_radians(), p.lon.to_radians(), self.decl);
        // Equation 11.
        let cos_chi = phi.sin() * d.sin() + phi.cos() * d.cos() * ((lt - 12.0) * PI / 12.0).cos();
        let root = cos_chi.abs().sqrt();
        let lit = if self.impc_e_layer { cos_chi.sin() * root } else { cos_chi.signum() * root };
        let d_e = (2.0 * (lit - 1.0)).exp();
        // Equations 9 and 10 as the paper defines their symbols: lambda the
        // geographic longitude and phi the geographic latitude.
        let psi = lam + d * phi.cos();
        let w_e = (-0.4 * (psi.cos() - lam.cos())).exp();
        1.36e11 * self.e_solar * d_e * w_e
    }

    /// The E layer's own density at a height, electrons per cubic metre
    /// (equation 7 times the peak). Not the model's total density.
    pub fn e_layer_density(&self, p: LatLon, h_km: f64) -> f64 {
        let z = (h_km - HM_E) / H_E;
        self.nm_e(p) * (0.5 * (1.0 - z - (-z).exp())).exp()
    }
}

/// The settings of an NEDM config.
pub fn settings(v: &crate::ionoconfig::Values) -> Settings {
    use crate::ionoconfig::Val;
    let mut s = Settings::default();
    if matches!(v.get("f107_source"), Some(Val::Choice(c)) if c == "user") {
        s.f107_source = F107Source::User;
    }
    if let Some(Val::Number(x)) = v.get("f107_user") {
        s.f107_user = *x;
    }
    s
}

/// The maps as the app lists them: densities in units of 10^11 m^-3.
pub fn app_outputs(m: &Model) -> Vec<super::Output> {
    m.outputs()
        .into_iter()
        .map(|o| {
            let dens = o.unit == "m^-3";
            let k = if dens { 1e-11 } else { 1.0 };
            super::Output::new(o.key, o.label, if dens { "10^11 m^-3" } else { o.unit }, o.lo * k, o.hi * k, o.hint)
        })
        .collect()
}

impl super::Model for Model {
    fn eval(&self, p: LatLon) -> Vec<f32> {
        let mut v = Model::eval(self, p);
        for (x, o) in v.iter_mut().zip(self.outputs()) {
            if o.unit == "m^-3" {
                *x *= 1e-11;
            }
        }
        v
    }

    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        Model::density(self, p, h_km)
    }

    fn bands(&self, p: LatLon) -> super::Bands {
        let e = super::Band::new(HM_E, HM_E - H_E, HM_E + H_E, plasma_mhz(self.nm_e(p)));
        [None, e, None, None]
    }

    fn note(&self) -> String {
        format!("Run on F10.7 = {:.1}. Only the parts of NEDM whose coefficients are published are computed: the peak height (NPHM) and the E layer.", self.f107())
    }
}

#[cfg(test)]
mod app_tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    /// Peak heights recovered from DLR's own IMPC service for the same inputs.
    #[test]
    fn peak_height_matches_the_dlr_service() {
        for (lat, lon, (y, mo, d, h), f107, want) in [
            (45.0, 10.0, (2024, 6, 26, 14), 100.0, 252.35729),
            (0.0, 0.0, (2022, 10, 5, 20), 200.0, 384.99214),
        ] {
            let time = Utc.with_ymd_and_hms(y, mo, d, h, 0, 0).unwrap();
            let s = Settings { f107_source: F107Source::User, f107_user: f107, ..Settings::default() };
            let m = Model::new(&s, &Drivers::quiet(time));
            let got = m.hmf2(LatLon::new(lat, lon));
            assert!((got - want).abs() < 1e-3, "{got} vs {want}");
        }
    }
}
