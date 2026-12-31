//! Both the plot list and the source list use the builder's input contracts.
use crate::dropdown::DropdownUi;
use crate::units::WithUnit;
use super::{data::Offer, schema::*, Definition, Source};
use crate::i18n::tr;
use egui::{Button, DragValue, ScrollArea, Ui};

pub struct Editor {
    pub index: Option<usize>,
    pub draft: Definition,
    pub site: [f64; 2],
    pub path: bool,
    query: String,
}

impl Editor {
    pub fn new(site: [f64; 2], path: bool, previous: Option<(usize, Definition)>) -> Self {
        let index = previous.as_ref().map(|v| v.0);
        let draft = previous.map(|v| v.1).unwrap_or_else(|| Definition {
            options: Options::new(Kind::Map, site),
            sources: vec![],
        });
        Self {
            index,
            draft,
            site,
            path,
            query: String::new(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, all: &[Offer]) -> bool {
        let mut save = false;
        let narrow = ui.available_width() < 710.;
        if narrow {
            egui::ComboBox::from_id_salt("kind")
                .selected_text(self.draft.options.kind.label())
                .width(ui.available_width())
                .height(365.)
                .show_ui(ui, |ui| self.kinds(ui, all, true));
            ui.separator();
            ScrollArea::vertical()
                .id_salt("options")
                .show(ui, |ui| save = self.settings(ui, all));
        } else {
            let w = (ui.available_width() * 0.28).clamp(260., 324.);
            let height = ui.available_height();
            let layout = egui::Layout::top_down(egui::Align::Min);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(w, height), layout, |ui| {
                    ScrollArea::vertical()
                        .id_salt("kinds")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.kinds(ui, all, false));
                });
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), height),
                    layout,
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt("options")
                            .auto_shrink([false, false])
                            .show(ui, |ui| save = self.settings(ui, all));
                    },
                );
            });
        }
        save
    }

    fn kinds(&mut self, ui: &mut Ui, all: &[Offer], dropdown: bool) {
        let mut group = "";
        for &kind in Kind::ALL {
            if group != kind.group() {
                group = kind.group();
                ui.add_space(8.);
                ui.strong(group);
                ui.separator();
            }
            let default = initial(kind, self.site, self.path, all);
            let response = ui
                .add_enabled(
                    default.is_some(),
                    Button::selectable(kind == self.draft.options.kind, kind.label()),
                )
                .on_hover_text(kind.hint())
                .on_disabled_hover_text(reason(kind));
            crate::dropdown::reveal_selected(&response, dropdown && kind == self.draft.options.kind);
            if response.clicked() && self.draft.options.kind != kind {
                let Some(mut options) = default else { continue };
                options.name = std::mem::take(&mut self.draft.options.name);
                self.draft = Definition {
                    options,
                    sources: vec![],
                };
                self.query.clear();
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui, all: &[Offer]) -> bool {
        let kind = self.draft.options.kind;
        ui.heading(kind.label());
        ui.label(kind.hint());
        ui.add_space(6.);
        ui.add(
            egui::TextEdit::singleline(&mut self.draft.options.name)
                .hint_text("Graph name (optional)")
                .desired_width(f32::INFINITY),
        );
        let axes = (
            self.draft.options.x,
            self.draft.options.y,
            self.draft.options.delay,
        );
        controls(ui, &mut self.draft.options, self.site, all);
        if self.draft.sources.iter().any(|s| {
            all.iter()
                .any(|a| s.key == a.meta.key && matches!(a.pick, super::data::Pick::Geographic(..)))
        }) {
            geographic_controls(ui, &mut self.draft.options);
        }
        let o = &self.draft.options;
        if axes != (o.x, o.y, o.delay) {
            self.draft.sources.retain(|s| {
                all.iter()
                    .any(|a| a.meta.key == s.key && o.accepts(&a.meta.schema))
            });
        }
        ui.separator();
        let sources = &mut self.draft.sources;
        ui.horizontal(|ui| {
            ui.strong(format!("Selected sources ({})", sources.len()));
            if !sources.is_empty() && ui.small_button("Clear").clicked() {
                sources.clear()
            }
        });
        let mut remove = None;
        let mut reference = None;
        for (i, s) in sources.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Remove source")
                    .clicked()
                {
                    remove = Some(i)
                }
                if compares(kind) {
                    let first = if kind == Kind::Dual {
                        let frequency = |s: &Source| {
                            all.iter()
                                .find(|a| a.meta.key == s.key)
                                .and_then(|a| a.meta.schema.frequency())
                        };
                        sources
                            .iter()
                            .position(|r| frequency(r) == frequency(s))
                            .unwrap_or(0)
                    } else {
                        0
                    };
                    if i == first {
                        ui.strong("Reference");
                    } else if ui.small_button("Make reference").clicked() {
                        reference = Some((first, i))
                    }
                }
                if let Some(a) = all.iter().find(|a| s.key == a.meta.key) {
                    ui.add(egui::Label::new(&a.meta.name).truncate());
                } else {
                    let title = egui::RichText::new(format!("Unavailable · {}", s.name))
                        .color(ui.visuals().warn_fg_color);
                    ui.add(egui::Label::new(title).truncate());
                }
            });
        }
        if let Some((first, i)) = reference {
            sources.swap(first, i)
        }
        if let Some(i) = remove {
            sources.remove(i);
        }
        let selected: Vec<_> = sources
            .iter()
            .filter_map(|s| all.iter().find(|a| a.meta.key == s.key))
            .collect();
        let allowed = |a: &&Offer| {
            if selected.iter().any(|b| b.meta.key == a.meta.key) {
                return true;
            }
            if !eligible(o, &a.meta.schema, self.path, all)
                || !selected
                    .iter()
                    .all(|b| o.compatible(&a.meta.schema, &b.meta.schema))
            {
                return false;
            }
            if compares(kind) && (selected.is_empty() || kind == Kind::Dual) && !partner(o, a, all)
            {
                return false;
            }
            true
        };
        let input = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search layers, models, tracers or units")
                .desired_width(f32::INFINITY),
        );
        let query = self.query.to_lowercase();
        let mut toggle = None;
        ScrollArea::vertical()
            .id_salt(("sources", kind.label()))
            .max_height((ui.available_height() - 80.).max(165.))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut count = 0;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                for a in all.iter().filter(allowed) {
                    let hay = a.meta.name.to_lowercase();
                    if !query.split_whitespace().all(|q| hay.contains(q)) {
                        continue;
                    }
                    let mut checked = selected.iter().any(|b| b.meta.key == a.meta.key);
                    let r = ui.checkbox(&mut checked, &a.meta.name).on_hover_text(&a.meta.name);
                    if count == 0 && input.changed() {
                        r.scroll_to_me(Some(egui::Align::TOP))
                    }
                    count += 1;
                    if r.changed() {
                        toggle = Some(Source::from(a))
                    }
                }
                if count == 0 {
                    ui.weak(if query.is_empty() {
                        reason(kind)
                    } else {
                        "No matching sources."
                    });
                }
            });
        if let Some(s) = toggle {
            if let Some(i) = sources.iter().position(|a| a.key == s.key) {
                sources.remove(i);
            } else {
                sources.push(s)
            }
        }
        ui.separator();
        let valid = self.draft.resolve(all, self.path);
        ui.horizontal_wrapped(|ui| {
            let label = if self.index.is_some() {
                "Save changes"
            } else {
                "Add graph"
            };
            let save = ui
                .add_enabled(
                    valid.is_ok(),
                    Button::new(tr(label)).min_size(egui::vec2(110., 29.)),
                )
                .clicked();
            if let Err(msg) = valid {
                ui.weak(msg);
            }
            save
        })
        .inner
    }
}
fn compares(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Dual | Kind::Metrics | Kind::Errors | Kind::MufDiff
    )
}
fn partner(o: &Options, a: &Offer, all: &[Offer]) -> bool {
    all.iter().any(|b| {
        b.meta.key != a.meta.key
            && (o.kind != Kind::Dual || b.meta.schema.frequency() == a.meta.schema.frequency())
            && o.compatible(&a.meta.schema, &b.meta.schema)
    })
}

