//! On-disk antenna library and the background solve queue.
//!
//! `antennas.json` in the config directory (see [`crate::locations::config_dir`])
//! indexes the antennas. Each antenna owns `antennas/<id>/model.json` (the
//! normalised [`AntennaModel`]) and, once solved, `antennas/<id>/pattern.bin`
//! (see [`Pattern::write_to`]). Models and patterns are loaded lazily and
//! cached in memory.

use super::formats::Format;
use super::model::{AntennaModel, Ground};
use super::mom;
use super::pattern::{Pattern, Solution};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const INDEX_FILE: &str = "antennas.json";
const ANTENNA_DIR: &str = "antennas";
const MODEL_FILE: &str = "model.json";
const PATTERN_FILE: &str = "pattern.bin";

/// What the solver reported, kept in the index so the list can show it
/// without loading the pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct SolveSummary {
    pub peak_dbi: f32,
    pub peak_el_deg: i32,
    pub peak_az_deg: i32,
    /// Feed-point impedance per source, (R, X) ohms.
    pub impedance: Vec<[f64; 2]>,
    pub efficiency: f64,
    pub unknowns: usize,
    pub notes: Vec<String>,
}

impl SolveSummary {
    fn from_solution(s: &Solution) -> Self {
        let (peak_dbi, peak_el_deg, peak_az_deg) = s.pattern.peak();
        Self {
            peak_dbi,
            peak_el_deg,
            peak_az_deg,
            impedance: s.impedances.iter().map(|z| [z.re, z.im]).collect(),
            efficiency: s.efficiency,
            unknowns: s.unknowns,
            notes: s.notes.clone(),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "peak_dbi": self.peak_dbi,
            "peak_el_deg": self.peak_el_deg,
            "peak_az_deg": self.peak_az_deg,
            "impedance": self.impedance,
            "efficiency": self.efficiency,
            "unknowns": self.unknowns,
            "notes": self.notes,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            peak_dbi: v.get("peak_dbi")?.as_f64()? as f32,
            peak_el_deg: v.get("peak_el_deg")?.as_i64()? as i32,
            peak_az_deg: v.get("peak_az_deg")?.as_i64()? as i32,
            impedance: v
                .get("impedance")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|p| {
                            let p = p.as_array()?;
                            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
                        })
                        .collect()
                })
                .unwrap_or_default(),
            efficiency: v.get("efficiency").and_then(Value::as_f64).unwrap_or(1.0),
            unknowns: v.get("unknowns").and_then(Value::as_u64).unwrap_or(0) as usize,
            notes: v
                .get("notes")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|n| n.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    /// `R +jX Ω` of the first source.
    pub fn impedance_label(&self) -> String {
        match self.impedance.first() {
            Some([r, x]) => format!("{r:.1} {x:+.1}j Ω"),
            None => String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AntennaEntry {
    pub id: String,
    pub name: String,
    /// Importer that read the file, e.g. "EZNEC".
    pub format: String,
    /// File name the model was imported from.
    pub source_file: String,
    /// RFC 3339 import time.
    pub imported_at: String,
    pub freq_mhz: f64,
    /// One-line description of the model (wires, sources, ground).
    pub summary: String,
    /// Importer notes: what was approximated.
    pub notes: Vec<String>,
    /// Some for a fixed external pattern. The flag records whether both
    /// linear polarization components were present in the original export.
    pub fixed_components: Option<bool>,
    pub solved: Option<SolveSummary>,
    /// Why the last solve failed, if it did.
    pub error: Option<String>,
}

impl AntennaEntry {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "format": self.format,
            "source_file": self.source_file,
            "imported_at": self.imported_at,
            "freq_mhz": self.freq_mhz,
            "summary": self.summary,
            "notes": self.notes,
            "fixed_components":self.fixed_components,
            "solved": self.solved.as_ref().map(SolveSummary::to_json),
            "error": self.error,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = v.get("id")?.as_str()?.to_string();
        Some(Self {
            id,
            name: v.get("name")?.as_str()?.to_string(),
            format: s("format"),
            source_file: s("source_file"),
            imported_at: s("imported_at"),
            freq_mhz: v.get("freq_mhz").and_then(Value::as_f64).unwrap_or(0.0),
            summary: s("summary"),
            notes: v
                .get("notes")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|n| n.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            fixed_components: v.get("fixed_components").and_then(Value::as_bool),
            solved: v.get("solved").and_then(SolveSummary::from_json),
            error: v.get("error").and_then(Value::as_str).map(str::to_string),
        })
    }

    /// Short status for lists: peak gain, or the solve state.
    pub fn status(&self) -> String {
        if self.fixed_components.is_some() {
            return self.summary.clone();
        }
        match (&self.solved, &self.error) {
            (Some(s), _) => format!(
                "{:+.1} dBi at {}° el, {}",
                s.peak_dbi,
                s.peak_el_deg,
                s.impedance_label()
            ),
            (None, Some(e)) => format!("solve failed: {e}"),
            (None, None) => "not solved".into(),
        }
    }
}

pub struct AntennaStore {
    items: Vec<AntennaEntry>,
    dir: Option<PathBuf>,
    models: RefCell<HashMap<String, Arc<AntennaModel>>>,
    patterns: RefCell<HashMap<String, Arc<Pattern>>>,
    /// Patterns re-solved over another ground, by (antenna id, εr bits,
    /// σ bits). Kept in memory only: they are quick to work out again.
    ground_patterns: Arc<Mutex<HashMap<GroundKey, GroundState>>>,
    /// Called when a background ground solve finishes.
    repaint: Option<Arc<dyn Fn() + Send + Sync>>,
}

type GroundKey = (String, u64, u64);

enum GroundState {
    Running,
    Done(Arc<Pattern>),
    Failed,
}

impl AntennaStore {
    /// Open the library in the per-user config directory (or `$TRAYZERS_CONFIG_DIR`).
    pub fn load() -> Self {
        Self::open(crate::locations::config_dir())
    }

    pub fn open(dir: Option<PathBuf>) -> Self {
        let mut store = Self {
            items: Vec::new(),
            dir,
            models: RefCell::new(HashMap::new()),
            patterns: RefCell::new(HashMap::new()),
            ground_patterns: Arc::default(),
            repaint: None,
        };
        if let Some(path) = store.index_path() {
            match fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(v) => {
                        store.items = v
                            .get("antennas")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(AntennaEntry::from_json).collect())
                            .unwrap_or_default();
                    }
                    Err(e) => log::warn!("antennas: {} is not valid JSON: {e}", path.display()),
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => log::warn!("antennas: cannot read {}: {e}", path.display()),
            }
        }
        store.sort();
        store
    }

    #[allow(dead_code)]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn items(&self) -> &[AntennaEntry] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn index_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(INDEX_FILE))
    }

    fn antenna_dir(&self, id: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(ANTENNA_DIR).join(id))
    }

    fn sort(&mut self) {
        self.items.sort_by_cached_key(|a| a.name.to_lowercase());
    }

    fn write_index(&self) -> io::Result<()> {
        let Some(path) = self.index_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let doc = json!({
            "version": 1,
            "antennas": self.items.iter().map(AntennaEntry::to_json).collect::<Vec<_>>(),
        });
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&doc)?)?;
        fs::rename(&tmp, &path)
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|a| a.id == id)
    }

    /// Entry whose name matches, ignoring case and surrounding space.
    pub fn find_name(&self, name: &str) -> Option<usize> {
        let want = name.trim().to_lowercase();
        self.items
            .iter()
            .position(|a| a.name.to_lowercase() == want)
    }

    /// Entries matching every whitespace-separated token of `query` in the
    /// name, format or source file. An empty query matches everything.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let tokens: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                tokens.is_empty() || {
                    let hay = format!(
                        "{} {} {}",
                        a.name.to_lowercase(),
                        a.format.to_lowercase(),
                        a.source_file.to_lowercase()
                    );
                    tokens.iter().all(|t| hay.contains(t.as_str()))
                }
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Name for an import: the model title, else the file stem, made unique.
    fn unique_name(&self, title: &str, source_file: &str) -> String {
        let base = {
            let t = title.trim();
            if t.is_empty() {
                Path::new(source_file)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("antenna")
                    .to_string()
            } else {
                t.to_string()
            }
        };
        if self.find_name(&base).is_none() {
            return base;
        }
        for n in 2.. {
            let candidate = format!("{base} ({n})");
            if self.find_name(&candidate).is_none() {
                return candidate;
            }
        }
        unreachable!()
    }

    /// Publish every frequency in one operation. A failed sweep should not
    /// leave a partial antenna list or orphaned pattern files.
    pub fn add_patterns(
        &mut self,
        source: &str,
        patterns: Vec<super::formats::field::Imported>,
    ) -> io::Result<Vec<String>> {
        let mut ids = vec![];
        let result = (|| {
            for item in patterns {
                let pattern = item.pattern;
                let mhz = pattern.freq_mhz;
                let title = format!("{} · {mhz:.6} MHz", super::formats::stem(source));
                let name = self.unique_name(&title, source);
                let id = new_id(&name);
                if let Some(dir) = self.antenna_dir(&id) {
                    fs::create_dir_all(dir.parent().unwrap())?;
                    fs::create_dir(&dir)?;
                    ids.push(id.clone());
                    pattern.write_to(&dir.join(PATTERN_FILE))?;
                } else {
                    ids.push(id.clone());
                    self.patterns
                        .borrow_mut()
                        .insert(id.clone(), Arc::new(pattern.clone()));
                }
                let (gain, el, az) = pattern.peak();
                let summary = format!(
                    "Fixed pattern · peak {gain:+.2} dBi at {el}° elevation, {az}° azimuth"
                );
                self.items.push(AntennaEntry {
                    id,
                    name,
                    format: item.format.into(),
                    source_file: source.into(),
                    imported_at: now_rfc3339(),
                    freq_mhz: mhz,
                    summary,
                    notes: item.notes,
                    solved: None,
                    error: None,
                    fixed_components: Some(item.polarized),
                });
            }
            self.sort();
            self.write_index()
        })();
        if let Err(e) = result {
            self.items.retain(|i| !ids.contains(&i.id));
            for id in ids {
                self.patterns.borrow_mut().remove(&id);
                if let Some(dir) = self.antenna_dir(&id) {
                    let _ = fs::remove_dir_all(dir);
                }
            }
            return Err(e);
        }
        Ok(ids)
    }

    /// Add an imported model. Returns the index of the new entry.
    pub fn add(
        &mut self,
        model: &AntennaModel,
        format: Format,
        source_file: &str,
    ) -> io::Result<usize> {
        let name = self.unique_name(&model.title, source_file);
        let id = new_id(&name);
        if let Some(dir) = self.antenna_dir(&id) {
            fs::create_dir_all(&dir)?;
            let tmp = dir.join("model.json.tmp");
            fs::write(&tmp, serde_json::to_string_pretty(&model.to_json())?)?;
            fs::rename(&tmp, dir.join(MODEL_FILE))?;
        }
        self.models
            .borrow_mut()
            .insert(id.clone(), Arc::new(model.clone()));
        self.items.push(AntennaEntry {
            id: id.clone(),
            name,
            format: format.label().to_string(),
            source_file: Path::new(source_file)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(source_file)
                .to_string(),
            imported_at: now_rfc3339(),
            freq_mhz: model.freq_mhz,
            summary: model.summary(),
            notes: model.notes.clone(),
            fixed_components: None,
            solved: None,
            error: None,
        });
        self.sort();
        self.write_index()?;
        Ok(self.find(&id).expect("entry just added"))
    }

    pub fn rename(&mut self, idx: usize, name: &str) -> io::Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "name is empty"));
        }
        if self.find_name(name).is_some_and(|i| i != idx) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("an antenna named {name} already exists"),
            ));
        }
        let id = self.items[idx].id.clone();
        self.items[idx].name = name.to_string();
        self.sort();
        let _ = id;
        self.write_index()
    }

    pub fn remove(&mut self, idx: usize) -> io::Result<()> {
        let entry = self.items.remove(idx);
        self.models.borrow_mut().remove(&entry.id);
        self.patterns.borrow_mut().remove(&entry.id);
        self.forget_ground_patterns(&entry.id);
        if let Some(dir) = self.antenna_dir(&entry.id) {
            let _ = fs::remove_dir_all(dir);
        }
        self.write_index()
    }

    /// The normalised model of entry `idx` (cached after the first read).
    pub fn model(&self, idx: usize) -> Option<Arc<AntennaModel>> {
        let entry = self.items.get(idx)?;
        if entry.fixed_components.is_some() {
            return None;
        }
        let id = &entry.id;
        if let Some(m) = self.models.borrow().get(id) {
            return Some(Arc::clone(m));
        }
        let path = self.antenna_dir(id)?.join(MODEL_FILE);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                log::warn!("antennas: cannot read {}: {e}", path.display());
                return None;
            }
        };
        let v: Value = serde_json::from_str(&text).ok()?;
        match AntennaModel::from_json(&v) {
            Ok(m) => {
                let m = Arc::new(m);
                self.models.borrow_mut().insert(id.clone(), Arc::clone(&m));
                Some(m)
            }
            Err(e) => {
                log::warn!("antennas: {} is not a valid model: {e}", path.display());
                None
            }
        }
    }

    /// The solved pattern of entry `idx`, if it has one (cached after the first read).
    pub fn pattern(&self, idx: usize) -> Option<Arc<Pattern>> {
        let entry = self.items.get(idx)?;
        if entry.fixed_components.is_none() {
            entry.solved.as_ref()?;
        }
        if let Some(p) = self.patterns.borrow().get(&entry.id) {
            return Some(Arc::clone(p));
        }
        let path = self.antenna_dir(&entry.id)?.join(PATTERN_FILE);
        match Pattern::read_from(&path) {
            Ok(p) => {
                let p = Arc::new(p);
                self.patterns
                    .borrow_mut()
                    .insert(entry.id.clone(), Arc::clone(&p));
                Some(p)
            }
            Err(e) => {
                log::warn!("antennas: cannot read {}: {e}", path.display());
                None
            }
        }
    }

    /// Have `f` called (from another thread) when a pattern asked for with
    /// [`Self::pattern_over`] becomes available.
    pub fn set_repaint(&mut self, f: impl Fn() + Send + Sync + 'static) {
        self.repaint = Some(Arc::new(f));
    }

    /// The pattern of entry `idx` over `ground` (εr, σ S/m) instead of the
    /// ground in its model; None leaves the model's ground. An antenna
    /// modelled in free space has no ground to replace and is returned as it
    /// is. The first request for a ground starts a solve in the background
    /// and returns the model's own pattern until that finishes.
    pub fn pattern_over(&self, idx: usize, ground: Option<(f64, f64)>) -> Option<Arc<Pattern>> {
        let base = self.pattern(idx)?;
        let Some((eps_r, sigma)) = ground else {
            return Some(base);
        };
        let Some(model) = self.model(idx) else {
            return Some(base);
        };
        match model.ground {
            Ground::FreeSpace => return Some(base),
            Ground::Real { eps_r: e, sigma: s }
                if (e - eps_r).abs() < 1e-9 && (s - sigma).abs() < 1e-12 =>
            {
                return Some(base)
            }
            _ => {}
        }
        let key: GroundKey = (self.items[idx].id.clone(), eps_r.to_bits(), sigma.to_bits());
        let mut cache = self.ground_patterns.lock().unwrap();
        match cache.get(&key) {
            Some(GroundState::Done(p)) => return Some(Arc::clone(p)),
            Some(_) => return Some(base),
            None => {}
        }
        cache.insert(key.clone(), GroundState::Running);
        drop(cache);
        let cache = Arc::clone(&self.ground_patterns);
        let name = self.items[idx].name.clone();
        let repaint = self.repaint.clone();
        std::thread::Builder::new()
            .name(format!("ground solve {}", key.0))
            .spawn(move || {
                let mut over = (*model).clone();
                over.ground = Ground::Real { eps_r, sigma };
                let label = format!("Antenna ground solve · {name} · εr {eps_r}, σ {sigma}");
                let state = match crate::priority::run(label, || mom::solve_with(&over, crate::priority::active)) {
                    Ok(s) => GroundState::Done(Arc::new(s.pattern)),
                    Err(e) => {
                        log::warn!(
                            "antenna {}: solve over εr {eps_r}, σ {sigma} failed: {e}",
                            key.0
                        );
                        GroundState::Failed
                    }
                };
                // Only if nobody dropped the request meanwhile (a re-solve
                // or a removal of the antenna).
                if let Some(slot) = cache.lock().unwrap().get_mut(&key) {
                    *slot = state;
                }
                if let Some(f) = repaint {
                    f();
                }
            })
            .expect("spawn ground solve thread");
        Some(base)
    }

    /// Ground solves still running in the background.
    pub fn ground_solves_running(&self) -> usize {
        self.ground_patterns
            .lock()
            .unwrap()
            .values()
            .filter(|s| matches!(s, GroundState::Running))
            .count()
    }

    fn forget_ground_patterns(&self, id: &str) {
        self.ground_patterns
            .lock()
            .unwrap()
            .retain(|k, _| k.0 != id);
    }

    /// Record a finished solve: write the pattern and the summary.
    pub fn set_solution(&mut self, idx: usize, solution: &Solution) -> io::Result<()> {
        let id = self.items[idx].id.clone();
        if let Some(dir) = self.antenna_dir(&id) {
            fs::create_dir_all(&dir)?;
            let tmp = dir.join("pattern.bin.tmp");
            solution.pattern.write_to(&tmp)?;
            fs::rename(&tmp, dir.join(PATTERN_FILE))?;
        }
        self.forget_ground_patterns(&id);
        self.patterns
            .borrow_mut()
            .insert(id, Arc::new(solution.pattern.clone()));
        self.items[idx].solved = Some(SolveSummary::from_solution(solution));
        self.items[idx].error = None;
        self.write_index()
    }

    pub fn set_error(&mut self, idx: usize, error: String) -> io::Result<()> {
        self.items[idx].error = Some(error);
        self.write_index()
    }
}

