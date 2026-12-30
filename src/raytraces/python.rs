//! Explicit, local Python bindings. Merely reading a benchmark, displaying an
//! editor or starting Trayzers must never execute an interpreter.
use crate::i18n::tr;
mod worker;
use super::{Control, Method, Profile};
use hf_raytracers::{
    Backend, Error, ExternalLaunch, ExternalSolver, Geometry, Leg, Medium, Settings,
};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::Instant;
use worker::Worker;

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub(super) struct Spec {
    id: String,
    name: String,
    version: String,
    geometries: Vec<String>,
    modes: Vec<String>,
    backends: Vec<String>,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub(super) struct Registration {
    pub key: u64,
    pub label: String,
    python: String,
    source: String,
    factory: String,
    spec: Spec,
    enabled: bool,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub(super) struct Report {
    pub key: u64,
    pub split: bool,
    pub revision: String,
    pub python: String,
    pub sdk: String,
    pub spec: Spec,
    pub policy: String,
    pub setup_ms: f64,
    pub compute_ms: f64,
    pub calls: usize,
    pub legs: usize,
}
impl Report {
    pub fn summary(&self) -> String {
        format!("{} {} · Python {} · pytrazers {} · {}\nWorker setup {:.3} s · Python trace {:.3} s · {} batches · {} legs\nRevision {}",
            self.spec.id,self.spec.version,self.python,self.sdk,self.policy,self.setup_ms/1000.,self.compute_ms/1000.,self.calls,self.legs,self.revision)
    }
}

static REGISTRY: LazyLock<RwLock<Vec<Registration>>> = LazyLock::new(|| {
    let saved = crate::locations::config_dir()
        .and_then(|dir| std::fs::read(dir.join("settings.json")).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| serde_json::from_value(v.get("pytrazers")?.clone()).ok())
        .unwrap_or_default();
    RwLock::new(saved)
});

impl Registration {
    pub fn method(&self) -> Method {
        Method::External(self.key, self.spec.modes.iter().any(|x| x == "O"))
    }
    fn validate(&self) -> Result<(), String> {
        if !std::path::Path::new(&self.python).is_absolute()
            || (!self.source.starts_with("entry:")
                && !std::path::Path::new(&self.source).is_absolute())
        {
            return Err(
                "Choose an absolute interpreter path and a solver file or entry:name.".into(),
            );
        }
        Ok(())
    }
}

pub(super) fn registered() -> Vec<Registration> {
    REGISTRY
        .read()
        .unwrap()
        .iter()
        .filter(|r| r.enabled)
        .cloned()
        .collect()
}
pub(super) fn problem(
    options: &super::Options,
    geometry: Geometry,
    backend: Backend,
) -> Option<&'static str> {
    if options.ensemble {
        return None;
    }
    let Method::External(key, _) = options.method else {
        return None;
    };
    let rows = REGISTRY.read().unwrap();
    let Some(r) = rows.iter().find(|r| r.key == key && r.enabled) else {
        return Some("Python solver missing or disabled. Check Settings → Python raytracers.");
    };
    let spec = &r.spec;
    let (required,message)=match geometry{
        Geometry::Section=>("section","This Python solver does not support 2D sections."),
        Geometry::Sweep=>("sweep","This Python solver does not support 2.5D maps."),
        Geometry::Volume=>("volume","This Python solver needs a planar route. Choose a 2.5D map or a great-circle-only slice."),
    };
    if !spec.geometries.iter().any(|g| g == required) {
        return Some(message);
    }
    match backend {
        Backend::Gpu if !spec.backends.iter().any(|b| b == "gpu") => {
            Some("This Python solver does not support Force GPU.")
        }
        Backend::Cpu if !spec.backends.iter().any(|b| b == "cpu") => {
            Some("This Python solver does not support Force CPU.")
        }
        _ => None,
    }
}
pub(super) fn verification_geometry(method: Method) -> Geometry {
    if let Method::External(key, _) = method {
        if let Some(r) = registered().iter().find(|r| r.key == key) {
            if !r.spec.geometries.iter().any(|g| g == "sweep") {
                return if r.spec.geometries.iter().any(|g| g == "section") {
                    Geometry::Section
                } else {
                    Geometry::Volume
                };
            }
        }
    }
    Geometry::Sweep
}

pub(super) fn name(key: u64) -> String {
    REGISTRY
        .read()
        .unwrap()
        .iter()
        .find(|r| r.key == key)
        .map(|r| format!("Python · {}", r.label))
        .unwrap_or_else(|| format!("Missing Python solver {key:x}"))
}

#[derive(Default)]
struct Editor {
    open: bool,
    draft: Registration,
    pending: Option<std::thread::JoinHandle<Result<(Registration, String), String>>>,
    notice: String,
}
fn persist(rows: Vec<Registration>) -> Result<(), String> {
    crate::compute::save_setting("pytrazers", serde_json::json!(rows))?;
    *REGISTRY.write().unwrap() = rows;
    Ok(())
}

pub(crate) fn controls(ui: &mut egui::Ui) {
    static EDITOR: LazyLock<Mutex<Editor>> = LazyLock::new(Default::default);
    let mut state = EDITOR.lock().unwrap();
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(tr("Python raytracers"));
        if ui.button(tr("Manage…")).clicked() {
            state.open = true;
        }
        ui.label(crate::i18n::msg("{0} enabled", &[&registered().len()]));
    });
    if !state.open && state.pending.is_none() {
        return;
    }
    let mut open = state.open;
    if state.pending.as_ref().is_some_and(|h| h.is_finished()) {
        let result = state
            .pending
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err("Probe failed.".into()));
        state.notice = match result.and_then(|(r, summary)| {
            let mut rows = REGISTRY.read().unwrap().clone();
            rows.retain(|old| old.key != r.key);
            rows.push(r);
            persist(rows)?;
            Ok(summary)
        }) {
            Ok(summary) => {
                state.draft = Registration::default();
                summary
            }
            Err(e) => e,
        };
    }
    if state.pending.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
    egui::Window::new(tr("Python raytracers"))
        .open(&mut open)
        .default_width(650.)
        .vscroll(true)
        .show(ui.ctx(), |ui| {
            let busy = state.pending.is_some();
            ui.add_enabled_ui(!busy, |ui| state.edit(ui));
            if busy {
                ui.spinner();
            }
            ui.label(tr(&state.notice));
        });
    state.open = open;
}

