//! Ionosphere model configs: named sets of options for one of the
//! ionosphere models, kept in the Library.
//!
//! A config has a name, a model type that is fixed once it is saved, and a
//! value for each option of that model. The options, their choices, their
//! defaults and their hints are taken from each model's own documentation
//! (see [`ModelType::sources`]); the lists live in `ionoconfig/` by model.
//!
//! The configs are stored in `ionosphere_models.json` next to the other
//! libraries. SAMI3 results live in separate files keyed by config ID.

pub mod archive;
mod echaim;
mod iri;
pub mod live;
pub mod peaks;
mod nedm;
mod nequick;
mod sami3;
mod sami3_runs;
mod wam;
pub use sami3::duration as sami3_duration;

pub use iri::{iri_switches, STANDARD_FALSE as IRI_STANDARD_FALSE};

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;

const INDEX_FILE: &str = "ionosphere_models.json";

/// The models a config can be for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ModelType {
    Iri2026,
    NeQuick2,
    EChaim,
    Nedm,
    Sami3,
    WamCapture,
    Archive(archive::Source),
}

impl ModelType {
    pub const ALL: [ModelType; 9] = [
        ModelType::Iri2026,
        ModelType::NeQuick2,
        ModelType::EChaim,
        ModelType::Nedm,
        ModelType::Sami3,
        ModelType::WamCapture,
        ModelType::Archive(archive::Source::Gis),
        ModelType::Archive(archive::Source::Wam),
        ModelType::Archive(archive::Source::Icon),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Archive(source) => source.label(),
            ModelType::Iri2026 => "IRI-2026",
            ModelType::NeQuick2 => "NeQuick 2",
            ModelType::EChaim => "E-CHAIM",
            ModelType::Nedm => "NEDM",
            ModelType::Sami3 => "SAMI3",
            ModelType::WamCapture => "WAM-IPE Nowcast Capture",
        }
    }

    /// Name in the saved file and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Self::Archive(source) => source.key(),
            ModelType::Iri2026 => "iri-2026",
            ModelType::NeQuick2 => "nequick-2",
            ModelType::EChaim => "e-chaim",
            ModelType::Nedm => "nedm",
            ModelType::Sami3 => "sami3",
            ModelType::WamCapture => "wam-ipe-nowcast-capture",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let k = key.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|m| {
            m.key() == k || m.label().to_ascii_lowercase() == k || m.key().replace('-', "") == k
        })
    }

    pub fn full_name(self) -> &'static str {
        match self {
            Self::Archive(source) => source.full_name(),
            ModelType::Iri2026 => iri::FULL_NAME,
            ModelType::NeQuick2 => nequick::FULL_NAME,
            ModelType::EChaim => echaim::FULL_NAME,
            ModelType::Nedm => nedm::FULL_NAME,
            ModelType::Sami3 => sami3::FULL_NAME,
            ModelType::WamCapture => "WAM-IPE Nowcast Capture",
        }
    }

    /// What the model is, who keeps it and what it covers.
    pub fn about(self) -> &'static str {
        match self {
            Self::Archive(source) => source.about(),
            ModelType::Iri2026 => iri::ABOUT,
            ModelType::NeQuick2 => nequick::ABOUT,
            ModelType::EChaim => echaim::ABOUT,
            ModelType::Nedm => nedm::ABOUT,
            ModelType::Sami3 => sami3::ABOUT,
            ModelType::WamCapture => "Save a local copy of the latest downloaded maps and the full electron density profile. It stays fixed when the app refreshes.",
        }
    }

    /// The documentation the options were taken from.
    pub fn sources(self) -> &'static str {
        match self {
            Self::Archive(source) => source.sources(),
            ModelType::Iri2026 => iri::SOURCES,
            ModelType::NeQuick2 => nequick::SOURCES,
            ModelType::EChaim => echaim::SOURCES,
            ModelType::Nedm => nedm::SOURCES,
            ModelType::Sami3 => sami3::SOURCES,
            ModelType::WamCapture => "NOAA WAM-IPE · ipe05 maps and ipe10 density",
        }
    }

    /// The model's options, in the order they are shown.
    pub fn options(self) -> &'static [Opt] {
        static CELLS: [OnceLock<Vec<Opt>>; ModelType::ALL.len()] =
            [const { OnceLock::new() }; ModelType::ALL.len()];
        let i = Self::ALL.iter().position(|m| *m == self).expect("listed");
        CELLS[i].get_or_init(|| live::options(self, match self {
            ModelType::Iri2026 => iri::options(),
            ModelType::NeQuick2 => nequick::options(),
            ModelType::EChaim => echaim::options(),
            ModelType::Nedm => nedm::options(),
            ModelType::Sami3 => sami3::options(),
            ModelType::WamCapture | Self::Archive(_) => Vec::new(),
        }))
    }

    pub fn option(self, key: &str) -> Option<&'static Opt> {
        self.options().iter().find(|o| o.key == key)
    }

    /// Every option at its default.
    pub fn defaults(self) -> Values {
        self.options()
            .iter()
            .map(|o| (o.key.to_owned(), o.default.clone()))
            .collect()
    }
}

