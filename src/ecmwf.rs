//! Soil moisture from ECMWF's open data: the IFS deterministic forecast on
//! its 0.25° grid, top soil layer (0 to 7 cm), volumetric water content.
//!
//! The run used is the latest one published whose forecast steps reach the
//! current time, and of it the step valid at or just before now. Only the
//! one field is downloaded (a byte range of the step's GRIB file, found
//! through its index). The field is GRIB2 with CCSDS packing, decoded here.

use crate::realtime::{self, LatLonGrid};
use chrono::{DateTime, Duration as ChronoDuration, TimeZone, Timelike, Utc};
use std::sync::{Arc, Mutex};

pub struct SoilMoisture {
    /// m³ of water per m³ of soil; NaN where the model has no soil (sea).
    pub grid: Arc<LatLonGrid>,
    pub init: DateTime<Utc>,
    pub step_h: u32,
}

impl SoilMoisture {
    pub fn valid(&self) -> DateTime<Utc> {
        self.init + ChronoDuration::hours(self.step_h as i64)
    }

    /// For the status line under the layer.
    pub fn stamp(&self) -> String {
        format!(
            "run {} UTC +{} h, valid {} UTC",
            self.init.format("%-d %b %H"),
            self.step_h,
            self.valid().format("%-d %b %H:%M")
        )
    }

    /// Volumetric water content of the soil at a point, if there is soil.
    pub fn at(&self, lat: f64, lon: f64) -> Option<f64> {
        let v = self.grid.sample(lat as f32, lon as f32);
        (v.is_finite() && v > 0.0).then_some(v as f64)
    }
}

/// The field already decoded, so that a poll that finds the same run and
/// step downloads nothing.
#[derive(Default)]
pub struct Cache(Mutex<Option<Held>>);

/// (run, step) and its field.
type Held = ((DateTime<Utc>, u32), Arc<LatLonGrid>);

/// The runs to try, newest first, each with the step valid at or just
/// before `now`. Runs start every six hours; steps are three hours apart.
pub fn candidates(now: DateTime<Utc>) -> Vec<(DateTime<Utc>, u32)> {
    let day = now.date_naive();
    let latest = Utc
        .from_utc_datetime(&day.and_hms_opt(now.hour() / 6 * 6, 0, 0).unwrap());
    (0..8)
        .map(|k| {
            let init = latest - ChronoDuration::hours(6 * k);
            let step = ((now - init).num_hours().max(0) / 3 * 3) as u32;
            (init, step)
        })
        // The 06 and 18 UTC runs stop at 90 hours, the others at 144.
        .filter(|(init, step)| *step <= if init.hour() % 12 == 0 { 144 } else { 90 })
        .collect()
}

fn file_url(init: DateTime<Utc>, step: u32, stream: &str, ext: &str) -> String {
    format!(
        "https://data.ecmwf.int/forecasts/{d}/{h}z/ifs/0p25/{stream}/{d}{h}0000-{step}h-{stream}-fc.{ext}",
        d = init.format("%Y%m%d"),
        h = init.format("%H"),
    )
}

/// Byte range of the top-layer soil moisture field in a step's index (one
/// JSON object per line).
pub fn find_in_index(index: &str) -> Option<(u64, u64)> {
    index.lines().find_map(|line| {
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        let is = |k: &str, want: &str| v.get(k).and_then(|x| x.as_str()) == Some(want);
        if !(is("param", "vsw") && is("levelist", "1")) {
            return None;
        }
        let offset = v.get("_offset")?.as_u64()?;
        let length = v.get("_length")?.as_u64()?;
        (length > 0).then(|| (offset, offset + length - 1))
    })
}

