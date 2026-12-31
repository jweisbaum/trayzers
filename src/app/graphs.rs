//! Graphs store source identities and plot settings only. Resolve against the
//! current catalogue on entry and whenever the corresponding inputs change.
mod compare;
mod data;
mod editor;
mod figure;
mod geographic;
mod render;
mod schema;
mod soundings;
use super::TrayzersApp;
use crate::i18n::tr;
use data::Offer;
use editor::Editor;
use figure::Figure;
use schema::{Kind, Options, Schema};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Source {
    key: String,
    name: String,
}
impl From<&Offer> for Source {
    fn from(o: &Offer) -> Self {
        Self {
            key: o.meta.key.clone(),
            name: o.meta.name.clone(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Definition {
    options: Options,
    sources: Vec<Source>,
}
impl Definition {
    fn title(&self) -> &str {
        if self.options.name.trim().is_empty() {
            self.options.kind.label()
        } else {
            &self.options.name
        }
    }
    fn resolve(&self, all: &[Offer], path: bool) -> Result<Vec<Offer>, String> {
        let mut selected = vec![];
        let mut missing = vec![];
        for s in &self.sources {
            if let Some(a) = all.iter().find(|a| a.meta.key == s.key) {
                selected.push(a.clone())
            } else {
                missing.push(s.name.as_str())
            }
        }
        if !missing.is_empty() {
            return Err(format!(
                "Unavailable · {}. Restore the sources or edit this graph.",
                missing.join(", ")
            ));
        }
        self.options
            .validate(&selected.iter().map(|a| a.meta.clone()).collect::<Vec<_>>())?;
        if matches!(self.options.kind, Kind::Section | Kind::Curved)
            && !path
            && !selected
                .iter()
                .any(|s| matches!(s.meta.schema, Schema::Rays { .. }))
        {
            return Err("Choose a raytrace or set both stations to define the section.".into());
        }
        Ok(selected)
    }
}

fn load(dir: &Path) -> Result<Vec<Definition>, String> {
    let bytes = match fs::read(dir.join("graphs.json")) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    serde_json::from_slice(&bytes).map_err(|e| format!("Could not read graphs.json. {e}"))
}

fn save(dir: &Path, items: &[Definition]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    serde_json::to_writer(&tmp, items).map_err(|e| e.to_string())?;
    tmp.persist(dir.join("graphs.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

struct ResultView {
    figure: Figure,
    stamps: Vec<String>,
}
#[derive(Default)]
struct Card {
    rendered: Option<ResultView>,
    views: Vec<render::View>,
    worker: Option<JoinHandle<Result<ResultView, String>>>,
    error: Option<String>,
    revision: Option<String>,
    dirty: bool,
}

impl Card {
    fn update(
        &mut self,
        def: &Definition,
        all: &[Offer],
        app: &mut TrayzersApp,
        check: bool,
        capacity: bool,
    ) {
        if self.worker.as_ref().is_some_and(|h| h.is_finished()) {
            match self
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("The graph worker stopped unexpectedly.".into()))
            {
                Ok(v) => {
                    self.rendered = Some(v);
                    self.views.clear();
                    self.error = None;
                }
                Err(e) => {
                    self.rendered = None;
                    self.error = Some(e);
                }
            }
        }
        if check || self.revision.is_none() {
            let selected = def.resolve(all, has_path(app));
            let revision = match &selected {
                Ok(s) => data::revision(app, s, def.options.kind),
                Err(e) => e.clone(),
            };
            if self.revision.as_ref() != Some(&revision) {
                self.dirty = true;
                self.revision = Some(revision);
                self.rendered = None;
                self.error = None;
            }
        }
        if !self.dirty || self.worker.is_some() || !capacity || crate::priority::active() {
            return;
        }
        self.dirty = false;
        self.rendered = None;
        self.error = None;
        match start(def, all, app) {
            Ok(w) => self.worker = Some(w),
            Err(e) => self.error = Some(e),
        }
    }
}
fn has_path(app: &TrayzersApp) -> bool {
    app.center_set && app.slice_target.is_some()
}

fn start(
    def: &Definition,
    all: &[Offer],
    app: &mut TrayzersApp,
) -> Result<JoinHandle<Result<ResultView, String>>, String> {
    let selected = def.resolve(all, has_path(app))?;
    let section = data::section(app, &selected);
    let work = selected
        .iter()
        .map(|s| s.prepare(app, section))
        .collect::<Result<Vec<_>, String>>()?;
    let options = def.options.clone();
    let label = format!("Graph · {}", def.title());
    std::thread::Builder::new()
        .name("graph".into())
        .spawn(move || {
            crate::priority::run(label, || {
                let g = data::sample(options.clone(), section, work.clone())?;
                let mut stamps = vec![];
                for s in &g.inputs {
                    if !s.stamp.is_empty() && !stamps.contains(&s.stamp) {
                        stamps.push(s.stamp.clone());
                    }
                }
                Ok(ResultView {
                    figure: Figure::build(&g)?,
                    stamps,
                })
            })
        })
        .map_err(|e| e.to_string())
}

impl Card {
    fn show(&mut self, ui: &mut egui::Ui, fullscreen: bool, gpu: &mut render::Buffers) {
        if self.worker.is_some() || self.dirty {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Preparing graph…");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(70));
        } else if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        } else if let Some(v) = &self.rendered {
            if !v.stamps.is_empty() {
                ui.small(v.stamps.join("  ·  "));
            }
            render::show(ui, &v.figure, &mut self.views, fullscreen, gpu);
        }
    }
}

#[derive(Default)]
pub(super) struct Playground {
    gpu: render::Buffers,
    pub open: bool,
    loaded: bool,
    defs: Vec<Definition>,
    cards: Vec<Card>,
    offers: Vec<Offer>,
    editor: Option<Editor>,
    checked: Option<Instant>,
    confirm: Option<usize>,
    focus: Option<usize>,
    fullscreen: Option<usize>,
    error: Option<String>,
    read_error: bool,
}
enum Action {
    Edit(usize),
    Delete(usize),
}
impl Playground {
    pub(super) fn release_unused(&mut self, gl: &eframe::glow::Context, exiting: bool) {
        self.gpu.collect(gl, exiting || !self.open);
    }

    pub fn expanded(&self) -> bool {
        self.open && self.fullscreen.is_some()
    }
    pub fn sampling(&self) -> bool {
        self.open && (!self.loaded || self.cards.iter().any(|c| c.worker.is_some() || c.dirty))
    }
    pub fn new(open: bool) -> Self {
        Self {
            open,
            ..Default::default()
        }
    }
    pub fn toggle(&mut self) {
        self.fullscreen = None;
        self.open = !self.open;
        self.checked = None;
    }
    fn edit(&mut self, app: &TrayzersApp, index: Option<usize>) {
        self.confirm = None;
        self.editor = Some(Editor::new(
            [app.center.lat, app.center.lon],
            has_path(app),
            index.map(|i| (i, self.defs[i].clone())),
        ));
    }
    fn commit(&mut self, at: Option<usize>, item: Option<Definition>) -> Result<(), String> {
        let mut list = self.defs.clone();
        let index = at.unwrap_or_default();
        let deleting = item.is_none();
        match (at, item) {
            (Some(i), None) => {
                list.remove(i);
            }
            (Some(i), Some(def)) => list[i] = def,
            (None, Some(def)) => list.insert(0, def),
            _ => return Ok(()),
        }
        save(
            &crate::locations::config_dir().ok_or("No settings folder available.")?,
            &list,
        )?;
        self.defs = list;
        if at.is_some() {
            self.cards.remove(index);
        }
        if !deleting {
            self.cards.insert(index, Card::default());
            self.focus = Some(index);
        }
        self.error = None;
        self.editor = None;
        self.confirm = None;
        Ok(())
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut TrayzersApp) {
        if !self.loaded {
            self.loaded = true;
            match crate::locations::config_dir()
                .ok_or("No settings folder available.".into())
                .and_then(|p| load(&p))
            {
                Ok(items) => {
                    self.defs = items;
                    self.cards.resize_with(self.defs.len(), Card::default);
                    if self.defs.is_empty() {
                        self.edit(app, None)
                    }
                }
                Err(e) => {
                    self.error = Some(e);
                    self.read_error = true;
                }
            }
        }
        let entering = self.checked.is_none();
        let check = self
            .checked
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(2));
        if check {
            self.offers = data::catalogue(app, &self.offers);
            self.checked = Some(Instant::now());
            if entering {
                for card in &mut self.cards {
                    card.revision = None;
                }
            }
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        if let Some(i) = self.fullscreen {
            let card = &mut self.cards[i];
            let def = &self.defs[i];
            card.update(def, &self.offers, app, check, true);
            ui.horizontal_wrapped(|ui| {
                if super::expand_button(ui, true, None) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.fullscreen = None;
                    self.focus = Some(i);
                }
                ui.add(egui::Label::new(egui::RichText::new(def.title()).heading()).truncate());
                if ui.button(tr("Reset view")).clicked() {
                    card.views.clear();
                }
                if ui.button(tr("Refresh")).clicked() {
                    card.revision = None;
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("expanded_graph")
                .auto_shrink([false, false])
                .show(ui, |ui| card.show(ui, true, &mut self.gpu));
            return;
        }
        ui.horizontal_wrapped(|ui|{
            if ui.button(tr("Back")).on_hover_text(tr("Return to the map")).clicked(){
                self.open=false;self.checked=None;self.editor=None;self.confirm=None;
            }
            ui.separator();
            ui.heading(tr("Graph Playground"));
            if let Some(e)=&self.editor {
                ui.separator();
                ui.strong(tr(if e.index.is_some(){"Edit graph"}else{"New graph"}));
                if ui.button(tr("Cancel")).clicked(){self.editor=None}
            }else if !self.read_error{
                if ui.button(tr("New graph")).clicked(){self.edit(app,None)}
                ui.weak("Wheel to zoom · Drag to pan or rotate 3D · Shift-drag to pan 3D · Double-click to reset");
            }
        });
        ui.separator();
        if let Some(msg) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, msg);
        }
        if let Some(editor) = &mut self.editor {
            editor.path = has_path(app);
            if editor.show(ui, &self.offers) {
                let (i, item) = (editor.index, editor.draft.clone());
                if let Err(e) = self.commit(i, Some(item)) {
                    self.error = Some(e)
                }
                ui.ctx().request_repaint();
            }
            return;
        }
        if self.defs.is_empty() {
            ui.weak("Choose New graph to add your first graph.");
            return;
        }
        let mut capacity =
            2usize.saturating_sub(self.cards.iter().filter(|c| c.worker.is_some()).count());
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("plots")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, (def, card)) in self.defs.iter().zip(&mut self.cards).enumerate() {
                    let busy = card.worker.is_some();
                    card.update(def, &self.offers, app, check, capacity > 0);
                    if !busy && card.worker.is_some() {
                        capacity = capacity.saturating_sub(1)
                    }
                    ui.push_id(i, |ui| {
                        let response = egui::Frame::group(ui.style())
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    if super::expand_button(ui, false, None) {
                                        self.fullscreen = Some(i);
                                    }
                                    ui.add(egui::Label::new(egui::RichText::new(def.title()).heading()).truncate());
                                    if !def.options.name.trim().is_empty() {
                                        ui.weak(def.options.kind.label());
                                    }
                                    ui.separator();
                                    if ui.button(tr("Edit")).clicked() {
                                        action = Some(Action::Edit(i))
                                    }
                                    if ui.button(tr("Refresh")).clicked() {
                                        card.revision = None;
                                    }
                                    if ui.button("Reset view").clicked() {
                                        card.views.clear()
                                    }
                                    if self.confirm == Some(i) {
                                        if ui.button("Delete graph").clicked() {
                                            action = Some(Action::Delete(i))
                                        }
                                        if ui.button(tr("Cancel")).clicked() {
                                            self.confirm = None
                                        }
                                    } else if ui.button(tr("Delete")).clicked() {
                                        self.confirm = Some(i)
                                    }
                                });
                                card.show(ui, false, &mut self.gpu);
                            })
                            .response;
                        if self.focus == Some(i) && card.worker.is_none() && !card.dirty {
                            response.scroll_to_me(Some(egui::Align::TOP));
                            self.focus = None;
                        }
                    });
                    ui.add_space(10.);
                }
            });
        match action {
            Some(Action::Edit(i)) => self.edit(app, Some(i)),
            Some(Action::Delete(i)) => {
                if let Err(e) = self.commit(Some(i), None) {
                    self.error = Some(e)
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
