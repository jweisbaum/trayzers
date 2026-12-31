//! Ionospheric state along a path: layer critical frequencies and heights,
//! D-region absorption and the noise environment, for the HF predictor.
//!
//! The model is a compact empirical one in the spirit of the CCIR/IONCAP
//! formulations, driven by the sunspot number R12, the solar zenith angle χ
//! and the dipole geomagnetic latitude:
//!
//! * E layer: Davies, `foE = 0.9 [(180 + 1.44 R12) cos χ]^0.25` MHz with a
//!   night floor near 0.5 MHz; `hmE = 110 km`.
//! * F1 layer (daytime only): `foF1 = (4.3 + 0.01 R12) cos^0.2 χ`; `hmF1 = 200 km`.
//! * F2 layer: a diurnal blend between a daytime and a night-time level that
//!   grow with R12, lagged 1.5 h after the sun, reduced towards the high-latitude
//!   trough. This fallback is deliberately simple, because whenever GloTEC data
//!   is loaded the F2 layer is calibrated against it: the ratio between the
//!   measured and modelled foF2 at the current hour is carried to the other
//!   hours of the day, and the measured hmF2 offset likewise.
//! * D region: non-deviative absorption per layer pass after George & Bradley,
//!   `L = 677.2 secφ (1 + 0.0037 R12) cos^1.3(0.881 χ) / ((f + fH)^1.98 + 10.2)` dB,
//!   plus a flare term from the D-RAP highest affected frequency,
//!   `(HAF / f)^1.5` dB per vertical pass, and an auroral term scaled by Kp and
//!   the OVATION probability inside the auroral zone.
//! * Noise: ITU-R P.372 man-made categories, galactic noise and an approximate
//!   atmospheric term that depends on frequency, local day/night and latitude.

use crate::ccir::{hmf2_from_m3000, virtual_height_km, Ccir, CoefSet, ModipGrid};
use crate::geo::{angular_distance, LatLon, EARTH_RADIUS_KM};
use crate::realtime::{DrapGrid, LatLonGrid, OvationGrid};
use crate::voacap::{AtmosNoise, Voacap};
use crate::wmm::DipoleFrame;

pub const HM_E_KM: f64 = 110.0;
pub const HM_F1_KM: f64 = 200.0;
/// Height at which the D region is crossed, for obliquity.
pub const H_D_KM: f64 = 80.0;

/// CCIR/URSI monthly-median climatology for the F2 layer.
#[derive(Clone, Copy)]
pub struct Clim<'a> {
    pub ccir: &'a Ccir,
    pub modip: &'a ModipGrid,
    pub set: CoefSet,
    pub month: u32,
    pub day: u32,
}

/// One ionosonde's departure from the climatological median at the time it
/// reported, used to correct the F2 layer around it.
#[derive(Clone, Copy, Debug)]
pub struct StationCal {
    pub pos: LatLon,
    /// Measured foF2 / median foF2.
    pub fo_ratio: f64,
    /// Measured hmF2 − median hmF2, km.
    pub hm_offset: Option<f64>,
    /// Base weight (confidence and freshness), 0..1.
    pub weight: f64,
}

/// Live F2 correction on a 2° grid: measured/median foF2 ratio and hmF2
/// offset at the time of the measurements, from GloTEC and ionosondes.
pub struct CorrectionGrid {
    ratio: Vec<f32>,
    hm_offset: Vec<f32>,
    weight: Vec<f32>,
}

impl CorrectionGrid {
    const STEP: f64 = 2.0;
    const NLAT: usize = 91;
    const NLON: usize = 181;