impl Editor {
    fn edit(&mut self, ui: &mut egui::Ui) {
        let mut rows = REGISTRY.read().unwrap().clone();
        let mut remove = None;
        let mut save = false;
        for r in &mut rows {
            ui.push_id(r.key, |ui| {
                ui.horizontal(|ui| {
                    save |= ui.checkbox(&mut r.enabled, &r.label).changed();
                    if ui.button(tr("Edit")).clicked() {
                        self.draft = r.clone();
                    }
                    if ui.button(tr("Remove")).clicked() {
                        remove = Some(r.key);
                    }
                });
                ui.small(format!(
                    "{} {} · {} · {}",
                    r.spec.id,
                    r.spec.version,
                    r.spec.geometries.join(", "),
                    r.spec.backends.join(", ")
                ));
            });
        }
        if save || remove.is_some() {
            rows.retain(|r| Some(r.key) != remove);
            if let Err(e) = persist(rows) {
                self.notice = e;
            } else if remove == Some(self.draft.key) {
                self.draft = Registration::default();
            }
        }
        ui.separator();
        ui.strong(if self.draft.key == 0 {
            tr("Add a solver")
        } else {
            tr("Edit solver")
        });
        ui.label(tr("Choose a Python environment with pytrazers installed. A trusted solver runs with your user permissions."));
        let d = &mut self.draft;
        if d.factory.is_empty() && d.source.is_empty() {
            d.factory = "Solver".into();
        }
        egui::Grid::new("python_binding")
            .num_columns(3)
            .show(ui, |ui| {
                let python_hint = "/usr/local/bin/python3 or /opt/anaconda3/envs/rays/bin/python or /Users/me/.venv/bin/python";
                for (label, value, hint) in [
                    ("Python path", &mut d.python, python_hint),
                    ("Solver file or entry:name", &mut d.source, ""),
                ] {
                    ui.label(tr(label));
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .hint_text(egui::RichText::new(hint).small())
                            .min_size(egui::vec2(405., 0.)),
                    );
                    if ui.button(tr("Browse…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            *value = p.display().to_string();
                        }
                    }
                    ui.end_row();
                }
                ui.label(tr("Class Name"));
                ui.add_enabled(
                    !d.source.starts_with("entry:"),
                    egui::TextEdit::singleline(&mut d.factory),
                );
                ui.end_row();
                ui.label(tr("Label (optional)"));
                ui.text_edit_singleline(&mut d.label);
                ui.end_row();
            });
        ui.horizontal(|ui| {
            if ui.button(tr("Trust, check and save")).clicked() {
                let draft = self.draft.clone();
                self.notice = "Checking interpreter and solver…".into();
                self.pending = Some(std::thread::spawn(move || {
                    crate::job_log::run("Python raytracer check", || draft.probe())
                }));
                ui.ctx().request_repaint();
            }
            if ui.button(tr("New")).clicked() {
                self.draft = Registration::default();
                self.notice.clear();
            }
        });
    }
}

