//! Climatology map layers: the long-term median maps behind HF prediction
//! programs, evaluated over the globe for one month, time and sunspot
//! number.
//!
//! - foF2 from the CCIR (Oslo 1966) coefficients, and from URSI-88.
//! - Median sporadic-E critical frequency foEs, from the coefficient maps
//!   VOACAP uses.
//! - Atmospheric radio noise from the CCIR Report 322 maps.
//! - Total external noise: that atmospheric noise with the ITU-R P.372
//!   man-made and galactic noise added. Those two are formulas of frequency
//!   (and, for man-made noise, the kind of surroundings) that are the same
//!   everywhere, so they have no map of their own.

use crate::ccir::{Ccir, CoefSet, ModipGrid};
use crate::geo::LatLon;
use crate::iono::NoiseEnv;
use crate::realtime::LatLonGrid;
use crate::voacap::Voacap;

/// Which maps to compute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Which {
    pub fof2_ccir: bool,
    pub fof2_ursi: bool,
    pub foes: bool,
    pub noise_atmos: bool,
    pub noise_total: bool,
}

impl Which {
    pub fn any(self) -> bool {
        self.fof2_ccir || self.fof2_ursi || self.foes || self.noise_atmos || self.noise_total
    }
}

/// What the maps are computed for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conditions {
    pub month: u32,
    pub day: u32,
    pub ut_hours: f64,
    /// 12-month smoothed sunspot number.
    pub r12: f64,
    /// Frequency of the noise maps, MHz.
    pub f_mhz: f64,
    /// Surroundings for the man-made part of the total noise.
    pub env: NoiseEnv,
    /// Where the sun is overhead, for the F2 peak height.
    pub subsolar: LatLon,
}

#[derive(Default)]
pub struct Grids {
    /// foF2, MHz.
    pub fof2_ccir: Option<LatLonGrid>,
    pub fof2_ursi: Option<LatLonGrid>,
    /// F2 peak height for each foF2 map, km, from the CCIR M(3000)F2 maps.
    pub hmf2_ccir: Option<LatLonGrid>,
    pub hmf2_ursi: Option<LatLonGrid>,
    /// Median foEs, MHz.
    pub foes: Option<LatLonGrid>,
    /// Noise figure F_a, dB above kT₀.
    pub noise_atmos: Option<LatLonGrid>,
    pub noise_total: Option<LatLonGrid>,
}

/// P.372 galactic noise figure, dB above kT₀.
pub fn galactic_fa(f_mhz: f64) -> f64 {
    52.0 - 23.0 * f_mhz.max(0.1).log10()
}

/// Colour range (low, high) of a noise map at `f_mhz`, dB above kT₀: 60 dB
/// ending near the loudest atmospheric noise found at that frequency.
pub fn noise_range(f_mhz: f64) -> (i16, i16) {
    let hi = (95.0 - 28.0 * f_mhz.max(0.1).log10()).round() as i16;
    (hi - 60, hi)
}

const DLAT: f64 = 2.5;
const DLON: f64 = 5.0;

/// A global 2.5° × 5° grid of `f`.
fn grid(f: impl Fn(LatLon) -> f64 + Sync) -> LatLonGrid {
    use rayon::prelude::*;
    let (nlat, nlon) = ((180.0 / DLAT) as usize + 1, (360.0 / DLON) as usize);
    let values = (0..nlat * nlon)
        .into_par_iter()
        .map(|i| {
            let lat = -90.0 + (i / nlon) as f64 * DLAT;
            let lon = -180.0 + (i % nlon) as f64 * DLON;
            f(LatLon::new(lat, lon)) as f32
        })
        .collect();
    LatLonGrid {
        nlat,
        nlon,
        lat0: -90.0,
        dlat: DLAT,
        lon0: -180.0,
        dlon: DLON,
        values,
    }
}

