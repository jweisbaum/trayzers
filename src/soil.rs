//! Ground under a location: how its conductivity σ (S/m) and relative
//! permittivity εr are chosen, and the SoilGrids lookup.
//!
//! A location's *soil conductivity mode* is one of:
//! - **Ignore**: the location says nothing; antennas keep their models' ground.
//! - **Defaults**: one of the usual ground classes (salt water … very poor).
//! - **Specified**: σ and εr typed in.
//! - **Dataset**: ITU-R P.832 or SoilGrids 250 m.
//!
//! ITU-R P.832 (World Atlas of Ground Conductivities) is published only as
//! printed maps, so there is nothing to download: the conductivity read off
//! the atlas is picked from the atlas's standard values and paired with the
//! permittivity ITU-R P.368 uses for that ground.
//!
//! SoilGrids (ISRIC, 250 m grid) has no conductivity layer. Its point query
//! gives the soil's volumetric water content and texture; the permittivity is
//! estimated from the water content with Topp's equation and the conductivity
//! is the one ITU-R P.368 pairs with that permittivity. It is an estimate for
//! typically moist soil, not a measurement.

use crate::geo::LatLon;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The usual ground classes of antenna modelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoilClass {
    SaltWater,
    FreshWater,
    VeryGood,
    Good,
    Average,
    Poor,
    VeryPoor,
}

impl SoilClass {
    pub const ALL: [SoilClass; 7] = [
        SoilClass::SaltWater,
        SoilClass::FreshWater,
        SoilClass::VeryGood,
        SoilClass::Good,
        SoilClass::Average,
        SoilClass::Poor,
        SoilClass::VeryPoor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SoilClass::SaltWater => "Salt water",
            SoilClass::FreshWater => "Fresh water",
            SoilClass::VeryGood => "Very good",
            SoilClass::Good => "Good",
            SoilClass::Average => "Average",
            SoilClass::Poor => "Poor",
            SoilClass::VeryPoor => "Very poor",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            SoilClass::SaltWater => "sea water",
            SoilClass::FreshWater => "lakes and rivers",
            SoilClass::VeryGood => "rich, wet farmland",
            SoilClass::Good => "rich soil, low hills",
            SoilClass::Average => "pastoral, medium hills, heavy clay",
            SoilClass::Poor => "sandy or rocky ground",
            SoilClass::VeryPoor => "cities, industrial areas, dry rock",
        }
    }

    /// (σ in S/m, εr).
    pub fn values(self) -> (f64, f64) {
        match self {
            SoilClass::SaltWater => (5.0, 80.0),
            SoilClass::FreshWater => (0.001, 80.0),
            SoilClass::VeryGood => (0.03, 20.0),
            SoilClass::Good => (0.01, 14.0),
            SoilClass::Average => (0.005, 13.0),
            SoilClass::Poor => (0.002, 13.0),
            SoilClass::VeryPoor => (0.001, 5.0),
        }
    }

    fn key(self) -> &'static str {
        match self {
            SoilClass::SaltWater => "salt_water",
            SoilClass::FreshWater => "fresh_water",
            SoilClass::VeryGood => "very_good",
            SoilClass::Good => "good",
            SoilClass::Average => "average",
            SoilClass::Poor => "poor",
            SoilClass::VeryPoor => "very_poor",
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == k)
    }
}

/// The standard conductivities of the ITU-R P.832 atlas, each with the
/// permittivity ITU-R P.368 uses for that ground: (label, σ S/m, εr).
pub const P832_VALUES: [(&str, f64, f64); 9] = [
    ("5 S/m (sea water)", 5.0, 70.0),
    ("30 mS/m", 0.03, 40.0),
    ("10 mS/m", 0.01, 30.0),
    ("3 mS/m", 0.003, 22.0),
    ("1 mS/m", 0.001, 15.0),
    ("0.3 mS/m", 0.0003, 7.0),
    ("0.1 mS/m", 0.0001, 3.0),
    ("0.03 mS/m", 0.00003, 3.0),
    ("0.01 mS/m", 0.00001, 3.0),
];