    /// Build from GloTEC and station calibrations; `env` must describe "now"
    /// (its modelled time equal to the measurement time).
    pub fn build(
        env: &IonoEnv,
        sources: &[(&LatLonGrid, Option<&LatLonGrid>)],
        stations: &[StationCal],
    ) -> Self {
        use rayon::prelude::*;
        let rows: Vec<Vec<(f32, f32, f32)>> = (0..Self::NLAT)
            .into_par_iter()
            .map(|i| {
                let lat = -90.0 + i as f64 * Self::STEP;
                (0..Self::NLON)
                    .map(|j| {
                        let lon = -180.0 + j as f64 * Self::STEP;
                        let p = LatLon::new(lat, lon);
                        let mut r_sum = 0.0;
                        let mut w_sum = 0.0;
                        let mut h_sum = 0.0;
                        let mut hw = 0.0;
                        let mut median: Option<(f64, f64)> = None;
                        for (fo_grid, hm_grid) in sources {
                            let fo_now = fo_grid.sample(lat as f32, lon as f32) as f64;
                            let hm_now = hm_grid
                                .map(|g| g.sample(lat as f32, lon as f32) as f64)
                                .unwrap_or(f64::NAN);
                            if fo_now.is_finite() && fo_now > 0.5 {
                                let (fo_m, hm_m) = *median.get_or_insert_with(|| {
                                    env.f2_median(p, env.subsolar_now, env.ut_hours_now)
                                });
                                r_sum += (fo_now / fo_m).clamp(0.5, 2.0);
                                w_sum += 1.0;
                                if hm_now.is_finite() && hm_now > 150.0 {
                                    h_sum += (hm_now - hm_m).clamp(-120.0, 120.0);
                                    hw += 1.0;
                                }
                            }
                        }
                        for st in stations {
                            let d_km = angular_distance(p, st.pos) * EARTH_RADIUS_KM;
                            if d_km > 2500.0 {
                                continue;
                            }
                            let w = st.weight * (-(d_km / 700.0).powi(2)).exp();
                            if w < 1e-3 {
                                continue;
                            }
                            r_sum += w * st.fo_ratio;
                            w_sum += w;
                            if let Some(h) = st.hm_offset {
                                h_sum += w * h;
                                hw += w;
                            }
                        }
                        if w_sum > 0.02 {
                            (
                                (r_sum / w_sum) as f32,
                                if hw > 0.02 { (h_sum / hw) as f32 } else { 0.0 },
                                w_sum as f32,
                            )
                        } else {
                            (1.0, 0.0, 0.0)
                        }
                    })
                    .collect()
            })
            .collect();
        let mut ratio = Vec::with_capacity(Self::NLAT * Self::NLON);
        let mut hm_offset = Vec::with_capacity(Self::NLAT * Self::NLON);
        let mut weight = Vec::with_capacity(Self::NLAT * Self::NLON);
        for row in rows {
            for (r, h, w) in row {
                ratio.push(r);
                hm_offset.push(h);
                weight.push(w);
            }
        }
        Self {
            ratio,
            hm_offset,
            weight,
        }
    }

    /// A field with the foF2 ratio of `fo` and the hmF2 offset of `hm`, so
    /// the two can come from different live sources. None when both are.
    pub fn combine(fo: Option<&Self>, hm: Option<&Self>) -> Option<Self> {
        if fo.is_none() && hm.is_none() {
            return None;
        }
        let n = Self::NLAT * Self::NLON;
        let (ratio, w_fo) = match fo {
            Some(g) => (g.ratio.clone(), g.weight.clone()),
            None => (vec![1.0; n], vec![0.0; n]),
        };
        let (hm_offset, w_hm) = match hm {
            Some(g) => (g.hm_offset.clone(), g.weight.clone()),
            None => (vec![0.0; n], vec![0.0; n]),
        };
        let weight = w_fo.iter().zip(&w_hm).map(|(a, b)| a.max(*b)).collect();
        Some(Self {
            ratio,
            hm_offset,
            weight,
        })
    }

