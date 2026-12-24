//! IONEX global ionosphere maps (IGS, CODE, UPC, JPL, …): decompression of the
//! `.gz` and Unix-compress `.Z` containers they ship in, the IONEX 1.x text
//! parser, and the feed that keeps the latest map set loaded.
//!
//! The default source is UPC-IonSAT's rapid 15-minute GIM
//! (`https://chapman.upc.es/tomion/rapid/uqrg.latest.Z`), which trails real
//! time by one to two days; the maps for the same UT of that day are the best
//! stand-in for now. Any IONEX URL can be substituted.

use crate::realtime::LatLonGrid;
use std::io::Read;

/// Decompress a `.gz` (DEFLATE) or `.Z` (LZW) payload, or pass plain text through.
pub fn decompress(bytes: &[u8]) -> Result<Vec<u8>, String> {
    match bytes {
        [0x1f, 0x8b, ..] => {
            let mut out = Vec::new();
            flate2::read::MultiGzDecoder::new(bytes)
                .read_to_end(&mut out)
                .map_err(|e| format!("gzip: {e}"))?;
            Ok(out)
        }
        [0x1f, 0x9d, ..] => unlzw(bytes),
        _ => Ok(bytes.to_vec()),
    }
}

/// Unix `compress` (LZW) decoder, after Mark Adler's `unlzw`: variable code
/// width 9..=16 bits, optional block mode with clear code 256, and the
/// padding to whole groups of eight codes that `compress` emits whenever the
/// code width changes.
pub fn unlzw(input: &[u8]) -> Result<Vec<u8>, String> {
    if input.len() < 3 || input[0] != 0x1f || input[1] != 0x9d {
        return Err("not a compress (.Z) stream".into());
    }
    let flags = input[2];
    if flags & 0x60 != 0 {
        return Err("unknown compress flags".into());
    }
    let max_bits = (flags & 0x1f) as u32;
    if !(9..=16).contains(&max_bits) {
        return Err(format!("unsupported compress max bits {max_bits}"));
    }
    let block = flags & 0x80 != 0;
    let mut out = Vec::with_capacity(input.len() * 4);
    if input.len() == 3 {
        return Ok(out);
    }
    let mut prefix = vec![0u16; 65536];
    let mut suffix = vec![0u8; 65536];
    let mut bits: u32 = 9;
    let mut mask: u32 = 0x1ff;
    let mut end: u32 = if block { 256 } else { 255 };
    let mut buf: u32;
    let mut left: u32;
    let mut nxt: usize;
    let mut mark: usize;

    // First code is a literal.
    if input.len() < 5 {
        return Err("compress stream truncated".into());
    }
    buf = input[3] as u32 | ((input[4] as u32) << 8);
    let mut fin = buf & mask;
    let mut prev = fin;
    buf >>= bits;
    left = 16 - bits;
    if prev > 255 {
        return Err("invalid first compress code".into());
    }
    out.push(fin as u8);
    mark = 3;
    nxt = 5;
    let mut stack: Vec<u8> = Vec::with_capacity(65536);

    loop {
        // Widen the code when the table fills, padding to the group boundary.
        if end >= mask && bits < max_bits {
            let rem = (nxt - mark) % bits as usize;
            if rem != 0 {
                let skip = bits as usize - rem;
                if skip > input.len() - nxt {
                    break;
                }
                nxt += skip;
            }
            buf = 0;
            left = 0;
            mark = nxt;
            bits += 1;
            mask = (mask << 1) | 1;
        }
        // Read a code.
        while left < bits {
            if nxt >= input.len() {
                return Ok(out);
            }
            buf |= (input[nxt] as u32) << left;
            nxt += 1;
            left += 8;
        }
        let code = buf & mask;
        buf >>= bits;
        left -= bits;

        if block && code == 256 {
            let rem = (nxt - mark) % bits as usize;
            if rem != 0 {
                let skip = bits as usize - rem;
                if skip > input.len() - nxt {
                    break;
                }
                nxt += skip;
            }
            buf = 0;
            left = 0;
            mark = nxt;
            bits = 9;
            mask = 0x1ff;
            end = 255;
            continue;
        }

        let temp = code;
        let mut code = code;
        stack.clear();
        if code > end {
            // KwKwK: the code being defined right now.
            if code != end + 1 || prev > end {
                return Err("invalid compress code".into());
            }
            stack.push(fin as u8);
            code = prev;
        }
        while code >= 256 {
            stack.push(suffix[code as usize]);
            code = prefix[code as usize] as u32;
        }
        fin = code;
        stack.push(fin as u8);
        if end < mask {
            end += 1;
            prefix[end as usize] = prev as u16;
            suffix[end as usize] = fin as u8;
        }
        prev = temp;
        out.extend(stack.iter().rev());
    }
    Ok(out)
}