/// Where the atlas can be read.
pub const P832_URL: &str = "https://www.itu.int/rec/R-REC-P.832/en";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dataset {
    ItuP832,
    SoilGrids,
}

impl Dataset {
    pub const ALL: [Dataset; 2] = [Dataset::ItuP832, Dataset::SoilGrids];

    pub fn label(self) -> &'static str {
        match self {
            Dataset::ItuP832 => "ITU-R P.832",
            Dataset::SoilGrids => "SoilGrids 250 m",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ignore,
    Defaults,
    Specified,
    Dataset,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Ignore, Mode::Defaults, Mode::Specified, Mode::Dataset];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Ignore => "Ignore",
            Mode::Defaults => "Defaults",
            Mode::Specified => "Specified",
            Mode::Dataset => "Dataset",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Mode::Ignore => "ignore",
            Mode::Defaults => "defaults",
            Mode::Specified => "specified",
            Mode::Dataset => "dataset",
        }
    }
}

/// What SoilGrids returned for a point and the ground estimated from it.
#[derive(Clone, Debug, PartialEq)]
pub struct SoilGridsEstimate {
    /// The point that was looked up.
    pub at: LatLon,
    pub sigma: f64,
    pub eps_r: f64,
    /// Volumetric water content used (fraction), and texture (percent),
    /// averaged over the top metre.
    pub water: f64,
    pub clay_pct: f64,
    pub sand_pct: f64,
    pub fetched_at: String,
}

/// A location's soil setting. The choices of every mode are kept, so
/// switching mode and back loses nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Soil {
    pub mode: Mode,
    pub class: SoilClass,
    /// Specified values.
    pub sigma: f64,
    pub eps_r: f64,
    pub dataset: Dataset,
    /// Index into [`P832_VALUES`].
    pub p832: usize,
    pub soilgrids: Option<SoilGridsEstimate>,
}

impl Default for Soil {
    fn default() -> Self {
        Self {
            mode: Mode::Ignore,
            class: SoilClass::Average,
            sigma: 0.005,
            eps_r: 13.0,
            dataset: Dataset::SoilGrids,
            p832: 3,
            soilgrids: None,
        }
    }
}

impl Soil {
    /// The SoilGrids estimate, if it was looked up for `center`.
    pub fn soilgrids_for(&self, center: LatLon) -> Option<&SoilGridsEstimate> {
        self.soilgrids.as_ref().filter(|e| {
            (e.at.lat - center.lat).abs() < 2e-3 && (e.at.lon - center.lon).abs() < 2e-3
        })
    }

