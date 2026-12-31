//! Each run has a small JSON header followed by a compressed report. Listing
//! history reads just the headers. No WSPR request or solver is needed to reopen.
use super::*;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    thread::JoinHandle,
};

fn save(dir: &Path, report: &Report) -> io::Result<PathBuf> {
    let file = crate::priority::retry(|| stage(dir, report))?;
    let path = file.path().with_extension("verify");
    file.persist_noclobber(&path).map_err(|e| e.error)?;
    Ok(path)
}

fn stage(dir: &Path, report: &Report) -> io::Result<tempfile::NamedTempFile> {
    fs::create_dir_all(dir)?;
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{}-", report.info.started_ms))
        .suffix(".tmp")
        .tempfile_in(dir)?;
    serde_json::to_writer(&mut file, &report.info)?;
    file.write_all(b"\n")?;
    let mut output = BufWriter::new(GzEncoder::new(crate::priority::Interruptible(&mut file), Compression::fast()));
    serde_json::to_writer(&mut output, report)?;
    output.into_inner().map_err(|e| e.into_error())?.finish()?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn header(path: &Path) -> io::Result<(RunInfo, BufReader<File>)> {
    let mut input = BufReader::new(File::open(path)?);
    let mut line = String::new();
    input.read_line(&mut line)?;
    let info: RunInfo = serde_json::from_str(&line)?;
    Ok((info, input))
}

fn read(path: &Path) -> Result<Report, String> {
    let (info, input) = header(path).map_err(|e| e.to_string())?;
    let mut report: Report = serde_json::from_reader(BufReader::new(GzDecoder::new(input)))
        .map_err(|e| e.to_string())?;
    report.info = info;
    if let Some(data) = &mut report.data {
        Arc::get_mut(data).unwrap().restore()?;
        for row in &mut report.ranked {
            if row.model >= report.info.models.len() || row.predictions.len() != data.routes.len() {
                return Err("Invalid saved verification predictions.".into());
            }
            *row = ResultRow::new(
                std::mem::take(&mut row.name),
                row.model,
                data,
                row.predictions.clone(),
                row.elapsed,
            );
        }
    } else if !report.ranked.is_empty() {
        return Err("Missing saved verification observations.".into());
    }
    Ok(report)
}

pub(super) struct Entry {
    pub info: RunInfo,
    path: Option<PathBuf>,
    // While saving (or if the disk is unavailable), keep the immutable
    // observations and predictions shared with the current report.
    memory: Option<Report>,
    writer: Option<JoinHandle<io::Result<PathBuf>>>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        // A normal app exit immediately after a run must not truncate its file.
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

#[derive(Default)]
pub(super) struct History {
    dir: Option<PathBuf>,
    loaded: bool,
    writing: bool,
    pub entries: Vec<Entry>,
    pub problem: Option<String>,
}

impl History {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            ..Self::default()
        }
    }

    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Some(dir) = &self.dir else {
            return;
        };
        let files = match fs::read_dir(dir) {
            Ok(files) => files,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(e) => {
                self.problem = Some(format!("{} · {e}", dir.display()));
                return;
            }
        };
        for file in files {
            let path = match file {
                Ok(f) => f.path(),
                Err(e) => {
                    self.problem = Some(e.to_string());
                    continue;
                }
            };
            if path.extension().is_none_or(|e| e != "verify") {
                continue;
            }
            match header(&path) {
                Ok((info, _)) => self.entries.push(Entry {
                    info,
                    path: Some(path),
                    memory: None,
                    writer: None,
                }),
                Err(e) => self.problem = Some(format!("{} · {e}", path.display())),
            }
        }
        self.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.info.started_ms));
    }

    pub fn record(&mut self, report: &Report) {
        self.load();
        let mut entry = Entry {
            info: report.info.clone(),
            path: None,
            memory: Some(report.clone()),
            writer: None,
        };
        if let Some(dir) = self.dir.clone() {
            let snapshot = report.clone();
            match std::thread::Builder::new()
                .name("save-verification".into())
                .spawn(move || crate::job_log::run("Live Verify · Save", || save(&dir, &snapshot)))
            {
                Ok(writer) => {
                    entry.writer = Some(writer);
                    self.writing = true;
                }
                Err(e) => self.problem = Some(format!("Could not save verification · {e}")),
            }
        } else {
            self.problem = Some(
                "No configuration folder. Verification history is available for this session only."
                    .into(),
            );
        }
        self.entries.insert(0, entry);
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if !self.writing {
            return;
        }
        self.writing = false;
        for entry in &mut self.entries {
            let Some(writer) = &entry.writer else {
                continue;
            };
            if !writer.is_finished() {
                self.writing = true;
                continue;
            }
            let result = entry
                .writer
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("Verification writer stopped.")));
            match result {
                Ok(path) => {
                    entry.path = Some(path);
                    entry.memory = None;
                }
                Err(e) => self.problem = Some(format!("Could not save verification · {e}")),
            }
        }
        if self.writing {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }
}

