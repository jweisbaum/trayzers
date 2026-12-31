//! The ionosphere models behind the Library's model configs, rewritten in
//! Rust, and the maps they yield.
//!
//! A saved config of a model that is computed here gives a list of
//! gridded outputs ([`outputs`]); [`grids`] evaluates them all over the
//! globe for one time. The models that are not computed say why in
//! [`unavailable`].

pub mod echaim;
pub mod iri;
pub mod nedm;
pub mod nequick;
pub mod sami3;
pub mod wam;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use rayon::prelude::*;

use crate::ccir::{Ccir, ModipGrid};
use crate::geo::LatLon;
use crate::ionoconfig::{IonoConfig, ModelType, Values};
use crate::realtime::LatLonGrid;
use crate::wmm::{Wmm, WmmEpoch};

/// Solar and magnetic conditions for the time of a map.
#[derive(Clone, Debug, PartialEq)]
pub struct Drivers {
    pub time: DateTime<Utc>,
    /// 12-month smoothed sunspot number.
    pub r12: f64,
    pub ig12: f64,
    /// Daily 10.7 cm flux, its 81-day and its 12-month mean, sfu.
    pub f107: f64,
    pub f107_81: f64,
    pub f107_27: Option<f64>,
    /// Time-integrated hourly Dst for E-CHAIM.
    pub dsti: Option<f64>,
    pub f107_365: f64,
    /// Geographic observations, sampled independently at each point.
    pub peaks: crate::ionoconfig::peaks::Peaks,
    pub kp: f64,
    /// Three-hourly ap, oldest first; empty when not known.
    pub ap_3h: Vec<f64>,
}

impl Drivers {
    /// Middling, quiet conditions.
    pub fn quiet(time: DateTime<Utc>) -> Self {
        Self { time, peaks: Default::default(), f107_27: None, dsti: None, r12: 70.0, ig12: 70.0, f107: 120.0, f107_81: 120.0, f107_365: 120.0, kp: 2.0, ap_3h: Vec::new() }
    }
}

/// What the models share: coefficient maps and the magnetic field.
#[derive(Clone)]
#[allow(dead_code)]
pub struct Env {
    pub ccir: Arc<Ccir>,
    pub modip: Arc<ModipGrid>,
    pub wmm: Arc<WmmEpoch>,
}

impl Env {
    /// Built from the embedded coefficients, for a date.
    #[allow(dead_code)]
    pub fn embedded(time: DateTime<Utc>) -> Self {
        let epoch = Wmm::embedded().at(Wmm::decimal_year(time));
        Self { ccir: Arc::new(Ccir::embedded()), modip: Arc::new(ModipGrid::compute(&epoch)), wmm: Arc::new(epoch) }
    }
}

/// One gridded output of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub key: &'static str,
    pub label: String,
    pub unit: &'static str,
    /// The ends of the colour scale.
    pub lo: f32,
    pub hi: f32,
    pub hint: &'static str,
}

impl Output {
    pub fn new(key: &'static str, label: &str, unit: &'static str, lo: f32, hi: f32, hint: &'static str) -> Self {
        Self { key, label: label.to_owned(), unit, lo, hi, hint }
    }

    /// "2 blue to 16 MHz red".
    pub fn legend(&self) -> String {
        let n = |x: f32| if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x}") };
        format!("{} blue to {} {} red", n(self.lo), n(self.hi), self.unit).replace("  ", " ")
    }
}

/// A model made ready for one time and one set of settings.
pub trait Model: Send + Sync {
    /// A value for each output, in the order of [`outputs`]; NaN where
    /// the model gives none.
    fn eval(&self, p: LatLon) -> Vec<f32>;
    /// Electron density at a height, per cubic metre.
    #[allow(dead_code)]
    fn density(&self, p: LatLon, h_km: f64) -> f64;
    /// What it ran on, for the layer's options.
    fn note(&self) -> String;
    /// The D, E, F1 and F2 layers at a place, each from the model's own
    /// peak height and thickness; None where the model gives no layer
    /// there (no F1 at night) or none at all (see [`layer_support`]).
    fn bands(&self, _p: LatLon) -> Bands {
        [None; 4]
    }
}

/// An ionospheric layer as the slice draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    D,
    E,
    F1,
    F2,
}

