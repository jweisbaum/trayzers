//! Exchange completed interactive runs without rerunning the solvers.
mod format;
#[cfg(test)]
mod tests;
use super::{map, ui::method_name, LatLon, Run, RunMode, Section, State};
use crate::i18n::{logical, msg, tr};
use egui::Ui;
pub(super) use format::{center, color, methods, SavedGeometry, SavedMethod, SavedRoute};
use format::{ResultData, EXT};
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    thread::JoinHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key {
    Slice(u64),
    Map(u64),
}

impl Key {
    fn stem(self) -> String {
        match self {
            Self::Slice(id) => format!("Trayzers-slice-{id}"),
            Self::Map(id) => format!("Trayzers-map-{id}"),
        }
    }
    fn snapshot(self, slices: &State, maps: &map::State) -> Option<ResultData> {
        match self {
            Self::Slice(id) => slices
                .runs
                .iter()
                .find(|r| r.id == id)
                .cloned()
                .map(ResultData::Slice),
            Self::Map(id) => maps
                .export_result(id)
                .map(|(r, time)| ResultData::Map(r, time)),
        }
    }

    fn show(self, slices: &mut State, maps: &map::State) -> Option<View> {
        match self {
            Self::Slice(id) => {
                let run = slices.runs.iter_mut().find(|r| r.id == id)?;
                if !run.layers.iter().any(|l| l.enabled) {
                    for layer in &mut run.layers {
                        layer.enabled = true;
                    }
                }
                if run.options.mode() == RunMode::Ranges {
                    slices.open_report = Some(id);
                    slices.report_method = None;
                }
                Some(View::Slice(run.section, run.from_b))
            }
            Self::Map(id) => {
                let (center, radius, output) = maps.first_output(id)?;
                Some(View::Map(center, radius, output))
            }
        }
    }
}

pub(crate) enum View {
    Slice(Section, bool),
    Map(LatLon, f64, map::Output),
}

pub(super) fn valid_center(p: LatLon) -> bool {
    (-90.0..=90.).contains(&p.lat) && (-180.0..=180.).contains(&p.lon)
}

impl Run {
    fn validate_result(&self) -> Result<(), String> {
        let s = self.section;
        if !valid_center(s.center)
            || !(0.0..=360.).contains(&s.az_deg)
            || s.max_km <= 0.
            || s.max_km > std::f64::consts::TAU * crate::geo::EARTH_RADIUS_KM
            || self.layers.is_empty()
        {
            return Err("Invalid raytrace path or missing layers.".into());
        }
        let mut seen = HashSet::new();
        for layer in &self.layers {
            if !self.options.methods().contains(&layer.id.method)
                || !seen.insert(layer.id.method)
                || self.from_b != layer.from_b
                || layer.peak_km < 0.
                || layer.peak_cross_km.is_some_and(|p| p < 0.)
            {
                return Err("Invalid raytrace layer.".into());
            }
            if (self.options.mode() == RunMode::Ranges) != layer.report.is_some()
                || layer
                    .report
                    .as_ref()
                    .is_some_and(|r| !r.samples.get(r.best_index).is_some_and(|s| s.link.is_ok()))
            {
                return Err("Invalid homing range report.".into());
            }
        }
        Ok(())
    }

    fn row(&self) -> Row {
        let name = if self.options.ensemble {
            tr("Ensemble").to_owned()
        } else {
            method_name(self.options.method)
        };
        let mode = match self.options.mode() {
            RunMode::Fan => tr("Ray fan"),
            RunMode::Homing => tr("Homing solver"),
            RunMode::Ranges => tr("Homing Ranges"),
        };
        let s = self.section;
        let direction = if self.from_b { "B → A" } else { "A → B" };
        let geometry = if self.options.volume() { "3D" } else { "2D" };
        let title = format!(
            "{} #{}   ·   {geometry}   ·   {name}   ·   {mode}",
            tr("Slice"),
            self.id
        );
        let band = if self.options.mode() == RunMode::Ranges {
            format!(
                "{}–{}",
                self.options.ranges.start_mhz, self.options.ranges.stop_mhz
            )
        } else {
            self.options.mhz.to_string()
        };
        let summary = self
            .layers
            .first()
            .and_then(|l| l.details.lines().next())
            .unwrap_or_default();
        let detail = format!(
            "{direction}   ·   {band} MHz   ·   A {:.4}°, {:.4}°   ·   {summary}",
            s.center.lat, s.center.lon
        );
        Row {
            key: Key::Slice(self.id),
            title,
            detail,
        }
    }
}

impl ResultData {
    // Imports append to the normal layer catalogues. They never replace an
    // existing run, steal an editor, or change the active map or stations.
    fn install(self, slices: &mut State, maps: &mut map::State) -> Key {
        match self {
            Self::Map(run, valid) => Key::Map(maps.import_result(run, valid)),
            Self::Slice(mut run) => {
                slices.next_id += 1;
                let id = slices.next_id;
                run.id = id;
                for layer in &mut run.layers {
                    layer.id.run = id;
                    if let Some((label, _)) = layer.name.rsplit_once("  #") {
                        layer.name = format!("{label}  #{id}");
                    }
                }
                slices.runs.push(run);
                slices.revision += 1;
                Key::Slice(id)
            }
        }
    }
}

