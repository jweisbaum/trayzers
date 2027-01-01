//! Session history for work performed by the desktop app. Workers never call egui.
//! A handle owns one row, even when several jobs have the same name.
use crate::dropdown::DropdownUi;
use crate::i18n::tr;
use chrono::{DateTime, Utc};
use egui::{Color32, RichText, Ui};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Running,
    Paused,
    Succeeded,
    Failed,
    Cancelled,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Paused => "Paused",
            Self::Succeeded => "Succeeded",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }

    fn color(self, ui: &Ui) -> Color32 {
        match self {
            Self::Running => ui.visuals().hyperlink_color,
            Self::Succeeded => {
                if ui.visuals().dark_mode {
                    Color32::from_rgb(105, 210, 156)
                } else {
                    Color32::from_rgb(20, 118, 68)
                }
            }
            Self::Failed => ui.visuals().error_fg_color,
            Self::Paused | Self::Cancelled => ui.visuals().warn_fg_color,
        }
    }
}

#[derive(Clone)]
struct Entry {
    id: usize,
    label: String,
    started: DateTime<Utc>,
    clock: Instant,
    finished: Option<(DateTime<Utc>, Duration)>,
    status: Status,
    background: bool,
    error: Option<String>,
}

impl Entry {
    fn elapsed(&self) -> Duration {
        self.finished
            .map_or_else(|| self.clock.elapsed(), |(_, d)| d)
    }

    fn matches(&self, filter: Option<Status>, query: &str) -> bool {
        filter.is_none_or(|s| self.status == s)
            && (query.is_empty()
                || self.label.to_lowercase().contains(query)
                || self
                    .error
                    .as_ref()
                    .is_some_and(|e| e.to_lowercase().contains(query)))
    }
}

struct History {
    entries: Vec<Arc<Entry>>,
    revision: u64,
}

static HISTORY: Mutex<History> = Mutex::new(History {
    entries: Vec::new(),
    revision: 0,
});

fn history() -> std::sync::MutexGuard<'static, History> {
    HISTORY.lock().unwrap_or_else(|e| e.into_inner())
}

#[must_use]
pub struct Job {
    id: Option<usize>,
}

impl Job {
    pub fn start(label: impl Into<String>) -> Self {
        Self::new(label.into(), false)
    }

    pub(crate) fn background(label: impl Into<String>) -> Self {
        Self::new(label.into(), true)
    }

    fn new(label: String, background: bool) -> Self {
        let mut log = history();
        let id = log.entries.len();
        log.entries.push(Arc::new(Entry {
            id,
            label,
            started: Utc::now(),
            clock: Instant::now(),
            finished: None,
            status: Status::Running,
            background,
            error: None,
        }));
        log.revision += 1;
        Self { id: Some(id) }
    }

    fn finish(&mut self, status: Status, error: Option<String>) {
        let Some(id) = self.id.take() else { return };
        let mut log = history();
        let entry = Arc::make_mut(&mut log.entries[id]);
        entry.finished = Some((Utc::now(), entry.clock.elapsed()));
        entry.status = status;
        entry.error = error;
        log.revision += 1;
    }

    pub fn succeed(mut self) {
        self.finish(Status::Succeeded, None);
    }
    pub fn fail(mut self, error: impl ToString) {
        self.finish(Status::Failed, Some(error.to_string()));
    }
    pub fn cancel(mut self) {
        self.finish(Status::Cancelled, None);
    }

    pub fn complete<T, E: std::fmt::Display>(self, result: &Result<T, E>, cancelled: bool) {
        if cancelled {
            self.cancel();
        } else {
            self.result(result);
        }
    }

    pub fn result<T, E: std::fmt::Display>(self, result: &Result<T, E>) {
        match result {
            Ok(_) => self.succeed(),
            Err(error) => self.fail(error),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if self.id.is_some() {
            self.finish(
                Status::Failed,
                Some("Worker stopped unexpectedly.".to_owned()),
            );
        }
    }
}

pub fn run<T, E: std::fmt::Display>(
    label: impl Into<String>,
    f: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let job = Job::start(label);
    let result = f();
    job.result(&result);
    result
}

/// A nested transfer runs inside a retryable worker. Never block a Rayon
/// thread or record a failed transfer for a priority interruption.
pub(crate) fn download_task<T>(
    label: String,
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    log_download(label, f, str::to_owned)
}

/// Strip query parameters before adding a resource name to the log.
pub fn download<T>(url: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let path = path.split_once("://").map_or(path, |(_, s)| s);
    log_download(format!("Download · {path}"), f, |message| {
        // Network errors often echo the full URL, including its query.
        let detail = message
            .strip_prefix(url)
            .unwrap_or(message)
            .trim_start_matches(": ");
        detail.replace(url, path)
    })
}

fn log_download<T>(
    label: String,
    f: impl FnOnce() -> Result<T, String>,
    detail: impl FnOnce(&str) -> String,
) -> Result<T, String> {
    let interrupted = crate::priority::interrupted_since_now();
    if interrupted() {
        return Err("Download interrupted.".into());
    }
    let job = Job::background(label);
    let result = f();
    if interrupted() {
        job.cancel();
    } else if let Err(message) = &result {
        job.fail(detail(message));
    } else {
        job.succeed();
    }
    result
}

pub(crate) fn duration(d: Duration) -> String {
    if d.as_millis() == 0 {
        return "<1 ms".into();
    }
    if d.as_secs() == 0 {
        return format!("{} ms", d.as_millis());
    }
    let secs = d.as_secs();
    if secs < 60 {
        return format!("{:.3} s", d.as_secs_f64());
    }
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        d.subsec_millis()
    )
}