impl Layer {
    pub fn label(self) -> &'static str {
        match self {
            Layer::D => "D",
            Layer::E => "E",
            Layer::F1 => "F1",
            Layer::F2 => "F2",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// A layer at one place: its peak height, the heights its thickness
/// spans below and above, and its critical frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub hm: f64,
    pub lo: f64,
    pub hi: f64,
    /// MHz.
    pub fo: f64,
}

impl Band {
    /// A height with no thickness, drawn as a line.
    pub fn line(hm: f64, fo: f64) -> Option<Band> {
        hm.is_finite().then_some(Band { hm, lo: hm, hi: hm, fo: if fo.is_finite() { fo } else { 0.0 } })
    }

    /// A band, or None when a number is missing or the span is empty.
    pub fn new(hm: f64, lo: f64, hi: f64, fo: f64) -> Option<Band> {
        let ok = [hm, lo, hi].iter().all(|x| x.is_finite()) && hi > lo && lo <= hm && hm <= hi;
        ok.then_some(Band { hm, lo, hi, fo: if fo.is_finite() { fo } else { 0.0 } })
    }
}

/// D, E, F1 and F2, in that order.
pub type Bands = [Option<Band>; 4];

/// Plasma frequency of a density, m^-3 to MHz.
pub fn plasma_mhz(n: f64) -> f64 {
    (n.max(0.0) / 1.24e10).sqrt()
}

/// A usable total electron density profile for slice plots and raytracing.
pub fn supports_density(c: &IonoConfig) -> bool {
    c.ready() && match c.model {
        ModelType::Iri2026 => crate::ionoconfig::iri_switches(&c.values)[0],
        ModelType::Nedm => false, // Peak maps only.
        _ => true,
    }
}

pub(crate) type DensityColumn<'a> = Box<dyn Fn(LatLon) -> Vec<f64> + Sync + 'a>;

/// Build once per section, then evaluate a whole column (m⁻³) at each point.
/// Keep gaps as NaN. Only the raytracer needs to fill them before solving.
pub(crate) fn density_column<'a>(
    c: &'a IonoConfig,
    drivers: &Drivers,
    env: &Env,
    heights: &'a [f64],
) -> Result<DensityColumn<'a>, String> {
    if !supports_density(c) {
        return Err("This configuration has no available electron density profile.".into());
    }
    match c.model {
        ModelType::NeQuick2 => {
            let m = nequick::Model::new(&nequick::Settings::from_values(&c.values), drivers, env);
            if let Some(why) = &m.refused {
                return Err(format!("NeQuick 2 cannot run because {why}."));
            }
            Ok(Box::new(move |p| {
                let f = m.profile(p);
                heights.iter().map(|&h| f.density(h)).collect()
            }))
        }
        ModelType::Iri2026 => {
            let m = iri::Model::new(&iri::Settings::from_values(&c.values), drivers, env);
            Ok(Box::new(move |p| m.density_profile(p, heights)))
        }
        ModelType::EChaim => {
            let m = echaim::Model::new(&echaim::Settings::from_values(&c.values), drivers, env);
            Ok(Box::new(move |p| match m.profile(p) {
                Some(f) => heights.iter().map(|&h| m.density_at(&f, h)).collect(),
                None => vec![f64::NAN; heights.len()],
            }))
        }
        ModelType::Sami3 => {
            // Snapshot::density converts the stored cm⁻³ to m⁻³.
            let m = c.sami3.as_ref().ok_or("Generate SAMI3 first.")?;
            Ok(Box::new(move |p| heights.iter().map(|&h| m.density(p, h)).collect()))
        }
        ModelType::Archive(_) => wam::wam_column(&c.archive.as_ref().ok_or("Missing archive grid.")?.density, heights),
        ModelType::WamCapture => wam::wam_column(&c.capture.as_ref().ok_or("Missing WAM-IPE capture.")?.density, heights),
        ModelType::Nedm => Err("NEDM does not provide total electron density.".into()),
    }
}

/// Which layers a config describes with both a peak height and a
/// thickness: D, E, F1 and F2, in that order.
pub fn layer_support(model: ModelType, values: &Values) -> [bool; 4] {
    match model {
        ModelType::Iri2026 => iri::layer_support(&iri::Settings::from_values(values)),
        ModelType::NeQuick2 => [false, true, true, true],
        ModelType::EChaim => [false, true, true, true],
        ModelType::Nedm => [false, true, false, false],
        ModelType::Sami3 | ModelType::WamCapture | ModelType::Archive(_) => [false, true, true, true],
    }
}