/// A value of one option.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Grid(Option<std::sync::Arc<peaks::Saved>>),
    Source(live::Source),
    /// The key of one of the option's choices.
    Choice(String),
    Toggle(bool),
    Number(f64),
    /// Free text: the path of a file.
    Text(String),
}

impl Val {
    /// The value as the conditions of other options name it: a choice's
    /// key, "on" or "off".
    pub fn as_key(&self) -> String {
        match self {
            Val::Choice(k) => k.clone(),
            Val::Toggle(true) => "on".into(),
            Val::Toggle(false) => "off".into(),
            Val::Number(x) => x.to_string(),
            Val::Text(t) => t.clone(),
            Val::Grid(g) => if g.is_some() { "captured" } else { "runtime" }.into(),
            Val::Source(s) => s.key().into(),
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Val::Choice(k) => json!(k),
            Val::Toggle(b) => json!(b),
            Val::Number(x) => json!(x),
            Val::Text(t) => json!(t),
            Val::Grid(g) => g.as_ref().map_or(Value::Null, |s| s.to_json()),
            Val::Source(s) => json!(s),
        }
    }
}

pub type Values = BTreeMap<String, Val>;

/// What kind of setting an option is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Peak(peaks::Peak),
    Driver(live::Field),
    /// One of several alternatives: (key, name shown).
    Choice(Vec<(&'static str, &'static str)>),
    Toggle,
    Number {
        min: f64,
        max: f64,
        step: f64,
        decimals: usize,
        unit: &'static str,
    },
    /// Free text (a file path), with the words shown while it is empty.
    Text { empty: &'static str },
}

/// One option of a model.
#[derive(Clone, Debug)]
pub struct Opt {
    pub key: &'static str,
    /// Heading it is listed under.
    pub group: &'static str,
    pub label: &'static str,
    /// What the model's documentation calls it (a switch, an argument, a file).
    pub doc: &'static str,
    pub hint: &'static str,
    pub kind: Kind,
    pub default: Val,
    /// The option is used only while each of these other options has one
    /// of the listed values.
    pub when: Vec<(&'static str, Vec<&'static str>)>,
    /// A value that belongs to the option above it (the number that goes
    /// with "user value"): not shown while it is not used.
    pub sub: bool,
}

impl Opt {
    pub fn choice(
        key: &'static str,
        label: &'static str,
        doc: &'static str,
        choices: &[(&'static str, &'static str)],
        default: &'static str,
        hint: &'static str,
    ) -> Self {
        Self {
            key,
            group: "",
            label,
            doc,
            hint,
            kind: Kind::Choice(choices.to_vec()),
            default: Val::Choice(default.to_owned()),
            when: Vec::new(),
            sub: false,
        }
    }

