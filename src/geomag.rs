//! SWPC's geomagnetic maps: the Geospace model's ground magnetic
//! disturbance and the geoelectric field worked out from SECS maps.
//!
//! **Geospace ΔB.** SWPC runs the University of Michigan Geospace model
//! (SWMF) on the solar wind measured upstream and publishes the size of the
//! magnetic disturbance it predicts at the ground, in nT, as pictures only
//! (`services.swpc.noaa.gov/images/animations/geospace/global/`, one a
//! minute, listed in `products/animations/geospace/global.json`). This
//! module takes the picture valid nearest to now and inverts its colour
//! scale: 20 steps of 20 nT from 0 to 400 nT, so values come back to the
//! middle of a step and anything over 400 nT reads as 410.
//!
//! **SECS geoelectric field.** SWPC interpolates ground magnetometer
//! readings over North America with spherical elementary current systems
//! (SECS) and turns the result into the horizontal electric field at the
//! ground, in mV/km on a 0.5° grid every minute
//! (`json/lists/rgeojson/US-Canada-1D/` with a layered-earth conductivity,
//! `InterMagEarthScope/` with measured 3-D impedances over the contiguous
//! US). The SECS ΔB maps themselves were published as daily netCDF files
//! only until June 2024, so the field strength is what there is to read
//! today; it follows how fast the magnetic field is changing.
//!
//! Neither changes a ray path by itself: a few hundred nT is under one
//! percent of the main field. They show where and how strongly the
//! electrojets and storm currents are disturbing the ionosphere above.

use crate::realtime::{self, Colormap, LatLonGrid};
use chrono::{DateTime, NaiveDateTime, Utc};

const SWPC: &str = "https://services.swpc.noaa.gov";
const GEOSPACE_LIST: &str = "/products/animations/geospace/global.json";

/// The magnetic raster layers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
pub enum MagLayer {
    GeospaceDb,
    Efield1d,
    Efield3d,
}

impl MagLayer {
    pub const ALL: [MagLayer; 3] = [MagLayer::GeospaceDb, MagLayer::Efield1d, MagLayer::Efield3d];

    pub fn label(self) -> &'static str {
        match self {
            MagLayer::GeospaceDb => "Magnetic disturbance ΔB (SWPC Geospace)",
            MagLayer::Efield1d => "Geoelectric field (SWPC SECS, US–Canada 1-D)",
            MagLayer::Efield3d => "Geoelectric field (SWPC SECS, US 3-D)",
        }
    }

    /// Name on the command line (`--layers`, `--slice-layers`).
    pub fn key(self) -> &'static str {
        match self {
            MagLayer::GeospaceDb => "geospace-db",
            MagLayer::Efield1d => "secs-efield-1d",
            MagLayer::Efield3d => "secs-efield-3d",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            MagLayer::GeospaceDb => "Size of the magnetic disturbance at the ground that SWPC's Geospace model (SWMF) predicts from the solar wind, whole globe. Read back out of SWPC's picture, whose colour scale has 20 nT steps and stops at 400 nT. Large values mark the auroral electrojets and storm currents: expect absorption, sporadic E and a disturbed F2 layer on paths under them. The disturbance itself is under one percent of the main field and does not move a ray.",
            MagLayer::Efield1d => "Strength of the horizontal electric field at the ground over the US and Canada, which SWPC works out every minute from magnetometers interpolated with SECS and a layered-earth conductivity. It follows how fast the magnetic field is changing, so it marks where the ionospheric currents are flickering right now.",
            MagLayer::Efield3d => "As the 1-D map, with measured 3-D ground impedances (EarthScope) in place of a layered earth; contiguous US only.",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            MagLayer::GeospaceDb => "nT",
            _ => "mV/km",
        }
    }

    /// End of the colour scale, in the layer's unit.
    pub fn full(self) -> i16 {
        match self {
            MagLayer::GeospaceDb => 400,
            _ => 100,
        }
    }

    pub fn colormap(self) -> Colormap {
        Colormap::Rise { full: self.full() }
    }

    pub fn legend(self) -> String {
        format!(
            "clear under {}, yellow to red at {} {u} and above",
            self.full() / 25,
            self.full(),
            u = self.unit()
        )
    }
}

