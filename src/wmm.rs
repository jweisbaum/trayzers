//! World Magnetic Model coefficients and the centred-dipole geomagnetic frame.
//!
//! The geomagnetic latitude/longitude graticule uses the centred dipole (CD)
//! frame derived from the degree-1 Gauss coefficients (g10, g11, h11) of the
//! WMM, evaluated at the requested epoch using the model's secular variation.
//! Geomagnetic longitude 0° is the meridian containing the geographic south pole,
//! increasing eastward, following the convention of Laundal & Richmond (2017).

use crate::geo::{bearing, destination, normalize_lon, LatLon};

const WMM_COF: &str = include_str!("../assets/WMM2025.COF");

#[derive(Clone, Copy, Debug, Default)]
struct Coef {
    g: f64,
    h: f64,
    gdot: f64,
    hdot: f64,
}

#[derive(Clone, Debug)]
pub struct Wmm {
    pub epoch: f64,
    #[allow(dead_code)]
    pub name: String,
    /// Indexed by (n, m) with n in 1..=12, m in 0..=n.
    coefs: Vec<Vec<Coef>>,
}

impl Wmm {
    pub fn embedded() -> Self {
        Self::parse(WMM_COF).expect("embedded WMM coefficient file is valid")
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = lines.next()?;
        let mut hp = header.split_whitespace();
        let epoch: f64 = hp.next()?.parse().ok()?;
        let name = hp.next().unwrap_or("WMM").to_string();
        let mut coefs = vec![Vec::new(); 13];
        for row in lines {
            let f: Vec<&str> = row.split_whitespace().collect();
            if f.len() < 6 {
                break;
            }
            if f[0].starts_with("9999") {
                break;
            }
            let n: usize = f[0].parse().ok()?;
            let m: usize = f[1].parse().ok()?;
            if n == 0 || n > 12 || m > n {
                return None;
            }
            let c = Coef {
                g: f[2].parse().ok()?,
                h: f[3].parse().ok()?,
                gdot: f[4].parse().ok()?,
                hdot: f[5].parse().ok()?,
            };
            if coefs[n].len() <= m {
                coefs[n].resize(m + 1, Coef::default());
            }
            coefs[n][m] = c;
        }
        if coefs[1].len() < 2 {
            return None;
        }
        Some(Self { epoch, name, coefs })
    }

    fn coef_at(&self, n: usize, m: usize, year: f64) -> (f64, f64) {
        let c = self.coefs[n][m];
        let dt = year - self.epoch;
        (c.g + dt * c.gdot, c.h + dt * c.hdot)
    }

    /// Decimal year from a UTC time.
    pub fn decimal_year(t: chrono::DateTime<chrono::Utc>) -> f64 {
        use chrono::{Datelike, Timelike};
        let y = t.year();
        let days_in_year = if chrono::NaiveDate::from_ymd_opt(y, 12, 31)
            .unwrap()
            .ordinal()
            == 366
        {
            366.0
        } else {
            365.0
        };
        y as f64
            + (t.ordinal0() as f64 + t.num_seconds_from_midnight() as f64 / 86400.0) / days_in_year
    }

    /// Centred-dipole north geomagnetic pole (the pole in the northern hemisphere).
    pub fn dipole_north_pole(&self, year: f64) -> LatLon {
        let (g10, _) = self.coef_at(1, 0, year);
        let (g11, h11) = self.coef_at(1, 1, year);
        let b0 = (g10 * g10 + g11 * g11 + h11 * h11).sqrt();
        let colat = (-g10 / b0).clamp(-1.0, 1.0).acos().to_degrees();
        let lon = (-h11).atan2(-g11).to_degrees();
        LatLon::new(90.0 - colat, normalize_lon(lon))
    }

    /// Dipole moment magnitude in nT (the degree-1 field strength at the reference radius).
    #[allow(dead_code)]
    pub fn dipole_strength_nt(&self, year: f64) -> f64 {
        let (g10, _) = self.coef_at(1, 0, year);
        let (g11, h11) = self.coef_at(1, 1, year);
        (g10 * g10 + g11 * g11 + h11 * h11).sqrt()
    }