    pub fn toggle(
        key: &'static str,
        label: &'static str,
        doc: &'static str,
        default: bool,
        hint: &'static str,
    ) -> Self {
        Self {
            key,
            group: "",
            label,
            doc,
            hint,
            kind: Kind::Toggle,
            default: Val::Toggle(default),
            when: Vec::new(),
            sub: false,
        }
    }

    /// A number between `range.0` and `range.1`, dragged in steps of
    /// `range.2` and shown with `range.3` decimals.
    pub fn number(
        key: &'static str,
        label: &'static str,
        doc: &'static str,
        range: (f64, f64, f64, usize),
        unit: &'static str,
        default: f64,
        hint: &'static str,
    ) -> Self {
        Self {
            key,
            group: "",
            label,
            doc,
            hint,
            kind: Kind::Number {
                min: range.0,
                max: range.1,
                step: range.2,
                decimals: range.3,
                unit,
            },
            default: Val::Number(default),
            when: Vec::new(),
            sub: false,
        }
    }

    /// A line of free text, empty by default; `empty` is shown in the box
    /// until something is typed.
    pub fn text(
        key: &'static str,
        label: &'static str,
        doc: &'static str,
        empty: &'static str,
        hint: &'static str,
    ) -> Self {
        Self {
            key,
            group: "",
            label,
            doc,
            hint,
            kind: Kind::Text { empty },
            default: Val::Text(String::new()),
            when: Vec::new(),
            sub: false,
        }
    }

    /// Used only while option `key` has one of `values`.
    pub fn when(mut self, key: &'static str, values: &[&'static str]) -> Self {
        self.when.push((key, values.to_vec()));
        self
    }

    /// A value field of the option above.
    pub fn sub(mut self) -> Self {
        self.sub = true;
        self
    }

    /// The name shown for one of a choice's keys.
    pub fn choice_label(&self, key: &str) -> Option<&'static str> {
        match &self.kind {
            Kind::Choice(c) => c.iter().find(|(k, _)| *k == key).map(|(_, l)| *l),
            _ => None,
        }
    }

    /// `v` made valid for this option: a known choice, a number inside the
    /// range. None when it is the wrong kind of value altogether.
    pub fn checked(&self, v: &Val) -> Option<Val> {
        match (&self.kind, v) {
            (Kind::Choice(c), Val::Choice(k)) => {
                c.iter().any(|(ck, _)| ck == k).then(|| v.clone())
            }
            (Kind::Toggle, Val::Toggle(_)) => Some(v.clone()),
            (Kind::Peak(_), Val::Grid(_)) => Some(v.clone()),
            (Kind::Driver(f), Val::Source(s)) if f.valid(s) => Some(v.clone()),
            (Kind::Number { min, max, .. }, Val::Number(x)) if x.is_finite() => {
                Some(Val::Number(x.clamp(*min, *max)))
            }
            (Kind::Text { .. }, Val::Text(t)) => {
                Some(Val::Text(t.trim().chars().take(1024).collect()))
            }
            _ => None,
        }
    }

    fn read_json(&self, v: &Value) -> Option<Val> {
        let raw = match (&self.kind, v) {
            (Kind::Choice(_), Value::String(s)) => Val::Choice(s.clone()),
            (Kind::Toggle, Value::Bool(b)) => Val::Toggle(*b),
            (Kind::Peak(_), Value::Null) => Val::Grid(None),
            (Kind::Peak(_), value) => Val::Grid(Some(peaks::Saved::read(value)?)),
            (Kind::Driver(_), value) => Val::Source(serde_json::from_value(value.clone()).ok()?),
            (Kind::Number { .. }, Value::Number(n)) => Val::Number(n.as_f64()?),
            (Kind::Text { .. }, Value::String(t)) => Val::Text(t.clone()),
            _ => return None,
        };
        self.checked(&raw)
    }

    /// The value as text, for lists and messages.
    pub fn show(&self, v: &Val) -> String {
        match (&self.kind, v) {
            (Kind::Choice(_), Val::Choice(k)) => {
                self.choice_label(k).unwrap_or(k.as_str()).to_owned()
            }
            (_, Val::Toggle(b)) => if *b { "on" } else { "off" }.to_owned(),
            (Kind::Number { decimals, unit, .. }, Val::Number(x)) => {
                format!("{x:.*} {unit}", *decimals).trim_end().to_owned()
            }
            (_, Val::Text(t)) if t.is_empty() => "none".to_owned(),
            (_, v) => v.as_key(),
        }
    }
}