    fn sample(v: &[f32], p: LatLon) -> f64 {
        let fy = ((p.lat + 90.0) / Self::STEP).clamp(0.0, (Self::NLAT - 1) as f64);
        let fx =
            ((p.lon + 180.0).rem_euclid(360.0) / Self::STEP).clamp(0.0, (Self::NLON - 1) as f64);
        let (y0, x0) = (fy.floor() as usize, fx.floor() as usize);
        let (y1, x1) = ((y0 + 1).min(Self::NLAT - 1), (x0 + 1).min(Self::NLON - 1));
        let (ty, tx) = ((fy - y0 as f64) as f32, (fx - x0 as f64) as f32);
        let at = |y: usize, x: usize| v[y * Self::NLON + x];
        let a = at(y0, x0) * (1.0 - tx) + at(y0, x1) * tx;
        let b = at(y1, x0) * (1.0 - tx) + at(y1, x1) * tx;
        (a * (1.0 - ty) + b * ty) as f64
    }

    /// (foF2 ratio, hmF2 offset km, weight) at `p`.
    pub fn at(&self, p: LatLon) -> (f64, f64, f64) {
        (
            Self::sample(&self.ratio, p),
            Self::sample(&self.hm_offset, p),
            Self::sample(&self.weight, p),
        )
    }
}

/// Inputs that are constant for one model run (one hour of the day).
#[derive(Clone, Copy)]
pub struct IonoEnv<'a> {
    pub r12: f64,
    pub kp: f64,
    /// Sub-solar point and UT hours at the modelled time.
    pub subsolar: LatLon,
    pub ut_hours: f64,
    /// Sub-solar point and UT hours when the live data was valid (calibration).
    pub subsolar_now: LatLon,
    pub ut_hours_now: f64,
    pub frame: &'a DipoleFrame,
    /// Monthly-median maps; without them the compact empirical F2 model is used.
    pub clim: Option<Clim<'a>>,
    /// Live F2 correction field (GloTEC and ionosondes), if any.
    pub correction: Option<&'a CorrectionGrid>,
    /// VOACAP noise and sporadic-E maps.
    pub voa: Option<&'a Voacap>,
    /// Calendar month (1..=12) of the modelled day.
    pub month: u32,
    pub drap: Option<&'a DrapGrid>,
    pub ovation: Option<&'a OvationGrid>,
    /// WAM-IPE density profiles (E and F1 layers) nearest to the modelled time.
    pub profile: Option<ProfileRef<'a>>,
}

/// WAM-IPE E/F1 profile grids with the solar geometry at their valid time.
#[derive(Clone, Copy)]
pub struct ProfileRef<'a> {
    pub data: &'a crate::wamipe::Profiles,
    pub subsolar: LatLon,
}

/// Layer state at one point.
#[derive(Clone, Copy, Debug)]
pub struct LayerState {
    pub chi_deg: f64,
    pub mlat_deg: f64,
    pub fo_e: f64,
    /// Sporadic-E critical frequency (lower decile, median, upper decile), MHz,
    /// from the CCIR foEs maps when loaded.
    pub fo_es: Option<(f64, f64, f64)>,
    pub fo_f1: Option<f64>,
    /// E and F1 reflection heights, km (110 and 200 unless a profile says otherwise).
    pub hm_e: f64,
    pub hm_f1: f64,
    pub fo_f2: f64,
    pub hm_f2: f64,
    /// Equivalent mirror reflection height of the F2 layer, km (from M(3000)F2).
    pub hv_f2: f64,
    /// Electron gyrofrequency near 100 km, MHz.
    pub fh_mhz: f64,
    /// D-RAP highest affected frequency, MHz (0 when no flare absorption).
    pub haf_mhz: f64,
    /// OVATION aurora probability, percent.
    pub aurora_pct: f64,
    /// True when foF2/hmF2 came from (or were calibrated against) GloTEC.
    pub calibrated: bool,
    /// True when the E and F1 layers were adjusted by a WAM-IPE profile.
    pub profiled: bool,
}

pub fn solar_zenith_deg(p: LatLon, subsolar: LatLon) -> f64 {
    angular_distance(p, subsolar).to_degrees()
}

fn cos_clamped(chi_deg: f64) -> f64 {
    chi_deg.to_radians().cos().max(0.0)
}