/// One IONEX file: a sequence of TEC maps on a common grid.
pub struct IonexMaps {
    /// UNIX seconds of each map.
    pub epochs: Vec<i64>,
    pub maps: Vec<LatLonGrid>,
    /// Shell height, km.
    pub height_km: f64,
    pub description: String,
    pub source: String,
}

impl IonexMaps {
    /// Index of the map whose UT time of day is nearest to `t` (the file may
    /// describe an earlier day).
    pub fn index_for_time_of_day(&self, t: i64) -> Option<usize> {
        if self.epochs.is_empty() {
            return None;
        }
        let tod = t.rem_euclid(86_400);
        let dist = |e: i64| {
            let d = (e.rem_euclid(86_400) - tod).abs();
            d.min(86_400 - d)
        };
        (0..self.epochs.len()).min_by_key(|&i| dist(self.epochs[i]))
    }
}

fn field(line: &str, a: usize, b: usize) -> &str {
    let end = b.min(line.len());
    if a >= end {
        ""
    } else {
        line[a..end].trim()
    }
}

fn parse_epoch(line: &str) -> Option<i64> {
    let f: Vec<i64> = line
        .split_whitespace()
        .take(6)
        .filter_map(|x| x.parse::<f64>().ok())
        .map(|x| x as i64)
        .collect();
    if f.len() < 6 {
        return None;
    }
    let d = chrono::NaiveDate::from_ymd_opt(f[0] as i32, f[1] as u32, f[2] as u32)?;
    let t = d.and_hms_opt(f[3] as u32, f[4] as u32, f[5] as u32)?;
    Some(t.and_utc().timestamp())
}

/// Parse an IONEX 1.x text file (TEC maps only; RMS and height maps are skipped).
pub fn parse(text: &str, source: &str) -> Result<IonexMaps, String> {
    let mut lines = text.lines();
    let (mut lat1, mut lat2, mut dlat) = (f64::NAN, f64::NAN, f64::NAN);
    let (mut lon1, mut lon2, mut dlon) = (f64::NAN, f64::NAN, f64::NAN);
    let mut exponent: i32 = -1;
    let mut height_km = 450.0;
    let mut description = String::new();
    // Header.
    for line in lines.by_ref() {
        let label = field(line, 60, 80);
        match label {
            "LAT1 / LAT2 / DLAT" => {
                let v: Vec<f64> = line[..60]
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if v.len() >= 3 {
                    (lat1, lat2, dlat) = (v[0], v[1], v[2]);
                }
            }
            "LON1 / LON2 / DLON" => {
                let v: Vec<f64> = line[..60]
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if v.len() >= 3 {
                    (lon1, lon2, dlon) = (v[0], v[1], v[2]);
                }
            }
            "HGT1 / HGT2 / DHGT" => {
                if let Some(h) = line[..60]
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<f64>().ok())
                {
                    height_km = h;
                }
            }
            "EXPONENT" => {
                if let Some(e) = line[..60]
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<i32>().ok())
                {
                    exponent = e;
                }
            }
            "DESCRIPTION" => {
                if description.is_empty() {
                    description = field(line, 0, 60).to_owned();
                }
            }
            "END OF HEADER" => break,
            _ => {}
        }
    }
    if !(lat1.is_finite() && lon1.is_finite() && dlat != 0.0 && dlon != 0.0) {
        return Err("IONEX header lacks the grid definition".into());
    }
    let nlat = ((lat2 - lat1) / dlat).round() as usize + 1;
    let nlon = ((lon2 - lon1) / dlon).round() as usize + 1;
    if nlat < 2 || nlon < 2 || nlat > 2000 || nlon > 2000 {
        return Err("IONEX grid size is implausible".into());
    }
    let scale = 10f64.powi(exponent);

    let mut epochs = Vec::new();
    let mut maps = Vec::new();
    let mut in_tec = false;
    let mut epoch: Option<i64> = None;
    let mut values = vec![f32::NAN; nlat * nlon];
    let mut row: Option<usize> = None;
    let mut col = 0usize;
    for line in lines {
        let label = field(line, 60, 80);
        match label {
            "START OF TEC MAP" => {
                in_tec = true;
                epoch = None;
                values = vec![f32::NAN; nlat * nlon];
                row = None;
            }
            "EPOCH OF CURRENT MAP" if in_tec => epoch = parse_epoch(&line[..60.min(line.len())]),
            "LAT/LON1/LON2/DLON/H" if in_tec => {
                // Fixed columns: 2X,5F6.1 → latitude in columns 2..8.
                let lat: f64 = field(line, 2, 8)
                    .parse()
                    .map_err(|_| "bad IONEX row header")?;
                let r = ((lat - lat1) / dlat).round();
                row = (r >= 0.0 && (r as usize) < nlat).then_some(r as usize);
                col = 0;
            }
            "END OF TEC MAP" => {
                if in_tec {
                    // Store with latitude ascending for `LatLonGrid`.
                    let (lat0, step, mut v) = (lat1.min(lat2), dlat.abs(), values.clone());
                    if dlat < 0.0 {
                        let mut flipped = vec![f32::NAN; nlat * nlon];
                        for r in 0..nlat {
                            flipped[(nlat - 1 - r) * nlon..(nlat - r) * nlon]
                                .copy_from_slice(&v[r * nlon..(r + 1) * nlon]);
                        }
                        v = flipped;
                    }
                    let grid = LatLonGrid {
                        nlat,
                        nlon,
                        lat0,
                        dlat: step,
                        lon0: lon1,
                        dlon,
                        values: v,
                    };
                    if let Some(e) = epoch {
                        epochs.push(e);
                        maps.push(grid);
                    }
                }
                in_tec = false;
            }
            "START OF RMS MAP" | "START OF HEIGHT MAP" => in_tec = false,
            // Data lines carry 16 I5 values and fill all 80 columns, so the
            // label field holds digits rather than a keyword.
            _ if in_tec
                && label
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '-' || c == ' ') =>
            {
                if let Some(r) = row {
                    // Values are I5 fields, 16 per line.
                    let body = line.trim_end();
                    let mut i = 0;
                    while i + 5 <= body.len() + 4 && col < nlon {
                        let end = (i + 5).min(body.len());
                        if i >= body.len() {
                            break;
                        }
                        let txt = body[i..end].trim();
                        if txt.is_empty() {
                            break;
                        }
                        let raw: f64 = txt
                            .parse()
                            .map_err(|_| format!("bad IONEX value '{txt}'"))?;
                        values[r * nlon + col] = if raw >= 9999.0 {
                            f32::NAN
                        } else {
                            (raw * scale) as f32
                        };
                        col += 1;
                        i += 5;
                    }
                }
            }
            _ => {}
        }
    }
    if maps.is_empty() {
        return Err("IONEX file holds no TEC maps".into());
    }
    Ok(IonexMaps {
        epochs,
        maps,
        height_km,
        description,
        source: source.to_owned(),
    })
}