/// Put the options of one heading under it, each used only while
/// `needs` (an earlier option and its values) holds.
pub(crate) fn group(
    into: &mut Vec<Opt>,
    name: &'static str,
    needs: Option<(&'static str, &[&'static str])>,
    opts: Vec<Opt>,
) {
    for mut o in opts {
        o.group = name;
        if let Some((k, v)) = needs {
            o.when.insert(0, (k, v.to_vec()));
        }
        into.push(o);
    }
}

/// Whether option `opt` of `model` is used with these values: each of its
/// conditions holds, and the options the conditions name are used too.
pub fn applies(model: ModelType, opt: &Opt, values: &Values) -> bool {
    opt.when.iter().all(|(key, wanted)| {
        let Some(parent) = model.option(key) else {
            return false;
        };
        let v = values.get(*key).unwrap_or(&parent.default);
        wanted.iter().any(|w| *w == v.as_key()) && applies(model, parent, values)
    })
}

/// The first condition of `opt` that does not hold, as words: "foF2 is
/// Model map".
pub fn unmet(model: ModelType, opt: &Opt, values: &Values) -> Option<String> {
    for (key, wanted) in &opt.when {
        let parent = model.option(key)?;
        if !applies(model, parent, values) {
            return unmet(model, parent, values);
        }
        let v = values.get(*key).unwrap_or(&parent.default);
        if !wanted.iter().any(|w| *w == v.as_key()) {
            let names: Vec<String> = wanted
                .iter()
                .map(|w| match &parent.kind {
                    Kind::Choice(_) => parent.choice_label(w).unwrap_or(w).to_owned(),
                    _ => (*w).to_owned(),
                })
                .collect();
            return Some(format!("{} is {}", parent.label, names.join(" or ")));
        }
    }
    None
}

/// A saved config.
#[derive(Clone, Debug, PartialEq)]
pub struct IonoConfig {
    pub id: String,
    pub name: String,
    /// Fixed when the config is created.
    pub model: ModelType,
    /// A value for every option of the model.
    pub values: Values,
    pub saved_at: String,
    /// The last successful run, including when its settings are now stale.
    pub sami3: Option<std::sync::Arc<crate::ionomodel::sami3::Snapshot>>,
    /// Immutable, shared even when the config is copied into a worker.
    pub archive: Option<std::sync::Arc<archive::Snapshot>>,
    pub capture: Option<std::sync::Arc<crate::ionomodel::wam::Capture>>,
}

impl IonoConfig {
    pub fn builtin(model: ModelType) -> Self {
        Self {
            id: format!("default-{}", model.key()),
            name: model.label().to_owned(),
            model,
            values: model.defaults(),
            saved_at: String::new(),
            sami3: None,
            archive: None,
            capture: None,
        }
    }

    pub fn ready(&self) -> bool {
        match self.model {
            ModelType::Sami3 => self.sami3.as_ref().is_some_and(|s| s.values == self.values),
            ModelType::WamCapture => self.capture.is_some(),
            ModelType::Archive(source) => self.archive.as_ref().is_some_and(|a| a.source == source),
            _ => true,
        }
    }

    /// Epoch of the native density field, independent of the wall clock.
    pub fn snapshot_time(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        self.archive.as_ref().map(|a| a.density.valid)
            .or_else(|| self.capture.as_ref().map(|w| w.density.valid))
            .or_else(|| self.sami3.as_ref().map(|s| s.valid_at))
    }