/// Current time as RFC 3339 seconds.
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// A new identifier: a slug of `name` plus the time, so two imports of the
/// same file never collide.
pub fn new_id(name: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!(
        "{}_{:x}{:02x}",
        slug(name),
        nanos as u64 & 0xFFFF_FFFF_FFFF,
        seq & 0xFF
    )
}

/// File-system-safe stem for a name.
pub fn slug(name: &str) -> String {
    let mut s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "item".into()
    } else {
        s
    }
}

// ---------------------------------------------------------------- solving

#[derive(Clone, Debug)]
enum JobState {
    Running,
    Done(Box<Solution>),
    Failed(String),
}

/// Background solves, one thread per antenna; the app drains finished ones
/// each frame with [`SolveQueue::take_finished`].
#[derive(Clone, Default)]
pub struct SolveQueue {
    jobs: Arc<Mutex<Vec<(String, JobState)>>>,
}

impl SolveQueue {
    /// Start solving `model` for antenna `id` unless it is already running.
    pub fn start(&self, id: &str, model: Arc<AntennaModel>, on_done: impl Fn() + Send + 'static) {
        {
            let mut jobs = self.jobs.lock().unwrap();
            if jobs
                .iter()
                .any(|(j, s)| j == id && matches!(s, JobState::Running))
            {
                return;
            }
            jobs.retain(|(j, _)| j != id);
            jobs.push((id.to_string(), JobState::Running));
        }
        let jobs = Arc::clone(&self.jobs);
        let id = id.to_string();
        std::thread::Builder::new()
            .name(format!("solve {id}"))
            .spawn(move || {
                let t0 = std::time::Instant::now();
                let name = if model.title.is_empty() { &id } else { &model.title };
                let label = format!("Antenna solve · {name} · {} MHz", model.freq_mhz);
                let result = crate::priority::run(label, || mom::solve_with(&model, crate::priority::active));
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                match &result {
                    Ok(s) => log::info!(
                        "antenna {id}: solved {} unknowns in {ms:.0} ms, peak {:+.1} dBi",
                        s.unknowns,
                        s.pattern.peak().0
                    ),
                    Err(e) => log::warn!("antenna {id}: solve failed after {ms:.0} ms: {e}"),
                }
                let state = match result {
                    Ok(s) => JobState::Done(Box::new(s)),
                    Err(e) => JobState::Failed(e),
                };
                let mut jobs = jobs.lock().unwrap();
                if let Some(j) = jobs.iter_mut().find(|(j, _)| *j == id) {
                    j.1 = state;
                }
                drop(jobs);
                on_done();
            })
            .expect("spawn solver thread");
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .any(|(j, s)| j == id && matches!(s, JobState::Running))
    }

