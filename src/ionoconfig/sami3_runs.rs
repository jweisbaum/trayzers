//! A single background solve keeps the UI responsive and caps memory use.
//! Each config owns one durable result, replaced only on success.
use super::{IonoConfig, IonoConfigStore, ModelType};
use crate::ionomodel::{
    sami3::{self, Progress, Snapshot},
    NLAT, NLON,
};
use chrono::Utc;
use sami_rust::sami3::acceleration::Backend;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, Arc},
    thread::JoinHandle,
};

#[derive(Default)]
pub struct Runs {
    active: Option<Job>,
    pub messages: HashMap<String, String>,
}

struct Job {
    activity: crate::job_log::Job,
    id: String,
    progress: Arc<Progress>,
    worker: JoinHandle<Result<Snapshot, String>>,
}

impl Runs {
    pub fn active_id(&self) -> Option<&str> {
        self.active.as_ref().map(|j| j.id.as_str())
    }

    pub fn progress(&self) -> Option<(u32, bool)> {
        let p = &self.active.as_ref()?.progress;
        Some((p.percent.load(Relaxed), p.cancel.load(Relaxed)))
    }

    pub fn cancel(&self) {
        if let Some(j) = &self.active {
            j.progress.cancel.store(true, Relaxed);
        }
    }

    pub fn start(
        &mut self,
        c: &IonoConfig,
        wam: Option<&crate::wamipe::WamIpe>,
    ) -> Result<(), String> {
        if c.model != ModelType::Sami3 || self.active.is_some() {
            return Err("Select a SAMI3 config and wait for any current run to finish.".into());
        }
        let configured = c.values.clone();
        let progress = Arc::new(Progress::default());
        let p = Arc::clone(&progress);
        let now = Utc::now();
        let activity = crate::job_log::Job::background(format!("SAMI3 · {}", c.name));
        let values = match super::live::sami_values(&configured) {
            Ok(values) => values,
            Err(e) => {
                activity.fail(&e);
                return Err(e);
            }
        };
        let density = wam
            .filter(|_| values["initial"].as_key() == "wamipe")
            .and_then(|w| w.profiles.as_ref()?.density.clone());
        let backend = crate::compute::current();
        let worker = std::thread::Builder::new()
            .name("sami3".into())
            .spawn(move || {
                let mut snapshot = crate::priority::retry(|| {
                    if p.cancel.load(Relaxed) { return Err("Generation cancelled.".into()); }
                    p.percent.store(0, Relaxed);
                    sami3::generate_on(values.clone(), now, &p, backend, density.clone())
                })?;
                snapshot.values = configured;
                Ok(snapshot)
            })
            .map_err(|e| e.to_string())?;
        self.messages.remove(&c.id);
        self.active = Some(Job {
            activity,
            id: c.id.clone(),
            progress,
            worker,
        });
        Ok(())
    }
}

impl IonoConfigStore {
    pub fn poll_sami3(&mut self) {
        if !self
            .runs
            .active
            .as_ref()
            .is_some_and(|j| j.worker.is_finished())
        {
            return;
        }
        let job = self.runs.active.take().unwrap();
        let Some(idx) = self.find_id(&job.id) else {
            job.activity.cancel();
            return;
        };
        let c = &mut self.items[idx];
        let result = job
            .worker
            .join()
            .unwrap_or_else(|_| Err("SAMI3 worker stopped unexpectedly.".into()));
        let status = if job.progress.cancel.load(Relaxed) {
            Err("Generation cancelled.".to_owned())
        } else {
            result.and_then(|snapshot| {
                if snapshot.values != c.values || c.model != ModelType::Sami3 {
                    return Err("Settings changed during the run. Generate again.".to_owned());
                }
                if let Some(dir) = &self.dir {
                    save(dir, c, &snapshot)
                        .map_err(|e| format!("Could not save SAMI3 output. {e}"))?;
                }
                c.sami3 = Some(Arc::new(snapshot));
                Ok(())
            })
        };
        job.activity
            .complete(&status, job.progress.cancel.load(Relaxed));
        if let Err(msg) = status {
            self.runs.messages.insert(job.id, msg);
        }
    }

    pub(super) fn restore_sami3(&mut self) {
        let Some(dir) = &self.dir else { return };
        for c in self
            .items
            .iter_mut()
            .filter(|c| c.model == ModelType::Sami3)
        {
            match load(dir, c) {
                Ok(mut s) => {
                    super::live::freeze_sami_inputs(&mut s.values, Some(&s.used));
                    c.sami3 = Some(Arc::new(s));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    self.runs.messages.insert(
                        c.id.clone(),
                        format!("Could not read the saved run. {e} Generate again."),
                    );
                }
            }
            super::live::freeze_sami_inputs(&mut c.values, c.sami3.as_ref().map(|s| &s.used));
        }
    }