    /// Archive and SAMI3 replays use fixed indices. A WAM Nowcast Capture
    /// follows the live feed convention at its captured ipe10 epoch.
    pub fn ray_drivers(&self, mut d: crate::ionomodel::Drivers) -> crate::ionomodel::Drivers {
        if let Some(a) = &self.archive {
            return crate::ionomodel::Drivers::quiet(a.density.valid);
        }
        if let Some(s) = &self.sami3 {
            return crate::ionomodel::Drivers::quiet(s.valid_at);
        }
        if let Some(w) = &self.capture {
            d.time = w.density.valid;
        }
        d
    }

    /// How many options are not at the model's default.
    pub fn changed(&self) -> usize {
        changed(self.model, &self.values)
    }

    pub(crate) fn to_json(&self) -> Value {
        let values: Map<String, Value> = self
            .values
            .iter()
            .map(|(k, v)| (k.clone(), v.to_json()))
            .collect();
        let mut doc = json!({
            "id": self.id,
            "name": self.name,
            "model": self.model.key(),
            "saved_at": self.saved_at,
            "values": values,
        });
        if let Some(w) = &self.capture {
            doc["nowcast"] = w.metadata();
        }
        if let Some(a) = &self.archive {
            doc["archive"] = a.metadata();
        }
        doc
    }

    fn from_json(v: &Value) -> Option<Self> {
        let model = ModelType::from_key(v.get("model")?.as_str()?)?;
        let stored = v.get("values").and_then(Value::as_object);
        Some(Self {
            sami3: None,
            archive: None,
            capture: None,
            id: v.get("id")?.as_str()?.to_owned(),
            name: v.get("name")?.as_str()?.to_owned(),
            model,
            values: complete(model, |key| {
                if model == ModelType::Sami3 && key == "duration" && !stored?.contains_key(key) {
                    return sami3::legacy_duration(stored?.get("seconds")?.as_f64()?);
                }
                let opt = model.option(key)?;
                opt.read_json(stored?.get(key)?)
            }),
            saved_at: v
                .get("saved_at")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        })
    }
}

/// How many of `values` differ from the defaults of `model`.
pub fn changed(model: ModelType, values: &Values) -> usize {
    model
        .options()
        .iter()
        .filter(|o| values.get(o.key).is_some_and(|v| *v != o.default))
        .count()
}

/// A value for every option of `model`: what `get` gives, else the default.
fn complete(model: ModelType, get: impl Fn(&str) -> Option<Val>) -> Values {
    model
        .options()
        .iter()
        .map(|o| (o.key.to_owned(), get(o.key).unwrap_or_else(|| o.default.clone())))
        .collect()
}

/// The saved configs, sorted by name.
pub struct IonoConfigStore {
    items: Vec<IonoConfig>,
    pub runs: sami3_runs::Runs,
    pub downloads: archive::Downloads,
    /// None when no config directory is available: kept in memory only.
    dir: Option<PathBuf>,
}

impl IonoConfigStore {
    /// Open the store in the per-user config directory (or `$TRAYZERS_CONFIG_DIR`).
    pub fn load() -> Self {
        Self::open(crate::locations::config_dir())
    }

