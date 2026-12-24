//! Natural Earth 1:50m boundaries for slice crossings and country searches
//! (public domain).

use crate::geo::LatLon;

/// Little-endian line count (u32), then a point count (u32) and (f32 lon,
/// f32 lat) pairs for each line from ne_50m_admin_0_boundary_lines_land.
const BORDERS_BIN: &[u8] = include_bytes!("../assets/borders_50m.bin");

/// Land boundaries between countries, decoded on the first slice that needs them.
pub fn land_boundaries() -> &'static [Vec<LatLon>] {
    static LINES: std::sync::OnceLock<Vec<Vec<LatLon>>> = std::sync::OnceLock::new();
    LINES.get_or_init(|| parse(BORDERS_BIN).expect("embedded border data is valid"))
}

/// Natural Earth 1:50m admin-0 country polygons, by the gazetteer's country
/// name. Format: u32 country count; per country: u8 name length, UTF-8 name,
/// u32 ring count; per ring: u32 point count, then (f32 lon, f32 lat) pairs.
const COUNTRIES_BIN: &[u8] = include_bytes!("../assets/countries_50m.bin");

/// The closed rings (mainland, islands, enclaves) outlining `name`, one of
/// the names in [`crate::places::COUNTRIES`].
pub fn country_outline(name: &str) -> Option<&'static [Vec<LatLon>]> {
    static ALL: std::sync::OnceLock<Vec<(String, Vec<Vec<LatLon>>)>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| parse_countries(COUNTRIES_BIN).expect("embedded country data is valid"))
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, rings)| rings.as_slice())
}

fn parse_countries(mut b: &[u8]) -> Option<Vec<(String, Vec<Vec<LatLon>>)>> {
    let take_u32 = |b: &mut &[u8]| {
        let (h, rest) = b.split_first_chunk::<4>()?;
        *b = rest;
        Some(u32::from_le_bytes(*h))
    };
    let n = take_u32(&mut b)? as usize;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let (&len, rest) = b.split_first()?;
        let (name, rest) = rest.split_at_checked(len as usize)?;
        b = rest;
        let name = std::str::from_utf8(name).ok()?.to_owned();
        let rings = take_u32(&mut b)? as usize;
        let mut country = Vec::with_capacity(rings);
        for _ in 0..rings {
            let k = take_u32(&mut b)? as usize;
            let (pts, rest) = b.split_at_checked(k * 8)?;
            b = rest;
            country.push(
                pts.chunks_exact(8)
                    .map(|c| {
                        let lon = f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64;
                        let lat = f32::from_le_bytes([c[4], c[5], c[6], c[7]]) as f64;
                        LatLon::new(lat, lon)
                    })
                    .collect(),
            );
        }
        out.push((name, country));
    }
    Some(out)
}

fn parse(mut b: &[u8]) -> Option<Vec<Vec<LatLon>>> {
    fn take_u32(b: &mut &[u8]) -> Option<u32> {
        let (h, rest) = b.split_first_chunk::<4>()?;
        *b = rest;
        Some(u32::from_le_bytes(*h))
    }
    fn take_f32(b: &mut &[u8]) -> Option<f32> {
        let (h, rest) = b.split_first_chunk::<4>()?;
        *b = rest;
        Some(f32::from_le_bytes(*h))
    }
    let n = take_u32(&mut b)? as usize;
    let mut lines = Vec::with_capacity(n);
    for _ in 0..n {
        let k = take_u32(&mut b)? as usize;
        let mut line = Vec::with_capacity(k);
        for _ in 0..k {
            let lon = take_f32(&mut b)? as f64;
            let lat = take_f32(&mut b)? as f64;
            line.push(LatLon::new(lat, lon));
        }
        lines.push(line);
    }
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gazetteer_country_has_an_outline() {
        for (name, lat, lon) in crate::places::COUNTRIES {
            let rings = country_outline(name).unwrap_or_else(|| panic!("no outline for {name}"));
            assert!(rings.iter().all(|r| r.len() >= 4), "{name}");
            // The gazetteer's centre lies within the outline's bounding box.
            let pts = || rings.iter().flatten();
            let (lo, hi) = pts().fold((90.0f64, -90.0f64), |a, p| (a.0.min(p.lat), a.1.max(p.lat)));
            assert!((lo - 3.0..=hi + 3.0).contains(lat), "{name}: {lat} outside {lo}..{hi}");
            assert!(
                pts().any(|p| ((p.lon - lon + 540.0).rem_euclid(360.0) - 180.0).abs() < 25.0),
                "{name}"
            );
        }
        assert!(country_outline("Atlantis").is_none());
    }

    #[test]
    fn loads_embedded_borders() {
        let lines = land_boundaries();
        assert_eq!(lines.len(), 393);
        let pts: usize = lines.iter().map(|l| l.len()).sum();
        assert_eq!(pts, 19859);
        for l in lines {
            for p in l {
                assert!(p.lat.abs() <= 90.0 && p.lon.abs() <= 180.0);
            }
        }
    }
}