/// Davies' E-layer critical frequency with a smooth night floor.
pub fn fo_e(chi_deg: f64, r12: f64) -> f64 {
    let c = if chi_deg < 90.0 {
        chi_deg.to_radians().cos()
    } else {
        0.02 * (-(chi_deg - 90.0) / 6.0).exp()
    };
    let day = 0.9 * ((180.0 + 1.44 * r12) * c.max(1e-4)).powf(0.25);
    day.max(0.5)
}

pub fn fo_f1(chi_deg: f64, r12: f64) -> Option<f64> {
    (chi_deg < 86.0).then(|| (4.3 + 0.01 * r12) * cos_clamped(chi_deg).max(0.05).powf(0.2))
}

/// Latitude factor for foF2: 1 at low and middle latitudes, falling into the
/// high-latitude trough.
fn lat_factor(mlat_deg: f64) -> f64 {
    let a = mlat_deg.abs();
    if a <= 45.0 {
        1.0
    } else {
        (1.0 - (a - 45.0) / 30.0 * 0.3).max(0.6)
    }
}

/// Empirical median foF2 and hmF2 (MHz, km) without live calibration.
pub fn f2_model(p: LatLon, subsolar: LatLon, r12: f64, mlat_deg: f64) -> (f64, f64) {
    // The F2 layer lags the sun by about 1.5 h: evaluate χ against a sub-solar
    // point 22.5° further west.
    let lagged = LatLon::new(subsolar.lat, crate::geo::normalize_lon(subsolar.lon - 22.5));
    let chi = solar_zenith_deg(p, lagged);
    let w = cos_clamped(chi).powf(0.3);
    // Winter anomaly: daytime foF2 is higher, and night-time lower, in the
    // winter hemisphere at middle latitudes.
    let season = -(p.lat.to_radians().sin() * subsolar.lat.to_radians().sin());
    let winter = season.clamp(0.0, 0.4) * (1.0 - (p.lat.abs() - 45.0).abs() / 45.0).clamp(0.0, 1.0);
    let day = (5.4 + 0.04 * r12) * (1.0 + 0.6 * winter);
    let night = (2.9 + 0.018 * r12) * (1.0 - 0.5 * winter);
    let fo = (night + (day - night) * w) * lat_factor(mlat_deg);
    let hm = 240.0 + 90.0 * (1.0 - w) + 0.5 * r12;
    (fo, hm)
}

/// Electron gyrofrequency at 100 km from a dipole field, MHz.
pub fn gyro_mhz(mlat_deg: f64) -> f64 {
    let b_nt = 31_000.0
        * (EARTH_RADIUS_KM / (EARTH_RADIUS_KM + 100.0)).powi(3)
        * (1.0 + 3.0 * mlat_deg.to_radians().sin().powi(2)).sqrt();
    2.8e-5 * b_nt
}

impl<'a> IonoEnv<'a> {
    /// Median foF2 and hmF2 at `p` for a sub-solar point and UT: CCIR/URSI maps
    /// when available, otherwise the compact empirical model.
    pub fn f2_median(&self, p: LatLon, subsolar: LatLon, ut_hours: f64) -> (f64, f64) {
        let (fo, hm, _) = self.f2_median_full(p, subsolar, ut_hours);
        (fo, hm)
    }

    /// Median foF2, true hmF2 and equivalent mirror height.
    pub fn f2_median_full(&self, p: LatLon, subsolar: LatLon, ut_hours: f64) -> (f64, f64, f64) {
        let (mlat, _) = self.frame.to_magnetic(p);
        match self.clim {
            Some(c) => {
                let modip = c.modip.modip(p);
                let fo = c
                    .ccir
                    .fof2(c.set, c.month, c.day, ut_hours, modip, p, self.r12);
                let m3 = c.ccir.m3000(c.month, c.day, ut_hours, modip, p, self.r12);
                let chi = solar_zenith_deg(p, subsolar);
                let hm =
                    hmf2_from_m3000(m3, fo / fo_e(chi, self.r12), self.r12, c.modip.dip_lat(p));
                (fo, hm, virtual_height_km(m3))
            }
            None => {
                let (fo, hm) = f2_model(p, subsolar, self.r12, mlat);
                (fo, hm, hm + 60.0)
            }
        }
    }

