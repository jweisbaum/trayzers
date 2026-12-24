//! SWPC's own WAM-IPE anomaly maps, read back out of its picture.
//!
//! The WAM-IPE data files on NOMADS hold TEC, NmF2 and hmF2 only. The TEC
//! and MUF anomalies SWPC shows are published solely as a four-panel PNG
//! (TEC, MUF, TEC anomaly, MUF anomaly) every ten minutes of model time
//! under `services.swpc.noaa.gov/images/animations/wam-ipe/`. This module
//! picks the picture valid nearest to now and turns the two anomaly panels
//! back into numbers by inverting their blue-white-red colour scale.
//!
//! What that costs: the picture is drawn in 19 colour steps, so values come
//! back to the nearest step (about 3.2 TECU or 2.6 MHz); anything beyond the
//! end of the scale reads as the end of the scale; and the scale ends
//! (±30 TECU, ±25 MHz) and the panel positions are taken as SWPC draws them
//! today, checked only by the picture's size and the panel frames. SWPC
//! does not say on the picture what the anomaly is measured against.

use crate::realtime::{self, LatLonGrid};
use chrono::{DateTime, NaiveDateTime, Utc};

pub const BASE: &str = "https://services.swpc.noaa.gov/images/animations/wam-ipe/";

/// Folders tried in turn: the real-time run, then the newest and the
/// previous forecast run.
const FOLDERS: [(&str, &str); 3] = [
    ("wrs_ionosphere/", "real-time run"),
    ("wfs_ionosphere_new/", "forecast run"),
    ("wfs_ionosphere_old/", "previous forecast run"),
];

/// Ends of the colour scales SWPC draws the anomaly panels with.
pub const TEC_FULL: f32 = 30.0;
pub const MUF_FULL: f32 = 25.0;

/// The picture's size and the frames (x0, x1, y0, y1) of its two anomaly
/// panels, which span 180° W to 180° E and 90° N to 90° S.
const SIZE: (u32, u32) = (1600, 900);
const TEC_FRAME: (u32, u32, u32, u32) = (96, 671, 516, 803);
const MUF_FRAME: (u32, u32, u32, u32) = (867, 1442, 516, 803);

pub struct WamAnomaly {
    /// TEC anomaly, TECU.
    pub tec: LatLonGrid,
    /// MUF anomaly, MHz.
    pub muf: LatLonGrid,
    pub valid: DateTime<Utc>,
    pub init: DateTime<Utc>,
    /// Which run the picture is from.
    pub run: &'static str,
}

/// (initialisation, valid time) from a picture's file name,
/// `WRS_IPE05_GLOBAL_TEC-MUF-TEC-MUF_20261218T1500_20261218T1800.png`.
pub fn parse_name(name: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let stem = name.strip_suffix(".png")?;
    if !stem.contains("_IPE05_GLOBAL_TEC-MUF-TEC-MUF_") {
        return None;
    }
    let mut parts = stem.rsplit('_');
    let time = |s: &str| {
        NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M")
            .ok()
            .map(|t| t.and_utc())
    };
    let valid = time(parts.next()?)?;
    let init = time(parts.next()?)?;
    Some((init, valid))
}

/// The picture in a folder listing valid nearest to `now`.
pub fn nearest(listing: &str, now: DateTime<Utc>) -> Option<(String, DateTime<Utc>, DateTime<Utc>)> {
    let mut best: Option<(String, DateTime<Utc>, DateTime<Utc>)> = None;
    for part in listing.split("href=\"").skip(1) {
        let Some(name) = part.split('"').next() else {
            continue;
        };
        let Some((init, valid)) = parse_name(name) else {
            continue;
        };
        let off = (valid - now).num_seconds().abs();
        if best
            .as_ref()
            .is_none_or(|b| off < (b.2 - now).num_seconds().abs())
        {
            best = Some((name.to_owned(), init, valid));
        }
    }
    best
}

/// The value a pixel of an anomaly panel stands for, as a fraction of the
/// scale's end (−1 to 1); None for a pixel that is not on the scale (a
/// frame, a dark line). The scale is white at zero, losing green and blue
/// towards red and red and green towards blue; the grey night shading
/// darkens all three channels alike, so the ratios used here see through it.
pub fn pixel_fraction(r: u8, g: u8, b: u8) -> Option<f32> {
    let (r, g, b) = (r as f32, g as f32, b as f32);
    if r.max(g).max(b) < 90.0 {
        return None;
    }
    if (r - g).abs() <= 6.0 && (g - b).abs() <= 6.0 {
        return Some(0.0);
    }
    if r > b {
        ((g - b).abs() <= 12.0).then(|| (1.0 - 0.5 * (g + b) / r).clamp(0.0, 1.0))
    } else {
        ((r - g).abs() <= 12.0).then(|| -(1.0 - 0.5 * (r + g) / b).clamp(0.0, 1.0))
    }
}