/// How each model's layer heights and thicknesses are taken, for hints.
pub fn layer_source_hint(model: ModelType) -> &'static str {
    match model {
        ModelType::Archive(_) => "Peaks and layer edges are calculated from the saved electron density at the original altitude levels.",
        ModelType::WamCapture => "Captured WAM-IPE E and F1 peaks and edges from ipe10. F2 spans the ipe05 peak height plus or minus the ipe10 bottomside semi-thickness.",
        ModelType::Sami3 => "Saved SAMI3 profile. E and F bands extend to half density or a valley. Daytime F1 can also end at twice its peak density. Missing coverage leaves gaps.",
        ModelType::Iri2026 => "IRI's own layer regions: D from 11.5 km below to 4.6 km above its peak by day (4 below, 4.5 above at night), E from the top of the D region to the end of the E valley, F1 from the start of the intermediate region to hmF1, F2 from hmF2 − B0 to where the topside falls to 0.24 NmF2 (the level B0 is defined by).",
        ModelType::NeQuick2 => "NeQuick's Epstein layers: each from its peak height minus its bottom thickness to plus its top thickness; the F2 top is the topside thickness H0.",
        ModelType::EChaim => "E-CHAIM's thickness parameters: E at 102 km ± HE, F1 at hmF1 ± HF1, F2 from hmF2 − H0 to hmF2 + HTop. HE and HF1 shape the one bottomside profile; E-CHAIM has no separate E or F1 layer densities, so their shading is the profile's density at the peak height.",
        ModelType::Nedm => "NEDM's E layer: a Chapman layer at 110 km with a 10 km scale height, drawn ± one scale height. NEDM's F2 has a peak height but no thickness that can be computed here.",
    }
}

/// Why a model type yields no maps, if it does not. Every type offered
/// now is computed (NEDM in part); kept for types added before their
/// model is.
pub fn unavailable(model: ModelType) -> Option<&'static str> {
    match model {
        ModelType::NeQuick2 | ModelType::Nedm | ModelType::Iri2026 | ModelType::EChaim | ModelType::Sami3 | ModelType::WamCapture | ModelType::Archive(_) => None,
    }
}

/// The maps a config yields: none for a model that is not computed.
pub fn outputs(model: ModelType, values: &Values) -> Vec<Output> {
    match model {
        ModelType::Archive(_) => {
            let mut layers = sami3::outputs();
            let tec = layers.iter_mut().find(|o| o.key == "tec").unwrap();
            tec.label = "Vertical TEC (saved levels)".into();
            tec.hint = "Integral over the full altitude span of this archived density profile.";
            layers
        }
        ModelType::WamCapture => wam::outputs(),
        ModelType::Sami3 => sami3::outputs(),
        ModelType::NeQuick2 => nequick::outputs(&nequick::Settings::from_values(values)),
        ModelType::Iri2026 => iri::outputs(&iri::Settings::from_values(values)),
        ModelType::EChaim => echaim::outputs(&echaim::Settings::from_values(values)),
        ModelType::Nedm => {
            nedm::app_outputs(&nedm::Model::new(&nedm::settings(values), &Drivers::quiet(DateTime::UNIX_EPOCH)))
        }
    }
}

/// The model of a config, ready for a time.
pub fn build(c: &IonoConfig, d: &Drivers, env: &Env) -> Option<Box<dyn Model>> {
    match c.model {
        ModelType::Archive(_) => Some(Box::new(Arc::clone(c.archive.as_ref()?))),
        ModelType::WamCapture => Some(Box::new(Arc::clone(c.capture.as_ref()?))),
        ModelType::Sami3 if c.ready() => Some(Box::new(Arc::clone(c.sami3.as_ref()?))),
        ModelType::Sami3 => None,
        ModelType::NeQuick2 => Some(Box::new(nequick::Model::new(&nequick::Settings::from_values(&c.values), d, env))),
        ModelType::EChaim => Some(Box::new(echaim::Model::new(&echaim::Settings::from_values(&c.values), d, env))),
        ModelType::Iri2026 => Some(Box::new(iri::Model::new(&iri::Settings::from_values(&c.values), d, env))),
        ModelType::Nedm => Some(Box::new(nedm::Model::new(&nedm::settings(&c.values), d))),
    }
}

/// The grid the maps are evaluated on.
const STEP: f64 = 2.5;
pub(crate) const NLAT: usize = 73;
pub(crate) const NLON: usize = 145;