    pub(super) fn remove_sami3(&mut self, id: &str) {
        if self.runs.active_id() == Some(id) {
            self.runs.cancel();
        }
        self.runs.messages.remove(id);
        if let Some(path) = self.dir.as_ref().and_then(|d| path(d, id).ok()) {
            if let Err(e) = fs::remove_file(path) {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("Removing SAMI3 output: {e}");
                }
            }
        }
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid SAMI3 snapshot.")
}

fn path(dir: &Path, id: &str) -> io::Result<PathBuf> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(invalid());
    }
    Ok(dir.join("sami3").join(format!("{id}.bin")))
}

// A one-line JSON header and little-endian f32 density levels. A version
// change is required for any change to the axes, units or ordering.
fn save(dir: &Path, c: &IonoConfig, s: &Snapshot) -> io::Result<()> {
    let path = path(dir, &c.id)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let mut bytes = serde_json::to_vec(&json!({
        "version": 1, "config": c.to_json(),
        "field_steps": s.field_steps, "used": s.used, "wam_initial": s.wam_initial,
        "profile_backend": s.profile_backend.to_string(),
        "gpu_profiles": matches!(s.profile_backend, Backend::CubeCl | Backend::Wgpu),
        "valid_at": s.valid_at.to_rfc3339(), "completed_at": s.completed_at.to_rfc3339(),
    }))?;
    bytes.push(b'\n');
    bytes.reserve(s.levels.len() * NLAT * NLON * 4);
    for level in &s.levels {
        for n in &level.values {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, &path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn load(dir: &Path, c: &IonoConfig) -> io::Result<Snapshot> {
    let path = path(dir, &c.id)?;
    let heights = sami3::heights();
    let level_bytes = NLAT * NLON * 4;
    let size = heights.len() * level_bytes;
    if fs::metadata(&path)?.len() > (size + 65536) as u64 {
        return Err(invalid());
    }
    let bytes = fs::read(path)?;
    let end = bytes.iter().position(|&b| b == b'\n').ok_or_else(invalid)?;
    let header: Value = serde_json::from_slice(&bytes[..end])?;
    let data = &bytes[end + 1..];
    let mut stored = IonoConfig::from_json(&header["config"]).ok_or_else(invalid)?;
    if header["version"] != 1
        || data.len() != size
        || stored.id != c.id
        || stored.model != ModelType::Sami3
    {
        return Err(invalid());
    }
    // Retain the timestamp of an older, incompatible run without presenting
    // its grids as if they had been generated with the new settings.
    let old = &header["config"]["values"];
    // Earlier runs always used the altitude-only reference profile.
    if old.get("initial").is_none() {
        stored
            .values
            .insert("initial".into(), super::Val::Choice("reference".into()));
    }
    if let Some(utc) = old["utc"].as_str().filter(|t| !t.trim().is_empty()) {
        stored
            .values
            .insert("utc".into(), super::Val::Text(utc.into()));
    }
    if let Some(n) = old["seconds"]
        .as_f64()
        .filter(|&n| super::sami3::legacy_duration(n).is_none())
    {
        stored
            .values
            .insert("seconds".into(), super::Val::Number(n));
    }
    let time = |key: &str| {
        header[key]
            .as_str()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())
    };
    let mut levels = Vec::with_capacity(heights.len());
    for level in data.chunks_exact(level_bytes) {
        let values: Vec<_> = level
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        if values.iter().any(|&x| x.is_infinite() || x < 0.) || !values.iter().any(|&x| x > 0.) {
            return Err(invalid());
        }
        levels.push(sami3::grid(values));
    }
    Ok(Snapshot {
        field_steps: match header.get("field_steps") {
            None => [0; 3],
            Some(counts) => serde_json::from_value(counts.clone()).map_err(|_| invalid())?,
        },
        // Earlier snapshots either used direct wgpu or predated acceleration.
        profile_backend: match header["profile_backend"].as_str() {
            Some(name) => name.parse().map_err(|_| invalid())?,
            None if header["gpu_profiles"] == true => Backend::Wgpu,
            None => Backend::Cpu,
        },
        used: match header.get("used") {
            Some(v) => serde_json::from_value(v.clone()).map_err(|_| invalid())?,
            None => Default::default(),
        },
        wam_initial: header["wam_initial"].as_str().map(str::to_owned),
        values: stored.values,
        valid_at: time("valid_at")?,
        completed_at: time("completed_at")?,
        heights,
        levels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use crate::ionoconfig::Val;
    use crate::ionomodel::{self, Drivers, Env, Model, ModelLayer};
    use std::time::{Duration, Instant};

    fn finish(store: &mut IonoConfigStore) {
        let start = Instant::now();
        while store.runs.active_id().is_some() {
            assert!(start.elapsed() < Duration::from_secs(180));
            std::thread::sleep(Duration::from_millis(20));
            store.poll_sami3();
        }
    }

    #[test]
    fn wam_seed_is_used_and_recorded_in_the_saved_result() {
        use chrono::TimeZone;
        let dir = tempfile::tempdir().unwrap();
        let mut store = IonoConfigStore::open(Some(dir.path().to_owned()));
        let mut values = ModelType::Sami3.defaults();
        values.insert("initial".into(), Val::Choice("wamipe".into()));
        store.create("WAM seed", ModelType::Sami3, &values).unwrap();
        let c = &store.items[0];
        assert_eq!(c.values, values);
        let level = |n: f32| crate::realtime::LatLonGrid {
            nlat: 2,
            nlon: 2,
            lat0: -90.,
            lon0: 0.,
            dlat: 180.,
            dlon: 180.,
            values: vec![n, 3. * n, n, 3. * n],
        };
        let density = crate::wamipe::Density {
            valid: Utc.with_ymd_and_hms(2026, 12, 29, 23, 50, 0).unwrap(),
            label: "wrs 18z".into(),
            heights: vec![85., 120., 300., 500., 1000., 2000.],
            levels: [1e9, 1e10, 4e11, 8e10, 1e10, 1e9].map(level).into(),
        };
        let now = Utc.with_ymd_and_hms(2026, 12, 30, 0, 0, 20).unwrap();
        let snapshot = sami3::generate_on(
            values,
            now,
            &Progress::default(),
            crate::compute::ComputeBackend::ForceCpu,
            Some(Arc::new(density)),
        )
        .unwrap();
        save(dir.path(), c, &snapshot).unwrap();
        let store = IonoConfigStore::open(Some(dir.path().to_owned()));
        assert!(store.items[0].ready());
        let run = store.items[0].sami3.as_ref().unwrap();
        assert_eq!(run.valid_at, now);
        assert!(run.note().contains("WAM-IPE initial density"));
        assert!(run.note().contains("wrs 18z · 2026-12-29 23:50 UTC"));
        let at = |lon| run.density(LatLon::new(30., lon), 300.);
        assert!(
            at(0.) > 0. && at(180.) > 1.5 * at(0.),
            "{} vs {}",
            at(180.),
            at(0.)
        );
    }

    #[test]
    fn run_restore_refresh_and_remove() {
        let dir = std::env::temp_dir().join(format!("trayzers_sami3_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = IonoConfigStore::open(Some(dir.clone()));
        let mut values = ModelType::Sami3.defaults();
        values.insert(
            "live_speed".into(),
            Val::Source(super::super::live::Source::Captured {
                at: Utc::now().timestamp(),
                values: vec![410.],
            }),
        );
        store.create("Test run", ModelType::Sami3, &values).unwrap();
        let c = store.items[0].clone();
        ionomodel::sync(&store.items);
        assert!(ModelLayer::find("Test run", "tec").is_none());
        let before = Utc::now().timestamp();
        store.runs.start(&c, None).unwrap();
        let after = Utc::now().timestamp();
        assert!(store.runs.start(&c, None).is_err());
        finish(&mut store);
        assert!(store.runs.messages.is_empty(), "{:?}", store.runs.messages);
        let first = store.items[0].sami3.clone().unwrap();
        eprintln!("{}", first.sampling_note());
        assert!((before..=after).contains(&first.valid_at.timestamp()));
        assert!(ionomodel::sync(&store.items));
        assert!(!ionomodel::sync(&store.items));
        let layer = ModelLayer::find("Test run", "tec").unwrap();
        let e = layer.entry().unwrap();
        let drivers = Drivers::quiet(first.valid_at);
        let (maps, note) =
            ionomodel::grids(&e.config, &drivers, &Env::embedded(drivers.time)).unwrap();
        assert!(note.contains("Nowcast"));
        assert!(note.contains(&first.sampling_note()));
        assert!(note.contains("IRI-2026 initial density"));
        assert!(note.contains(&first.valid_at.format("%Y-%m-%d %H:%M:%S").to_string()));
        assert_eq!(maps.len(), e.outputs.len());
        for (output, grid) in e.outputs.iter().zip(&maps) {
            let key = output.key;
            let mut good: Vec<_> = grid
                .values
                .iter()
                .copied()
                .filter(|n| n.is_finite() && *n > 0.)
                .collect();
            let min_cells = if matches!(key, "fof1" | "hmf1") {
                10
            } else {
                NLAT * NLON / 2
            };
            assert!(
                good.len() > min_cells,
                "{key} has {} usable cells",
                good.len()
            );
            good.sort_unstable_by(f32::total_cmp);
            let (low, high) = (good[good.len() / 10], good[good.len() * 9 / 10]);
            let (map, _) = sami3::scale(output, grid);
            assert_ne!(map.rgba(low), map.rgba(high), "{key} lacks contrast");
            if key == "fof2" {
                assert!(high - low > 1., "nearly uniform F2 plasma at startup");
            }
        }
        let p = LatLon::new(30., 0.);
        let v = first.eval(p);
        assert!((v[0] as f64 - ionomodel::plasma_mhz(v[1] as f64 * 1e11)).abs() < 1e-4);
        assert!((first.density(p, 300.) * 1e-11 - v[8] as f64).abs() < 1e-4);
        assert!(first.bands(p)[3].is_some());

        let mut store = IonoConfigStore::open(Some(dir.clone()));
        let restored = store.items[0].sami3.clone().unwrap();
        assert_eq!(restored.completed_at, first.completed_at);
        assert_eq!(first.used["speed"], 410.);
        assert_eq!(restored.used, first.used);
        assert_eq!(restored.profile_backend, first.profile_backend);
        assert_eq!(restored.field_steps, first.field_steps);
        assert!(first.field_steps.iter().any(|&n| n > 0));
        assert_eq!(restored.valid_at, first.valid_at);
        assert_eq!(restored.eval(p)[3], v[3]);
        assert!(store.items[0].ready());
        let copy = store.duplicate(0).unwrap();
        assert!(!store.items[copy].ready());
        store.remove(copy).unwrap();

        store.runs.start(&store.items[0], None).unwrap();
        store.runs.cancel();
        finish(&mut store);
        assert_eq!(store.items[0].sami3.as_ref().unwrap(), &restored);

        let mut longer = values.clone();
        longer.insert("duration".into(), Val::Choice("1h".into()));
        store.update(0, "Test run", &longer).unwrap();
        assert!(!store.items[0].ready());
        ionomodel::sync(&store.items);
        assert!(layer.output().is_none());
        let mut bad = store.items[0].clone();
        bad.values.remove("duration");
        store.runs.start(&bad, None).unwrap();
        finish(&mut store);
        assert!(store.runs.messages[&c.id].contains("duration"));
        assert_eq!(store.items[0].sami3.as_ref().unwrap(), &restored);

        store.update(0, "Renamed", &values).unwrap();
        ionomodel::sync(&store.items);
        assert_eq!(ModelLayer::find("Renamed", "tec"), Some(layer));
        store.runs.start(&store.items[0], None).unwrap();
        finish(&mut store);
        assert!(ionomodel::sync(&store.items));
        let newer = store.items[0].sami3.as_ref().unwrap();
        assert_eq!(newer.used["speed"], 410.);
        assert_eq!(restored.used["speed"], 410.);
        assert!(newer.completed_at > restored.completed_at);
        assert!(newer.valid_at > restored.valid_at);
        assert_eq!(layer.entry().unwrap().config.sami3.as_ref().unwrap(), newer);

        // Old automatic drivers inherit their actual last-run values. With
        // no completed run the numerical setting remains available instead.
        let mut previous = c.clone();
        previous.values.insert(
            "live_speed".into(),
            Val::Source(super::super::live::Source::Runtime),
        );
        save(&dir, &previous, newer).unwrap();
        fs::write(
            dir.join(super::super::INDEX_FILE),
            json!({
                "configs": [previous.to_json()]
            })
            .to_string(),
        )
        .unwrap();
        let migrated = IonoConfigStore::open(Some(dir.clone()));
        assert!(migrated.items[0].ready());
        assert_eq!(migrated.items[0].values["live_speed"].as_key(), "manual");
        assert_eq!(migrated.items[0].values["speed"], Val::Number(410.));

        // Pre-IRI snapshots must never be relabelled as geographically initialized.
        let mut legacy = c.clone();
        legacy.values.remove("initial");
        save(&dir, &legacy, newer).unwrap();
        let old = load(&dir, &c).unwrap();
        assert_eq!(old.values["initial"].as_key(), "reference");
        assert_ne!(old.values, values);

        let file = path(&dir, &c.id).unwrap();
        fs::write(&file, b"truncated").unwrap();
        let mut store = IonoConfigStore::open(Some(dir.clone()));
        assert!(!store.items[0].ready());
        assert_eq!(store.items[0].values["live_speed"].as_key(), "manual");
        assert_eq!(store.items[0].values["speed"], Val::Number(400.));
        assert!(store.runs.messages.contains_key(&c.id));
        store.remove(0).unwrap();
        ionomodel::sync(&store.items);
        assert!(!file.exists());
        assert!(layer.output().is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