#[derive(Default)]
pub struct View {
    pub open: bool,
    filter: Option<Status>,
    query: String,
    revision: u64,
    paused: bool,
    rows: Vec<Arc<Entry>>,
    selected: Option<usize>,
}

impl View {
    fn refresh(&mut self, changed: bool) {
        let paused = crate::priority::active();
        let snapshot = {
            let log = history();
            if self.revision == log.revision && self.paused == paused && !changed {
                return;
            }
            self.paused = paused;
            self.revision = log.revision;
            log.entries.clone()
        };
        let query = self.query.trim().to_lowercase();
        // Do the filtering and sorting outside the worker lock.
        self.rows = snapshot
            .into_iter()
            .rev()
            .map(|mut row| {
                if paused && row.background && row.status == Status::Running {
                    Arc::make_mut(&mut row).status = Status::Paused;
                }
                row
            })
            .filter(|row| row.matches(self.filter, &query))
            .collect();
        self.rows.sort_by_key(|r| match r.status {
            Status::Running => 0,
            Status::Paused => 1,
            _ => 2,
        });
        if changed {
            self.selected = None;
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(tr("Back"))
                .on_hover_text(tr("Return to the map"))
                .clicked()
            {
                self.open = false;
            }
            ui.separator();
            ui.heading(tr("Job log"));
        });
        ui.separator();
        self.contents(ui);
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    fn contents(&mut self, ui: &mut Ui) {
        let prev = self.filter;
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            changed = ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(tr("Search jobs"))
                        .desired_width(210.),
                )
                .changed();
            egui::ComboBox::from_id_salt("job_status")
                .selected_text(tr(self.filter.map_or("All statuses", Status::label)))
                .show_ui(ui, |ui| {
                    ui.dropdown_value(&mut self.filter, None, tr("All statuses"));
                    for status in [
                        Status::Running,
                        Status::Paused,
                        Status::Succeeded,
                        Status::Failed,
                        Status::Cancelled,
                    ] {
                        ui.dropdown_value(&mut self.filter, Some(status), tr(status.label()));
                    }
                });
        });
        changed |= prev != self.filter;
        self.refresh(changed);
        ui.separator();
        if let Some(row) = self
            .selected
            .and_then(|id| self.rows.iter().find(|r| r.id == id))
        {
            egui::ScrollArea::vertical()
                .id_salt("job_details")
                .max_height(ui.available_height() * 0.32)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(row.status.color(ui), tr(row.status.label()));
                        ui.add(
                            egui::Label::new(RichText::new(&row.label).strong())
                                .selectable(true)
                                .truncate(),
                        );
                    });
                    if let Some(err) = &row.error {
                        ui.add(egui::Label::new(err).selectable(true).wrap());
                    }
                });
            ui.separator();
        }
        if self.rows.is_empty() {
            ui.weak(tr("No jobs to show"));
            return;
        }
        let line = ui.text_style_height(&egui::TextStyle::Body).max(16.);
        let h = line + 9.;
        let col = [line * 7.7, line * 10.6, line * 10.6, line * 6.8];
        let extra = col.iter().sum::<f32>() + 4. * ui.spacing().item_spacing.x + 16.;
        let name = (ui.available_width() - extra).max(220.);
        let rows = &self.rows;
        let selected = &mut self.selected;
        egui::ScrollArea::horizontal()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(name + extra);
                ui.horizontal(|ui| {
                    for (w, label) in [name, col[0], col[1], col[2], col[3]].into_iter().zip([
                        "Job",
                        "Status",
                        "Started (UTC)",
                        "Completed (UTC)",
                        "Duration",
                    ]) {
                        ui.add_sized(
                            [w, h],
                            egui::Label::new(RichText::new(tr(label)).strong())
                                .truncate()
                                .halign(egui::Align::Min),
                        )
                        .on_hover_text(tr(label));
                    }
                });
                ui.separator();
                let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if changed {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show_rows(ui, h, rows.len(), |ui, visible| {
                    for i in visible {
                        let r = &rows[i];
                        let active = *selected == Some(r.id);
                        let response = ui.horizontal(|ui| {
                            let mut text = r.label.clone();
                            if let Some(e) = &r.error {
                                text.push_str(" · ");
                                text.push_str(e.lines().next().unwrap_or_default());
                            }
                            let cell = ui.add_sized(
                                [name, h],
                                egui::Button::selectable(active, (text, egui::Atom::grow()))
                                    .truncate(),
                            );
                            let stamp =
                                |d: DateTime<Utc>| d.format("%Y-%m-%d %H:%M:%S").to_string();
                            let end = r.finished.map_or_else(|| "—".to_owned(), |(t, _)| stamp(t));
                            let data = [
                                RichText::new(tr(r.status.label())).color(r.status.color(ui)),
                                RichText::new(stamp(r.started)).small(),
                                RichText::new(end).small(),
                                RichText::new(duration(r.elapsed())).small(),
                            ];
                            for (w, text) in col.into_iter().zip(data) {
                                ui.add_sized(
                                    [w, h],
                                    egui::Label::new(text).truncate().halign(egui::Align::Min),
                                );
                            }
                            cell
                        });
                        if response.inner.clicked() {
                            *selected = (!active).then_some(r.id);
                        }
                        response.response.on_hover_ui(|ui| {
                            ui.strong(&r.label);
                            if let Some(e) = &r.error {
                                ui.label(e.chars().take(480).collect::<String>());
                            }
                            ui.small(format!(
                                "{}  {}",
                                tr("Started (UTC)"),
                                r.started.format("%Y-%m-%d %H:%M:%S%.3f")
                            ));
                            if let Some((end, _)) = r.finished {
                                ui.small(format!(
                                    "{}  {}",
                                    tr("Completed (UTC)"),
                                    end.format("%Y-%m-%d %H:%M:%S%.3f")
                                ));
                            }
                        });
                    }
                });
            });
    }
}