/// One map of a magnetic layer.
pub struct MagMap {
    pub grid: LatLonGrid,
    pub valid: DateTime<Utc>,
    /// Where it came from, for the options line.
    pub source: String,
    /// Largest value on the map.
    pub max: f32,
}

// ---------------------------------------------------------------- Geospace

const SIZE: (u32, u32) = (1200, 600);
/// The map's frame (x0, x1, y0, y1): 180° W to 180° E, 90° N to 90° S.
const FRAME: (u32, u32, u32, u32) = (150, 913, 112, 494);
const STEP_NT: f32 = 20.0;
/// The colour of each 20 nT step from 0, then the colour over 400 nT.
const SCALE: [[u8; 3]; 21] = [
    [209, 236, 244],
    [226, 244, 244],
    [236, 248, 226],
    [245, 251, 209],
    [255, 255, 191],
    [255, 245, 176],
    [254, 234, 159],
    [254, 224, 144],
    [254, 209, 130],
    [253, 193, 115],
    [253, 178, 101],
    [251, 158, 90],
    [248, 135, 79],
    [245, 117, 71],
    [237, 95, 61],
    [228, 76, 52],
    [219, 57, 43],
    [205, 38, 39],
    [191, 25, 39],
    [173, 8, 38],
    [165, 0, 38],
];

/// The disturbance (nT) a pixel of the map stands for: the middle of its
/// colour step. Land and grid lines are drawn as a light grey wash over the
/// colours, so a pixel may be up to a fifth darker than its step. None for
/// a pixel that is not on the scale (a coastline, a label).
pub fn pixel_nt(r: u8, g: u8, b: u8) -> Option<f32> {
    let p = [r as f32, g as f32, b as f32];
    let mut best: Option<(f32, usize)> = None;
    for (i, c) in SCALE.iter().enumerate() {
        let c = c.map(|x| x as f32);
        let dot = p[0] * c[0] + p[1] * c[1] + p[2] * c[2];
        let cc = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
        let a = (dot / cc).clamp(0.8, 1.02);
        let d: f32 = (0..3).map(|k| (p[k] - a * c[k]).powi(2)).sum();
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    let (d, i) = best?;
    (d <= 30.0).then_some((i as f32 + 0.5) * STEP_NT)
}

/// The picture as a 2° grid: each cell the median of its pixels.
pub fn decode_geospace(png: &[u8]) -> Result<LatLonGrid, String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| format!("Geospace picture: {e}"))?
        .to_rgb8();
    if img.dimensions() != SIZE {
        return Err(format!(
            "Geospace picture is {}×{}, not the {}×{} this reader knows",
            img.width(),
            img.height(),
            SIZE.0,
            SIZE.1
        ));
    }
    let (x0, x1, y0, y1) = FRAME;
    let dark = |x: u32, y: u32| img.get_pixel(x, y).0.iter().map(|c| *c as u32).sum::<u32>() < 90;
    let (xm, ym) = ((x0 + x1) / 2 + 37, (y0 + y1) / 2 + 23);
    if !dark(x0, ym) || !dark(x1, ym) || !dark(xm, y0) || !dark(xm, y1) || dark(x0 - 3, ym) {
        return Err("the Geospace map is not where it used to be in the picture".into());
    }
    let (nlat, nlon) = (90usize, 180usize);
    let (w, h) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let mut values = vec![f32::NAN; nlat * nlon];
    let mut cell: Vec<f32> = Vec::new();
    for j in 0..nlat {
        let ya = y0 as f64 + (178.0 - 2.0 * j as f64) / 180.0 * h;
        let yb = ya + 2.0 / 180.0 * h;
        for i in 0..nlon {
            let xa = x0 as f64 + 2.0 * i as f64 / 360.0 * w;
            let xb = xa + 2.0 / 360.0 * w;
            cell.clear();
            for y in (ya.ceil() as u32).max(y0 + 1)..=(yb.floor() as u32).min(y1 - 1) {
                for x in (xa.ceil() as u32).max(x0 + 1)..=(xb.floor() as u32).min(x1 - 1) {
                    let p = img.get_pixel(x, y).0;
                    if let Some(v) = pixel_nt(p[0], p[1], p[2]) {
                        cell.push(v);
                    }
                }
            }
            if !cell.is_empty() {
                cell.sort_by(|a, b| a.total_cmp(b));
                values[j * nlon + i] = cell[cell.len() / 2];
            }
        }
    }
    let read = values.iter().filter(|v| v.is_finite()).count();
    if read < nlat * nlon * 8 / 10 {
        return Err(format!(
            "only {read} of {} cells of the Geospace map could be read",
            nlat * nlon
        ));
    }
    Ok(LatLonGrid {
        nlat,
        nlon,
        lat0: -89.0,
        dlat: 2.0,
        lon0: -179.0,
        dlon: 2.0,
        values,
    })
}