pub fn compute(
    which: Which,
    c: &Conditions,
    ccir: &Ccir,
    voa: &Voacap,
    modip: &ModipGrid,
) -> Grids {
    let fof2 = |set: CoefSet| {
        grid(|p| ccir.fof2(set, c.month, c.day, c.ut_hours, modip.modip(p), p, c.r12))
    };
    let atmos = |p: LatLon| {
        voa.atmospheric_noise(c.month, p.lat, p.lon, c.ut_hours + p.lon / 15.0, c.f_mhz)
            .fa_db
    };
    // Peak height as the HF model derives it: M(3000)F2 with Bilitza's
    // correction, which depends on foF2/foE.
    let hmf2 = |set: CoefSet| {
        grid(|p| {
            let mp = modip.modip(p);
            let fo = ccir.fof2(set, c.month, c.day, c.ut_hours, mp, p, c.r12);
            let m3 = ccir.m3000(c.month, c.day, c.ut_hours, mp, p, c.r12);
            let chi = crate::geo::angular_distance(p, c.subsolar).to_degrees();
            crate::ccir::hmf2_from_m3000(
                m3,
                fo / crate::iono::fo_e(chi, c.r12),
                c.r12,
                modip.dip_lat(p),
            )
        })
    };
    Grids {
        fof2_ccir: which.fof2_ccir.then(|| fof2(CoefSet::Ccir)),
        fof2_ursi: which.fof2_ursi.then(|| fof2(CoefSet::Ursi)),
        hmf2_ccir: which.fof2_ccir.then(|| hmf2(CoefSet::Ccir)),
        hmf2_ursi: which.fof2_ursi.then(|| hmf2(CoefSet::Ursi)),
        foes: which.foes.then(|| {
            grid(|p| {
                voa.fo_es(c.month, modip.modip(p), p.lat, p.lon, c.ut_hours, c.r12)
                    .1
            })
        }),
        noise_atmos: which.noise_atmos.then(|| grid(atmos)),
        noise_total: which.noise_total.then(|| {
            grid(|p| crate::iono::noise_figure_db(c.env, None, c.f_mhz, p, 0.0, Some(atmos(p))))
        }),
    }
}

