//! Clocks at a station: civil and standard time from the station's time zone,
//! mean and apparent solar time, mean and apparent sidereal time, magnetic
//! local time, and the next sunrise and sunset.
//!
//! Solar position after Meeus (low precision, a few arc-seconds of time);
//! sidereal time after IAU 1982 with the leading nutation terms.

use crate::geo::LatLon;
use crate::wmm::DipoleFrame;
use chrono::{DateTime, Duration, FixedOffset, Offset, TimeZone, Utc};
use chrono_tz::{OffsetComponents, OffsetName, Tz};
use std::sync::OnceLock;

/// The readouts a station can show, in panel order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Civil,
    Standard,
    MeanSolar,
    ApparentSolar,
    MeanSidereal,
    ApparentSidereal,
    MagneticLocal,
    NextSunset,
    NextSunrise,
    SunsetCountdown,
    SunriseCountdown,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Civil,
        Kind::Standard,
        Kind::MeanSolar,
        Kind::ApparentSolar,
        Kind::MeanSidereal,
        Kind::ApparentSidereal,
        Kind::MagneticLocal,
        Kind::NextSunset,
        Kind::NextSunrise,
        Kind::SunsetCountdown,
        Kind::SunriseCountdown,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Civil => "Local civil time",
            Kind::Standard => "Local standard time",
            Kind::MeanSolar => "Local mean solar time",
            Kind::ApparentSolar => "Local apparent solar time",
            Kind::MeanSidereal => "Local mean sidereal time",
            Kind::ApparentSidereal => "Local apparent sidereal time",
            Kind::MagneticLocal => "Magnetic local time",
            Kind::NextSunset => "Next sunset",
            Kind::NextSunrise => "Next sunrise",
            Kind::SunsetCountdown => "Next sunset countdown",
            Kind::SunriseCountdown => "Next sunrise countdown",
        }
    }

    /// Short form for the readout lines.
    pub fn short(self) -> &'static str {
        match self {
            Kind::Civil => "civil",
            Kind::Standard => "standard",
            Kind::MeanSolar => "LMT",
            Kind::ApparentSolar => "LAT",
            Kind::MeanSidereal => "LMST",
            Kind::ApparentSidereal => "LAST",
            Kind::MagneticLocal => "MLT",
            Kind::NextSunset => "sunset",
            Kind::NextSunrise => "sunrise",
            Kind::SunsetCountdown => "sunset in",
            Kind::SunriseCountdown => "sunrise in",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Kind::Civil => "Wall-clock time in the station's time zone, with daylight saving time when it is in force",
            Kind::Standard => "The time zone's standard time, never shifted for daylight saving",
            Kind::MeanSolar => "UTC plus the longitude at 1 hour per 15°: noon is when the mean sun crosses the meridian",
            Kind::ApparentSolar => "Sundial time: noon is when the real sun crosses the meridian (mean solar time plus the equation of time)",
            Kind::MeanSidereal => "The right ascension on the meridian, from the mean equinox",
            Kind::ApparentSidereal => "Mean sidereal time corrected for nutation (the equation of the equinoxes)",
            Kind::MagneticLocal => "From the WMM2025 centred dipole: 12 MLT is the geomagnetic meridian through the sub-solar point",
            Kind::NextSunset => "When the sun's upper limb next sets (−0.833° with refraction), in the station's civil time",
            Kind::NextSunrise => "When the sun's upper limb next rises (−0.833° with refraction), in the station's civil time",
            Kind::SunsetCountdown => "Time left until the next sunset",
            Kind::SunriseCountdown => "Time left until the next sunrise",
        }
    }
}

/// Which readouts are on for one station.
pub type Flags = [bool; Kind::ALL.len()];

/// Sun altitude at rise and set: refraction plus the solar semi-diameter.
const HORIZON_DEG: f64 = -0.833;

fn julian_day(t: DateTime<Utc>) -> f64 {
    // Unix epoch is JD 2440587.5; keep the milliseconds.
    2440587.5 + t.timestamp_millis() as f64 / 86_400_000.0
}