pub fn fetch(cache: &Cache) -> Result<SoilMoisture, String> {
    let now = Utc::now();
    let mut last_err = String::from("no ECMWF run found");
    for (init, step) in candidates(now) {
        if let Some((key, grid)) = &*cache.0.lock().unwrap() {
            if *key == (init, step) {
                return Ok(SoilMoisture {
                    grid: Arc::clone(grid),
                    init,
                    step_h: step,
                });
            }
        }
        // The 06 and 18 UTC runs have gone under either stream name.
        for stream in ["oper", "scda"] {
            let index = match realtime::get_text_timeout(
                &file_url(init, step, stream, "index"),
                4 << 20,
                std::time::Duration::from_secs(30),
            ) {
                Ok(t) => t,
                Err(e) => {
                    // Not published yet (or not under this name): try on.
                    last_err = e;
                    continue;
                }
            };
            let range = find_in_index(&index)
                .ok_or("ECMWF index has no top-layer soil moisture (vsw, level 1)")?;
            let (mut parts, _) =
                realtime::get_ranges(&file_url(init, step, stream, "grib2"), &[range], 16 << 20)?;
            let bytes = parts.pop().ok_or("ECMWF: empty answer")?;
            let mut grid = decode_grib2(&bytes)?;
            // The model has no soil under the sea: nothing to show there.
            for v in &mut grid.values {
                if v.is_nan() || *v <= 0.0005 {
                    *v = f32::NAN;
                }
            }
            let grid = Arc::new(grid);
            *cache.0.lock().unwrap() = Some(((init, step), Arc::clone(&grid)));
            log::info!(
                "ECMWF soil moisture: run {} +{step} h ({} bytes)",
                init.format("%Y-%m-%d %H UTC"),
                bytes.len()
            );
            return Ok(SoilMoisture {
                grid,
                init,
                step_h: step,
            });
        }
    }
    Err(last_err)
}

// ------------------------------------------------------------------ GRIB2

fn be(b: &[u8], at: usize, n: usize) -> Result<u64, String> {
    let s = b.get(at..at + n).ok_or("GRIB: message cut short")?;
    Ok(s.iter().fold(0u64, |a, x| a << 8 | *x as u64))
}

/// GRIB's sign-and-magnitude integers.
fn be_signed(b: &[u8], at: usize, n: usize) -> Result<i64, String> {
    let v = be(b, at, n)?;
    let sign = 1u64 << (n * 8 - 1);
    Ok(if v & sign != 0 {
        -((v & (sign - 1)) as i64)
    } else {
        v as i64
    })
}