/// How far a live foF2 map departs from the monthly median, in percent of
/// the median: `100 · (live − median) / median`, the usual measure of
/// ionospheric storm effects. The median is evaluated at each of the live
/// grid's own points, for the time the live map is valid, so nothing is
/// interpolated and the two are compared at the same UT.
pub fn fof2_anomaly(
    live: &LatLonGrid,
    set: CoefSet,
    valid: chrono::DateTime<chrono::Utc>,
    r12: f64,
    ccir: &Ccir,
    modip: &ModipGrid,
) -> LatLonGrid {
    use chrono::{Datelike, Timelike};
    use rayon::prelude::*;
    let ut = valid.hour() as f64 + valid.minute() as f64 / 60.0 + valid.second() as f64 / 3600.0;
    let values = (0..live.nlat * live.nlon)
        .into_par_iter()
        .map(|i| {
            let v = live.values[i] as f64;
            if !(v.is_finite() && v > 0.0) {
                return f32::NAN;
            }
            let lat = (live.lat0 + (i / live.nlon) as f64 * live.dlat).clamp(-90.0, 90.0);
            let lon = crate::geo::normalize_lon(live.lon0 + (i % live.nlon) as f64 * live.dlon);
            let p = LatLon::new(lat, lon);
            let median = ccir.fof2(set, valid.month(), valid.day(), ut, modip.modip(p), p, r12);
            (100.0 * (v - median) / median) as f32
        })
        .collect();
    LatLonGrid {
        nlat: live.nlat,
        nlon: live.nlon,
        lat0: live.lat0,
        dlat: live.dlat,
        lon0: live.lon0,
        dlon: live.dlon,
        values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anomaly_is_percent_of_the_median_at_the_live_maps_time() {
        use chrono::TimeZone;
        let ccir = Ccir::embedded();
        let modip = ModipGrid::compute(&crate::wmm::Wmm::embedded().at(2026.9));
        let valid = chrono::Utc
            .with_ymd_and_hms(2026, 12, 17, 18, 30, 0)
            .unwrap();
        let r12 = 80.0;
        // A live grid on a different lattice from the climatology layers,
        // with longitudes counted 0–360 as GloTEC's are.
        let median_at = |lat: f64, lon: f64, set| {
            let p = LatLon::new(lat, crate::geo::normalize_lon(lon));
            ccir.fof2(set, 12, 17, 18.5, modip.modip(p), p, r12)
        };
        let (nlat, nlon) = (37, 45);
        let make = |f: &dyn Fn(f64, f64) -> f64| LatLonGrid {
            nlat,
            nlon,
            lat0: -90.0,
            dlat: 5.0,
            lon0: 0.0,
            dlon: 8.0,
            values: (0..nlat * nlon)
                .map(|i| f(-90.0 + (i / nlon) as f64 * 5.0, (i % nlon) as f64 * 8.0) as f32)
                .collect(),
        };
        // Live equal to the median: no anomaly anywhere.
        let same = make(&|lat, lon| median_at(lat, lon, CoefSet::Ccir));
        let a = fof2_anomaly(&same, CoefSet::Ccir, valid, r12, &ccir, &modip);
        assert!(a.values.iter().all(|v| v.abs() < 0.01));
        // 20 % above and 30 % below the median read as +20 and −30.
        let up = make(&|lat, lon| 1.2 * median_at(lat, lon, CoefSet::Ursi));
        let a = fof2_anomaly(&up, CoefSet::Ursi, valid, r12, &ccir, &modip);
        assert!(a.values.iter().all(|v| (v - 20.0).abs() < 0.01));
        let down = make(&|lat, lon| 0.7 * median_at(lat, lon, CoefSet::Ursi));
        let a = fof2_anomaly(&down, CoefSet::Ursi, valid, r12, &ccir, &modip);
        assert!(a.values.iter().all(|v| (v + 30.0).abs() < 0.01));
        // Against the other coefficient set, or another hour, it is not zero.
        let a = fof2_anomaly(&same, CoefSet::Ursi, valid, r12, &ccir, &modip);
        assert!(a.values.iter().any(|v| v.abs() > 3.0));
        let later = valid + chrono::Duration::hours(6);
        let a = fof2_anomaly(&same, CoefSet::Ccir, later, r12, &ccir, &modip);
        assert!(a.values.iter().any(|v| v.abs() > 20.0));
        // Cells with no live value stay empty, and the shape is the live one.
        let mut holes = same;
        holes.values[100] = f32::NAN;
        holes.values[101] = 0.0;
        let a = fof2_anomaly(&holes, CoefSet::Ccir, valid, r12, &ccir, &modip);
        assert!(a.values[100].is_nan() && a.values[101].is_nan() && a.values[102].is_finite());
        assert_eq!((a.nlat, a.nlon, a.lon0, a.dlon), (nlat, nlon, 0.0, 8.0));
    }

    #[test]
    fn maps_cover_the_globe_with_plausible_values() {
        let ccir = Ccir::embedded();
        let voa = Voacap::embedded();
        let modip = ModipGrid::compute(&crate::wmm::Wmm::embedded().at(2026.9));
        let c = Conditions {
            month: 12,
            day: 17,
            ut_hours: 18.0,
            r12: 80.0,
            f_mhz: 7.1,
            env: NoiseEnv::Rural,
            subsolar: LatLon::new(-23.4, -90.0),
        };
        let all = Which {
            fof2_ccir: true,
            fof2_ursi: true,
            foes: true,
            noise_atmos: true,
            noise_total: true,
        };
        let g = compute(all, &c, &ccir, &voa, &modip);
        let range = |g: &LatLonGrid| {
            assert_eq!((g.nlat, g.nlon), (73, 72));
            assert!(g.values.iter().all(|v| v.is_finite()));
            g.values
                .iter()
                .fold((f32::MAX, f32::MIN), |r, v| (r.0.min(*v), r.1.max(*v)))
        };
        // foF2 between 1 and 20 MHz, highest by day at low latitudes.
        for f in [g.fof2_ccir.as_ref().unwrap(), g.fof2_ursi.as_ref().unwrap()] {
            let (lo, hi) = range(f);
            assert!(lo >= 0.5 && hi > 8.0 && hi < 20.0, "{lo} {hi}");
            // 18 UT: midday over the Americas, 4 am in the western Pacific.
            assert!(f.sample(5.0, -90.0) > f.sample(5.0, 150.0) + 4.0);
        }
        for h in [g.hmf2_ccir.as_ref().unwrap(), g.hmf2_ursi.as_ref().unwrap()] {
            let (lo, hi) = range(h);
            assert!(lo >= 180.0 && hi <= 500.0 && hi > lo + 50.0, "{lo} {hi}");
        }
        // The two coefficient sets are different maps of the same thing.
        let (a, b) = (g.fof2_ccir.unwrap(), g.fof2_ursi.unwrap());
        let diff: f32 = a
            .values
            .iter()
            .zip(&b.values)
            .map(|(x, y)| (x - y).abs())
            .sum();
        let mean = diff / a.values.len() as f32;
        assert!(mean > 0.01 && mean < 1.5, "{mean}");
        let (lo, hi) = range(g.foes.as_ref().unwrap());
        assert!(lo >= 0.0 && hi > 2.0 && hi < 15.0, "{lo} {hi}");
        // The total is never below the atmospheric noise or the P.372 parts.
        let (at, tot) = (g.noise_atmos.unwrap(), g.noise_total.unwrap());
        let floor = (67.2 - 27.7 * 7.1f64.log10()).max(galactic_fa(7.1)) as f32;
        for (x, y) in at.values.iter().zip(&tot.values) {
            assert!(*y >= *x - 1e-3 && *y >= floor - 1e-3);
        }
        let (lo, hi) = range(&at);
        let (r_lo, r_hi) = noise_range(7.1);
        assert!(
            hi > lo + 10.0 && hi <= r_hi as f32 + 10.0 && hi > r_lo as f32,
            "{lo} {hi}"
        );
        // Nothing asked for, nothing computed.
        let none = compute(Which::default(), &c, &ccir, &voa, &modip);
        assert!(none.fof2_ccir.is_none() && none.noise_total.is_none() && !Which::default().any());
    }
}