/// Apparent right ascension and declination of the sun (degrees), and its
/// geometric mean longitude (degrees), at Julian day `jd`.
fn sun_ra_dec(jd: f64) -> (f64, f64, f64) {
    let t = (jd - 2451545.0) / 36525.0;
    let l0 = (280.46646 + t * (36000.76983 + 0.0003032 * t)).rem_euclid(360.0);
    let m = (357.52911 + t * (35999.05029 - 0.0001537 * t)).to_radians();
    let c = (1.914602 - t * (0.004817 + 0.000014 * t)) * m.sin()
        + (0.019993 - 0.000101 * t) * (2.0 * m).sin()
        + 0.000289 * (3.0 * m).sin();
    let omega = (125.04 - 1934.136 * t).to_radians();
    let lambda = (l0 + c - 0.00569 - 0.00478 * omega.sin()).to_radians();
    let eps = (obliquity_deg(t) + 0.00256 * omega.cos()).to_radians();
    let ra = (eps.cos() * lambda.sin()).atan2(lambda.cos()).to_degrees();
    let dec = (eps.sin() * lambda.sin()).asin().to_degrees();
    (ra.rem_euclid(360.0), dec, l0)
}

/// Mean obliquity of the ecliptic (degrees), `t` in Julian centuries.
fn obliquity_deg(t: f64) -> f64 {
    23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - 0.001813 * t))) / 60.0) / 60.0
}

/// Greenwich mean sidereal time (degrees).
fn gmst_deg(jd: f64) -> f64 {
    let d = jd - 2451545.0;
    let t = d / 36525.0;
    (280.46061837 + 360.98564736629 * d + t * t * (0.000387933 - t / 38_710_000.0))
        .rem_euclid(360.0)
}

/// Equation of the equinoxes (degrees): nutation in longitude times cos ε.
fn equation_of_equinoxes_deg(jd: f64) -> f64 {
    let t = (jd - 2451545.0) / 36525.0;
    let omega = (125.04452 - 1934.136261 * t).to_radians();
    let l = (280.4665 + 36000.7698 * t).to_radians();
    let lm = (218.3165 + 481267.8813 * t).to_radians();
    let dpsi_arcsec = -17.20 * omega.sin() - 1.32 * (2.0 * l).sin() - 0.23 * (2.0 * lm).sin()
        + 0.21 * (2.0 * omega).sin();
    dpsi_arcsec / 3600.0 * obliquity_deg(t).to_radians().cos()
}

/// Hours in 0..24 from degrees of hour angle.
fn hours(deg: f64) -> f64 {
    (deg / 15.0).rem_euclid(24.0)
}

/// Local mean solar time, hours.
pub fn mean_solar(t: DateTime<Utc>, lon: f64) -> f64 {
    let secs = t.timestamp_millis().rem_euclid(86_400_000) as f64 / 3_600_000.0;
    (secs + lon / 15.0).rem_euclid(24.0)
}

/// Local apparent solar time, hours: 12 plus the sun's local hour angle.
pub fn apparent_solar(t: DateTime<Utc>, lon: f64) -> f64 {
    let jd = julian_day(t);
    let (ra, _, _) = sun_ra_dec(jd);
    let lha = gmst_deg(jd) + equation_of_equinoxes_deg(jd) + lon - ra;
    hours(lha + 180.0)
}

/// Equation of time in minutes (apparent minus mean solar time).
#[cfg(test)]
pub fn equation_of_time_min(t: DateTime<Utc>) -> f64 {
    let (ra, _, l0) = sun_ra_dec(julian_day(t));
    let e = (l0 - 0.0057183 - ra + 180.0).rem_euclid(360.0) - 180.0;
    e * 4.0
}

/// Local mean sidereal time, hours.
pub fn mean_sidereal(t: DateTime<Utc>, lon: f64) -> f64 {
    hours(gmst_deg(julian_day(t)) + lon)
}

/// Local apparent sidereal time, hours.
pub fn apparent_sidereal(t: DateTime<Utc>, lon: f64) -> f64 {
    let jd = julian_day(t);
    hours(gmst_deg(jd) + equation_of_equinoxes_deg(jd) + lon)
}