impl Registration {
    fn probe(mut self) -> Result<(Self, String), String> {
        let (_child, hello) = Worker::open(&self, &Control::default())?;
        if self.key == 0 {
            self.key = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos() as u64;
        } else if hello.spec.id != self.spec.id {
            return Err("Solver ID changed. Add this as a new registration.".into());
        }
        self.enabled = true;
        self.spec = hello.spec;
        if self.label.trim().is_empty() {
            self.label = self.spec.name.clone();
        }
        let summary = format!(
            "Saved {} · Python {} · pytrazers {}",
            self.label, hello.python, hello.sdk
        );
        Ok((self, summary))
    }
}

pub(super) struct Session {
    worker: Mutex<Worker>,
    error: Mutex<Option<String>>,
    profile: Profile,
    devices: std::sync::atomic::AtomicU8,
    policy: &'static str,
    spec: Spec,
}

impl Session {
    pub fn start(
        method: Method,
        geometry: Geometry,
        air: &super::medium::Atmosphere,
        profile: &Profile,
        ctl: &Control,
        epoch: i64,
        max_hops: usize,
    ) -> Result<Option<Self>, String> {
        let Method::External(key, split) = method else {
            return Ok(None);
        };
        profile.python_setup();
        let r = registered()
            .into_iter()
            .find(|r| r.key == key)
            .ok_or("Python solver missing or disabled. Check Settings → Python raytracers.")?;
        let start = Instant::now();
        let (mut worker, mut report) = Worker::open(&r, ctl)?;
        if report.spec.id != r.spec.id || report.split != split {
            return Err("Python solver identity or modes changed. Recheck it in Settings.".into());
        }
        let geometry = match geometry {
            Geometry::Volume => "volume",
            Geometry::Sweep => "sweep",
            Geometry::Section => "section",
        };
        let policy = match profile.backend {
            Backend::Gpu => "gpu",
            Backend::Cpu => "cpu",
            _ => "auto",
        };
        if !report.spec.geometries.iter().any(|g| g == geometry) {
            return Err(format!("{} does not support {geometry} geometry.", r.label));
        }
        if policy != "auto" && !report.spec.backends.iter().any(|b| b == policy) {
            return Err(format!(
                "{} does not support forced {policy} tracing.",
                r.label
            ));
        }
        worker.prepare(air, ctl, geometry, policy, epoch, max_hops)?;
        report.policy = policy.into();
        report.setup_ms = start.elapsed().as_secs_f64() * 1000.;
        let spec = report.spec.clone();
        profile.python_start(report);
        Ok(Some(Self {
            devices: Default::default(),
            worker: Mutex::new(worker),
            error: Mutex::default(),
            profile: profile.clone(),
            policy,
            spec,
        }))
    }
    pub fn device_label(&self) -> &'static str {
        match self.devices.load(std::sync::atomic::Ordering::Relaxed) {
            1 => "CPU",
            2 => "GPU",
            3 => "CPU + GPU",
            _ => "No",
        }
    }
    pub fn check(&self) -> Result<(), String> {
        self.error.lock().unwrap().clone().map_or(Ok(()), Err)
    }
}

impl ExternalSolver for Session {
    fn propagate(
        &self,
        env: &dyn Medium,
        s: &Settings,
        shots: &[ExternalLaunch],
        ctl: &Control,
    ) -> Result<Vec<Leg>, Error> {
        let mut w = self.worker.lock().unwrap();
        if self.check().is_err() {
            return Err(Error::Invalid("Python worker stopped"));
        }
        let mut legs = Vec::with_capacity(shots.len());
        for part in shots.chunks(w.rows()) {
            let result = w.trace(env, s, part, ctl).and_then(|(batch, backend, ms)| {
                if !self.spec.backends.contains(&backend)
                    || (self.policy != "auto" && self.policy != backend)
                {
                    return Err(format!(
                        "Unexpected Python backend {backend} under {} policy.",
                        self.policy
                    ));
                }
                self.devices.fetch_or(
                    if backend == "gpu" { 2 } else { 1 },
                    std::sync::atomic::Ordering::Relaxed,
                );
                self.profile.python_batch(backend == "gpu", ms, batch.len());
                legs.extend(batch);
                Ok(())
            });
            if let Err(e) = result {
                *self.error.lock().unwrap() = Some(e);
                w.stop();
                return Err(if ctl.cancelled() {
                    Error::Cancelled
                } else {
                    Error::Invalid("Python raytrace failed")
                });
            }
        }
        Ok(legs)
    }
}

#[cfg(test)]
pub(super) fn register_fixture() -> u64 {
    let mut r = Registration {
        key: 12345678,
        python: std::env::var("PYTRAZERS_PYTHON").expect("set PYTRAZERS_PYTHON"),
        source: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/python_solver.py")
            .display()
            .to_string(),
        factory: "Solver".into(),
        label: "Virtual".into(),
        enabled: true,
        ..Default::default()
    };
    r.spec = Worker::open(&r, &Control::default()).unwrap().1.spec;
    let key = r.key;
    REGISTRY.write().unwrap().push(r);
    key
}