/// Download, decompress and parse an IONEX file.
pub fn fetch(url: &str) -> Result<IonexMaps, String> {
    let bytes = crate::realtime::get_bytes(url, 64 << 20)?;
    let text = decompress(&bytes)?;
    let text = String::from_utf8_lossy(&text);
    parse(&text, url)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live check of the UPC map: coverage per column and row, value range.
    #[test]
    #[ignore]
    fn live_map_coverage() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let m = fetch(crate::realtime::GIM_URL).unwrap();
        let now = chrono::Utc::now().timestamp();
        let i = m.index_for_time_of_day(now).unwrap();
        let g = &m.maps[i];
        println!(
            "{} maps, using {} ({}); grid {}x{} lat0 {} dlat {} lon0 {} dlon {}",
            m.maps.len(),
            i,
            m.epochs[i],
            g.nlat,
            g.nlon,
            g.lat0,
            g.dlat,
            g.lon0,
            g.dlon
        );
        let finite = |v: f32| v.is_finite();
        let per_col: Vec<usize> = (0..g.nlon)
            .map(|c| {
                (0..g.nlat)
                    .filter(|&r| finite(g.values[r * g.nlon + c]))
                    .count()
            })
            .collect();
        let per_row: Vec<usize> = (0..g.nlat)
            .map(|r| {
                (0..g.nlon)
                    .filter(|&c| finite(g.values[r * g.nlon + c]))
                    .count()
            })
            .collect();
        println!("finite per column: {:?}", per_col);
        println!("finite per row: {:?}", per_row);
        let vals: Vec<f32> = g.values.iter().copied().filter(|v| v.is_finite()).collect();
        let (mn, mx) = vals
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        println!(
            "finite {} of {}, min {mn} max {mx} mean {}",
            vals.len(),
            g.values.len(),
            vals.iter().sum::<f32>() / vals.len() as f32
        );
        for lon in [-170.0f32, -100.0, -30.0, 0.0, 30.0, 100.0, 170.0] {
            println!("sample lat 0 lon {lon}: {}", g.sample(0.0, lon));
        }
    }

    const SAMPLE: &str = "\
     1.0            IONOSPHERE MAPS     GPS                 IONEX VERSION / TYPE