/// Magnetic local time, hours, in the centred-dipole frame.
pub fn magnetic_local(frame: &DipoleFrame, subsolar: LatLon, p: LatLon) -> f64 {
    let (_, sub_mlon) = frame.to_magnetic(subsolar);
    let (_, mlon) = frame.to_magnetic(p);
    (12.0 + (mlon - sub_mlon) / 15.0).rem_euclid(24.0)
}

/// Sun altitude (degrees) at `p`.
pub fn sun_altitude(t: DateTime<Utc>, p: LatLon) -> f64 {
    let jd = julian_day(t);
    let (ra, dec, _) = sun_ra_dec(jd);
    let h = (gmst_deg(jd) + p.lon - ra).to_radians();
    let (phi, d) = (p.lat.to_radians(), dec.to_radians());
    (phi.sin() * d.sin() + phi.cos() * d.cos() * h.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

/// The next time after `from` that the sun rises (`rising`) or sets at `p`,
/// looking up to a year ahead (polar night and day). Found by stepping and
/// then bisecting to a fraction of a second.
pub fn next_crossing(from: DateTime<Utc>, p: LatLon, rising: bool) -> Option<DateTime<Utc>> {
    let step = Duration::minutes(10);
    let f = |t: DateTime<Utc>| sun_altitude(t, p) - HORIZON_DEG;
    let mut t0 = from;
    let mut f0 = f(t0);
    for _ in 0..(366 * 24 * 6) {
        let t1 = t0 + step;
        let f1 = f(t1);
        let crossed = if rising { f0 < 0.0 && f1 >= 0.0 } else { f0 >= 0.0 && f1 < 0.0 };
        if crossed {
            let (mut lo, mut hi) = (t0, t1);
            while hi - lo > Duration::milliseconds(200) {
                let mid = lo + (hi - lo) / 2;
                let below = f(mid) < 0.0;
                // Rising: below before, above after; setting: the reverse.
                if below == rising {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return Some(hi);
        }
        t0 = t1;
        f0 = f1;
    }
    None
}

static FINDER: OnceLock<tzf_rs::DefaultFinder> = OnceLock::new();

/// The IANA time zone at `p`, if the boundaries cover it.
pub fn zone_at(p: LatLon) -> Option<Tz> {
    let finder = FINDER.get_or_init(tzf_rs::DefaultFinder::new);
    finder.get_tz_name(p.lon, p.lat).parse().ok()
}

/// A zone that a station's times are shown in: its IANA zone, or the
/// nautical zone (whole hours of longitude) where there is none.
#[derive(Clone, Copy)]
pub enum Zone {
    Iana(Tz),
    Nautical(FixedOffset),
}

impl Zone {
    pub fn at(p: LatLon) -> Self {
        zone_at(p).map_or_else(
            || {
                let h = (p.lon / 15.0).round() as i32;
                Zone::Nautical(FixedOffset::east_opt(h * 3600).expect("within a day"))
            },
            Zone::Iana,
        )
    }

    /// Civil time formatted with the zone abbreviation, e.g. "14:03:22 EST".
    pub fn civil(&self, t: DateTime<Utc>, fmt: &str) -> String {
        match self {
            Zone::Iana(tz) => {
                let local = t.with_timezone(tz);
                format!("{} {}", local.format(fmt), abbreviation(local.offset()))
            }
            Zone::Nautical(off) => {
                format!("{} {}", t.with_timezone(off).format(fmt), utc_offset_label(*off))
            }
        }
    }

    /// Standard time (no daylight saving), with its abbreviation.
    pub fn standard(&self, t: DateTime<Utc>) -> String {
        match self {
            Zone::Iana(tz) => {
                let off = tz.offset_from_utc_datetime(&t.naive_utc());
                let base = off.base_utc_offset();
                let fixed = FixedOffset::east_opt(base.num_seconds() as i32)
                    .unwrap_or_else(|| off.fix());
                // In daylight saving time, borrow the abbreviation from the
                // nearest date half a year away that is in standard time.
                let name = [Duration::zero(), Duration::days(-182), Duration::days(182)]
                    .into_iter()
                    .map(|d| tz.offset_from_utc_datetime(&(t + d).naive_utc()))
                    .find(|o| o.dst_offset().is_zero() && o.base_utc_offset() == base)
                    .map_or_else(|| utc_offset_label(fixed), |o| abbreviation(&o));
                format!("{} {name}", t.with_timezone(&fixed).format("%H:%M:%S"))
            }
            Zone::Nautical(_) => self.civil(t, "%H:%M:%S"),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Zone::Iana(tz) => tz.name().to_owned(),
            Zone::Nautical(off) => format!("nautical {}", utc_offset_label(*off)),
        }
    }
}

fn abbreviation(off: &<Tz as TimeZone>::Offset) -> String {
    match off.abbreviation() {
        // Zones without a letter abbreviation give "+03" and the like.
        Some(a) if a.chars().any(|c| c.is_ascii_alphabetic()) => a.to_owned(),
        _ => utc_offset_label(off.fix()),
    }
}

fn utc_offset_label(off: FixedOffset) -> String {
    let s = off.local_minus_utc();
    let sign = if s < 0 { '−' } else { '+' };
    let (h, m) = (s.abs() / 3600, s.abs() % 3600 / 60);
    if m == 0 {
        format!("UTC{sign}{h}")
    } else {
        format!("UTC{sign}{h}:{m:02}")
    }
}

/// Hours as "HH:MM:SS".
pub fn hms(h: f64) -> String {
    let s = (h.rem_euclid(24.0) * 3600.0).floor() as i64 % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

/// A countdown as "5h 04m 09s", or days when it is long.
pub fn countdown(d: Duration) -> String {
    let s = d.num_seconds().max(0);
    let (days, h, m, sec) = (s / 86_400, s % 86_400 / 3600, s % 3600 / 60, s % 60);
    if days > 0 {
        format!("{days}d {h:02}h {m:02}m")
    } else {
        format!("{h}h {m:02}m {sec:02}s")
    }
}

/// The next sunrise and sunset at a point, kept until one has passed or the
/// point moves, so that the search runs rarely.
#[derive(Default)]
pub struct SunEvents {
    key: Option<(u64, u64)>,
    computed: Option<DateTime<Utc>>,
    pub sunrise: Option<DateTime<Utc>>,
    pub sunset: Option<DateTime<Utc>>,
}

impl SunEvents {
    pub fn update(&mut self, now: DateTime<Utc>, p: LatLon) {
        let key = Some((p.lat.to_bits(), p.lon.to_bits()));
        let passed = |t: Option<DateTime<Utc>>| t.is_some_and(|t| t <= now);
        // With no event in the next year, look again after a day.
        let stale = self.computed.is_none_or(|c| {
            (self.sunrise.is_none() || self.sunset.is_none()) && now - c > Duration::days(1)
        });
        if self.key != key || stale || passed(self.sunrise) || passed(self.sunset) {
            self.key = key;
            self.computed = Some(now);
            self.sunrise = next_crossing(now, p, true);
            self.sunset = next_crossing(now, p, false);
        }
    }
}

/// The readout lines for one station.
pub fn lines(
    flags: &Flags,
    now: DateTime<Utc>,
    p: LatLon,
    zone: &Zone,
    events: &SunEvents,
    frame: &DipoleFrame,
    subsolar: LatLon,
) -> Vec<(Kind, String)> {
    let event = |t: Option<DateTime<Utc>>| match t {
        Some(t) => {
            let fmt = if t - now > Duration::hours(20) { "%b %d %H:%M:%S" } else { "%H:%M:%S" };
            zone.civil(t, fmt)
        }
        None => "none within a year".to_owned(),
    };
    let count = |t: Option<DateTime<Utc>>| t.map_or_else(|| "—".to_owned(), |t| countdown(t - now));
    Kind::ALL
        .into_iter()
        .filter(|k| flags[k.index()])
        .map(|k| {
            let text = match k {
                Kind::Civil => zone.civil(now, "%H:%M:%S"),
                Kind::Standard => zone.standard(now),
                Kind::MeanSolar => hms(mean_solar(now, p.lon)),
                Kind::ApparentSolar => hms(apparent_solar(now, p.lon)),
                Kind::MeanSidereal => hms(mean_sidereal(now, p.lon)),
                Kind::ApparentSidereal => hms(apparent_sidereal(now, p.lon)),
                Kind::MagneticLocal => hms(magnetic_local(frame, subsolar, p)),
                Kind::NextSunset => event(events.sunset),
                Kind::NextSunrise => event(events.sunrise),
                Kind::SunsetCountdown => count(events.sunset),
                Kind::SunriseCountdown => count(events.sunrise),
            };
            (k, text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, s).unwrap()
    }

    #[test]
    fn sidereal_time_matches_meeus_example() {
        // Meeus example 12.a: 1987 April 10 0h UT, GMST 13h10m46.3668s,
        // GAST 13h10m46.1351s.
        let t = at(1987, 4, 10, 0, 0, 0);
        let gmst = mean_sidereal(t, 0.0) * 3600.0;
        assert!((gmst - (13.0 * 3600.0 + 10.0 * 60.0 + 46.3668)).abs() < 0.01, "{gmst}");
        let gast = apparent_sidereal(t, 0.0) * 3600.0;
        assert!((gast - (13.0 * 3600.0 + 10.0 * 60.0 + 46.1351)).abs() < 0.05, "{gast}");
    }

    #[test]
    fn equation_of_time_known_values() {
        // About +16.4 min in early November, −14.2 min mid-February.
        assert!((equation_of_time_min(at(2026, 11, 3, 12, 0, 0)) - 16.4).abs() < 0.2);
        assert!((equation_of_time_min(at(2026, 2, 11, 12, 0, 0)) + 14.2).abs() < 0.2);
        // Apparent minus mean solar time is the equation of time.
        let t = at(2026, 11, 3, 12, 0, 0);
        let d = (apparent_solar(t, -75.0) - mean_solar(t, -75.0)) * 60.0;
        assert!((d - equation_of_time_min(t)).abs() < 0.05, "{d}");
    }

    #[test]
    fn mean_solar_is_utc_plus_longitude() {
        let t = at(2026, 6, 1, 12, 0, 0);
        assert!((mean_solar(t, 90.0) - 18.0).abs() < 1e-9);
        assert!((mean_solar(t, -180.0) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn sunrise_sunset_new_york_solstice() {
        // New York, 2026 June 21: sunrise 09:25 UTC, sunset 00:31 UTC (+1 day).
        let p = LatLon::new(40.7128, -74.0060);
        let from = at(2026, 6, 21, 4, 0, 0);
        let rise = next_crossing(from, p, true).unwrap();
        let set = next_crossing(from, p, false).unwrap();
        assert!((rise - at(2026, 6, 21, 9, 25, 0)).num_seconds().abs() < 120, "{rise}");
        assert!((set - at(2026, 6, 22, 0, 31, 0)).num_seconds().abs() < 120, "{set}");
    }

    #[test]
    fn polar_night_has_a_late_sunrise() {
        // Longyearbyen in late November: no sun until mid-February.
        let p = LatLon::new(78.22, 15.65);
        let rise = next_crossing(at(2026, 11, 25, 0, 0, 0), p, true).unwrap();
        assert!(rise > at(2027, 2, 10, 0, 0, 0) && rise < at(2027, 2, 25, 0, 0, 0), "{rise}");
    }

    #[test]
    fn time_zones_from_coordinates() {
        let ny = Zone::at(LatLon::new(40.7128, -74.0060));
        assert_eq!(ny.name(), "America/New_York");
        // July: civil time is EDT, standard time is EST, an hour apart.
        let t = at(2026, 7, 1, 16, 0, 0);
        assert_eq!(ny.civil(t, "%H:%M:%S"), "12:00:00 EDT");
        assert_eq!(ny.standard(t), "11:00:00 EST");
        let tokyo = Zone::at(LatLon::new(35.68, 139.69));
        assert_eq!(tokyo.civil(t, "%H:%M"), "01:00 JST");
    }
}
