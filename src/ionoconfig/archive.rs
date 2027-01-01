//! Immutable archive snapshots. The source file is retained verbatim alongside
//! a compact, checksummed geographic volume for offline use by every worker.
use crate::i18n::tr;
mod catalog;
mod decode;
mod storage;
mod ui;
pub use ui::Picker;

use super::{IonoConfig, IonoConfigStore, ModelType};
use crate::wamipe::Density;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    thread::JoinHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Source {
    Gis,
    Wam,
    Icon,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Gis => "GIS",
            Self::Wam => "WAM-IPE Archive",
            Self::Icon => "ICON SAMI3",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Gis => "gis",
            Self::Wam => "wam-ipe-archive",
            Self::Icon => "icon-sami3",
        }
    }
    pub fn full_name(self) -> &'static str {
        match self {
            Self::Gis => "Global Ionospheric Specification (GIS)",
            Self::Wam => "WAM-IPE · Archived 3D nowcasts",
            Self::Icon => "ICON Level 4.4 · SAMI3",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Self::Gis => "Hourly electron density from FORMOSAT-7/COSMIC-2 and ground GNSS. All 51 heights from 0–1,000 km are saved. TACC recommends using 100 km through low Earth orbit.",
            Self::Wam => "Recent 10-minute WRS files available on NOAA’s rolling archive. Includes all ion densities, temperatures and velocities. Electron density is the sum of seven ion species. Older ipe10 files can be imported.",
            Self::Icon => "Save the entire daily ZIP (about 4.4 GB), including all three grids, fields and times. Rays use the selected hourly geographic I-2 grid, with 100 heights from 90 to 1,200 km.",
        }
    }
    pub fn sources(self) -> &'static str {
        match self {
            Self::Gis => "Taiwan Analysis Center for COSMIC · TROPS Level 3",
            Self::Wam => "NOAA NCEP NOMADS · WAM-IPE WRS · ipe10",
            Self::Icon => "NASA SPDF · ICON L4-4",
        }
    }
    fn raw_name(self) -> &'static str {
        match self {
            Self::Icon => "source.zip",
            _ => "source.nc",
        }
    }
}

pub struct Snapshot {
    pub source: Source,
    pub density: Density,
    origin: String,
    bytes: u64,
}

impl Snapshot {
    pub fn description(&self) -> String {
        let d = &self.density;
        let g = &d.levels[0];
        format!(
            "{} · {} UTC · {} × {} × {} · {:.0}–{:.0} km",
            d.label,
            d.valid.format("%Y-%m-%d %H:%M"),
            g.nlat,
            g.nlon,
            d.heights.len(),
            d.heights[0],
            d.heights.last().unwrap()
        )
    }

    pub fn metadata(&self) -> Value {
        json!({"source": self.source.key(), "valid": self.density.valid.to_rfc3339(),
            "product": self.density.label, "origin": self.origin, "raw_bytes": self.bytes})
    }
}

impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.metadata().fmt(f)
    }
}

#[derive(Clone, Debug)]
struct Selection {
    source: Source,
    valid: DateTime<Utc>,
    label: String,
    url: String,
}

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    status: Mutex<String>,
}

impl Progress {
    fn checkpoint(&self) -> Result<(), String> {
        if crate::priority::active() { return Err("Download interrupted.".into()); }
        self.check()
    }
    fn check(&self) -> Result<(), String> {
        if self.cancel.load(Relaxed) {
            Err("Download cancelled.".into())
        } else {
            Ok(())
        }
    }
    fn show(&self, message: impl Into<String>) {
        *self.status.lock().unwrap() = message.into();
    }
}

struct Prepared {
    dir: tempfile::TempDir,
    snapshot: Arc<Snapshot>,
}
struct Job {
    activity: crate::job_log::Job,
    name: String,
    progress: Arc<Progress>,
    worker: JoinHandle<Result<Prepared, String>>,
}

#[derive(Default)]
pub struct Downloads {
    active: Option<Job>,
    pub result: Option<Result<String, String>>,
}

impl Downloads {
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn progress(&self, ui: &mut egui::Ui) {
        if let Some(job) = &self.active {
            ui.horizontal_wrapped(|ui| {
                if crate::priority::active() && !job.progress.cancel.load(Relaxed) {
                    ui.label(format!("{} · {}", job.name, tr("Paused")));
                } else {
                    ui.spinner();
                    ui.label(format!("{} · {}", job.name, job.progress.status.lock().unwrap()));
                }
                if ui
                    .add_enabled(
                        !job.progress.cancel.load(Relaxed),
                        egui::Button::new(tr("Cancel download")),
                    )
                    .clicked()
                {
                    job.progress.cancel.store(true, Relaxed);
                    job.progress.show("Cancelling…");
                }
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
}

impl IonoConfigStore {
    fn start_archive(
        &mut self,
        name: &str,
        selection: Selection,
        local: Option<PathBuf>,
    ) -> Result<(), String> {
        if self.downloads.busy() {
            return Err("A download is already running.".into());
        }
        let name = self.check_name(name, None).map_err(|e| e.to_string())?;
        let dir = self.stage_archive().map_err(|e| e.to_string())?;
        let progress = Arc::new(Progress::default());
        progress.show("Connecting…");
        let p = progress.clone();
        let source = selection.source.label();
        let label = if let Some(path) = &local {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            format!("Import · {source} · {name} · {file}")
        } else {
            let valid = selection.valid.format("%Y-%m-%d %H:%M");
            format!("Download · {source} · {name} · {valid} UTC")
        };
        let activity = crate::job_log::Job::background(label);
        let worker = std::thread::Builder::new()
            .name("archive-download".into())
            .spawn(move || {
                let parent = dir.path().parent().unwrap().to_owned();
                let mut staged = Some(dir);
                crate::priority::retry(|| {
                    p.check()?;
                    let dir = match staged.take() {
                        Some(dir) => dir,
                        None => tempfile::Builder::new().prefix(".download-").tempdir_in(&parent)
                            .map_err(|e| e.to_string())?,
                    };
                    p.show("Connecting…");
                    let result = decode::prepare(dir, selection.clone(), local.clone(), &p);
                    p.check()?;
                    result
                })
            })
            .map_err(|e| e.to_string())?;
        self.downloads = Downloads {
            active: Some(Job {
                activity,
                name,
                progress,
                worker,
            }),
            result: None,
        };
        Ok(())
    }

    pub fn poll_archive(&mut self) {
        if !self
            .downloads
            .active
            .as_ref()
            .is_some_and(|j| j.worker.is_finished())
        {
            return;
        }
        let job = self.downloads.active.take().unwrap();
        let result = job
            .worker
            .join()
            .unwrap_or_else(|_| Err("The archive reader failed.".into()))
            .and_then(|ready| {
                job.progress.check()?;
                self.commit_archive(&job.name, ready)
                    .map_err(|e| e.to_string())
            })
            .map(|i| self.items[i].id.clone());
        job.activity.complete(&result, job.progress.cancel.load(Relaxed));
        self.downloads.result = Some(result);
    }
}

#[cfg(test)]
pub(crate) mod tests;
