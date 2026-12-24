//! Low-precision solar position (good to a few arc-minutes), after Meeus.

use crate::geo::{normalize_lon, LatLon};
use chrono::{DateTime, Datelike, Timelike, Utc};

/// Julian day for a UTC date-time.
pub fn julian_day(t: DateTime<Utc>) -> f64 {
    let (mut y, mut m) = (t.year() as f64, t.month() as f64);
    let d = t.day() as f64
        + (t.hour() as f64 + t.minute() as f64 / 60.0 + t.second() as f64 / 3600.0) / 24.0;
    if m <= 2.0 {
        y -= 1.0;
        m += 12.0;
    }
    let a = (y / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y + 4716.0)).floor() + (30.6001 * (m + 1.0)).floor() + d + b - 1524.5
}

/// Sub-solar point: the location where the sun is directly overhead.
pub fn subsolar_point(t: DateTime<Utc>) -> LatLon {
    let jd = julian_day(t);
    let n = jd - 2451545.0; // days since J2000.0
    let mean_lon = (280.460 + 0.9856474 * n).rem_euclid(360.0);
    let mean_anom = (357.528 + 0.9856003 * n).rem_euclid(360.0).to_radians();
    let ecl_lon =
        (mean_lon + 1.915 * mean_anom.sin() + 0.020 * (2.0 * mean_anom).sin()).to_radians();
    let obliq = (23.439 - 0.0000004 * n).to_radians();
    let decl = (obliq.sin() * ecl_lon.sin()).asin();
    let ra = (obliq.cos() * ecl_lon.sin()).atan2(ecl_lon.cos());
    // Greenwich mean sidereal time in degrees.
    let gmst = (280.46061837 + 360.98564736629 * n).rem_euclid(360.0);
    let gha = gmst - ra.to_degrees(); // Greenwich hour angle of the sun
    LatLon::new(decl.to_degrees(), normalize_lon(-gha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn jd_of_j2000() {
        let t = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        assert!((julian_day(t) - 2451545.0).abs() < 1e-9);
    }

    #[test]
    fn subsolar_near_equinox_and_solstice() {
        // March equinox 2026-03-20 ~14:46 UTC: declination near zero. EoT is about
        // -7.5 min, so the sun crossed Greenwich at ~12:07:30 and is 39.6 deg west.
        let t = Utc.with_ymd_and_hms(2026, 3, 20, 14, 46, 0).unwrap();
        let p = subsolar_point(t);
        assert!(p.lat.abs() < 0.3, "lat = {}", p.lat);
        assert!((p.lon + 39.6).abs() < 0.5, "lon = {}", p.lon);
        // June solstice: declination +23.44.
        let t = Utc.with_ymd_and_hms(2026, 6, 21, 8, 24, 0).unwrap();
        let p = subsolar_point(t);
        assert!((p.lat - 23.44).abs() < 0.1, "lat = {}", p.lat);
        // Noon UTC: subsolar longitude within the equation of time of Greenwich.
        let t = Utc.with_ymd_and_hms(2026, 11, 3, 12, 0, 0).unwrap();
        let p = subsolar_point(t);
        // EoT ~ +16.4 min in early Nov: the sun is already 4.1 deg west of Greenwich at noon.
        assert!((p.lon + 4.1).abs() < 0.5, "lon = {}", p.lon);
    }
}