    /// Coefficients advanced to `year`, ready for repeated field evaluations.
    pub fn at(&self, year: f64) -> WmmEpoch {
        let mut g = [[0.0; NMAX + 1]; NMAX + 1];
        let mut h = [[0.0; NMAX + 1]; NMAX + 1];
        for n in 1..=NMAX {
            for m in 0..=n {
                if m < self.coefs[n].len() {
                    let (gv, hv) = self.coef_at(n, m, year);
                    g[n][m] = gv;
                    h[n][m] = hv;
                }
            }
        }
        WmmEpoch { g, h }
    }
}

const NMAX: usize = 12;
/// Geomagnetic reference radius, km.
const RE_KM: f64 = 6371.2;
/// WGS84 ellipsoid.
const WGS84_A: f64 = 6378.137;
const WGS84_F: f64 = 1.0 / 298.257_223_563;

/// Magnetic field vector in nT: X north, Y east, Z down (geodetic frame).
#[derive(Clone, Copy, Debug)]
pub struct MagField {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl MagField {
    pub fn h(&self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn f(&self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
    /// Inclination (dip) in degrees, positive downward.
    pub fn inclination_deg(&self) -> f64 {
        self.z.atan2(self.h()).to_degrees()
    }
    /// Declination in degrees, positive east.
    #[cfg(test)]
    pub fn declination_deg(&self) -> f64 {
        self.y.atan2(self.x).to_degrees()
    }
    /// Electron gyrofrequency in MHz: f_H = e·B / (2π m_e) ≈ 27.99 Hz per nT.
    pub fn gyrofrequency_mhz(&self) -> f64 {
        self.f() * 27.992_490_9e-6
    }
}

/// WMM Gauss coefficients for one instant.
pub struct WmmEpoch {
    g: [[f64; NMAX + 1]; NMAX + 1],
    h: [[f64; NMAX + 1]; NMAX + 1],
}

impl WmmEpoch {
    /// Main field at geodetic latitude/longitude (degrees) and height above the
    /// WGS84 ellipsoid (km). Follows the algorithm of the NOAA WMM reference code.
    pub fn field(&self, p: LatLon, alt_km: f64) -> MagField {
        let phi = p.lat.to_radians();
        let lambda = p.lon.to_radians();
        let (sin_phi, cos_phi) = phi.sin_cos();

        // Geodetic to geocentric spherical.
        let e2 = WGS84_F * (2.0 - WGS84_F);
        let rc = WGS84_A / (1.0 - e2 * sin_phi * sin_phi).sqrt();
        let xp = (rc + alt_km) * cos_phi;
        let zp = (rc * (1.0 - e2) + alt_km) * sin_phi;
        let r = (xp * xp + zp * zp).sqrt();
        let phig = (zp / r).asin();
        let (sin_phig, cos_phig) = phig.sin_cos();

        // Schmidt semi-normalised associated Legendre functions and d/dφ' derivatives.
        let (pcup, dpcup) = legendre_schmidt(sin_phig);

        let mut cos_ml = [0.0; NMAX + 1];
        let mut sin_ml = [0.0; NMAX + 1];
        for (m, (c, s)) in cos_ml.iter_mut().zip(sin_ml.iter_mut()).enumerate() {
            let (sv, cv) = (m as f64 * lambda).sin_cos();
            *c = cv;
            *s = sv;
        }

        let rr = RE_KM / r;
        let mut ratio = rr * rr;
        let (mut bx, mut by, mut bz) = (0.0, 0.0, 0.0);
        for n in 1..=NMAX {
            ratio *= rr; // (a/r)^(n+2)
            for m in 0..=n {
                let idx = n * (n + 1) / 2 + m;
                let (g, h) = (self.g[n][m], self.h[n][m]);
                let gc_hs = g * cos_ml[m] + h * sin_ml[m];
                let gs_hc = g * sin_ml[m] - h * cos_ml[m];
                bz -= ratio * gc_hs * (n as f64 + 1.0) * pcup[idx];
                by += ratio * gs_hc * m as f64 * pcup[idx];
                bx -= ratio * gc_hs * dpcup[idx];
            }
        }
        by /= cos_phig.abs().max(1e-10) * cos_phig.signum();

        // Rotate from geocentric to geodetic frame.
        let psi = phig - phi;
        let (sin_psi, cos_psi) = psi.sin_cos();
        MagField {
            x: bx * cos_psi - bz * sin_psi,
            y: by,
            z: bx * sin_psi + bz * cos_psi,
        }
    }
}

/// Schmidt semi-normalised P_n^m(x) and the derivative with respect to latitude,
/// indexed by `n(n+1)/2 + m`, for x = sin(latitude).
fn legendre_schmidt(x: f64) -> (Vec<f64>, Vec<f64>) {
    let count = (NMAX + 1) * (NMAX + 2) / 2;
    let mut p = vec![0.0; count];
    let mut dp = vec![0.0; count];
    let z = ((1.0 - x) * (1.0 + x)).max(0.0).sqrt();
    p[0] = 1.0;
    dp[0] = 0.0;
    for n in 1..=NMAX {
        for m in 0..=n {
            let idx = n * (n + 1) / 2 + m;
            if n == m {
                let i1 = (n - 1) * n / 2 + m - 1;
                p[idx] = z * p[i1];
                dp[idx] = z * dp[i1] + x * p[i1];
            } else if n == 1 && m == 0 {
                let i1 = (n - 1) * n / 2 + m;
                p[idx] = x * p[i1];
                dp[idx] = x * dp[i1] - z * p[i1];
            } else {
                let i2 = (n - 1) * n / 2 + m;
                if m > n - 2 {
                    p[idx] = x * p[i2];
                    dp[idx] = x * dp[i2] - z * p[i2];
                } else {
                    let i1 = (n - 2) * (n - 1) / 2 + m;
                    let k = (((n - 1) * (n - 1)) as f64 - (m * m) as f64)
                        / ((2 * n - 1) as f64 * (2 * n - 3) as f64);
                    p[idx] = x * p[i2] - k * p[i1];
                    dp[idx] = x * dp[i2] - z * p[i2] - k * dp[i1];
                }
            }
        }
    }
    // Convert from Gauss to Schmidt semi-normalisation.
    let mut norm = vec![0.0; count];
    norm[0] = 1.0;
    for n in 1..=NMAX {
        let idx = n * (n + 1) / 2;
        norm[idx] = norm[idx - n] * (2 * n - 1) as f64 / n as f64;
        for m in 1..=n {
            let i = idx + m;
            let two = if m == 1 { 2.0 } else { 1.0 };
            norm[i] = norm[i - 1] * (((n - m + 1) as f64 * two) / (n + m) as f64).sqrt();
        }
    }
    for i in 0..count {
        p[i] *= norm[i];
        dp[i] = -dp[i] * norm[i];
    }
    (p, dp)
}

/// The centred-dipole coordinate frame for one epoch.
#[derive(Clone, Copy, Debug)]
pub struct DipoleFrame {
    pub north_pole: LatLon,
    /// Bearing from the geomagnetic north pole toward the geographic south pole:
    /// the direction of geomagnetic longitude 0.
    zero_meridian_bearing: f64,
}

impl DipoleFrame {
    pub fn new(north_pole: LatLon) -> Self {
        let zero_meridian_bearing = bearing(north_pole, LatLon::new(-90.0, north_pole.lon));
        Self {
            north_pole,
            zero_meridian_bearing,
        }
    }

    /// Geographic location of a point given in geomagnetic latitude/longitude (degrees).
    pub fn to_geographic(self, mag_lat: f64, mag_lon: f64) -> LatLon {
        let colat = (90.0 - mag_lat).to_radians();
        // Viewed from above the pole, east is counter-clockwise, so bearing decreases.
        let brg = self.zero_meridian_bearing - mag_lon;
        destination(self.north_pole, brg, colat)
    }

    /// Geomagnetic (latitude, longitude) in degrees of a geographic location.
    pub fn to_magnetic(self, p: LatLon) -> (f64, f64) {
        let colat = crate::geo::angular_distance(self.north_pole, p).to_degrees();
        let mag_lat = 90.0 - colat;
        if !(1e-9..=180.0 - 1e-9).contains(&colat) {
            return (mag_lat, 0.0);
        }
        let brg = bearing(self.north_pole, p);
        (mag_lat, normalize_lon(self.zero_meridian_bearing - brg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_embedded_file() {
        let w = Wmm::embedded();
        assert_eq!(w.epoch, 2025.0);
        assert!(w.name.contains("WMM"));
        assert_eq!(w.coefs[12].len(), 13);
    }

    #[test]
    fn dipole_pole_matches_published_wmm2025_value() {
        // NOAA lists the 2025.0 geomagnetic (dipole) north pole at about 80.8N, 72.3W.
        let w = Wmm::embedded();
        let p = w.dipole_north_pole(2025.0);
        assert!((p.lat - 80.8).abs() < 0.3, "lat = {}", p.lat);
        assert!((p.lon + 72.3).abs() < 0.6, "lon = {}", p.lon);
        assert!(w.dipole_strength_nt(2025.0) > 29_000.0);
    }

    #[test]
    fn frame_maps_poles_and_equator() {
        let w = Wmm::embedded();
        let f = DipoleFrame::new(w.dipole_north_pole(2026.0));
        let np = f.to_geographic(90.0, 0.0);
        assert!((np.lat - f.north_pole.lat).abs() < 1e-6);
        let sp = f.to_geographic(-90.0, 0.0);
        assert!((sp.lat + f.north_pole.lat).abs() < 1e-6);
        assert!((normalize_lon(sp.lon - f.north_pole.lon - 180.0)).abs() < 1e-6);
        // Geomagnetic equator points are 90 deg from the pole.
        let q = f.to_geographic(0.0, 45.0);
        assert!((crate::geo::angular_distance(q, f.north_pole).to_degrees() - 90.0).abs() < 1e-6);
        // Longitude 0 meridian passes through the geographic south pole direction.
        let z = f.to_geographic(0.0, 0.0);
        assert!((crate::geo::bearing(f.north_pole, z) - f.zero_meridian_bearing).abs() < 1e-6);
    }

    #[test]
    fn matches_noaa_wmm2025_test_values() {
        // Official WMM2025 test values from NOAA NCEI (WMM2025_TestValues.txt).
        let table = include_str!("../tests/data/wmm2025_test_values.txt");
        let w = Wmm::embedded();
        let mut checked = 0;
        for line in table.lines().filter(|l| !l.trim().is_empty()) {
            let f: Vec<f64> = line
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            let (year, alt, lat, lon) = (f[0], f[1], f[2], f[3]);
            let (d_ref, i_ref, h_ref, x_ref, y_ref, z_ref, f_ref) =
                (f[4], f[5], f[6], f[7], f[8], f[9], f[10]);
            let b = w.at(year).field(LatLon::new(lat, lon), alt);
            let tol = 0.05; // nT: reference values are rounded through intermediate steps
            assert!(
                (b.x - x_ref).abs() < tol,
                "X at {lat},{lon}: {} vs {x_ref}",
                b.x
            );
            assert!(
                (b.y - y_ref).abs() < tol,
                "Y at {lat},{lon}: {} vs {y_ref}",
                b.y
            );
            assert!(
                (b.z - z_ref).abs() < tol,
                "Z at {lat},{lon}: {} vs {z_ref}",
                b.z
            );
            assert!((b.h() - h_ref).abs() < tol, "H at {lat},{lon}");
            assert!((b.f() - f_ref).abs() < tol, "F at {lat},{lon}");
            assert!(
                (b.declination_deg() - d_ref).abs() < 0.01,
                "D at {lat},{lon}: {} vs {d_ref}",
                b.declination_deg()
            );
            assert!(
                (b.inclination_deg() - i_ref).abs() < 0.01,
                "I at {lat},{lon}: {} vs {i_ref}",
                b.inclination_deg()
            );
            checked += 1;
        }
        assert_eq!(checked, 100);
    }

    #[test]
    fn gyrofrequency_scale() {
        // 50,000 nT is about 1.40 MHz.
        let b = MagField {
            x: 0.0,
            y: 0.0,
            z: 50_000.0,
        };
        assert!((b.gyrofrequency_mhz() - 1.3996).abs() < 0.001);
    }

    #[test]
    fn magnetic_round_trip() {
        let w = Wmm::embedded();
        let f = DipoleFrame::new(w.dipole_north_pole(2026.0));
        for &(lat, lon) in &[(42.0, -71.0), (-33.0, 151.0), (0.0, 0.0), (65.0, 20.0)] {
            let (ml, mn) = f.to_magnetic(LatLon::new(lat, lon));
            let back = f.to_geographic(ml, mn);
            assert!(
                (back.lat - lat).abs() < 1e-6 && (normalize_lon(back.lon - lon)).abs() < 1e-6,
                "{lat},{lon} -> {ml},{mn} -> {back:?}"
            );
        }
    }
}