    /// Ground of a location at `center` as (εr, σ S/m); None when the mode
    /// is Ignore or the chosen dataset has no value yet.
    pub fn ground(&self, center: LatLon) -> Option<(f64, f64)> {
        match self.mode {
            Mode::Ignore => None,
            Mode::Defaults => {
                let (sigma, eps_r) = self.class.values();
                Some((eps_r, sigma))
            }
            Mode::Specified => Some((self.eps_r.max(1.0), self.sigma.max(0.0))),
            Mode::Dataset => match self.dataset {
                Dataset::ItuP832 => {
                    let (_, sigma, eps_r) = P832_VALUES[self.p832.min(P832_VALUES.len() - 1)];
                    Some((eps_r, sigma))
                }
                Dataset::SoilGrids => self.soilgrids_for(center).map(|e| (e.eps_r, e.sigma)),
            },
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "mode": self.mode.key(),
            "class": self.class.key(),
            "sigma": self.sigma,
            "eps_r": self.eps_r,
            "dataset": match self.dataset {
                Dataset::ItuP832 => "p832",
                Dataset::SoilGrids => "soilgrids",
            },
            "p832": self.p832,
            "soilgrids": self.soilgrids.as_ref().map(|e| json!({
                "lat": e.at.lat,
                "lon": e.at.lon,
                "sigma": e.sigma,
                "eps_r": e.eps_r,
                "water": e.water,
                "clay_pct": e.clay_pct,
                "sand_pct": e.sand_pct,
                "fetched_at": e.fetched_at,
            })),
        })
    }

    /// Missing or unknown fields fall back to the defaults (mode Ignore).
    pub fn from_json(v: Option<&Value>) -> Self {
        let mut s = Self::default();
        let Some(v) = v else {
            return s;
        };
        let text = |k: &str| v.get(k).and_then(Value::as_str);
        let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
        if let Some(m) = text("mode").and_then(|k| Mode::ALL.into_iter().find(|m| m.key() == k)) {
            s.mode = m;
        }
        if let Some(c) = text("class").and_then(SoilClass::from_key) {
            s.class = c;
        }
        if let Some(x) = num("sigma") {
            s.sigma = x.max(0.0);
        }
        if let Some(x) = num("eps_r") {
            s.eps_r = x.max(1.0);
        }
        if text("dataset") == Some("p832") {
            s.dataset = Dataset::ItuP832;
        }
        if let Some(i) = v.get("p832").and_then(Value::as_u64) {
            s.p832 = (i as usize).min(P832_VALUES.len() - 1);
        }
        s.soilgrids = v.get("soilgrids").and_then(|e| {
            let n = |k: &str| e.get(k).and_then(Value::as_f64);
            Some(SoilGridsEstimate {
                at: LatLon::new(n("lat")?, n("lon")?),
                sigma: n("sigma")?,
                eps_r: n("eps_r")?,
                water: n("water").unwrap_or(0.0),
                clay_pct: n("clay_pct").unwrap_or(0.0),
                sand_pct: n("sand_pct").unwrap_or(0.0),
                fetched_at: e
                    .get("fetched_at")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        });
        s
    }
}

/// "εr 13, σ 5 mS/m".
pub fn ground_label(eps_r: f64, sigma: f64) -> String {
    let s = if sigma >= 1.0 {
        format!("{sigma:.3} S/m")
    } else {
        format!("{:.3} mS/m", sigma * 1000.0)
    };
    // Trim trailing zeros of the number.
    let (num, unit) = s.split_once(' ').unwrap_or((&s, ""));
    let num = num.trim_end_matches('0').trim_end_matches('.');
    format!("εr {}, σ {num} {unit}", (eps_r * 10.0).round() / 10.0)
}

/// Topp's equation: relative permittivity of soil from its volumetric water
/// content (fraction, 0 to about 0.55).
pub fn topp_permittivity(water: f64) -> f64 {
    let t = water.clamp(0.0, 0.55);
    3.03 + 9.3 * t + 146.0 * t * t - 76.7 * t * t * t
}

/// Conductivity ITU-R P.368 pairs with a ground of permittivity `eps_r`,
/// interpolated between its ground types (very dry εr 3 … land εr 40).
pub fn p368_conductivity(eps_r: f64) -> f64 {
    const PAIRS: [(f64, f64); 6] = [
        (3.0, 1e-4),
        (7.0, 3e-4),
        (15.0, 1e-3),
        (22.0, 3e-3),
        (30.0, 1e-2),
        (40.0, 3e-2),
    ];
    let e = eps_r.clamp(PAIRS[0].0, PAIRS[PAIRS.len() - 1].0);
    for w in PAIRS.windows(2) {
        let ((e0, s0), (e1, s1)) = (w[0], w[1]);
        if e <= e1 {
            let f = (e - e0) / (e1 - e0);
            return 10f64.powf(s0.log10() + f * (s1.log10() - s0.log10()));
        }
    }
    PAIRS[PAIRS.len() - 1].1
}

/// `x` rounded to `digits` significant figures.
fn round_sig(x: f64, digits: i32) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let scale = 10f64.powi(digits - 1 - x.log10().floor() as i32);
    (x * scale).round() / scale
}

/// Depth layers asked of SoilGrids: the top metre.
const DEPTHS: [&str; 5] = ["0-5cm", "5-15cm", "15-30cm", "30-60cm", "60-100cm"];