fn eligible(o: &Options, s: &Schema, path: bool, all: &[Offer]) -> bool {
    o.accepts(s)
        && (!matches!(o.kind, Kind::Section | Kind::Curved)
            || !matches!(s, Schema::Volume)
            || path
            || all
                .iter()
                .any(|a| matches!(a.meta.schema, Schema::Rays { .. })))
}

fn initial(kind: Kind, site: [f64; 2], path: bool, all: &[Offer]) -> Option<Options> {
    let mut o = Options::new(kind, site);
    if kind == Kind::Scatter {
        for y in Metric::ALL {
            o.y = y;
            if all.iter().any(|a| o.accepts(&a.meta.schema)) {
                return Some(o);
            }
        }
        return None;
    }
    if matches!(kind, Kind::Iso | Kind::Coast)
        && !all.iter().any(|a| matches!(a.meta.schema, Schema::Volume))
    {
        return None;
    }
    all.iter()
        .any(|a| {
            eligible(&o, &a.meta.schema, path, all)
                && (!matches!(kind, Kind::Iso | Kind::Coast)
                    || matches!(a.meta.schema, Schema::Rays { .. }))
                && (!compares(kind) || partner(&o, a, all))
        })
        .then_some(o)
}

fn reason(kind: Kind) -> &'static str {
    use Kind::*;
    match kind {
        Section | Curved => "Set Station B or run a raytrace to define a path.",
        Local3 | Geo3 | Ortho => "Run a 3D raytrace or import a .trz containing paths. Older raster-only exports have no trajectories.",
        Iso | Coast => "Requires a 3D raytrace and a 3D electron density model.",
        Muf | MufDiff => {
            "Requires raytrace MUF rasters in MHz. Differences need two at the same transmitter."
        }
        Polar => "Run or import a raytrace raster with a transmitter site.",
        Wedges => "Requires a ray fan with recorded first-hop escapes.",
        Scatter => "Requires two recorded measurements on the same ray.",
        Metrics | Dual => {
            "Requires matching returns at the same frequency, mode, hop, path and launch elevation."
        }
        Absorption => "Requires timestamped raytraces with absorption in dB.",
        Errors => "Requires two measurements of the same physical quantity with matching units.",
        _ => kind.hint(),
    }
}