    pub fn running_count(&self) -> usize {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, s)| matches!(s, JobState::Running))
            .count()
    }

    /// Remove and return every finished job.
    pub fn take_finished(&self) -> Vec<(String, Result<Solution, String>)> {
        let mut jobs = self.jobs.lock().unwrap();
        let mut out = Vec::new();
        jobs.retain(|(id, state)| match state {
            JobState::Running => true,
            JobState::Done(s) => {
                out.push((id.clone(), Ok((**s).clone())));
                false
            }
            JobState::Failed(e) => {
                out.push((id.clone(), Err(e.clone())));
                false
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::antenna::model::Ground;
    use crate::antenna::pattern::Pattern;
    use num_complex::Complex64;

    fn temp_dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("trayzers_antennas_{}_{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn add_rename_solve_remove_round_trip() {
        let dir = temp_dir("rt");
        let mut s = AntennaStore::open(Some(dir.clone()));
        let m = AntennaModel::dipole(14.1, 10.0, Ground::Perfect);
        let i = s.add(&m, Format::Eznec, "/tmp/Dipole.ez").unwrap();
        assert_eq!(s.items()[i].name, "14.1 MHz dipole");
        assert_eq!(s.items()[i].source_file, "Dipole.ez");
        assert_eq!(s.items()[i].format, "EZNEC");
        // Same title again gets a numbered name.
        let j = s.add(&m, Format::Mmana, "dipole.maa").unwrap();
        assert_eq!(s.items()[j].name, "14.1 MHz dipole (2)");
        assert_eq!(s.search("mmana"), vec![j]);
        assert_eq!(s.search("").len(), 2);

        let model = s.model(i).expect("model loads");
        assert_eq!(*model, m);

        let mut pattern = Pattern::empty(14.1, 0);
        let k = pattern.index(30, 90);
        pattern.total[k] = 7.5;
        let sol = Solution {
            pattern,
            impedances: vec![Complex64::new(72.0, 5.0)],
            input_power_w: 0.01,
            efficiency: 0.99,
            unknowns: 20,
            notes: vec!["test".into()],
        };
        s.set_solution(i, &sol).unwrap();
        let st = s.items()[i].solved.as_ref().unwrap();
        assert_eq!((st.peak_el_deg, st.peak_az_deg), (30, 90));
        assert_eq!(st.impedance_label(), "72.0 +5.0j Ω");
        s.rename(i, "Home dipole").unwrap();
        // Renaming re-sorts the list, so look the entry up again.
        let i = s.find_name("Home dipole").unwrap();
        assert!(s.rename(i, "14.1 MHz dipole (2)").is_err());

        let again = AntennaStore::open(Some(dir.clone()));
        assert_eq!(again.items(), s.items());
        let i2 = again.find_name("home dipole").unwrap();
        let p = again.pattern(i2).expect("pattern loads");
        assert!((p.at(30, 90) - 7.5).abs() < 1e-6);
        assert!(again
            .pattern(again.find_name("14.1 MHz dipole (2)").unwrap())
            .is_none());

        let mut again = again;
        let id = again.items()[i2].id.clone();
        again.remove(i2).unwrap();
        assert!(again.find(&id).is_none());
        assert!(!dir.join(ANTENNA_DIR).join(&id).exists());
        assert_eq!(AntennaStore::open(Some(dir.clone())).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pattern_over_another_ground_is_solved_in_the_background() {
        let dir = temp_dir("ground");
        let mut s = AntennaStore::open(Some(dir.clone()));
        let avg = Ground::Real {
            eps_r: 13.0,
            sigma: 0.005,
        };
        let m = AntennaModel::dipole(14.1, 10.0, avg);
        let i = s.add(&m, Format::Builtin, "test").unwrap();
        s.set_solution(i, &mom::solve(&m).unwrap()).unwrap();
        let base = s.pattern(i).unwrap();
        // No ground, or the model's own, is the stored pattern itself.
        assert!(Arc::ptr_eq(&s.pattern_over(i, None).unwrap(), &base));
        assert!(Arc::ptr_eq(
            &s.pattern_over(i, Some((13.0, 0.005))).unwrap(),
            &base
        ));
        // Sea water: the stored pattern at first, the new one once solved.
        let sea = Some((80.0, 5.0));
        assert!(Arc::ptr_eq(&s.pattern_over(i, sea).unwrap(), &base));
        let t0 = std::time::Instant::now();
        while s.ground_solves_running() > 0 {
            assert!(t0.elapsed().as_secs() < 60, "ground solve did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let over = s.pattern_over(i, sea).unwrap();
        assert!(!Arc::ptr_eq(&over, &base));
        let worst = (0..=90)
            .flat_map(|el| (0..360).step_by(15).map(move |az| (el, az)))
            .map(|(el, az)| {
                (over.gain(el as f64, az as f64) - base.gain(el as f64, az as f64)).abs()
            })
            .filter(|d| d.is_finite())
            .fold(0.0f32, f32::max);
        assert!(worst > 0.5, "the ground made no difference ({worst} dB)");
        // A new solution drops the patterns worked out for the old one.
        s.set_solution(i, &mom::solve(&m).unwrap()).unwrap();
        assert!(Arc::ptr_eq(
            &s.pattern_over(i, sea).unwrap(),
            &s.pattern(i).unwrap()
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_are_unique_and_safe() {
        let a = new_id("Home / Tower #2");
        let b = new_id("Home / Tower #2");
        assert_ne!(a, b);
        assert!(a.starts_with("home_tower_2_"));
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        assert_eq!(slug("***"), "item");
    }

    #[test]
    fn queue_reports_failures() {
        let q = SolveQueue::default();
        let mut m = AntennaModel::dipole(14.1, 10.0, Ground::Perfect);
        m.sources.clear(); // invalid: the solver refuses it
        q.start("x", Arc::new(m), || {});
        let t0 = std::time::Instant::now();
        loop {
            let done = q.take_finished();
            if !done.is_empty() {
                assert_eq!(done[0].0, "x");
                assert!(done[0].1.is_err());
                break;
            }
            assert!(t0.elapsed().as_secs() < 20, "solver did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!q.is_running("x"));
    }
}