/// The SoilGrids point-query URL for `p`. The point is rounded to 0.001°
/// (about 100 m, finer than the 250 m grid).
pub fn soilgrids_url(p: LatLon) -> String {
    let mut url = format!(
        "https://rest.isric.org/soilgrids/v2.0/properties/query?lon={:.3}&lat={:.3}",
        p.lon, p.lat
    );
    for prop in ["clay", "sand", "wv0033", "wv1500"] {
        url.push_str("&property=");
        url.push_str(prop);
    }
    for d in DEPTHS {
        url.push_str("&depth=");
        url.push_str(d);
    }
    url.push_str("&value=mean");
    url
}

/// Thickness-weighted mean of one property over the top metre, in the
/// property's target units; None when SoilGrids has no value there.
fn layer_mean(v: &Value, name: &str) -> Option<f64> {
    let layer = v
        .pointer("/properties/layers")?
        .as_array()?
        .iter()
        .find(|l| l.get("name").and_then(Value::as_str) == Some(name))?;
    let d_factor = layer
        .pointer("/unit_measure/d_factor")
        .and_then(Value::as_f64)
        .filter(|d| *d > 0.0)?;
    let (mut sum, mut weight) = (0.0, 0.0);
    for d in layer.get("depths")?.as_array()? {
        let Some(mean) = d.pointer("/values/mean").and_then(Value::as_f64) else {
            continue;
        };
        let top = d.pointer("/range/top_depth").and_then(Value::as_f64)?;
        let bottom = d.pointer("/range/bottom_depth").and_then(Value::as_f64)?;
        let w = (bottom - top).max(0.0);
        sum += mean / d_factor * w;
        weight += w;
    }
    (weight > 0.0).then(|| sum / weight)
}

/// Turn a SoilGrids point-query response into a ground estimate for `at`.
pub fn estimate_from_soilgrids(text: &str, at: LatLon) -> Result<SoilGridsEstimate, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("SoilGrids reply is not JSON: {e}"))?;
    let none = || {
        "SoilGrids has no soil data at this point (water, ice, bare rock or a built-up area)."
            .to_string()
    };
    // Water content: 10⁻² cm³/cm³ at field capacity (33 kPa) and at the
    // wilting point (1500 kPa); the soil is taken to sit midway.
    let fc = layer_mean(&v, "wv0033").ok_or_else(none)?;
    let wp = layer_mean(&v, "wv1500").ok_or_else(none)?;
    let water = ((fc + wp) / 2.0 / 100.0).clamp(0.0, 0.6);
    let eps_r = topp_permittivity(water);
    Ok(SoilGridsEstimate {
        at,
        sigma: round_sig(p368_conductivity(eps_r), 3),
        eps_r: (eps_r * 10.0).round() / 10.0,
        water,
        clay_pct: layer_mean(&v, "clay").unwrap_or(0.0),
        sand_pct: layer_mean(&v, "sand").unwrap_or(0.0),
        fetched_at: crate::antenna::store::now_rfc3339(),
    })
}

fn estimate_to_json(e: &SoilGridsEstimate) -> Value {
    json!({
        "sigma": e.sigma,
        "eps_r": e.eps_r,
        "water": e.water,
        "clay_pct": e.clay_pct,
        "sand_pct": e.sand_pct,
        "fetched_at": e.fetched_at,
    })
}

/// An estimate kept for the cell `at` is in, as one for `at`.
fn estimate_from_json(v: &Value, at: LatLon) -> Option<SoilGridsEstimate> {
    let f = |k: &str| v.get(k).and_then(Value::as_f64);
    Some(SoilGridsEstimate {
        at,
        sigma: f("sigma")?,
        eps_r: f("eps_r")?,
        water: f("water")?,
        clay_pct: f("clay_pct")?,
        sand_pct: f("sand_pct")?,
        fetched_at: v.get("fetched_at")?.as_str()?.to_owned(),
    })
}

pub fn fetch_soilgrids(at: LatLon) -> Result<SoilGridsEstimate, String> {
    let text = crate::realtime::get_text_timeout(
        &soilgrids_url(at),
        4 * 1024 * 1024,
        Duration::from_secs(60),
    )
    .map_err(|e| format!("SoilGrids request failed: {e}"))?;
    estimate_from_soilgrids(&text, at)
}

#[derive(Clone)]
enum FetchState {
    Running,
    Done(Result<SoilGridsEstimate, String>),
}