/// (run start, valid time) from `…/Global_20261219T2103_20261219T231900.png`.
pub fn parse_geospace_name(url: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let stem = url.rsplit('/').next()?.strip_suffix(".png")?;
    let mut parts = stem.rsplit('_');
    let valid = NaiveDateTime::parse_from_str(parts.next()?, "%Y%m%dT%H%M%S").ok()?;
    let run = NaiveDateTime::parse_from_str(parts.next()?, "%Y%m%dT%H%M").ok()?;
    Some((run.and_utc(), valid.and_utc()))
}

/// The listed picture valid nearest to `now`.
pub fn nearest_geospace(list: &str, now: DateTime<Utc>) -> Option<(String, DateTime<Utc>, DateTime<Utc>)> {
    let v: serde_json::Value = serde_json::from_str(list).ok()?;
    v.as_array()?
        .iter()
        .filter_map(|e| {
            let url = e.get("url")?.as_str()?;
            let (run, valid) = parse_geospace_name(url)?;
            Some((url.to_owned(), run, valid))
        })
        .min_by_key(|(_, _, valid)| (*valid - now).num_seconds().abs())
}

fn largest(g: &LatLonGrid) -> f32 {
    g.values.iter().copied().filter(|v| v.is_finite()).fold(0.0, f32::max)
}

pub fn fetch_geospace() -> Result<MagMap, String> {
    let now = Utc::now();
    let list = realtime::get_text(&format!("{SWPC}{GEOSPACE_LIST}"), 1 << 20)?;
    let (url, run, valid) =
        nearest_geospace(&list, now).ok_or("no Geospace picture is listed")?;
    if (valid - now).num_hours().abs() >= 3 {
        return Err(format!(
            "the newest Geospace picture is for {} UT",
            valid.format("%d %b %H:%M")
        ));
    }
    let png = realtime::get_bytes(&format!("{SWPC}{url}"), 4 << 20)?;
    let grid = decode_geospace(&png)?;
    Ok(MagMap {
        max: largest(&grid),
        grid,
        valid,
        source: format!("model run from {} UT", run.format("%H:%M")),
    })
}

// ---------------------------------------------------------------- SECS geoelectric

/// Which of SWPC's two geoelectric maps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Efield {
    /// US and Canada, layered-earth conductivity.
    OneD,
    /// Contiguous US, measured 3-D impedances.
    ThreeD,
}

impl Efield {
    fn folder(self) -> &'static str {
        match self {
            Efield::OneD => "/json/lists/rgeojson/US-Canada-1D/",
            Efield::ThreeD => "/json/lists/rgeojson/InterMagEarthScope/",
        }
    }
}