/// One anomaly panel as a 2° grid: each cell the median of its pixels.
fn panel_grid(
    img: &image::RgbImage,
    frame: (u32, u32, u32, u32),
    full: f32,
) -> Result<LatLonGrid, String> {
    let (x0, x1, y0, y1) = frame;
    let dark = |x: u32, y: u32| img.get_pixel(x, y).0.iter().map(|c| *c as u32).sum::<u32>() < 150;
    // Outside the frame is the dark page, inside it the light map.
    let ym = (y0 + y1) / 2;
    if !dark(x0 - 8, ym) || !dark(x1 + 8, ym) || dark(x0 + 6, y0 + 6) || dark(x1 - 6, y1 - 6) {
        return Err("the anomaly panels are not where they used to be".into());
    }
    let (nlat, nlon) = (90usize, 180usize);
    let (w, h) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let mut values = vec![f32::NAN; nlat * nlon];
    let mut cell: Vec<f32> = Vec::new();
    for j in 0..nlat {
        // Row j covers latitudes −90 + 2j to −88 + 2j; y grows southwards.
        let ya = y0 as f64 + (178.0 - 2.0 * j as f64) / 180.0 * h;
        let yb = ya + 2.0 / 180.0 * h;
        for i in 0..nlon {
            let xa = x0 as f64 + 2.0 * i as f64 / 360.0 * w;
            let xb = xa + 2.0 / 360.0 * w;
            cell.clear();
            for y in (ya.ceil() as u32).max(y0 + 1)..=(yb.floor() as u32).min(y1 - 1) {
                for x in (xa.ceil() as u32).max(x0 + 1)..=(xb.floor() as u32).min(x1 - 1) {
                    let p = img.get_pixel(x, y).0;
                    if let Some(t) = pixel_fraction(p[0], p[1], p[2]) {
                        cell.push(t);
                    }
                }
            }
            if !cell.is_empty() {
                cell.sort_by(|a, b| a.total_cmp(b));
                values[j * nlon + i] = cell[cell.len() / 2] * full;
            }
        }
    }
    let read = values.iter().filter(|v| v.is_finite()).count();
    if read < nlat * nlon * 8 / 10 {
        return Err(format!(
            "only {read} of {} cells of an anomaly panel could be read",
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

/// Both anomaly grids from the picture's bytes.
pub fn decode(png: &[u8]) -> Result<(LatLonGrid, LatLonGrid), String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| format!("WAM-IPE picture: {e}"))?
        .to_rgb8();
    if img.dimensions() != SIZE {
        return Err(format!(
            "WAM-IPE picture is {}×{}, not the {}×{} this reader knows",
            img.width(),
            img.height(),
            SIZE.0,
            SIZE.1
        ));
    }
    Ok((
        panel_grid(&img, TEC_FRAME, TEC_FULL)?,
        panel_grid(&img, MUF_FRAME, MUF_FULL)?,
    ))
}

fn base() -> String {
    crate::identity::var("SWPC_WAMIPE_URL").unwrap_or_else(|_| BASE.to_owned())
}

/// Download and read the picture valid nearest to now.
pub fn fetch() -> Result<WamAnomaly, String> {
    let now = Utc::now();
    let base = base();
    let mut best: Option<(String, DateTime<Utc>, DateTime<Utc>, &'static str)> = None;
    let mut last_err = None;
    for (folder, run) in FOLDERS {
        let url = format!("{base}{folder}");
        match realtime::get_text_timeout(&url, 4 << 20, std::time::Duration::from_secs(30)) {
            Ok(listing) => {
                if let Some((name, init, valid)) = nearest(&listing, now) {
                    let off = (valid - now).num_seconds().abs();
                    if best
                        .as_ref()
                        .is_none_or(|b| off < (b.2 - now).num_seconds().abs())
                    {
                        best = Some((format!("{url}{name}"), init, valid, run));
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
        // A picture within a quarter of an hour is as near as they come.
        if best
            .as_ref()
            .is_some_and(|b| (b.2 - now).num_minutes().abs() <= 15)
        {
            break;
        }
    }
    let (url, init, valid, run) = best.ok_or_else(|| {
        last_err.unwrap_or_else(|| "no WAM-IPE anomaly picture is listed".to_owned())
    })?;
    let png = realtime::get_bytes(&url, 4 << 20)?;
    let (tec, muf) = decode(&png)?;
    Ok(WamAnomaly {
        tec,
        muf,
        valid,
        init,
        run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M")
            .unwrap()
            .and_utc()
    }

    #[test]
    fn names_give_their_times_and_the_nearest_is_picked() {
        let (init, valid) =
            parse_name("WRS_IPE05_GLOBAL_TEC-MUF-TEC-MUF_20261218T1500_20261218T1800.png").unwrap();
        assert_eq!((init, valid), (t("20261218T1500"), t("20261218T1800")));
        assert!(parse_name("latest.png").is_none());
        assert!(parse_name("WRS_WAM05_GLOBAL_DEN400-ON2-DEN400_20261218T1500_20261218T1750.png").is_none());
        let listing = r#"<a href="latest.png">x</a>
            <a href="WRS_IPE05_GLOBAL_TEC-MUF-TEC-MUF_20261218T1500_20261218T1740.png">a</a>
            <a href="WRS_IPE05_GLOBAL_TEC-MUF-TEC-MUF_20261218T1500_20261218T1750.png">b</a>
            <a href="WRS_IPE05_GLOBAL_TEC-MUF-TEC-MUF_20261218T1500_20261218T1800.png">c</a>"#;
        let hit = nearest(listing, t("20261218T1752")).unwrap();
        assert_eq!(hit.2, t("20261218T1750"));
        assert!(nearest("nothing here", t("20261218T1752")).is_none());
    }

    #[test]
    fn scale_colours_read_back_as_their_values() {
        // The scale's own steps, as sampled from SWPC's colour bar.
        assert_eq!(pixel_fraction(255, 254, 254), Some(0.0));
        let step = |r, g, b| pixel_fraction(r, g, b).unwrap() * TEC_FULL;
        assert!((step(255, 228, 228) - 3.16).abs() < 0.1);
        assert!((step(255, 120, 120) - 15.8).abs() < 0.2);
        assert!((step(255, 12, 12) - 28.4).abs() < 0.3);
        assert!((step(228, 228, 255) + 3.16).abs() < 0.1);
        assert!((step(12, 12, 255) + 28.4).abs() < 0.3);
        assert_eq!(step(255, 0, 0), TEC_FULL);
        assert_eq!(step(0, 0, 255), -TEC_FULL);
        // Night shading (all channels × 0.8) leaves the value alone.
        assert!((step(204, 96, 96) - step(255, 120, 120)).abs() < 0.1);
        assert_eq!(pixel_fraction(204, 204, 204), Some(0.0));
        // The page, and colours off the scale, are not read.
        assert_eq!(pixel_fraction(26, 26, 26), None);
        assert_eq!(pixel_fraction(255, 200, 40), None);
        assert_eq!(pixel_fraction(40, 200, 255), None);
    }

    /// `TRAYZERS_TEST_PNG=picture.png cargo test -- --ignored real_picture --nocapture`
    #[test]
    #[ignore]
    fn real_picture_reads() {
        let png = std::fs::read(crate::identity::var("TEST_PNG").unwrap()).unwrap();
        let (tec, muf) = decode(&png).unwrap();
        for (name, g) in [("tec", &tec), ("muf", &muf)] {
            let mut v: Vec<f32> = g.values.iter().copied().filter(|x| x.is_finite()).collect();
            v.sort_by(|a, b| a.total_cmp(b));
            println!(
                "{name}: {} cells, min {:.1} p10 {:.1} median {:.1} p90 {:.1} max {:.1}",
                v.len(),
                v[0],
                v[v.len() / 10],
                v[v.len() / 2],
                v[v.len() * 9 / 10],
                v[v.len() - 1]
            );
        }
        for (lat, lon) in [(25.0, -10.0), (-10.0, -5.0), (5.0, -110.0), (30.0, 60.0), (-60.0, 150.0)] {
            println!("{lat} {lon}: tec {:+.1} muf {:+.1}", tec.sample(lat, lon), muf.sample(lat, lon));
        }
    }

    #[test]
    fn a_drawn_panel_reads_back_on_the_right_cells() {
        let mut img = image::RgbImage::from_pixel(SIZE.0, SIZE.1, image::Rgb([26, 26, 26]));
        for frame in [TEC_FRAME, MUF_FRAME] {
            let (x0, x1, y0, y1) = frame;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    // Red over the north-east quarter, blue over the south-west.
                    let east = x > (x0 + x1) / 2;
                    let north = y < (y0 + y1) / 2;
                    let c = match (east, north) {
                        (true, true) => [255, 120, 120],
                        (false, false) => [120, 120, 255],
                        _ => [255, 254, 254],
                    };
                    img.put_pixel(x, y, image::Rgb(c));
                }
            }
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (tec, muf) = decode(&png).unwrap();
        assert!((tec.sample(40.0, 90.0) - 15.9).abs() < 0.2);
        assert!((tec.sample(-40.0, -90.0) + 15.9).abs() < 0.2);
        assert_eq!(tec.sample(40.0, -90.0), 0.0);
        assert!((muf.sample(40.0, 90.0) - 13.2).abs() < 0.2);
        // A picture of another size is refused.
        let small = image::RgbImage::new(800, 450);
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(small)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(decode(&png).is_err());
    }
}