struct Row {
    key: Key,
    title: String,
    detail: String,
}

fn rows(slices: &State, maps: &map::State) -> Vec<Row> {
    slices
        .runs
        .iter()
        .map(Run::row)
        .chain(maps.result_rows().map(|(id, method, detail)| Row {
            key: Key::Map(id),
            title: format!("{} #{id}   ·   {method}", tr("Map")),
            detail,
        }))
        .collect()
}

enum Task {
    Import(PathBuf),
    Export(Key, PathBuf),
}

enum Completed {
    Import(ResultData),
    Export(PathBuf),
}

// macOS can present a sheet and keep the app responsive while the user
// chooses files. Poll it from the same UI thread on all desktop platforms.
type Picker = std::pin::Pin<Box<dyn std::future::Future<Output = Vec<Task>> + Send>>;

#[derive(Debug)]
struct Receipt {
    name: String,
    imported: Option<Key>,
}

#[derive(Default)]
pub struct Transfers {
    exporting: bool,
    selected: HashSet<Key>,
    picker: Option<Picker>,
    queue: VecDeque<Task>,
    worker: Option<(String, JoinHandle<Result<Completed, String>>)>,
    results: Vec<Result<Receipt, String>>,
    reveal: Option<Key>,
    importing: bool,
}

impl Transfers {
    fn busy(&self) -> bool {
        self.picker.is_some() || self.worker.is_some() || !self.queue.is_empty()
    }