/// The newest file in a folder listing and its time, from names like
/// `20261219T223230-14-Efield-US-Canada.json`.
pub fn newest_efield(listing: &str) -> Option<(String, DateTime<Utc>)> {
    listing
        .split("href=\"")
        .skip(1)
        .filter_map(|part| {
            let name = part.split('"').next()?;
            if !name.ends_with(".json") || !name.contains("-Efield-") {
                return None;
            }
            let t = NaiveDateTime::parse_from_str(name.get(..15)?, "%Y%m%dT%H%M%S").ok()?;
            Some((name.to_owned(), t.and_utc()))
        })
        .max_by_key(|(_, t)| *t)
}

/// Field strength √(Ex² + Ey²) in mV/km on the file's 0.5° grid, set into
/// a whole circle of longitude so everywhere outside the map is empty.
pub fn decode_efield(json: &str) -> Result<LatLonGrid, String> {
    const STEP: f64 = 0.5;
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("geoelectric map: {e}"))?;
    let feats = v
        .get("features")
        .and_then(|f| f.as_array())
        .ok_or("geoelectric map: no features")?;
    let mut pts: Vec<(f64, f64, f32)> = Vec::with_capacity(feats.len());
    for f in feats {
        let c = f.pointer("/geometry/coordinates").and_then(|c| c.as_array());
        let (Some(lon), Some(lat)) = (
            c.and_then(|c| c.first()).and_then(|x| x.as_f64()),
            c.and_then(|c| c.get(1)).and_then(|x| x.as_f64()),
        ) else {
            continue;
        };
        let e = |k: &str| f.pointer(&format!("/properties/{k}")).and_then(|x| x.as_f64());
        if let (Some(ex), Some(ey)) = (e("Ex"), e("Ey")) {
            if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
                pts.push((lat, lon, ex.hypot(ey) as f32));
            }
        }
    }
    if pts.len() < 100 {
        return Err(format!("geoelectric map: only {} points", pts.len()));
    }
    let lat_lo = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let lat_hi = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let nlat = ((lat_hi - lat_lo) / STEP).round() as usize + 1;
    let nlon = (360.0 / STEP) as usize;
    let mut values = vec![f32::NAN; nlat * nlon];
    for (lat, lon, e) in pts {
        let j = ((lat - lat_lo) / STEP).round() as usize;
        let i = (((lon + 180.0) / STEP).round() as usize) % nlon;
        if j < nlat {
            values[j * nlon + i] = e;
        }
    }
    Ok(LatLonGrid {
        nlat,
        nlon,
        lat0: lat_lo,
        dlat: STEP,
        lon0: -180.0,
        dlon: STEP,
        values,
    })
}