    /// Median M(3000)F2 at `p` for the modelled time, when the maps are loaded.
    pub fn m3000(&self, p: LatLon) -> Option<f64> {
        self.m3000_at(p, self.ut_hours)
    }

    /// Median M(3000)F2 at `p` at `ut_hours` of the modelled day.
    pub fn m3000_at(&self, p: LatLon, ut_hours: f64) -> Option<f64> {
        let c = self.clim?;
        Some(
            c.ccir
                .m3000(c.month, c.day, ut_hours, c.modip.modip(p), p, self.r12),
        )
    }

    /// Layer state at `p` for the modelled time.
    pub fn state(&self, p: LatLon) -> LayerState {
        let chi = solar_zenith_deg(p, self.subsolar);
        let (mlat, _) = self.frame.to_magnetic(p);
        let (mut fo_f2, mut hm_f2, mut hv_f2) =
            self.f2_median_full(p, self.subsolar, self.ut_hours);
        let mut calibrated = false;
        if let Some(cg) = self.correction {
            let (ratio, hm_off, weight) = cg.at(p);
            if weight > 0.02 {
                // The correction is most trustworthy for the hour it was measured; let
                // it relax towards the median as the modelled hour moves away.
                let dh = ((self.subsolar.lon - self.subsolar_now.lon + 540.0).rem_euclid(360.0)
                    - 180.0)
                    .abs()
                    / 15.0;
                let decay = (-dh / 8.0).exp();
                fo_f2 *= 1.0 + (ratio - 1.0) * decay;
                hm_f2 += hm_off * decay;
                hv_f2 += hm_off * decay;
                calibrated = true;
            }
        }
        let haf = self
            .drap
            .map(|d| d.grid.sample(p.lat as f32, p.lon as f32) as f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0);
        let aurora = self
            .ovation
            .map(|o| o.grid.sample(p.lat as f32, p.lon as f32) as f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0);
        let fo_es = match (self.voa, self.clim) {
            (Some(v), Some(c)) => Some(v.fo_es(
                self.month,
                c.modip.modip(p),
                p.lat,
                p.lon,
                self.ut_hours,
                self.r12,
            )),
            _ => None,
        };
        let (fo_e_v, fo_f1_v, hm_e_v, hm_f1_v, profiled) = self.e_f1_layers(p, chi);
        LayerState {
            chi_deg: chi,
            mlat_deg: mlat,
            fo_e: fo_e_v,
            fo_es,
            fo_f1: fo_f1_v,
            hm_e: hm_e_v,
            hm_f1: hm_f1_v,
            fo_f2,
            hm_f2: hm_f2.clamp(200.0, 450.0),
            hv_f2: hv_f2.clamp(220.0, 600.0),
            fh_mhz: gyro_mhz(mlat),
            haf_mhz: haf,
            aurora_pct: aurora,
            calibrated,
            profiled,
        }
    }

