//! Explicit, local Python bindings. Merely reading a benchmark, displaying an
//! editor or starting Trayzers must never execute an interpreter.
mod continuations;
mod grids;
mod manager;
mod worker;
use super::{Control, Method, Profile};
use hf_raytracers::{
    Backend, Error, ExternalLaunch, ExternalSolver, Geometry, Leg, Medium, Settings,
};
pub(crate) use manager::Manager;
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
    #[serde(default)]
    shared_fields: Vec<String>,
    #[serde(default)]
    multi: bool,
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
#[serde(default)]
pub(super) struct Performance {
    pub batches: usize,
    pub legs: usize,
    pub reused: usize,
    pub elapsed_ms: f64,
    pub compute_ms: f64,
    pub codec_ms: f64,
    pub local_ms: f64,
    pub remote_ms: f64,
    pub host_ms: f64,
    pub requests: usize,
    pub remote_points: usize,
    pub local_points: usize,
}

impl Performance {
    pub fn add(&mut self, m: &Self) {
        self.batches += m.batches;
        self.legs += m.legs;
        self.reused += m.reused;
        self.elapsed_ms += m.elapsed_ms;
        self.compute_ms += m.compute_ms;
        self.codec_ms += m.codec_ms;
        self.local_ms += m.local_ms;
        self.remote_ms += m.remote_ms;
        self.host_ms += m.host_ms;
        self.requests += m.requests;
        self.remote_points += m.remote_points;
        self.local_points += m.local_points;
    }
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
    #[serde(default)]
    pub performance: Performance,
    #[serde(default)]
    pub grids: Vec<String>,
    #[serde(default)]
    pub protocol: u32,
    pub setup_ms: f64,
    pub compute_ms: f64,
    pub calls: usize,
    pub legs: usize,
}
impl Report {
    pub fn summary(&self) -> String {
        let mut info = format!("{} {} · Python {} · pytrazers {} · {}\nWorker setup {:.3} s · Python trace {:.3} s · {} batches · {} legs\nRevision {}",
            self.spec.id,self.spec.version,self.python,self.sdk,self.policy,self.setup_ms/1000.,self.compute_ms/1000.,self.calls,self.legs,self.revision);
        let p = &self.performance;
        if self.protocol >= 2 || p.requests > 0 || p.codec_ms > 0. {
            let math = (p.compute_ms - p.remote_ms - p.local_ms).max(0.);
            let transport = (p.elapsed_ms - p.compute_ms - p.codec_ms).max(0.)
                + (p.remote_ms - p.host_ms).max(0.);
            info.push_str(&format!("\nProtocol {} · local grids {} · {} reused hops\nSolver {:.1} ms · local lookup {:.1} ms · host sampling {:.1} ms · worker encoding/decoding {:.1} ms · other communication ≈ {:.1} ms\n{} local samples · {} host samples in {} requests",
                self.protocol,if self.grids.is_empty() {"none".into()} else {self.grids.join(", ")},p.reused,math,p.local_ms,p.host_ms,p.codec_ms,transport,
                p.local_points,p.remote_points,p.requests));
        }
        info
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
        fn check_file(value: &str, field: &str) -> Result<(), String> {
            if value.trim().is_empty() {
                return Err(format!("{field} is empty. Select a file with Browse."));
            }
            let path = std::path::Path::new(value);
            if !path.is_absolute() {
                return Err(format!(
                    "{field} must be an absolute path. Received '{value}'."
                ));
            }
            let meta = path
                .metadata()
                .map_err(|e| format!("Cannot access {field} '{value}'. {e}"))?;
            if !meta.is_file() {
                return Err(format!(
                    "{field} '{value}' is not a file. Choose the file inside the folder."
                ));
            }
            Ok(())
        }
        check_file(&self.python, "Python path")?;
        if let Some(entry) = self.source.strip_prefix("entry:") {
            if entry.trim().is_empty() || entry.chars().any(char::is_whitespace) {
                return Err("Enter the installed raytracer name after 'entry:' without spaces, for example entry:snell.".into());
            }
        } else {
            if self.source.trim().is_empty() {
                return Err("Choose a Python solver file or enter an installed entry point such as entry:snell.".into());
            }
            check_file(&self.source, "Solver file")?;
            if self.factory.trim().is_empty() {
                return Err(format!("Class Name is empty. Enter the class or factory defined in '{}', for example Solver.", self.source));
            }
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
    method_problem(options.method, geometry, backend)
}

pub(super) fn method_problem(
    method: Method,
    geometry: Geometry,
    backend: Backend,
) -> Option<&'static str> {
    let Method::External(key, _) = method else {
        return None;
    };
    let rows = REGISTRY.read().unwrap();
    let Some(r) = rows.iter().find(|r| r.key == key && r.enabled) else {
        return Some("Python solver missing or disabled. Check Library → Python Raytracers.");
    };
    if method != r.method() {
        return Some(
            "Python solver modes changed. Deselect the old entry and select the current solver.",
        );
    }
    let spec = &r.spec;
    let (required, message) = match geometry {
        Geometry::Section => (
            "section",
            "This Python solver does not support 2D sections.",
        ),
        Geometry::Sweep => ("sweep", "This Python solver does not support 2.5D raytracing."),
        Geometry::Volume => (
            "volume",
            "This Python solver does not support 3D paths. Choose Great-circle only.",
        ),
    };
    if !spec.geometries.iter().any(|g| g == required) {
        return Some(message);
    }
    r.backend_problem(backend)
}

impl Registration {
    pub(super) fn backend_problem(&self, backend: Backend) -> Option<&'static str> {
        let spec = &self.spec;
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

fn persist(rows: Vec<Registration>) -> Result<(), String> {
    crate::compute::save_setting("pytrazers", serde_json::json!(rows)).map_err(|e| {
        let path = crate::locations::config_dir()
            .unwrap_or_default()
            .join("settings.json");
        format!(
            "Could not save Python raytracers to {}. {e}",
            path.display()
        )
    })?;
    *REGISTRY.write().unwrap() = rows;
    Ok(())
}

impl Registration {
    fn probe(mut self, ctl: &Control) -> Result<(Self, String), String> {
        let (_child, hello) = Worker::open(&self, ctl)?;
        if self.key == 0 {
            self.key = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos() as u64;
            self.enabled = true;
        } else if hello.spec.id != self.spec.id {
            return Err(format!("Expected solver ID '{}' but '{}' reported '{}'. Add a new raytracer to use a different solver.", self.spec.id, self.source, hello.spec.id));
        }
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
    pub(super) local_fields: Vec<String>,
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
            .ok_or("Python solver missing or disabled. Check Library → Python Raytracers.")?;
        let start = Instant::now();
        let (mut worker, mut report) = Worker::open(&r, ctl)?;
        if report.spec.id != r.spec.id || report.split != split {
            return Err("Python solver identity or modes changed. Recheck it in Library → Python Raytracers.".into());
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
        report.grids = worker.grids.clone();
        report.policy = policy.into();
        report.setup_ms = start.elapsed().as_secs_f64() * 1000.;
        let spec = report.spec.clone();
        profile.python_start(report);
        Ok(Some(Self {
            devices: Default::default(),
            local_fields: worker.grids.clone(),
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
        for part in shots.chunks(w.rows(s)) {
            let result = w
                .trace(env, s, part, ctl)
                .and_then(|(batch, backend, timing)| {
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
                    self.profile.python_batch(backend == "gpu", &timing);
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
pub(crate) fn register_fixture() -> u64 {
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
    let mut rows = REGISTRY.write().unwrap();
    rows.retain(|row| row.key != key);
    rows.push(r);
    key
}