fn geographic_controls(ui: &mut Ui, o: &mut Options) {
    use Kind::*;
    let section = matches!(o.kind, Section | Curved);
    if !section && !matches!(o.kind, Local3 | Geo3 | Ortho | Iso | Coast) {
        return;
    }
    ui.separator();
    ui.strong("Geographic ray selection");
    ui.horizontal_wrapped(|ui| {
        let mut one = o.launch.is_some();
        if ui.checkbox(&mut one, "Single launch").changed() {
            o.launch = one.then_some(1)
        }
        if let Some(id) = &mut o.launch {
            ui.add(DragValue::new(id).range(1..=u32::MAX as u64).prefix("#"));
            ui.small("Use the launch number from a ray tooltip. Includes every hop and branch.");
        }
    });
    if o.launch.is_some() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Launch bearing");
        ui.add(
            DragValue::new(&mut o.bearing)
                .range(0.0..=360.)
                .speed(0.5)
                .with_unit("°"),
        );
        if !section {
            ui.label("Sector width");
            ui.add(
                DragValue::new(&mut o.sector)
                    .range(0.0..=360.)
                    .speed(1.)
                    .with_unit("°"),
            );
            if ui.button("All bearings").clicked() {
                o.sector = 360.
            }
            if ui.button("Nearest bearing").clicked() {
                o.sector = 0.
            }
        }
    });
    if section || o.sector == 0. {
        ui.small("Uses the closest recorded bearing and its actual launch angles.");
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Launch elevation");
        ui.add(
            DragValue::new(&mut o.elevations[0])
                .range(0.0..=90.)
                .speed(0.1)
                .with_unit("°"),
        );
        ui.label("to");
        ui.add(
            DragValue::new(&mut o.elevations[1])
                .range(0.0..=90.)
                .speed(0.1)
                .with_unit("°"),
        );
    });
}
fn controls(ui: &mut Ui, o: &mut Options, site: [f64; 2], all: &[Offer]) {
    use Kind::*;
    let k = o.kind;
    ui.horizontal_wrapped(|ui| {
        if matches!(k, Section | Curved | Local3 | Geo3 | Coast) {
            ui.checkbox(&mut o.split, "Separate panels");
        }
        if matches!(k, Section | Curved | Local3 | Geo3 | Coast | Iso | Ortho) {
            ui.checkbox(&mut o.by_mode, "Colour by O / X / scalar mode");
        }
        if matches!(k, Section | Curved) {
            ui.label("Background");
            ui.selectable_value(&mut o.plasma, false, "Electron density");
            ui.selectable_value(&mut o.plasma, true, "Plasma frequency");
        }
        if matches!(k, Map | Distribution | Errors) {
            ui.label("3D density altitude");
            ui.add(DragValue::new(&mut o.alt).range(0..=2000).with_unit(" km"));
        }
        if matches!(k, Distribution | Errors | Metrics) {
            ui.label("Histogram bins");
            ui.add(DragValue::new(&mut o.bins).range(4..=200));
        }
        if matches!(
            k,
            Grid | Iso | Map | Polar | MufDiff | Wedges | Geo3 | Local3 | Dual
        ) {
            ui.label("Columns");
            ui.add(DragValue::new(&mut o.cols).range(1..=6));
        }
        if k == Iso {
            ui.label("Plasma frequencies");
            for f in [&mut o.low, &mut o.high] {
                ui.add(
                    DragValue::new(f)
                        .range(0.01..=60.)
                        .speed(0.1)
                        .with_unit(" MHz"),
                );
            }
        }
        if k == Profile {
            ui.checkbox(&mut o.log, "Logarithmic density");
        }
        if matches!(k, Ionogram | Grid) {
            ui.selectable_value(&mut o.delay, false, "Virtual height (km)");
            ui.selectable_value(&mut o.delay, true, "Group delay (ms)");
            let mut on = o.muf.is_some();
            if ui.checkbox(&mut on, "Mark MUF").changed() {
                o.muf = on.then_some(10.)
            }
            if let Some(f) = &mut o.muf {
                ui.add(
                    DragValue::new(f)
                        .range(0.01..=100.)
                        .speed(0.1)
                        .with_unit(" MHz"),
                );
            }
        }
        if k == Scatter {
            for x in [true, false] {
                ui.label(if x { "X" } else { "Y" });
                egui::ComboBox::from_id_salt(("axis", x))
                    .selected_text(if x { o.x } else { o.y }.label())
                    .width(175.)
                    .show_ui(ui, |ui| {
                        for m in Metric::ALL {
                            let mut candidate = o.clone();
                            if x {
                                candidate.x = m
                            } else {
                                candidate.y = m
                            }
                            if all.iter().any(|a| candidate.accepts(&a.meta.schema)) {
                                ui.dropdown_value(
                                    if x { &mut o.x } else { &mut o.y },
                                    m,
                                    m.label(),
                                );
                            }
                        }
                    });
            }
        }
    });
    if matches!(k, Profile | Heights | Group | Ionogram | Grid) && !o.delay {
        ui.horizontal_wrapped(|ui| {
            ui.label("Profile site");
            ui.add(
                DragValue::new(&mut o.site[0])
                    .range(-90.0..=90.0)
                    .speed(0.1)
                    .with_unit("° lat"),
            );
            ui.add(
                DragValue::new(&mut o.site[1])
                    .range(-180.0..=180.0)
                    .speed(0.1)
                    .with_unit("° lon"),
            );
            if ui.button("Station A").clicked() {
                o.site = site
            }
        });
    }
}