/// Background SoilGrids lookups, one per location id; the app drains the
/// finished ones each frame.
#[derive(Clone, Default)]
pub struct SoilFetch {
    jobs: Arc<Mutex<HashMap<String, FetchState>>>,
}

impl SoilFetch {
    /// Look up `at` for location `id` unless that is already under way.
    pub fn start(&self, id: &str, at: LatLon, on_done: impl Fn() + Send + 'static) {
        self.start_with(id, at, true, on_done);
    }

    /// As [`Self::start`]; `cached` false asks SoilGrids even when the
    /// answer for this place is in the cache.
    pub fn start_with(&self, id: &str, at: LatLon, cached: bool, on_done: impl Fn() + Send + 'static) {
        {
            let mut jobs = self.jobs.lock().unwrap();
            if matches!(jobs.get(id), Some(FetchState::Running)) {
                return;
            }
            jobs.insert(id.to_string(), FetchState::Running);
        }
        let jobs = Arc::clone(&self.jobs);
        let id = id.to_string();
        std::thread::Builder::new()
            .name("soilgrids".into())
            .spawn(move || {
                let label = format!("SoilGrids · {:.4}, {:.4}", at.lat, at.lon);
                let result = crate::priority::run(label, || {
                    let kept = cached
                        .then(|| crate::cache::place_json(at, "soilgrids.json"))
                        .flatten()
                        .and_then(|v| estimate_from_json(&v, at));
                    match kept {
                        Some(e) => Ok(e),
                        None => {
                            let r = fetch_soilgrids(at);
                            if let Ok(e) = &r {
                                crate::cache::put_place_json(at, "soilgrids.json", &estimate_to_json(e));
                            }
                            r
                        }
                    }
                });
                if let Err(e) = &result {
                    log::warn!("soil: {e}");
                }
                jobs.lock().unwrap().insert(id, FetchState::Done(result));
                on_done();
            })
            .expect("spawn soil lookup thread");
    }

    pub fn is_running(&self, id: &str) -> bool {
        matches!(self.jobs.lock().unwrap().get(id), Some(FetchState::Running))
    }

    pub fn running_count(&self) -> usize {
        self.jobs
            .lock()
            .unwrap()
            .values()
            .filter(|s| matches!(s, FetchState::Running))
            .count()
    }