    // The utility bar lays out from right to left.
    pub fn buttons(&mut self, ui: &mut Ui) {
        let enabled = !self.busy() && !self.exporting;
        if ui
            .add_enabled(enabled, egui::Button::new(tr("Export")))
            .on_hover_text(tr("Export raytraces"))
            .clicked()
        {
            self.selected.clear();
            self.exporting = true;
        }
        if ui
            .add_enabled(enabled, egui::Button::new(tr("Import")))
            .on_hover_text(tr("Import raytraces"))
            .clicked()
        {
            let files = rfd::AsyncFileDialog::new()
                .set_title(logical("Import raytraces"))
                .add_filter("Trayzers", &[EXT])
                .pick_files();
            self.picker = Some(Box::pin(async move {
                files
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|file| Task::Import(file.path().to_owned()))
                    .collect()
            }));
            ui.ctx().request_repaint();
        }
    }

    fn choose_folder(&mut self, selected: Vec<Key>) {
        let folder = rfd::AsyncFileDialog::new()
            .set_title(logical("Export raytraces"))
            .pick_folder();
        self.picker = Some(Box::pin(async move {
            let Some(folder) = folder.await else {
                return Vec::new();
            };
            selected
                .into_iter()
                .map(|key| Task::Export(key, folder.path().to_owned()))
                .collect()
        }));
    }

    fn start(&mut self, jobs: impl IntoIterator<Item = Task>) {
        self.results.clear();
        self.queue.extend(jobs);
        self.importing = matches!(self.queue.front(), Some(Task::Import(_)));
    }

    pub fn poll(&mut self, ctx: &egui::Context, slices: &mut State, maps: &mut map::State) {
        if let Some(picker) = &mut self.picker {
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            match picker.as_mut().poll(&mut cx) {
                std::task::Poll::Pending => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(75));
                    return;
                }
                std::task::Poll::Ready(jobs) => {
                    self.picker = None;
                    if !jobs.is_empty() {
                        self.exporting = false;
                        self.start(jobs);
                    }
                }
            }
        }
        if self
            .worker
            .as_ref()
            .is_some_and(|(_, handle)| handle.is_finished())
        {
            let (name, handle) = self.worker.take().unwrap();
            let result = handle
                .join()
                .unwrap_or_else(|_| Err("Transfer interrupted.".into()));
            self.results.push(match result {
                Ok(Completed::Import(data)) => {
                    let key = data.install(slices, maps);
                    Ok(Receipt {
                        name: format!("{name} → {}", key.stem()),
                        imported: Some(key),
                    })
                }
                Ok(Completed::Export(path)) => Ok(Receipt {
                    name: path.display().to_string(),
                    imported: None,
                }),
                Err(e) => Err(format!("{name} · {e}")),
            });
        }
        // Keep at most one additional result in memory, even for large batches.
        if self.worker.is_none() {
            if let Some(task) = self.queue.pop_front() {
                let (name, data) = match &task {
                    Task::Import(path) => (
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        None,
                    ),
                    Task::Export(key, _) => (key.stem(), key.snapshot(slices, maps)),
                };
                let verb = if matches!(task, Task::Import(_)) {
                    "Import"
                } else {
                    "Export"
                };
                let label = format!("{verb} · {name}");
                match std::thread::Builder::new()
                    .name("raytrace-file".into())
                    .spawn(move || {
                        crate::job_log::run(label, || match task {
                            Task::Import(path) => ResultData::read(&path).map(Completed::Import),
                            Task::Export(key, dir) => data
                                .ok_or("Raytrace no longer available.")?
                                .write(&dir, &key.stem())
                                .map(Completed::Export),
                        })
                    }) {
                    Ok(worker) => self.worker = Some((name, worker)),
                    Err(e) => self.results.push(Err(format!("{name} · {e}"))),
                }
            }
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    // A compact status menu keeps import in place. Only an explicit Show
    // action moves to the stations in the file.
    pub fn status(&mut self, ui: &mut Ui) -> bool {
        let done = self.results.len();
        let total = done + self.queue.len() + usize::from(self.worker.is_some());
        if total == 0 {
            return false;
        }
        let verb = if self.importing {
            tr("Import")
        } else {
            tr("Export")
        };
        if done < total {
            ui.spinner();
            ui.small(format!("{verb} {done} / {total}"));
            return true;
        }
        let failures = self.results.iter().filter(|r| r.is_err()).count();
        let counts = msg(
            "{0} completed · {1} failed",
            &[&(done - failures), &failures],
        );
        let label = if ui.available_width() < 230. {
            verb.to_owned()
        } else {
            format!("{verb} · {counts}")
        };
        let mut text = egui::RichText::new(format!("{label} ▼")).small();
        if failures > 0 {
            text = text.color(ui.visuals().error_fg_color);
        }
        ui.menu_button(text, |ui| {
            ui.set_max_width(460.);
            ui.strong(&counts);
            egui::ScrollArea::vertical()
                .max_height(240.)
                .show(ui, |ui| {
                    for result in &self.results {
                        match result {
                            Ok(receipt) => {
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(key) = receipt.imported {
                                        if ui
                                            .button(tr("Show"))
                                            .on_hover_text(tr(
                                                "Show this result at its original location",
                                            ))
                                            .clicked()
                                        {
                                            self.reveal = Some(key);
                                            ui.close();
                                        }
                                    }
                                    ui.add(egui::Label::new(&receipt.name).wrap());
                                });
                            }
                            Err(message) => {
                                ui.colored_label(ui.visuals().error_fg_color, message);
                            }
                        }
                    }
                });
        })
        .response
        .on_hover_text(counts);
        if ui.small_button("×").on_hover_text(tr("Close")).clicked() {
            self.results.clear();
        }
        true
    }

    pub fn dialog(
        &mut self,
        ctx: &egui::Context,
        slices: &mut State,
        maps: &map::State,
    ) -> Option<View> {
        if self.exporting {
            let modal = egui::Modal::new(egui::Id::unique("export_raytraces")).show(ctx, |ui| {
                self.export_ui(ui, slices, maps);
            });
            if modal.should_close() && self.picker.is_none() {
                self.exporting = false;
            }
        }
        self.reveal.take()?.show(slices, maps)
    }

    fn export_ui(&mut self, ui: &mut Ui, slices: &State, maps: &map::State) {
        let rows = rows(slices, maps);
        let keys: HashSet<_> = rows.iter().map(|r| r.key).collect();
        self.selected.retain(|key| keys.contains(key));
        let screen = ui.ctx().content_rect();
        ui.set_width((screen.width() - 64.).clamp(240., 680.));
        if self.picker.is_some() {
            ui.disable();
        }
        ui.heading(tr("Export raytraces"));
        ui.separator();
        if rows.is_empty() {
            ui.weak(tr("No completed raytraces. Run a trace or import a file."));
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr("Raytrace results"));
                ui.weak(format!("({})", rows.len()));
                if ui.small_button(tr("Select all")).clicked() {
                    self.selected = keys;
                }
                if ui.small_button(tr("Select none")).clicked() {
                    self.selected.clear();
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("transfer_runs")
                .max_height(screen.height() * 0.55)
                .show(ui, |ui| {
                    for row in &rows {
                        ui.separator();
                        ui.push_id(row.key, |ui| {
                            let mut selected = self.selected.contains(&row.key);
                            if ui
                                .checkbox(&mut selected, egui::RichText::new(&row.title).strong())
                                .changed()
                            {
                                if selected {
                                    self.selected.insert(row.key);
                                } else {
                                    self.selected.remove(&row.key);
                                }
                            }
                            ui.indent("location", |ui| {
                                ui.small(&row.detail);
                            });
                        });
                    }
                });
        }
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let count = self.selected.len();
            if ui
                .add_enabled(
                    count > 0,
                    egui::Button::new(format!("{} ({count})", tr("Export selected…"))),
                )
                .clicked()
            {
                self.choose_folder(
                    rows.into_iter()
                        .map(|row| row.key)
                        .filter(|key| self.selected.contains(key))
                        .collect(),
                );
                ui.ctx().request_repaint();
            }
            if ui.button(tr("Cancel")).clicked() {
                self.exporting = false;
            }
        });
    }
}