    pub fn open(dir: Option<PathBuf>) -> Self {
        let mut store = Self {
            items: Vec::new(),
            runs: sami3_runs::Runs::default(),
            downloads: Default::default(),
            dir,
        };
        if let Some(path) = store.index_path() {
            match fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(v) => {
                        store.items = v
                            .get("configs")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(IonoConfig::from_json).collect())
                            .unwrap_or_default();
                    }
                    Err(e) => {
                        log::warn!("ionosphere models: {} is not valid JSON: {e}", path.display())
                    }
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => log::warn!("ionosphere models: cannot read {}: {e}", path.display()),
            }
        }
        store.sort();
        store.restore_sami3();
        store.restore_captures();
        store.restore_archives();
        store
    }

    fn index_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(INDEX_FILE))
    }

    fn sort(&mut self) {
        self.items.sort_by_cached_key(|c| c.name.to_lowercase());
    }

    fn write(&self) -> io::Result<()> {
        let Some(path) = self.index_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let doc = json!({
            "version": 1,
            "configs": self.items.iter().map(IonoConfig::to_json).collect::<Vec<_>>(),
        });
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&doc)?)?;
        fs::rename(&tmp, &path)
    }

    pub fn items(&self) -> &[IonoConfig] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn find_id(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|c| c.id == id)
    }

    /// The config named `name`, ignoring case and surrounding space.
    pub fn find(&self, name: &str) -> Option<usize> {
        let want = name.trim().to_lowercase();
        self.items.iter().position(|c| c.name.to_lowercase() == want)
    }

    /// Configs whose name or model type holds every word of `query`. A
    /// word may sit anywhere in the name or the type; in the model's full
    /// name it must begin a word, so that "iri" does not find the
    /// "Empirical" of E-CHAIM.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let tokens: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let hay = format!("{} {}", c.name.to_lowercase(), c.model.label().to_lowercase());
                let full = c.model.full_name().to_lowercase();
                tokens.iter().all(|t| {
                    hay.contains(t.as_str())
                        || full
                            .split(|ch: char| !ch.is_alphanumeric())
                            .any(|w| w.starts_with(t.as_str()))
                })
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn check_name(&self, name: &str, except: Option<usize>) -> io::Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "name is empty"));
        }
        if self.find(name).is_some_and(|i| Some(i) != except) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("a config named {name} already exists"),
            ));
        }
        Ok(name.to_owned())
    }

    /// Save a new config. Returns its index.
    pub fn create(&mut self, name: &str, model: ModelType, values: &Values) -> io::Result<usize> {
        self.create_with_capture(name, model, values, None)
    }

    fn create_with_capture(
        &mut self,
        name: &str,
        model: ModelType,
        values: &Values,
        capture: Option<std::sync::Arc<crate::ionomodel::wam::Capture>>,
    ) -> io::Result<usize> {
        let name = self.check_name(name, None)?;
        if matches!(model, ModelType::Archive(_)) {
            return Err(io::Error::other("Download an archive grid first."));
        }
        let id = crate::antenna::store::new_id(&name);
        if model == ModelType::WamCapture {
            let data = capture.as_ref().ok_or_else(|| io::Error::other("A complete WAM-IPE nowcast is required."))?;
            self.save_capture(&id, data)?;
        }
        self.items.push(IonoConfig {
            id: id.clone(),
            sami3: None,
            archive: None,
            capture,
            name,
            model,
            values: complete(model, |k| model.option(k)?.checked(values.get(k)?)),
            saved_at: crate::antenna::store::now_rfc3339(),
        });
        self.sort();
        if let Err(error) = self.write() {
            self.items.retain(|c| c.id != id);
            if model == ModelType::WamCapture {
                self.remove_capture(&id);
            }
            return Err(error);
        }
        Ok(self.find_id(&id).expect("just added"))
    }

    /// Change the name and the option values of a saved config. Its model
    /// type stays what it was created with. Returns its new index.
    pub fn update(&mut self, idx: usize, name: &str, values: &Values) -> io::Result<usize> {
        let name = self.check_name(name, Some(idx))?;
        let model = self.items[idx].model;
        let id = self.items[idx].id.clone();
        let entry = &mut self.items[idx];
        entry.name = name;
        entry.values = complete(model, |k| model.option(k)?.checked(values.get(k)?));
        entry.saved_at = crate::antenna::store::now_rfc3339();
        self.sort();
        self.write()?;
        Ok(self.find_id(&id).expect("still there"))
    }

    /// A copy of a config under a new name. Returns the copy's index.
    pub fn duplicate(&mut self, idx: usize) -> io::Result<usize> {
        let (model, values) = (self.items[idx].model, self.items[idx].values.clone());
        let base = format!("{} copy", self.items[idx].name);
        let mut name = base.clone();
        let mut n = 2;
        while self.find(&name).is_some() {
            name = format!("{base} {n}");
            n += 1;
        }
        if matches!(model, ModelType::Archive(_)) {
            return self.duplicate_archive(idx, &name);
        }
        self.create_with_capture(&name, model, &values, self.items[idx].capture.clone())
    }

    pub fn remove(&mut self, idx: usize) -> io::Result<()> {
        let removed = self.items.remove(idx);
        if let Err(e) = self.write() {
            self.items.insert(idx, removed);
            return Err(e);
        }
        if removed.model == ModelType::Sami3 {
            self.remove_sami3(&removed.id);
        } else if removed.model == ModelType::WamCapture {
            self.remove_capture(&removed.id);
        } else if matches!(removed.model, ModelType::Archive(_)) {
            self.remove_archive(&removed.id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("trayzers_iono_{}_{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn every_model_lists_well_formed_options() {
        for model in ModelType::ALL {
            let opts = model.options();
            assert_eq!(opts.is_empty(), matches!(model, ModelType::WamCapture | ModelType::Archive(_)));
            assert!(!model.about().is_empty() && !model.sources().is_empty());
            assert_eq!(ModelType::from_key(model.key()), Some(model));
            assert_eq!(ModelType::from_key(model.label()), Some(model));
            for (i, o) in opts.iter().enumerate() {
                let at = format!("{model:?} {}", o.key);
                assert!(!o.group.is_empty() && !o.label.is_empty(), "{at}: group, label");
                assert!(!o.doc.is_empty(), "{at}: the documentation's name for it");
                assert!(o.hint.len() > 20 && o.hint.ends_with('.'), "{at}: a hint");
                assert!(
                    !opts[..i].iter().any(|p| p.key == o.key),
                    "{at}: key used twice"
                );
                assert_eq!(o.checked(&o.default).as_ref(), Some(&o.default), "{at}: default");
                if let Kind::Choice(c) = &o.kind {
                    assert!(c.len() >= 2, "{at}: at least two choices");
                    for (j, (k, _)) in c.iter().enumerate() {
                        assert!(!c[..j].iter().any(|(p, _)| p == k), "{at}: choice {k} twice");
                    }
                }
                if let Kind::Number { min, max, step, .. } = &o.kind {
                    assert!(min < max && *step > 0.0, "{at}: range");
                }
                // Conditions name earlier options and values those can take.
                for (key, wanted) in &o.when {
                    let parent = opts[..i]
                        .iter()
                        .find(|p| p.key == *key)
                        .unwrap_or_else(|| panic!("{at}: condition on {key}, not listed before it"));
                    for w in wanted {
                        let ok = match &parent.kind {
                            Kind::Choice(c) => c.iter().any(|(k, _)| k == w),
                            Kind::Toggle => *w == "on" || *w == "off",
                            Kind::Driver(_) => *w == "manual",
                            Kind::Number { .. } | Kind::Text { .. } | Kind::Peak(_) => false,
                        };
                        assert!(ok, "{at}: {key} cannot be {w}");
                    }
                }
                assert!(!o.sub || !o.when.is_empty(), "{at}: a value field needs its condition");
            }
            // With everything at its default nothing is reported as changed.
            assert_eq!(changed(model, &model.defaults()), 0);
        }
    }

    #[test]
    fn options_are_used_only_while_their_conditions_hold() {
        let m = ModelType::Iri2026;
        let mut v = m.defaults();
        let map = m.option("fof2_map").unwrap();
        let user = m.option("fof2_user").unwrap();
        assert!(applies(m, map, &v) && !applies(m, user, &v));
        v.insert("fof2_source".into(), Val::Choice("user".into()));
        assert!(!applies(m, map, &v) && applies(m, user, &v));
        assert_eq!(unmet(m, map, &v).as_deref(), Some("foF2 is Model map"));
        // Turning the electron density off takes its options with it.
        v.insert("ne".into(), Val::Toggle(false));
        assert!(!applies(m, user, &v));
        assert_eq!(unmet(m, user, &v).as_deref(), Some("Electron density is on"));
    }

    #[test]
    fn configs_are_saved_edited_copied_and_deleted() {
        let dir = temp_dir("store");
        let mut s = IonoConfigStore::open(Some(dir.clone()));
        assert!(s.is_empty());
        let mut v = ModelType::Iri2026.defaults();
        v.insert("fof2_map".into(), Val::Choice("ccir".into()));
        let i = s.create("  Quiet day  ", ModelType::Iri2026, &v).unwrap();
        assert_eq!(s.items()[i].name, "Quiet day");
        assert_eq!(s.items()[i].changed(), 1);
        assert!(s.create("quiet DAY", ModelType::NeQuick2, &Values::new()).is_err());
        assert!(s.create(" ", ModelType::NeQuick2, &Values::new()).is_err());
        let j = s.create("Arctic", ModelType::EChaim, &Values::new()).unwrap();
        assert_eq!(s.items()[j].values, ModelType::EChaim.defaults());

        // Editing changes the name and the values, never the type.
        let i = s.find("Quiet day").unwrap();
        let mut v2 = s.items()[i].values.clone();
        v2.insert("fof2_storm".into(), Val::Toggle(false));
        // A value of another kind, a choice that does not exist and a
        // number out of range do not get in.
        v2.insert("fof2_map".into(), Val::Choice("nonsense".into()));
        v2.insert("tec_max".into(), Val::Number(1e9));
        let i = s.update(i, "Storm off", &v2).unwrap();
        let c = &s.items()[i];
        assert_eq!((c.name.as_str(), c.model), ("Storm off", ModelType::Iri2026));
        assert_eq!(c.values["fof2_storm"], Val::Toggle(false));
        assert_eq!(c.values["fof2_map"], Val::Choice("ursi".into()), "back to the default");
        assert_eq!(c.values["tec_max"], Val::Number(30000.0));

        let k = s.duplicate(i).unwrap();
        assert_eq!(s.items()[k].name, "Storm off copy");
        assert_eq!(s.items()[k].model, ModelType::Iri2026);
        let i = s.find("Storm off").unwrap();
        assert_eq!(s.items()[k].values, s.items()[i].values);
        assert_eq!(s.search("iri").len(), 2);
        assert_eq!(s.search("arctic e-chaim").len(), 1);
        assert_eq!(s.search("canadian").len(), 1, "the model's full name is searched too");

        // What is on disk reads back the same.
        let again = IonoConfigStore::open(Some(dir.clone()));
        assert_eq!(again.items(), s.items());
        let i = s.find("Arctic").unwrap();
        s.remove(i).unwrap();
        assert_eq!(IonoConfigStore::open(Some(dir.clone())).len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_loses_only_what_is_damaged() {
        let dir = temp_dir("damaged");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(INDEX_FILE),
            r#"{"version":1,"configs":[
                {"id":"a","name":"Old","model":"iri-2026","values":{"fof2_map":"ccir","gone":1,"fof2_storm":"yes"}},
                {"id":"b","name":"Unknown","model":"some-other-model","values":{}},
                {"id":"c","name":"Bare","model":"nedm"}
            ]}"#,
        )
        .unwrap();
        let s = IonoConfigStore::open(Some(dir.clone()));
        assert_eq!(s.len(), 2, "the unknown model type is left out");
        let old = &s.items()[s.find("Old").unwrap()];
        assert_eq!(old.values["fof2_map"], Val::Choice("ccir".into()));
        assert_eq!(old.values["fof2_storm"], Val::Toggle(true), "wrong kind: default");
        assert!(!old.values.contains_key("gone"));
        assert_eq!(old.values.len(), ModelType::Iri2026.options().len());
        assert_eq!(s.items()[s.find("Bare").unwrap()].values, ModelType::Nedm.defaults());
        let _ = fs::remove_dir_all(&dir);
    }
}