/// One GRIB2 message with a regular latitude/longitude grid, packed simply
/// (template 5.0) or with CCSDS (5.42), as a grid of ascending latitude.
pub fn decode_grib2(b: &[u8]) -> Result<LatLonGrid, String> {
    if b.get(..4) != Some(b"GRIB") || b.get(7) != Some(&2) {
        return Err("not a GRIB edition 2 message".into());
    }
    let mut p = 16;
    // (ni, nj, la1, lo1, la2, di, dj, scan)
    let mut geom: Option<(usize, usize, f64, f64, f64, f64, u8)> = None;
    // (template, R, E, D, bits, [ccsds flags, block, rsi])
    let mut pack: Option<(u16, f64, i32, i32, u32, [u32; 3])> = None;
    let mut bitmap: Option<&[u8]> = None;
    let mut data: Option<&[u8]> = None;
    while p + 5 <= b.len() && &b[p..p + 4] != b"7777" {
        let len = be(b, p, 4)? as usize;
        let s = b.get(p..p + len).ok_or("GRIB: section cut short")?;
        if len < 5 {
            return Err("GRIB: bad section length".into());
        }
        match s[4] {
            3 => {
                if be(s, 12, 2)? != 0 {
                    return Err("GRIB: not a regular latitude/longitude grid".into());
                }
                let deg = |at: usize| Ok::<f64, String>(be_signed(s, at, 4)? as f64 * 1e-6);
                let (ni, nj) = (be(s, 30, 4)? as usize, be(s, 34, 4)? as usize);
                let scan = *s.get(71).ok_or("GRIB: grid section cut short")?;
                geom = Some((ni, nj, deg(46)?, deg(50)?, deg(55)?, deg(63)?, scan));
            }
            5 => {
                let template = be(s, 9, 2)? as u16;
                let r = f32::from_bits(be(s, 11, 4)? as u32) as f64;
                let e = be_signed(s, 15, 2)? as i32;
                let d = be_signed(s, 17, 2)? as i32;
                let bits = be(s, 19, 1)? as u32;
                let extra = match template {
                    0 => [0; 3],
                    42 => [be(s, 21, 1)? as u32, be(s, 22, 1)? as u32, be(s, 23, 2)? as u32],
                    t => return Err(format!("GRIB: packing template 5.{t} is not supported")),
                };
                pack = Some((template, r, e, d, bits, extra));
            }
            6 => match s[5] {
                255 => {}
                0 => bitmap = Some(&s[6..]),
                _ => return Err("GRIB: predefined bitmaps are not supported".into()),
            },
            7 => data = Some(&s[5..]),
            _ => {}
        }
        p += len;
    }
    let (ni, nj, la1, lo1, la2, di, scan) = geom.ok_or("GRIB: no grid section")?;
    let (template, r, e, d, bits, extra) = pack.ok_or("GRIB: no packing section")?;
    let data = data.ok_or("GRIB: no data section")?;
    let n = ni.checked_mul(nj).filter(|n| (1..=20_000_000).contains(n)).ok_or("GRIB: bad grid size")?;
    if scan & 0b0011_0000 != 0 {
        return Err("GRIB: column-wise scanning is not supported".into());
    }
    let present = |k: usize| bitmap.is_none_or(|m| m.get(k / 8).is_some_and(|x| x >> (7 - k % 8) & 1 == 1));
    let packed_n = (0..n).filter(|k| present(*k)).count();
    let raw: Vec<u32> = if bits == 0 {
        vec![0; packed_n]
    } else if bits > 24 {
        return Err("GRIB: more than 24 bits per value".into());
    } else if template == 42 {
        aec_decode(data, bits, extra[1], extra[2], extra[0], packed_n)?
    } else {
        let mut reader = Bits::new(data);
        (0..packed_n).map(|_| reader.take(bits)).collect::<Result<_, _>>()?
    };
    let scale = 2f64.powi(e) / 10f64.powi(d);
    let offset = r / 10f64.powi(d);
    let mut it = raw.into_iter();
    let field: Vec<f32> = (0..n)
        .map(|k| match present(k).then(|| it.next()).flatten() {
            Some(x) => (offset + x as f64 * scale) as f32,
            None => f32::NAN,
        })
        .collect();
    // Into rows of ascending latitude, each running east from lon0.
    let west_to_east = scan & 0x80 == 0;
    let south_to_north = scan & 0x40 != 0;
    let dlat = if nj > 1 { (la2 - la1).abs() / (nj - 1) as f64 } else { 1.0 };
    let dlon = if di > 0.0 { di } else { 360.0 / ni as f64 };
    let mut values = vec![f32::NAN; n];
    for j in 0..nj {
        let row = if south_to_north { j } else { nj - 1 - j };
        for i in 0..ni {
            let col = if west_to_east { i } else { ni - 1 - i };
            values[row * ni + col] = field[j * ni + i];
        }
    }
    Ok(LatLonGrid {
        nlat: nj,
        nlon: ni,
        lat0: la1.min(la2),
        dlat,
        lon0: if west_to_east { lo1 } else { lo1 - dlon * (ni - 1) as f64 },
        dlon,
        values,
    })
}

/// Reads bits, most significant first.
struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, pos: 0 }
    }

    fn take(&mut self, n: u32) -> Result<u32, String> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.b.get(self.pos / 8).ok_or("packed data cut short")?;
            v = v << 1 | (byte >> (7 - self.pos % 8) & 1) as u32;
            self.pos += 1;
        }
        Ok(v)
    }

    /// A fundamental sequence: the number of zero bits before a one.
    fn unary(&mut self) -> Result<u32, String> {
        let mut n = 0;
        while self.take(1)? == 0 {
            n += 1;
            if n > 1 << 24 {
                return Err("packed data: runaway code".into());
            }
        }
        Ok(n)
    }
}