/// Every output of a config over the globe, in the order of [`outputs`],
/// and the model's note on what it ran on.
pub fn grids(c: &IonoConfig, d: &Drivers, env: &Env) -> Option<(Vec<LatLonGrid>, String)> {
    if let Some(w) = &c.capture {
        return Some((w.maps().into_iter().cloned().collect(), w.note()));
    }
    let model = build(c, d, env)?;
    let n = outputs(c.model, &c.values).len();
    let (ny, nx, y, x, dy, dx) = c.archive.as_ref().map_or((NLAT, NLON, -90., -180., STEP, STEP), |a| {
        let g = &a.density.levels[0];
        (g.nlat, g.nlon, g.lat0, g.lon0, g.dlat, g.dlon)
    });
    let cells: Vec<Vec<f32>> = (0..ny * nx)
        .into_par_iter()
        .map(|i| {
            let p = LatLon::new(y + (i / nx) as f64 * dy, x + (i % nx) as f64 * dx);
            let mut v = model.eval(p);
            v.resize(n, f32::NAN);
            v
        })
        .collect();
    let out = (0..n)
        .map(|k| LatLonGrid {
            nlat: ny,
            nlon: nx,
            lat0: y,
            dlat: dy,
            lon0: x,
            dlon: dx,
            values: cells.iter().map(|v| v[k]).collect(),
        })
        .collect();
    Some((out, model.note()))
}

impl Output {
    /// Blue to red over the output's range.
    pub fn colormap(&self) -> crate::realtime::Colormap {
        crate::realtime::Colormap::Span {
            lo10: (self.lo * 10.0).round() as i16,
            hi10: (self.hi * 10.0).round() as i16,
        }
    }
}

/// A saved config whose model is computed, with the maps it yields.
#[derive(Clone)]
pub struct Entry {
    pub slot: u32,
    pub config: IonoConfig,
    pub outputs: Vec<Output>,
}

/// One map of one config: what the raster picker and the slice list.
/// `slot` stands for the config (its place in a table that only grows
/// while the app runs), `out` for the output, by its place in
/// [`outputs`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
#[serde(from = "SavedLayer", into = "SavedLayer")]
pub struct ModelLayer {
    pub slot: u32,
    pub out: u16,
}

#[derive(Default)]
struct Registry {
    /// Config ids, by slot.
    slots: Vec<String>,
    entries: Vec<Entry>,
}

static REGISTRY: std::sync::RwLock<Option<Registry>> = std::sync::RwLock::new(None);

/// Make the saved configs the ones the layers are listed from. Called
/// whenever they may have changed; does nothing when they have not.
pub fn sync(items: &[IonoConfig]) -> bool {
    let available = |c: &&IonoConfig| c.ready() && unavailable(c.model).is_none();
    {
        let r = REGISTRY.read().expect("registry");
        if let Some(r) = r.as_ref() {
            let live: Vec<&IonoConfig> = items.iter().filter(available).collect();
            if live.len() == r.entries.len() && live.iter().zip(&r.entries).all(|(a, b)| **a == b.config) {
                return false;
            }
        }
    }
    let mut guard = REGISTRY.write().expect("registry");
    let r = guard.get_or_insert_with(Registry::default);
    r.entries.clear();
    for c in items.iter().filter(available) {
        let slot = match r.slots.iter().position(|id| *id == c.id) {
            Some(i) => i,
            None => {
                r.slots.push(c.id.clone());
                r.slots.len() - 1
            }
        } as u32;
        r.entries.push(Entry { slot, config: c.clone(), outputs: outputs(c.model, &c.values) });
    }
    true
}

/// The configs that yield maps, in the Library's order.
pub fn entries() -> Vec<Entry> {
    REGISTRY.read().expect("registry").as_ref().map(|r| r.entries.clone()).unwrap_or_default()
}

/// "Jons model (IRI-2026)": how a config is named wherever its maps are.
pub fn config_label(c: &IonoConfig) -> String {
    format!("{} ({})", c.name, c.model.label())
}

