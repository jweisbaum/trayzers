//! Spherical geometry: great circles and the azimuthal equidistant projection.

use std::f64::consts::PI;

pub const EARTH_RADIUS_KM: f64 = 6371.0088;

/// A point on the sphere in degrees.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    pub const fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }
}

pub fn normalize_lon(lon: f64) -> f64 {
    let mut l = (lon + 180.0).rem_euclid(360.0) - 180.0;
    if l == -180.0 {
        l = 180.0;
    }
    l
}

/// Great-circle angular distance in radians.
pub fn angular_distance(a: LatLon, b: LatLon) -> f64 {
    let (la1, lo1) = (a.lat.to_radians(), a.lon.to_radians());
    let (la2, lo2) = (b.lat.to_radians(), b.lon.to_radians());
    let dlat = la2 - la1;
    let dlon = lo2 - lo1;
    let h = (dlat / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * h.sqrt().min(1.0).asin()
}

/// Initial bearing from `a` to `b` in degrees, 0..360 clockwise from north.
pub fn bearing(a: LatLon, b: LatLon) -> f64 {
    let (la1, lo1) = (a.lat.to_radians(), a.lon.to_radians());
    let (la2, lo2) = (b.lat.to_radians(), b.lon.to_radians());
    let dlon = lo2 - lo1;
    let y = dlon.sin() * la2.cos();
    let x = la1.cos() * la2.sin() - la1.sin() * la2.cos() * dlon.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

/// Point reached travelling `dist_rad` radians from `start` along bearing `bearing_deg`.
pub fn destination(start: LatLon, bearing_deg: f64, dist_rad: f64) -> LatLon {
    let la1 = start.lat.to_radians();
    let lo1 = start.lon.to_radians();
    let brg = bearing_deg.to_radians();
    let la2 = (la1.sin() * dist_rad.cos() + la1.cos() * dist_rad.sin() * brg.cos())
        .clamp(-1.0, 1.0)
        .asin();
    let lo2 = lo1
        + (brg.sin() * dist_rad.sin() * la1.cos()).atan2(dist_rad.cos() - la1.sin() * la2.sin());
    LatLon::new(la2.to_degrees(), normalize_lon(lo2.to_degrees()))
}

/// Azimuthal equidistant projection centred on a point.
///
/// Projected coordinates are in radians of arc: `x` east, `y` north, with the
/// distance from the origin equal to the great-circle angular distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AzEq {
    center: LatLon,
    sin_lat0: f64,
    cos_lat0: f64,
    lon0: f64,
}

impl AzEq {
    pub fn new(center: LatLon) -> Self {
        let lat0 = center.lat.to_radians();
        Self {
            center,
            sin_lat0: lat0.sin(),
            cos_lat0: lat0.cos(),
            lon0: center.lon.to_radians(),
        }
    }

    pub fn center(&self) -> LatLon {
        self.center
    }

    /// Forward projection. Returns `(x, y)` in radians. At the exact antipode
    /// the direction is undefined; we return a point on the rim at due north.
    pub fn forward(&self, p: LatLon) -> (f64, f64) {
        let lat = p.lat.to_radians();
        let dlon = p.lon.to_radians() - self.lon0;
        let (sin_lat, cos_lat) = lat.sin_cos();
        let (sin_dlon, cos_dlon) = dlon.sin_cos();
        let cos_c = (self.sin_lat0 * sin_lat + self.cos_lat0 * cos_lat * cos_dlon).clamp(-1.0, 1.0);
        let c = cos_c.acos();
        if c < 1e-12 {
            return (0.0, 0.0);
        }
        let sin_c = c.sin();
        if sin_c.abs() < 1e-12 {
            return (0.0, PI);
        }
        let k = c / sin_c;
        let x = k * cos_lat * sin_dlon;
        let y = k * (self.cos_lat0 * sin_lat - self.sin_lat0 * cos_lat * cos_dlon);
        (x, y)
    }

    /// Inverse projection from `(x, y)` in radians. Returns `None` beyond the antipode.
    #[inline]
    pub fn inverse(&self, x: f64, y: f64) -> Option<LatLon> {
        let c = (x * x + y * y).sqrt();
        if c > PI {
            return None;
        }
        if c < 1e-12 {
            return Some(self.center);
        }
        let (sin_c, cos_c) = c.sin_cos();
        let lat = (cos_c * self.sin_lat0 + y * sin_c * self.cos_lat0 / c)
            .clamp(-1.0, 1.0)
            .asin();
        let lon =
            self.lon0 + (x * sin_c).atan2(c * self.cos_lat0 * cos_c - y * self.sin_lat0 * sin_c);
        Some(LatLon::new(
            lat.to_degrees(),
            normalize_lon(lon.to_degrees()),
        ))
    }
}

/// Maidenhead locator helpers.
pub mod maidenhead {
    use super::LatLon;

    /// Encode to a 4- or 6-character locator.
    pub fn encode(p: LatLon, chars: usize) -> String {
        let lon = (p.lon + 180.0).rem_euclid(360.0);
        let lat = (p.lat + 90.0).clamp(0.0, 179.999_999);
        let mut s = String::new();
        let f_lon = (lon / 20.0).floor();
        let f_lat = (lat / 10.0).floor();
        s.push((b'A' + f_lon as u8) as char);
        s.push((b'A' + f_lat as u8) as char);
        if chars < 4 {
            return s;
        }
        let lon = lon - f_lon * 20.0;
        let lat = lat - f_lat * 10.0;
        let sq_lon = (lon / 2.0).floor();
        let sq_lat = lat.floor();
        s.push((b'0' + sq_lon as u8) as char);
        s.push((b'0' + sq_lat as u8) as char);
        if chars >= 6 {
            let lon = lon - sq_lon * 2.0;
            let lat = lat - sq_lat;
            let ss_lon = (lon / (2.0 / 24.0)).floor().min(23.0);
            let ss_lat = (lat / (1.0 / 24.0)).floor().min(23.0);
            s.push((b'a' + ss_lon as u8) as char);
            s.push((b'a' + ss_lat as u8) as char);
        }
        s
    }

    /// Decode a 2/4/6-character locator to the centre of its cell.
    pub fn decode(loc: &str) -> Option<LatLon> {
        let b: Vec<u8> = loc.trim().bytes().map(|c| c.to_ascii_uppercase()).collect();
        if b.len() < 2 || !b.len().is_multiple_of(2) || b.len() > 8 {
            return None;
        }
        let field = |c: u8| -> Option<f64> {
            if (b'A'..=b'R').contains(&c) {
                Some((c - b'A') as f64)
            } else {
                None
            }
        };
        let digit = |c: u8| -> Option<f64> {
            if c.is_ascii_digit() {
                Some((c - b'0') as f64)
            } else {
                None
            }
        };
        let sub = |c: u8| -> Option<f64> {
            if (b'A'..=b'X').contains(&c) {
                Some((c - b'A') as f64)
            } else {
                None
            }
        };
        let mut lon = field(b[0])? * 20.0 - 180.0;
        let mut lat = field(b[1])? * 10.0 - 90.0;
        let (mut w, mut h) = (20.0, 10.0);
        if b.len() >= 4 {
            lon += digit(b[2])? * 2.0;
            lat += digit(b[3])?;
            w = 2.0;
            h = 1.0;
        }
        if b.len() >= 6 {
            lon += sub(b[4])? * (2.0 / 24.0);
            lat += sub(b[5])? * (1.0 / 24.0);
            w = 2.0 / 24.0;
            h = 1.0 / 24.0;
        }
        if b.len() >= 8 {
            lon += digit(b[6])? * (w / 10.0);
            lat += digit(b[7])? * (h / 10.0);
            w /= 10.0;
            h /= 10.0;
        }
        Some(LatLon::new(lat + h / 2.0, lon + w / 2.0))
    }
}

/// H3 hexagonal cell indexes (Uber's H3, via the pure-Rust `h3o` crate).
pub mod h3 {
    use super::LatLon;
    use std::str::FromStr;

    /// Centre of the H3 cell with this hexadecimal index, e.g. `892a1072b5bffff`.
    pub fn decode(index: &str) -> Option<LatLon> {
        let t = index.trim();
        if t.len() < 15 || t.len() > 16 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let cell = h3o::CellIndex::from_str(t).ok()?;
        let ll = h3o::LatLng::from(cell);
        Some(LatLon::new(ll.lat(), ll.lng()))
    }

    /// Closed outline of the H3 cell with this hexadecimal index.
    pub fn boundary(index: &str) -> Option<Vec<LatLon>> {
        let cell = h3o::CellIndex::from_str(index.trim()).ok()?;
        let mut pts: Vec<LatLon> = cell
            .boundary()
            .iter()
            .map(|v| LatLon::new(v.lat(), v.lng()))
            .collect();
        let first = *pts.first()?;
        pts.push(first);
        Some(pts)
    }

    /// Hexadecimal index of the cell containing `p` at `resolution` (0–15).
    pub fn encode(p: LatLon, resolution: u8) -> Option<String> {
        let res = h3o::Resolution::try_from(resolution.min(15)).ok()?;
        let ll = h3o::LatLng::new(p.lat, p.lon).ok()?;
        Some(ll.to_cell(res).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    #[test]
    fn distance_and_bearing_known_values() {
        // London to New York, roughly 5570 km, initial bearing ~288 deg.
        let london = LatLon::new(51.5074, -0.1278);
        let ny = LatLon::new(40.7128, -74.0060);
        let d_km = angular_distance(london, ny) * EARTH_RADIUS_KM;
        assert!(close(d_km, 5570.0, 15.0), "d = {d_km}");
        assert!(close(bearing(london, ny), 288.3, 0.5));
    }

    #[test]
    fn destination_round_trip() {
        let a = LatLon::new(35.0, -120.0);
        let b = LatLon::new(-20.0, 30.0);
        let d = angular_distance(a, b);
        let brg = bearing(a, b);
        let c = destination(a, brg, d);
        assert!(close(c.lat, b.lat, 1e-6));
        assert!(close(c.lon, b.lon, 1e-6));
    }

    #[test]
    fn projection_round_trip() {
        let proj = AzEq::new(LatLon::new(42.0, -71.0));
        for &(lat, lon) in &[
            (0.0, 0.0),
            (51.5, -0.1),
            (-33.9, 151.2),
            (35.7, 139.7),
            (-70.0, 10.0),
        ] {
            let p = LatLon::new(lat, lon);
            let (x, y) = proj.forward(p);
            let q = proj.inverse(x, y).unwrap();
            assert!(close(q.lat, lat, 1e-7), "{p:?} -> {q:?}");
            assert!(close(q.lon, lon, 1e-7), "{p:?} -> {q:?}");
            // Radius equals angular distance.
            let r = (x * x + y * y).sqrt();
            assert!(close(r, angular_distance(proj.center(), p), 1e-9));
        }
    }

    #[test]
    fn projection_orientation_at_origin() {
        let proj = AzEq::new(LatLon::new(0.0, 0.0));
        let (x, y) = proj.forward(LatLon::new(10.0, 0.0));
        assert!(x.abs() < 1e-12 && y > 0.0, "north is up");
        let (x, y) = proj.forward(LatLon::new(0.0, 10.0));
        assert!(x > 0.0 && y.abs() < 1e-12, "east is right");
        assert!(proj.inverse(PI + 0.01, 0.0).is_none());
    }

    #[test]
    fn maidenhead_round_trip() {
        let p = LatLon::new(42.3601, -71.0589); // Boston
        assert_eq!(maidenhead::encode(p, 6), "FN42li");
        let c = maidenhead::decode("FN42li").unwrap();
        assert!(close(c.lat, 42.3542, 0.03) && close(c.lon, -71.0417, 0.05));
        assert_eq!(maidenhead::encode(LatLon::new(0.0, 0.0), 4), "JJ00");
        assert_eq!(maidenhead::encode(LatLon::new(45.0, -71.0), 2), "FN");
        assert!(maidenhead::decode("ZZ99").is_none());
        assert!(maidenhead::decode("FN4").is_none());
    }

    #[test]
    fn h3_round_trip() {
        let p = LatLon::new(39.3984, -76.6803);
        let idx = h3::encode(p, 9).unwrap();
        assert_eq!(idx.len(), 15);
        let c = h3::decode(&idx).unwrap();
        // A resolution-9 cell is about 200 m across.
        assert!(close(c.lat, p.lat, 0.003) && close(c.lon, p.lon, 0.003));
        assert!(h3::decode("FM19pj").is_none());
        assert!(h3::decode("zzzzzzzzzzzzzzz").is_none());
    }
}