test                test                12/12/26  000UT     PGM / RUN BY / DATE
Synthetic maps                                              DESCRIPTION
  2026    12    10     0     0     0                        EPOCH OF FIRST MAP
  2026    12    10     2     0     0                        EPOCH OF LAST MAP
  7200                                                      INTERVAL
     2                                                      # OF MAPS IN FILE
  6371.0                                                    BASE RADIUS
     2                                                      MAP DIMENSION
   450.0 450.0   0.0                                        HGT1 / HGT2 / DHGT
    10.0 -10.0 -10.0                                        LAT1 / LAT2 / DLAT
  -180.0 180.0 180.0                                        LON1 / LON2 / DLON
    -1                                                      EXPONENT
                                                            END OF HEADER
     1                                                      START OF TEC MAP
  2026    12    10     0     0     0                        EPOCH OF CURRENT MAP
    10.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
  100  110  120
     0.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
  200  210 9999
   -10.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
  300  310  320
     1                                                      END OF TEC MAP
     1                                                      START OF RMS MAP
  2026    12    10     0     0     0                        EPOCH OF CURRENT MAP
    10.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
    5    5    5
     1                                                      END OF RMS MAP
     2                                                      START OF TEC MAP
  2026    12    10     2     0     0                        EPOCH OF CURRENT MAP
    10.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
   10   11   12
     0.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
   20   21   22
   -10.0-180.0 180.0 180.0 450.0                            LAT/LON1/LON2/DLON/H
   30   31   32
     2                                                      END OF TEC MAP
                                                            END OF FILE
";

    /// Rows wider than one line: 16 I5 values fill all 80 columns, so the
    /// label field holds digits; those lines must still be read as data.
    #[test]
    fn parses_full_width_data_lines() {
        let header = "\
     1.0            IONOSPHERE MAPS     GPS                 IONEX VERSION / TYPE
     1                                                      # OF MAPS IN FILE
     2                                                      MAP DIMENSION
   450.0 450.0   0.0                                        HGT1 / HGT2 / DHGT
     0.0 -20.0 -20.0                                        LAT1 / LAT2 / DLAT
  -180.0 180.0  20.0                                        LON1 / LON2 / DLON
    -1                                                      EXPONENT
                                                            END OF HEADER
     1                                                      START OF TEC MAP
  2026    12    10     0     0     0                        EPOCH OF CURRENT MAP
     0.0-180.0 180.0  20.0 450.0                            LAT/LON1/LON2/DLON/H
";
        let full: String = (0..16).map(|i| format!("{:5}", 100 + i)).collect();
        let short: String = (16..19).map(|i| format!("{:5}", 100 + i)).collect();
        let text = format!("{header}{full}\n{short}\n     1                                                      END OF TEC MAP\n");
        assert_eq!(full.len(), 80);
        let m = parse(&text, "test").unwrap();
        let g = &m.maps[0];
        assert_eq!((g.nlat, g.nlon), (2, 19));
        // Latitude ascending: the 0° row (the only one given) is stored last.
        let got: Vec<f32> = g.values[19..].to_vec();
        let want: Vec<f32> = (0..19).map(|i| (100 + i) as f32 / 10.0).collect();
        assert_eq!(got, want);
        assert!(g.values[..19].iter().all(|v| v.is_nan()));
        assert!((g.sample(0.0, 0.0) - 10.9).abs() < 1e-5); // column 9 is lon 0
    }

    #[test]
    fn parses_synthetic_ionex() {
        let m = parse(SAMPLE, "test").unwrap();
        assert_eq!(m.maps.len(), 2);
        assert_eq!(m.epochs[1] - m.epochs[0], 7200);
        let g = &m.maps[0];
        assert_eq!((g.nlat, g.nlon), (3, 3));
        // Latitude ascending: row 0 is -10°.
        assert_eq!(g.values[0], 30.0);
        assert_eq!(g.values[2 * 3 + 2], 12.0);
        assert!(g.values[5].is_nan()); // 9999
        assert!((g.sample(10.0, -180.0) - 10.0).abs() < 1e-6);
        assert_eq!(
            m.index_for_time_of_day(m.epochs[1] + 86_400 * 2 + 600),
            Some(1)
        );
        assert_eq!(m.height_km, 450.0);
    }

    #[test]
    fn lzw_decodes_streams_from_the_system_compress_tool() {
        // Vectors produced with macOS /usr/bin/compress (block mode, 16-bit codes):
        // the WMM test table (9 KB compressed) and a 48 KB word salad that forces
        // several code-width changes.
        let plain = include_bytes!("../tests/data/wmm2025_test_values.txt");
        let z = include_bytes!("../tests/data/wmm2025_test_values.txt.Z");
        assert_eq!(unlzw(z).unwrap(), plain.to_vec());
        let plain = include_bytes!("../tests/data/lzw_sample.txt");
        let z = include_bytes!("../tests/data/lzw_sample.txt.Z");
        assert_eq!(unlzw(z).unwrap(), plain.to_vec());
        assert!(unlzw(&[0u8, 1, 2]).is_err());
        assert_eq!(decompress(b"plain text").unwrap(), b"plain text".to_vec());
    }
}