#[cfg(test)]
pub(crate) fn recorded_statuses(label: &str) -> Vec<&'static str> {
    history()
        .entries
        .iter()
        .filter(|row| row.label.contains(label))
        .map(|row| row.status.label())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(query: &str) -> View {
        let mut view = View {
            query: query.to_owned(),
            ..Default::default()
        };
        view.refresh(true);
        view
    }

    #[test]
    fn raytrace_interrupts_a_blocked_download_and_retries_after_the_last_trace() {
        use crate::priority;
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::sync::mpsc::channel;

        // The app's gates are process-wide. Don't interrupt concurrent tests.
        const CHILD: &str = "TRAYZERS_DOWNLOAD_PRIORITY_TEST";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "job_log::tests::raytrace_interrupts_a_blocked_download_and_retries_after_the_last_trace"])
                .env(CHILD, "1")
                .status().unwrap();
            assert!(status.success());
            return;
        }
        let timeout = Duration::from_secs(5);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/slow", listener.local_addr().unwrap());
        let (sent, received) = channel();
        let server = std::thread::spawn(move || {
            for body in ["part", "complete"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(timeout)).unwrap();
                let mut input = BufReader::new(&socket);
                let mut line = String::new();
                loop {
                    line.clear();
                    assert_ne!(input.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n{body}"
                )
                .unwrap();
                sent.send(body).unwrap();
                if body == "part" {
                    // No more bytes until the app closes the stalled connection.
                    match socket.read(&mut [0]) {
                        Ok(0) => (),
                        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
                        r => panic!("expected a disconnect, got {r:?}"),
                    }
                    sent.send("disconnected").unwrap();
                }
            }
        });
        let worker = std::thread::spawn(move || {
            priority::run("test-stalled-request", || {
                let config = ureq::Agent::config_builder()
                    .proxy(None)
                    .timeout_global(Some(Duration::from_secs(30)))
                    .build();
                let client = priority::http(config.into())?;
                let mut response = client.get(&url).call().map_err(|e| e.to_string())?;
                crate::realtime::response_bytes(&mut response, 64)
            })
        });
        assert_eq!(received.recv_timeout(timeout).unwrap(), "part");
        let pending = Job::background("test-queued-download");
        let mut view = search("test-queued-download");
        let first = priority::trace();
        let second = priority::trace();
        assert_eq!(received.recv_timeout(timeout).unwrap(), "disconnected");
        view.refresh(false);
        assert_eq!(view.rows[0].status, Status::Paused);
        assert!(priority::http(ureq::agent()).is_err());
        assert!(priority::verify_http(ureq::agent()).is_err());
        drop(first);
        assert!(received.recv_timeout(Duration::from_millis(60)).is_err());
        drop(second);
        assert_eq!(received.recv_timeout(timeout).unwrap(), "complete");
        assert_eq!(worker.join().unwrap().unwrap(), b"complete");
        server.join().unwrap();
        view.refresh(false);
        assert_eq!(view.rows[0].status, Status::Running);
        pending.succeed();
        assert_eq!(
            recorded_statuses("test-stalled-request"),
            ["Cancelled", "Succeeded"]
        );
        priority::verify(|| {
            assert!(priority::http(ureq::agent()).is_err());
            assert!(priority::verify_http(ureq::agent()).is_ok());
        });
    }

    #[test]
    fn same_name_jobs_finish_independently_and_keep_their_timing() {
        let label = "test-simultaneous-raytraces";
        let first = Job::start(label);
        let second = Job::start(label);
        let mut view = search(label);
        assert_eq!(view.rows.len(), 2);
        let snapshot = view.rows[0].clone();
        assert_eq!(snapshot.status, Status::Running);
        assert!(snapshot.finished.is_none());
        std::thread::spawn(move || second.fail("invalid input"))
            .join()
            .unwrap();
        view.refresh(false);
        assert_eq!(view.rows[0].status, Status::Running);
        let failed = &view.rows[1];
        assert_eq!(failed.id, snapshot.id);
        assert_eq!(failed.status, Status::Failed);
        assert_eq!(failed.error.as_deref(), Some("invalid input"));
        assert!(snapshot.finished.is_none());
        let completed = failed.finished.unwrap();
        assert_eq!(completed.1, failed.elapsed());
        first.succeed();
        view.refresh(false);
        assert_eq!(view.rows[0].finished, Some(completed));
        assert_eq!(view.rows[1].status, Status::Succeeded);
        assert!(view.rows[1].finished.is_some());
    }

    #[test]
    fn retries_cancellations_and_stopped_workers_keep_distinct_outcomes() {
        let label = "test-refresh-retry";
        let url = "https://test.invalid/test-refresh-retry?token=private";
        let failure = download(url, || {
            Err::<(), _>(format!("{url}: TEST-REFRESH-UNAVAILABLE"))
        });
        assert_eq!(
            failure.as_ref().unwrap_err(),
            &format!("{url}: TEST-REFRESH-UNAVAILABLE")
        );
        assert_eq!(download(url, || Ok::<_, String>(42)), Ok(42));
        Job::start(label).complete(&failure, true);
        drop(Job::start(label));
        let mut view = search(label);
        assert_eq!(
            view.rows.iter().map(|r| r.status).collect::<Vec<_>>(),
            [
                Status::Failed,
                Status::Cancelled,
                Status::Succeeded,
                Status::Failed
            ]
        );
        assert!(view
            .rows
            .iter()
            .all(|r| r.finished.is_some() && !r.label.contains("private")));
        view.filter = Some(Status::Failed);
        view.query = " test-refresh-unavailable ".into();
        view.refresh(true);
        assert_eq!(view.rows.len(), 1);
        assert!(view.rows[0].label.ends_with(label));
        assert_eq!(
            view.rows[0].error.as_deref(),
            Some("TEST-REFRESH-UNAVAILABLE")
        );
        view.filter = Some(Status::Succeeded);
        view.refresh(true);
        assert!(view.rows.is_empty());
    }

    #[test]
    fn job_table_shows_times_and_opens_failure_details() {
        let name = "test-job-table";
        Job::start(name).fail("Failed to read data.\nDetailed reason.");
        let running = Job::start(name);
        let mut view = search(name);
        view.open = true;
        let ctx = egui::Context::default();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(960., 480.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| view.show(ui),
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let labels = frame(vec![]);
        for text in [
            "Job log",
            "Back",
            "Started (UTC)",
            "Completed (UTC)",
            "Duration",
            "Running",
            "Failed",
            "—",
        ] {
            assert!(
                labels.iter().any(|(s, _)| s == text),
                "{text} missing in {labels:?}"
            );
        }
        let times: Vec<_> = labels
            .iter()
            .filter(|(s, _)| s.len() == 19 && s.contains('-') && s.contains(':'))
            .collect();
        assert_eq!(times.len(), 3, "{labels:?}");
        assert!(times[1].1.right() < times[2].1.left());
        let pos = labels
            .iter()
            .find(|(s, _)| s.contains("Failed to read data"))
            .unwrap()
            .1
            .center();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(frame(vec![])
            .iter()
            .any(|(s, _)| s.contains("Detailed reason.")));
        let pos = labels.iter().find(|(s, _)| s == "Back").unwrap().1.center();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(!view.open);
        running.cancel();
    }
}