/// Decoder for the CCSDS 121.0-B adaptive entropy coder ("AEC", "szip") as
/// GRIB2 uses it: `n` unsigned samples of `bits` bits, in blocks of `block`
/// samples, with a reference sample every `rsi` blocks.
pub fn aec_decode(
    data: &[u8],
    bits: u32,
    block: u32,
    rsi: u32,
    flags: u32,
    n: usize,
) -> Result<Vec<u32>, String> {
    const PREPROCESS: u32 = 8;
    const SIGNED: u32 = 1;
    const RESTRICTED: u32 = 16;
    const PAD_RSI: u32 = 32;
    if !(1..=32).contains(&bits) || block == 0 || rsi == 0 {
        return Err("CCSDS: bad parameters".into());
    }
    if flags & SIGNED != 0 {
        return Err("CCSDS: signed samples are not supported".into());
    }
    let pp = flags & PREPROCESS != 0;
    let id_len = if flags & RESTRICTED != 0 && bits <= 4 {
        if bits <= 2 { 1 } else { 2 }
    } else if bits > 16 {
        5
    } else if bits > 8 {
        4
    } else {
        3
    };
    let uncompressed = (1u32 << id_len) - 1;
    let (block, rsi) = (block as usize, rsi as usize);
    let xmax: u64 = (1u64 << bits) - 1;
    let mut r = Bits::new(data);
    let mut out: Vec<u32> = Vec::with_capacity(n + rsi * block);
    while out.len() < n {
        // One reference sample interval.
        let start = out.len();
        let mut blocks = 0;
        while blocks < rsi && out.len() < n {
            let reference = pp && blocks == 0;
            let id = r.take(id_len)?;
            let rest = block - reference as usize;
            if id == uncompressed {
                for _ in 0..block {
                    out.push(r.take(bits)?);
                }
                blocks += 1;
            } else if id == 0 {
                let second = r.take(1)? == 1;
                if reference {
                    out.push(r.take(bits)?);
                }
                if second {
                    // Second extension: one code for each pair of samples.
                    let mut i = reference as usize;
                    while i < block {
                        let m = r.unary()?;
                        if m > 90 {
                            return Err("CCSDS: bad second-extension code".into());
                        }
                        // m = a(a+1)/2 + second of the pair, a = their sum.
                        let mut a = 0u32;
                        while (a + 1) * (a + 2) / 2 <= m {
                            a += 1;
                        }
                        let d1 = m - a * (a + 1) / 2;
                        if i.is_multiple_of(2) {
                            out.push(a - d1);
                            i += 1;
                        }
                        out.push(d1);
                        i += 1;
                    }
                    blocks += 1;
                } else {
                    // A run of all-zero blocks.
                    let mut zeros = r.unary()? as usize + 1;
                    if zeros == 5 {
                        // To the end of the segment of 64 blocks, or of the interval.
                        zeros = (rsi - blocks).min(64 - blocks % 64);
                    } else if zeros > 5 {
                        zeros -= 1;
                    }
                    let zeros = zeros.min(rsi - blocks);
                    out.resize(out.len() + zeros * block - reference as usize, 0);
                    blocks += zeros;
                }
            } else {
                // Split samples: the high parts as unary codes, then the
                // low k bits of each.
                let k = id - 1;
                if reference {
                    out.push(r.take(bits)?);
                }
                let at = out.len();
                for _ in 0..rest {
                    out.push(r.unary()? << k);
                }
                if k > 0 {
                    for v in &mut out[at..] {
                        *v |= r.take(k)?;
                    }
                }
                blocks += 1;
            }
        }
        if pp {
            // Undo the preprocessor: each sample was coded as its mapped
            // difference from the one before.
            let med = xmax / 2 + 1;
            let mut x = out[start] as u64;
            for v in &mut out[start + 1..] {
                let d = *v as u64;
                let half = (d >> 1) + (d & 1);
                let mask = if x & med != 0 { xmax } else { 0 };
                if half <= (mask ^ x) {
                    x = if d & 1 == 1 { x - half } else { x + half };
                } else {
                    x = mask ^ d;
                }
                *v = x as u32;
            }
        }
        if flags & PAD_RSI != 0 {
            r.pos = r.pos.div_ceil(8) * 8;
        }
    }
    out.truncate(n);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes bits, most significant first.
    #[derive(Default)]
    struct W(Vec<u8>, usize);
    impl W {
        fn put(&mut self, v: u32, n: u32) {
            for i in (0..n).rev() {
                if self.1.is_multiple_of(8) {
                    self.0.push(0);
                }
                let last = self.0.len() - 1;
                self.0[last] |= ((v >> i & 1) as u8) << (7 - self.1 % 8);
                self.1 += 1;
            }
        }
        fn unary(&mut self, v: u32) {
            self.put(0, v);
            self.put(1, 1);
        }
    }

    #[test]
    fn ccsds_blocks_of_every_kind_decode() {
        // 8-bit samples, blocks of 8, 4 blocks per interval, preprocessed.
        // Interval 1: a split block (k = 1) with the reference, a zero
        // block, a second-extension block, an uncompressed block.
        let mut w = W::default();
        w.put(2, 3); // k = 1
        w.put(100, 8); // reference
        let mapped = [2u32, 1, 4, 3, 0, 5, 2]; // +1 -1 +2 -2 0 -3 +1
        for d in mapped {
            w.unary(d >> 1);
        }
        for d in mapped {
            w.put(d & 1, 1);
        }
        w.put(0, 3);
        w.put(0, 1); // zero blocks
        w.unary(0); // one of them
        w.put(0, 3);
        w.put(1, 1); // second extension: pairs (0,1) (1,0) (0,0) (2,1)
        for (a, b) in [(0u32, 1u32), (1, 0), (0, 0), (2, 1)] {
            let s = a + b;
            w.unary(s * (s + 1) / 2 + b);
        }
        w.put(7, 3); // uncompressed
        for d in [0u32, 2, 0, 1, 0, 0, 4, 3] {
            w.put(d, 8);
        }
        let got = aec_decode(&w.0, 8, 8, 4, 8, 32).unwrap();
        let mut want = vec![100u32];
        let mut x = 100i64;
        let deltas = [1, -1, 2, -2, 0, -3, 1]
            .into_iter()
            .chain([0; 8])
            .chain([0, -1, -1, 0, 0, 0, 1, -1])
            .chain([0, 1, 0, -1, 0, 0, 2, -2]);
        for d in deltas {
            x += d;
            want.push(x as u32);
        }
        assert_eq!(got, want);
    }

    #[test]
    fn the_run_and_step_cover_the_current_time() {
        let now = Utc.with_ymd_and_hms(2026, 12, 19, 1, 30, 0).unwrap();
        let c = candidates(now);
        // The 00 UTC run of the day first (step 0), then 18 UTC the day before.
        assert_eq!(c[0], (Utc.with_ymd_and_hms(2026, 12, 19, 0, 0, 0).unwrap(), 0));
        assert_eq!(c[1], (Utc.with_ymd_and_hms(2026, 12, 18, 18, 0, 0).unwrap(), 6));
        assert_eq!(c[2].1, 12);
        for (init, step) in &c {
            let valid = *init + ChronoDuration::hours(*step as i64);
            assert!(valid <= now && now - valid < ChronoDuration::hours(3));
        }
    }

    #[test]
    fn the_index_gives_the_top_layer_field() {
        let index = concat!(
            r#"{"param": "sot", "levelist": "1", "levtype": "sol", "_offset": 0, "_length": 10}"#, "\n",
            r#"{"param": "vsw", "levelist": "2", "levtype": "sol", "_offset": 10, "_length": 10}"#, "\n",
            r#"{"param": "vsw", "levelist": "1", "levtype": "sol", "_offset": 897299, "_length": 315353}"#, "\n",
        );
        assert_eq!(find_in_index(index), Some((897299, 897299 + 315353 - 1)));
        assert_eq!(find_in_index("{}"), None);
    }

    /// A real field from ECMWF, when one has been saved next to the tests
    /// (`cargo test -- --ignored` with ECMWF_VSW_GRIB set to its path).
    #[test]
    #[ignore]
    fn a_real_field_decodes() {
        let path = std::env::var("ECMWF_VSW_GRIB").expect("ECMWF_VSW_GRIB");
        let g = decode_grib2(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!((g.nlon, g.nlat), (1440, 721));
        assert!((g.lat0 + 90.0).abs() < 1e-6 && (g.dlon - 0.25).abs() < 1e-9);
        let (lo, hi) = g.values.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
        println!("range {lo} to {hi}; Sahara {}, Amazon {}, mid-Atlantic {}, Germany {}",
            g.sample(23.0, 10.0), g.sample(-3.0, -62.0), g.sample(30.0, -40.0), g.sample(51.0, 10.0));
        assert!(lo >= 0.0 && hi <= 1.0);
        // Dry desert, wet rain forest, no soil at sea.
        assert!(g.sample(23.0, 10.0) < 0.15);
        assert!(g.sample(-3.0, -62.0) > 0.25);
        assert!(g.sample(30.0, -40.0) < 0.001);
    }
}