impl Page {
    pub(super) fn open_history(&mut self, index: usize) {
        if self.running() {
            return;
        }
        let entry = &self.history.entries[index];
        if let Some(report) = &entry.memory {
            self.enter_report(report.clone());
            return;
        }
        let Some(path) = entry.path.clone() else {
            return;
        };
        self.enter_report(Report {
            info: entry.info.clone(),
            ..Default::default()
        });
        match std::thread::Builder::new()
            .name("read-verification".into())
            .spawn(move || crate::priority::run("Live Verify · Open", || read(&path)))
        {
            Ok(worker) => self.loading = Some(worker),
            Err(e) => self.report.errors.push(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        let data = Arc::new(data::sample());
        let predictions = (0..data.routes.len())
            .map(|i| Prediction {
                reached: i % 2 == 0,
                limited: i >= 2,
            })
            .collect::<Vec<_>>();
        Report {
            info: RunInfo {
                started_ms: 1234567890,
                description: "Adaptive azimuths".into(),
                models: vec![("Test".into(), "2026-12-29 10:00".into())],
                methods: vec!["C".into()],
                bands: data.selected,
                slots: 2,
                stage: "Completed".into(),
                elapsed: Duration::from_millis(12345),
            },
            ranked: vec![ResultRow::new(
                "C".into(),
                0,
                &data,
                predictions,
                Duration::from_secs(1),
            )],
            data: Some(data),
            errors: vec![],
        }
    }

    #[test]
    fn restarting_restores_full_reports_and_filters_from_headers() {
        let temp = tempfile::tempdir().unwrap();
        let dir = Some(temp.path().to_owned());
        let original = report();
        {
            let mut history = History::new(dir.clone());
            history.record(&original);
            let mut cancelled = original.clone();
            cancelled.info.started_ms += 1;
            cancelled.info.stage = "Cancelled".into();
            history.record(&cancelled);
            assert_eq!(history.entries.len(), 2);
            // Drop waits for both pending files even at immediate shutdown.
        }

        fs::write(temp.path().join("partial.tmp"), "incomplete").unwrap();
        let mut page = Page {
            history: History::new(dir),
            ..Page::default()
        };
        page.history.load();
        assert_eq!(page.history.entries.len(), 2);
        assert_eq!(page.history.entries[0].info.stage, "Cancelled");
        assert!(page.history.entries.iter().all(|e| e.memory.is_none()));
        page.open_history(1);
        assert!(!page.setup);
        let ctx = egui::Context::default();
        let start = Instant::now();
        while page.loading.is_some() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
            page.poll(&ctx);
        }
        assert!(page.report.errors.is_empty(), "{:?}", page.report.errors);
        assert_eq!(page.report.info.elapsed, original.info.elapsed);
        assert_eq!(page.report.ranked[0].scores, original.ranked[0].scores);
        assert_eq!(page.report.data.as_ref().unwrap().stats[ALL].comparisons, 5);
        page.filter_results(LinkFilters {
            send: filters::Area::Grid("JN51".into()),
            ..Default::default()
        });
        assert_eq!(
            page.filtered.as_ref().unwrap().ranked[0].scores[ALL].count(),
            2
        );
        page.back_to_setup();
        assert!(page.setup && page.report.data.is_none() && page.filtered.is_none());
        assert_eq!(page.history.entries.len(), 2);
    }

    #[test]
    fn invalid_history_is_isolated_and_incomplete_files_are_ignored() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let good = save(dir, &report()).unwrap();
        let mut invalid = report();
        invalid.ranked[0].model = 999;
        let bad = save(dir, &invalid).unwrap();
        fs::write(dir.join("broken.verify"), b"broken").unwrap();
        fs::write(dir.join("partial.tmp"), b"{").unwrap();
        let mut history = History::new(Some(dir.to_owned()));
        history.load();
        assert_eq!(history.entries.len(), 2);
        assert!(history.problem.is_some());
        assert!(read(&bad).is_err());
        assert!(read(&good).is_ok());
    }
}