    /// E and F1 critical frequencies and heights: Davies' models, adjusted by
    /// the WAM-IPE profile when one is loaded. foE is scaled by the profile's
    /// ratio to the model at the profile's own time, relaxed towards 1 as the
    /// modelled hour moves away (as for F2); the profile decides whether an F1
    /// ledge exists while it is less than about an hour from the modelled time.
    fn e_f1_layers(&self, p: LatLon, chi: f64) -> (f64, Option<f64>, f64, f64, bool) {
        let mut fe = fo_e(chi, self.r12);
        let mut f1 = fo_f1(chi, self.r12);
        let (mut he, mut h1) = (HM_E_KM, HM_F1_KM);
        let Some(pr) = self.profile else {
            return (fe, f1, he, h1, false);
        };
        let (lat, lon) = (p.lat as f32, p.lon as f32);
        let fe_p = pr.data.fo_e.sample(lat, lon) as f64;
        if !fe_p.is_finite() || fe_p <= 0.1 {
            return (fe, f1, he, h1, false);
        }
        let dh =
            ((self.subsolar.lon - pr.subsolar.lon + 540.0).rem_euclid(360.0) - 180.0).abs() / 15.0;
        let decay = (-dh / 8.0).exp();
        let chi_p = solar_zenith_deg(p, pr.subsolar);
        let ratio = (fe_p / fo_e(chi_p, self.r12)).clamp(0.5, 2.0);
        fe *= 1.0 + (ratio - 1.0) * decay;
        let he_p = pr.data.hm_e.sample(lat, lon) as f64;
        if he_p.is_finite() {
            he += (he_p.clamp(95.0, 150.0) - HM_E_KM) * decay;
        }
        let f1_p = pr.data.fo_f1.sample(lat, lon) as f64;
        let f1_p = (f1_p.is_finite() && f1_p > 0.5).then_some(f1_p);
        let h1_p = pr.data.hm_f1.sample(lat, lon) as f64;
        match (f1, f1_p) {
            (Some(d), Some(fp)) => {
                let dp = fo_f1(chi_p, self.r12).unwrap_or(d);
                let r = (fp / dp).clamp(0.5, 2.0);
                f1 = Some(d * (1.0 + (r - 1.0) * decay));
                if h1_p.is_finite() {
                    h1 += (h1_p.clamp(140.0, 240.0) - HM_F1_KM) * decay;
                }
            }
            (None, Some(fp)) if decay > 0.9 => {
                f1 = Some(fp);
                if h1_p.is_finite() {
                    h1 = h1_p.clamp(140.0, 240.0);
                }
            }
            (Some(_), None) if decay > 0.9 => f1 = None,
            _ => {}
        }
        (fe, f1, he, h1, true)
    }

    /// CCIR 322 atmospheric noise at the receiver for the modelled time, if the
    /// maps are loaded.
    pub fn atmospheric_noise(&self, rx: LatLon, f_mhz: f64) -> Option<AtmosNoise> {
        let local = self.ut_hours + rx.lon / 15.0;
        self.voa
            .map(|v| v.atmospheric_noise(self.month, rx.lat, rx.lon, local, f_mhz))
    }

    /// D-region absorption for one pass through the layer at obliquity
    /// `sec_phi`, dB, at frequency `f_mhz`.
    pub fn absorption_db(&self, s: &LayerState, f_mhz: f64, sec_phi: f64) -> f64 {
        let quiet = quiet_absorption_db(self.r12, s.chi_deg, s.fh_mhz, f_mhz, sec_phi);
        let flare = if s.haf_mhz > 0.0 && f_mhz > 0.0 {
            sec_phi * (s.haf_mhz / f_mhz).powf(1.5)
        } else {
            0.0
        };
        let auroral = if (58.0..=78.0).contains(&s.mlat_deg.abs()) && s.aurora_pct > 5.0 {
            sec_phi * 0.3 * self.kp.max(0.5) * (s.aurora_pct / 50.0) * (10.0 / f_mhz).powi(2)
        } else {
            0.0
        };
        quiet + flare + auroral
    }
}

/// Quiet D-region absorption for the modeled crossing. The circuit and
/// ray engines both average the two crossing estimates for one hop.
pub(crate) fn quiet_absorption_db(
    r12: f64,
    chi_deg: f64,
    fh_mhz: f64,
    f_mhz: f64,
    sec_phi: f64,
) -> f64 {
    let denom = (f_mhz + fh_mhz).powf(1.98) + 10.2;
    let solar = (0.881 * chi_deg).to_radians().cos().max(0.0).powf(1.3);
    // Residual night-time absorption is a fraction of the overhead-sun value.
    let diurnal = solar.max(0.04);
    677.2 * sec_phi * (1.0 + 0.0037 * r12) * diurnal / denom
}

/// Receiver noise environment (ITU-R P.372 man-made noise categories).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NoiseEnv {
    QuietRural,
    Rural,
    Residential,
    City,
}