    /// Remove and return every finished lookup as (location id, result).
    pub fn take_finished(&self) -> Vec<(String, Result<SoilGridsEstimate, String>)> {
        let mut jobs = self.jobs.lock().unwrap();
        let done: Vec<String> = jobs
            .iter()
            .filter(|(_, s)| matches!(s, FetchState::Done(_)))
            .map(|(id, _)| id.clone())
            .collect();
        done.into_iter()
            .filter_map(|id| match jobs.remove(&id) {
                Some(FetchState::Done(r)) => Some((id, r)),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_resolve_to_the_expected_ground() {
        let at = LatLon::new(40.0, -95.0);
        let mut s = Soil::default();
        assert_eq!(s.ground(at), None);
        s.mode = Mode::Defaults;
        assert_eq!(s.ground(at), Some((13.0, 0.005)));
        s.class = SoilClass::SaltWater;
        assert_eq!(s.ground(at), Some((80.0, 5.0)));
        s.mode = Mode::Specified;
        s.sigma = 0.02;
        s.eps_r = 17.0;
        assert_eq!(s.ground(at), Some((17.0, 0.02)));
        s.mode = Mode::Dataset;
        s.dataset = Dataset::ItuP832;
        s.p832 = 2;
        assert_eq!(s.ground(at), Some((30.0, 0.01)));
        // SoilGrids has nothing until it is fetched, and only for this point.
        s.dataset = Dataset::SoilGrids;
        assert_eq!(s.ground(at), None);
        s.soilgrids = Some(SoilGridsEstimate {
            at,
            sigma: 0.002,
            eps_r: 18.0,
            water: 0.3,
            clay_pct: 30.0,
            sand_pct: 20.0,
            fetched_at: String::new(),
        });
        assert_eq!(s.ground(at), Some((18.0, 0.002)));
        assert_eq!(s.ground(LatLon::new(41.0, -95.0)), None);
        // Everything survives a save and load.
        assert_eq!(Soil::from_json(Some(&s.to_json())), s);
        assert_eq!(Soil::from_json(None), Soil::default());
    }

    #[test]
    fn every_class_has_plausible_values() {
        for c in SoilClass::ALL {
            let (sigma, eps_r) = c.values();
            assert!(sigma > 0.0 && (1.0..=81.0).contains(&eps_r), "{c:?}");
            assert_eq!(SoilClass::from_key(c.key()), Some(c));
        }
    }

    #[test]
    fn permittivity_and_conductivity_rise_with_water() {
        // Dry soil is near 3, saturated loam in the 20s to 30s.
        assert!((topp_permittivity(0.0) - 3.03).abs() < 1e-9);
        assert!((topp_permittivity(0.25) - 13.28).abs() < 0.05);
        assert!(topp_permittivity(0.45) > 28.0);
        let mut last = 0.0;
        for k in 0..=11 {
            let s = p368_conductivity(topp_permittivity(k as f64 * 0.05));
            assert!(s >= last);
            last = s;
        }
        assert!((p368_conductivity(15.0) - 1e-3).abs() < 1e-9);
        assert!((p368_conductivity(100.0) - 3e-2).abs() < 1e-9);
        assert!((p368_conductivity(1.0) - 1e-4).abs() < 1e-12);
    }

    #[test]
    fn soilgrids_reply_is_averaged_over_depth() {
        let layer = |name: &str, d: f64, a: f64, b: f64| {
            json!({
                "name": name,
                "unit_measure": { "d_factor": d },
                "depths": [
                    { "range": { "top_depth": 0, "bottom_depth": 5 }, "values": { "mean": a } },
                    { "range": { "top_depth": 5, "bottom_depth": 15 }, "values": { "mean": b } },
                ],
            })
        };
        let reply = json!({ "properties": { "layers": [
            layer("clay", 10.0, 300.0, 360.0),
            layer("sand", 10.0, 100.0, 100.0),
            layer("wv0033", 10.0, 360.0, 360.0),
            layer("wv1500", 10.0, 180.0, 180.0),
        ]}});
        let at = LatLon::new(40.0, -95.0);
        let e = estimate_from_soilgrids(&reply.to_string(), at).unwrap();
        assert!((e.water - 0.27).abs() < 1e-9);
        assert!((e.clay_pct - 34.0).abs() < 1e-9);
        assert!((e.sand_pct - 10.0).abs() < 1e-9);
        assert!((e.eps_r - 14.7).abs() < 0.11);
        assert!(e.sigma > 8e-4 && e.sigma < 1.1e-3);
        // A point with no values (open water) is an error, not a zero.
        let empty = json!({ "properties": { "layers": [
            { "name": "wv0033", "unit_measure": { "d_factor": 10 },
              "depths": [{ "range": { "top_depth": 0, "bottom_depth": 5 }, "values": { "mean": null } }] },
        ]}});
        assert!(estimate_from_soilgrids(&empty.to_string(), at).is_err());
        assert!(soilgrids_url(LatLon::new(40.12345, -95.98765)).contains("lon=-95.988&lat=40.123"));
    }

    /// Asks the live SoilGrids service; run with `--ignored`.
    #[test]
    #[ignore]
    fn soilgrids_live_lookup() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let e = fetch_soilgrids(LatLon::new(40.0, -95.0)).unwrap();
        println!("{e:?}");
        assert!((3.0..=40.0).contains(&e.eps_r));
        assert!(e.sigma > 5e-5 && e.sigma < 0.05);
        assert!(e.clay_pct > 1.0 && e.water > 0.05);
    }

    #[test]
    fn ground_labels_read_naturally() {
        assert_eq!(ground_label(13.0, 0.005), "εr 13, σ 5 mS/m");
        assert_eq!(ground_label(80.0, 5.0), "εr 80, σ 5 S/m");
        assert_eq!(ground_label(14.7, 0.00096), "εr 14.7, σ 0.96 mS/m");
    }
}