// Slots and output indices are local to a running process. Use stable keys
// on disk, including when a config has moved in the Library.
pub(crate) mod saved_slot {
    pub fn serialize<S: serde::Serializer>(slot: &u32, s: S) -> Result<S::Ok, S::Error> {
        let registry = super::REGISTRY.read().expect("registry");
        let id = registry.as_ref().and_then(|r| r.slots.get(*slot as usize));
        s.serialize_str(id.map_or("", String::as_str))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
        let id: String = serde::Deserialize::deserialize(d)?;
        let registry = super::REGISTRY.read().expect("registry");
        Ok(registry.as_ref().and_then(|r| r.slots.iter().position(|s| *s == id))
            .map_or(u32::MAX, |i| i as u32))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedLayer(#[serde(with = "saved_slot")] u32, String);

impl From<ModelLayer> for SavedLayer {
    fn from(layer: ModelLayer) -> Self {
        Self(layer.slot, layer.output().map_or_else(String::new, |o| o.key.into()))
    }
}

impl From<SavedLayer> for ModelLayer {
    fn from(SavedLayer(slot, key): SavedLayer) -> Self {
        let mut layer = Self { slot, out: u16::MAX };
        if let Some(i) = layer.entry().and_then(|e| e.outputs.iter().position(|o| o.key == key)) {
            layer.out = i as u16;
        }
        layer
    }
}

impl ModelLayer {
    pub fn entry(self) -> Option<Entry> {
        entries().into_iter().find(|e| e.slot == self.slot)
    }

    pub fn output(self) -> Option<Output> {
        self.entry()?.outputs.into_iter().nth(self.out as usize)
    }

    /// "Jons model (NeQuick 2): foF2".
    pub fn label(self) -> String {
        match self.entry() {
            Some(e) => match e.outputs.get(self.out as usize) {
                Some(o) => format!("{}: {}", config_label(&e.config), o.label),
                None => config_label(&e.config),
            },
            None => "Deleted model config".to_owned(),
        }
    }

    pub fn hint(self) -> String {
        match (self.entry(), self.output()) {
            (Some(e), Some(o)) => match &e.config.capture {
                Some(w) => format!("{} {}", o.hint, w.times()),
                None => format!(
                    "{} Computed by {} with the options of the Library config \"{}\".",
                    o.hint,
                    e.config.model.label(),
                    e.config.name
                ),
            },
            _ => String::new(),
        }
    }

    /// The layer of config `name` (without regard to case) whose output
    /// has this key.
    pub fn find(name: &str, key: &str) -> Option<Self> {
        let e = entries().into_iter().find(|e| e.config.name.eq_ignore_ascii_case(name.trim()))?;
        let out = e.outputs.iter().position(|o| o.key == key.trim())?;
        Some(Self { slot: e.slot, out: out as u16 })
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use chrono::TimeZone;

    /// Each model gives exactly the layers it says it supports, as
    /// ordered spans, somewhere on a sunlit meridian and a polar one.
    #[test]
    fn bands_follow_layer_support() {
        let time = Utc.with_ymd_and_hms(2024, 6, 21, 12, 0, 0).unwrap();
        let (d, env) = (Drivers::quiet(time), Env::embedded(time));
        for model in [ModelType::Iri2026, ModelType::NeQuick2, ModelType::EChaim, ModelType::Nedm] {
            let values = model.defaults();
            let c = IonoConfig {
                sami3: None,
                archive: None,
                capture: None,
                id: "t".into(),
                name: "t".into(),
                model,
                values: values.clone(),
                saved_at: String::new(),
            };
            let support = layer_support(model, &values);
            let m = build(&c, &d, &env).expect("computed model");
            let mut seen = [false; 4];
            for lat in [-60.0, -30.0, 0.0, 30.0, 50.0, 65.0, 75.0, 85.0] {
                let bands = m.bands(LatLon::new(lat, 10.0));
                let mut last_hm = 0.0;
                for (i, b) in bands.iter().enumerate() {
                    let Some(b) = b else { continue };
                    assert!(support[i], "{model:?} gave unsupported layer {i}");
                    assert!(b.lo <= b.hm && b.hm <= b.hi && b.hi > b.lo, "{model:?} layer {i}: {b:?}");
                    assert!(b.hm > last_hm, "{model:?} layer {i} below the one under it: {bands:?}");
                    assert!((50.0..1500.0).contains(&b.hm), "{model:?} layer {i}: {b:?}");
                    last_hm = b.hm;
                    seen[i] = true;
                }
            }
            for i in 0..4 {
                if support[i] {
                    assert!(seen[i], "{model:?} supports layer {i} but gave it nowhere");
                }
            }
        }
    }
}