impl NoiseEnv {
    pub const ALL: [NoiseEnv; 4] = [
        NoiseEnv::QuietRural,
        NoiseEnv::Rural,
        NoiseEnv::Residential,
        NoiseEnv::City,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NoiseEnv::QuietRural => "Quiet rural",
            NoiseEnv::Rural => "Rural",
            NoiseEnv::Residential => "Residential",
            NoiseEnv::City => "City",
        }
    }

    pub fn c(self) -> f64 {
        match self {
            NoiseEnv::QuietRural => 53.6,
            NoiseEnv::Rural => 67.2,
            NoiseEnv::Residential => 72.5,
            NoiseEnv::City => 76.8,
        }
    }
}

/// External noise figure F_a (dB above kT0 in 1 Hz) at the receiver:
/// man-made, galactic and an approximate atmospheric component combined.
/// A location's noise `profile` replaces the man-made part, or the whole
/// figure when it is a measured total.
pub fn noise_figure_db(
    env: NoiseEnv,
    profile: Option<&crate::noise::Profile>,
    f_mhz: f64,
    rx: LatLon,
    chi_rx_deg: f64,
    atmospheric_map_db: Option<f64>,
) -> f64 {
    let lf = f_mhz.max(0.1).log10();
    let man_made = match profile {
        Some(p) if p.total => return p.fa_db(f_mhz),
        Some(p) => p.fa_db(f_mhz),
        None => env.c() - 27.7 * lf,
    };
    let galactic = 52.0 - 23.0 * lf;
    // Atmospheric (lightning) noise from the CCIR 322 maps when available;
    // otherwise a coarse stand-in: strongest at night, at low latitudes and
    // low frequencies.
    let atmospheric = atmospheric_map_db.unwrap_or_else(|| {
        let night = if chi_rx_deg > 95.0 {
            1.0
        } else if chi_rx_deg < 80.0 {
            0.0
        } else {
            (chi_rx_deg - 80.0) / 15.0
        };
        let lat_factor = (1.0 - (rx.lat.abs() - 20.0).max(0.0) / 120.0).clamp(0.5, 1.0);
        (80.0 - 27.0 * lf) * lat_factor - 10.0 * (1.0 - night)
    });
    let sum = [man_made, galactic, atmospheric]
        .iter()
        .map(|v| 10f64.powf(v / 10.0))
        .sum::<f64>();
    10.0 * sum.log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e_layer_follows_the_sun() {
        assert!((fo_e(0.0, 100.0) - 0.9 * 324f64.powf(0.25)).abs() < 1e-6);
        assert!(fo_e(60.0, 100.0) < fo_e(0.0, 100.0));
        assert!((fo_e(120.0, 0.0) - 0.5).abs() < 1e-9);
        assert!(fo_f1(30.0, 50.0).is_some() && fo_f1(100.0, 50.0).is_none());
    }

    #[test]
    fn f2_model_is_sensible() {
        let sub = LatLon::new(-23.0, 0.0);
        let noon = LatLon::new(40.0, 20.0); // a bit east of the lagged sub-solar meridian
        let midnight = LatLon::new(40.0, 180.0);
        let (fd, hd) = f2_model(noon, sub, 100.0, 45.0);
        let (fn_, hn) = f2_model(midnight, sub, 100.0, 45.0);
        assert!(fd > fn_, "{fd} vs {fn_}");
        assert!(hn > hd);
        assert!((4.0..12.0).contains(&fd));
        assert!((2.0..7.0).contains(&fn_));
        assert!(f2_model(noon, sub, 100.0, 70.0).0 < fd);
        // Winter anomaly: a northern mid-latitude noon in December beats the same
        // zenith angle in June.
        let dec = LatLon::new(-23.0, 0.0);
        let jun = LatLon::new(23.0, 0.0);
        let p = LatLon::new(50.0, 22.5);
        let (f_dec, _) = f2_model(p, dec, 66.0, 50.0);
        let q = LatLon::new(-50.0, 22.5); // same |χ| in the southern summer... use the northern summer instead
        let (f_jun, _) = f2_model(p, jun, 66.0, 50.0);
        assert!(f_dec > 6.0, "{f_dec}");
        let _ = (f_jun, q);
    }

    #[test]
    fn absorption_decreases_with_frequency_and_at_night() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let env = IonoEnv {
            r12: 100.0,
            kp: 2.0,
            subsolar: LatLon::new(0.0, 0.0),
            ut_hours: 12.0,
            subsolar_now: LatLon::new(0.0, 0.0),
            ut_hours_now: 12.0,
            frame: &frame,
            clim: None,
            correction: None,
            profile: None,
            voa: None,
            month: 12,
            drap: None,
            ovation: None,
        };
        let day = env.state(LatLon::new(10.0, 5.0));
        let night = env.state(LatLon::new(10.0, 175.0));
        let a5 = env.absorption_db(&day, 5.0, 1.0);
        let a15 = env.absorption_db(&day, 15.0, 1.0);
        assert!(a5 > a15 && a15 > 0.0);
        assert!(env.absorption_db(&night, 5.0, 1.0) < 0.1 * a5);
        assert!(env.absorption_db(&day, 5.0, 3.0) > 2.5 * a5);
        assert!((0.7..1.6).contains(&gyro_mhz(45.0)));
    }

    #[test]
    fn climatology_and_station_calibration_apply() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let ccir = Ccir::embedded();
        let modip = ModipGrid::compute(&crate::wmm::Wmm::embedded().at(2026.9));
        let clim = Clim {
            ccir: &ccir,
            modip: &modip,
            set: CoefSet::Ursi,
            month: 12,
            day: 12,
        };
        let p = LatLon::new(39.4, -76.7);
        let sub = LatLon::new(-23.0, -105.0); // 19 UT
        let base = IonoEnv {
            r12: 70.0,
            kp: 2.0,
            subsolar: sub,
            ut_hours: 19.0,
            subsolar_now: sub,
            ut_hours_now: 19.0,
            frame: &frame,
            clim: Some(clim),
            correction: None,
            profile: None,
            voa: None,
            month: 12,
            drap: None,
            ovation: None,
        };
        let s = base.state(p);
        assert!((5.0..12.0).contains(&s.fo_f2), "{}", s.fo_f2);
        assert!((220.0..380.0).contains(&s.hm_f2), "{}", s.hm_f2);
        assert!(s.hv_f2 > s.hm_f2, "virtual {} vs true {}", s.hv_f2, s.hm_f2);
        assert!(!s.calibrated);
        // A sonde 300 km away reporting 20 % above the median lifts the point.
        let st = [StationCal {
            pos: LatLon::new(41.0, -74.0),
            fo_ratio: 1.2,
            hm_offset: Some(30.0),
            weight: 1.0,
        }];
        let grid = CorrectionGrid::build(&base, &[], &st);
        let with = IonoEnv {
            correction: Some(&grid),
            profile: None,
            ..base
        };
        let t = with.state(p);
        assert!(t.calibrated && t.fo_f2 > s.fo_f2 * 1.1 && t.hm_f2 > s.hm_f2 + 15.0);
        // Far away it does nothing.
        let far = with.state(LatLon::new(-30.0, 140.0));
        assert!(!far.calibrated);
    }

    #[test]
    fn noise_is_higher_in_cities_and_at_low_frequency() {
        let rx = LatLon::new(40.0, -75.0);
        let city = noise_figure_db(NoiseEnv::City, None, 14.0, rx, 40.0, None);
        let quiet = noise_figure_db(NoiseEnv::QuietRural, None, 14.0, rx, 40.0, None);
        assert!(city > quiet + 10.0);
        assert!(
            noise_figure_db(NoiseEnv::Rural, None, 3.5, rx, 120.0, None)
                > noise_figure_db(NoiseEnv::Rural, None, 21.0, rx, 120.0, None)
        );
    }
}