pub fn fetch_efield(which: Efield) -> Result<MagMap, String> {
    let folder = format!("{SWPC}{}", which.folder());
    let listing = realtime::get_text(&folder, 4 << 20)?;
    let (name, valid) = newest_efield(&listing).ok_or("no geoelectric map is listed")?;
    if (Utc::now() - valid).num_hours().abs() >= 3 {
        return Err(format!(
            "the newest geoelectric map is for {} UT",
            valid.format("%d %b %H:%M")
        ));
    }
    let json = realtime::get_text(&format!("{folder}{name}"), 16 << 20)?;
    let grid = decode_efield(&json)?;
    let points = grid.values.iter().filter(|v| v.is_finite()).count();
    Ok(MagMap {
        max: largest(&grid),
        grid,
        valid,
        source: format!("{points} grid points"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_geospace_picture_back_into_nanotesla() {
        // SWPC's picture for 2026-12-19 23:19 UT: quiet, with up to about
        // 100 nT over Arctic Canada and 200 nT and more around Antarctica.
        let png = std::fs::read("tests/data/geospace-global.png").unwrap();
        let g = decode_geospace(&png).unwrap();
        assert_eq!(g.sample(0.0, 0.0), 10.0, "quiet equator: lowest step");
        assert_eq!(g.sample(35.0, -100.0), 10.0, "quiet land reads as sea does");
        let arctic = g.sample(75.0, -100.0);
        assert!((50.0..=130.0).contains(&arctic), "Arctic Canada {arctic}");
        let south = g.sample(-80.0, 60.0);
        assert!((120.0..=260.0).contains(&south), "Antarctic coast {south}");
        assert!(g.values.iter().filter(|v| v.is_finite()).count() > 16_000);
        assert!(largest(&g) < 300.0);
        // Scale colours, washed-over land, and things that are not the scale.
        assert_eq!(pixel_nt(209, 236, 244), Some(10.0));
        assert_eq!(pixel_nt(198, 223, 231), Some(10.0));
        assert_eq!(pixel_nt(254, 209, 130), Some(170.0));
        assert_eq!(pixel_nt(165, 0, 38), Some(410.0));
        assert_eq!(pixel_nt(0, 0, 0), None);
        assert_eq!(pixel_nt(90, 90, 90), None);
    }

    #[test]
    fn picks_the_geospace_picture_nearest_to_now() {
        let list = r#"[
            {"url": "/images/animations/geospace/global/Global_20261219T1447_20261219T192600.png", "time_tag": "2026-12-19T19:26:00Z"},
            {"url": "/images/animations/geospace/global/Global_20261219T2103_20261219T224500.png", "time_tag": "2026-12-19T22:45:00Z"},
            {"url": "/images/animations/geospace/global/Global_20261219T2103_20261219T231900.png", "time_tag": "2026-12-19T23:19:00Z"}
        ]"#;
        let now = "2026-12-19T22:50:00Z".parse().unwrap();
        let (url, run, valid) = nearest_geospace(list, now).unwrap();
        assert!(url.ends_with("_20261219T224500.png"));
        assert_eq!(run.to_rfc3339(), "2026-12-19T21:03:00+00:00");
        assert_eq!(valid.to_rfc3339(), "2026-12-19T22:45:00+00:00");
    }

    #[test]
    fn reads_the_geoelectric_field_strength() {
        let mut feats = Vec::new();
        for j in 0..20 {
            for i in 0..20 {
                let (lat, lon) = (30.0 + 0.5 * j as f64, -100.0 + 0.5 * i as f64);
                let (ex, ey) = if j == 4 && i == 6 { (30.0, -40.0) } else { (0.6, 0.8) };
                feats.push(format!(
                    r#"{{"type":"Feature","geometry":{{"type":"Point","coordinates":[{lon},{lat}]}},"properties":{{"Ex":{ex},"Ey":{ey},"quality_flag":5}}}}"#
                ));
            }
        }
        let json = format!(r#"{{"type":"FeatureCollection","features":[{}]}}"#, feats.join(","));
        let g = decode_efield(&json).unwrap();
        assert!((g.sample(32.0, -97.0) - 50.0).abs() < 1e-3);
        assert!((g.sample(35.0, -95.0) - 1.0).abs() < 1e-3);
        assert!(g.sample(35.0, 10.0).is_nan(), "empty outside the map");
        assert!(g.sample(60.0, -95.0).is_nan());
        let listing = r#"<a href="20261219T223130-14-Efield-US-Canada.json">x</a>
            <a href="20261219T223230-14-Efield-US-Canada.json">x</a> <a href="../">up</a>"#;
        let (name, t) = newest_efield(listing).unwrap();
        assert_eq!(name, "20261219T223230-14-Efield-US-Canada.json");
        assert_eq!(t.to_rfc3339(), "2026-12-19T22:32:30+00:00");
    }

    /// Live check; `cargo test -- --ignored geomag_live --nocapture`.
    #[test]
    #[ignore]
    fn geomag_live() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let g = fetch_geospace().unwrap();
        println!("Geospace: valid {} ({}), max {} nT", g.valid, g.source, g.max);
        for w in [Efield::OneD, Efield::ThreeD] {
            let e = fetch_efield(w).unwrap();
            println!("{w:?}: valid {} ({}), max {:.1} mV/km", e.valid, e.source, e.max);
        }
    }
}
