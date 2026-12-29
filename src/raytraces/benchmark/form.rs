use crate::i18n::tr;
use super::*;
use crate::ionomodel::config_label;
use egui::{ComboBox, DragValue, ScrollArea};

impl Page {
    fn select(&mut self, index: Option<usize>) {
        self.viewing = None;
        self.selected = index;
        let mut draft = index
            .map(|i| self.book.plans[i].clone())
            .unwrap_or_default();
        if index.is_none() {
            let mut suffix = 1;
            while self.book.plans.iter().any(|plan| plan.name == draft.name) {
                suffix += 1;
                draft.name = format!("New benchmark {suffix}");
            }
        }
        self.editing = draft.tests.enabled().next().unwrap_or_default();
        self.draft = Some(draft);
        self.notice = None;
    }

    fn save_draft(&mut self, time: DateTime<Utc>) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        // Run starts from the open draft. Give it the same fixed UTC second
        // that we store on disk, even when the draft started at "Now".
        draft.utc = Some(utc_input(time));
        let plan = draft.clone();
        if let Some(i) = self.selected {
            self.book.plans[i] = plan;
        } else {
            self.selected = Some(self.book.plans.len());
            self.book.plans.push(plan);
        }
        self.notice = Some(
            self.book
                .save()
                .err()
                .unwrap_or_else(|| "Benchmark saved.".to_owned()),
        );
    }

    pub(super) fn form(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
    ) -> bool {
        if self.draft.is_none() {
            self.select((!self.book.plans.is_empty()).then_some(0));
        }
        let mut launch = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr("Benchmark"));
            if ui.button(tr("+ Add benchmark")).clicked() {
                self.select(None);
            }
            let title = self
                .selected
                .map(|i| self.book.plans[i].name.as_str())
                .unwrap_or("Unsaved benchmark");
            ComboBox::from_id_salt("benchmarks")
                .width(205.)
                .truncate()
                .selected_text(title)
                .show_ui(ui, |ui| {
                    if self.book.plans.is_empty() {
                        ui.label(tr("No saved benchmarks yet."));
                    }
                    for i in 0..self.book.plans.len() {
                        if ui
                            .selectable_label(self.selected == Some(i), &self.book.plans[i].name)
                            .clicked()
                        {
                            self.select(Some(i));
                        }
                    }
                });
            if ui
                .selectable_label(self.viewing.is_none(), tr("Setup"))
                .clicked()
            {
                self.viewing = None;
            }
            let n = self.book.history.len();
            if ui
                .add_enabled(
                    n > 0,
                    egui::Button::selectable(self.viewing.is_some(), crate::i18n::msg("History ({0})", &[&n])),
                )
                .clicked()
            {
                self.viewing = n.checked_sub(1);
            }
        });
        if let Some(err) = &self.book.problem {
            ui.colored_label(ui.visuals().warn_fg_color, err);
        }
        if let Some(msg) = &self.notice {
            ui.label(msg);
        }
        ui.separator();
        if let Some(mut i) = self.viewing {
            let label = |rec: &Record| {
                format!(
                    "{}   ·   {}   ·   {}",
                    rec.started,
                    rec.plan.name,
                    rec.status()
                )
            };
            ui.horizontal_wrapped(|ui|{
                ComboBox::from_id_salt("benchmark_results").width(ui.available_width().min(520.)).truncate()
                    .selected_text(label(&self.book.history[i])).show_ui(ui,|ui|{
                        for (i2,r) in self.book.history.iter().enumerate().rev() {
                            ui.selectable_value(&mut i,i2,label(r));
                        }
                    });
                self.viewing=Some(i);
                let hint = "Start a new benchmark at the recorded UTC time with the current model and stations.";
                if ui.button(tr("Copy setup")).on_hover_text(tr(hint)).clicked(){
                    let r=&self.book.history[i];
                    let mut p=r.plan.clone();
                    p.name.push_str(" copy");
                    p.utc=Some(r.utc_input());
                    self.editing=p.tests.enabled().next().unwrap_or_default();
                    self.draft=Some(p);
                    self.selected=None;
                    self.viewing=None;
                }
            });
            ScrollArea::vertical()
                .id_salt(("results", i))
                .show(ui, |ui| {
                    self.book.history[i].show(
                        ui,
                        &mut self.viewer,
                        self.book.output_dir().as_deref(),
                    )
                });
            return false;
        }
        let plan = self.draft.as_mut().unwrap();
        let mut save_time = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut plan.name);
            let valid = plan.resolve(locations, configs);
            let save = ui
                .add_enabled(valid.is_ok(), egui::Button::new(tr("Save benchmark")))
                .clicked();
            let run = egui::Button::new(tr("Run benchmark")).fill(ui.visuals().selection.bg_fill);
            launch = ui
                .add_enabled(valid.is_ok(), run)
                .on_hover_text(
                    tr("Save and run each method separately. Only Cancel is available during the run."),
                )
                .clicked();
            match valid {
                Ok(selection) if save || launch => save_time = Some(selection.time),
                Err(reason) => {
                    ui.colored_label(ui.visuals().warn_fg_color, reason);
                }
                _ => {}
            }
        });
        ScrollArea::vertical().id_salt("benchmark_form").show(ui,|ui|{
            ui.group(|ui| {
                ui.set_min_width(ui.available_width());
                plan.inputs(ui,locations,configs,antennas);
            });
            ui.add_space(6.);
            ui.group(|ui| {
                Plan::methods_ui(ui, &mut plan.methods, &mut plan.tests.python);
                ui.label(crate::i18n::msg("{0} enabled types · {1} total runs", &[&plan.tests.enabled().count(), &plan.tasks().len()]));
                if plan.tasks().iter().any(|t|!super::super::uses_fan(t.method)) {
                    crate::i18n::small(ui, "F and J search every map cell and use endpoint searches for slice fans. Large grids can take a long time.");
                }
            });
            ui.add_space(6.);
            ui.group(|ui|plan.types_ui(ui,&mut self.editing));
            ui.add_space(8.);
            crate::i18n::small(ui, "Large sweeps and receiver grids can take a long time. You can cancel between or during tests.");
        });
        if let Some(time) = save_time {
            self.save_draft(time);
        }
        launch
    }
}

impl Plan {
    fn methods_ui(ui: &mut Ui, methods: &mut config::Methods, selected: &mut Vec<u64>) {
        let external = super::super::python::registered();
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr("Raytracers"));
            if ui.button(tr("Select all")).clicked() {
                methods.fill(true);
                *selected = external.iter().map(|r| r.key).collect();
            }
            if ui.button(tr("Select none")).clicked() {
                methods.fill(false);
                selected.clear();
            }
        });
        let columns = if ui.available_width() >= 840. {
            4
        } else if ui.available_width() >= 420. {
            2
        } else {
            1
        };
        ui.columns(columns, |cols| {
            for (i, (method, enabled)) in
                Method::ALL.into_iter().zip(methods.iter_mut()).enumerate()
            {
                cols[i % columns].checkbox(enabled, super::super::ui::method_name(method));
            }
        });
        for r in &external {
            let mut enabled = selected.contains(&r.key);
            if ui
                .checkbox(&mut enabled, crate::i18n::msg("Python · {0}", &[&r.label]))
                .changed()
            {
                selected.retain(|&k| k != r.key);
                if enabled {
                    selected.push(r.key);
                }
            }
        }
        selected.retain(|&key| {
            if external.iter().any(|r| r.key == key) {
                return true;
            }
            let mut on = true;
            ui.checkbox(&mut on, crate::i18n::msg("Unavailable Python solver {0}", &[&format_args!("{:x}", key)]));
            on
        });
        ui.small(crate::i18n::msg("{0} of {1} selected", &[&(methods.iter().filter(|&&b| b).count() + selected.len()), &(methods.len() + external.len())]));
    }

    fn types_ui(&mut self, ui: &mut Ui, editing: &mut Kind) {
        ui.set_min_width(ui.available_width());
        ui.strong(tr("Benchmark types"));
        crate::i18n::small(ui, "Check the tests to run. Select a name to edit its settings.");
        let choose = |ui: &mut Ui, tests: &mut Tests, editing: &mut Kind| {
            for kind in Kind::ALL {
                let enabled = &mut tests.enabled[kind as usize];
                ui.horizontal(|ui| {
                    if ui.checkbox(enabled, "").changed() && *enabled {
                        *editing = kind;
                    }
                    if ui
                        .selectable_label(*editing == kind, tr(kind.label()))
                        .clicked()
                    {
                        *editing = kind;
                    }
                });
            }
        };
        if ui.available_width() >= 645. {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(196., 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| choose(ui, &mut self.tests, editing),
                );
                ui.separator();
                ui.vertical(|ui| self.tests.settings_ui(ui, *editing, self.methods));
            });
        } else {
            choose(ui, &mut self.tests, editing);
            ui.separator();
            self.tests.settings_ui(ui, *editing, self.methods);
        }
    }

    fn inputs(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Electron density"));
            let current = configs
                .iter()
                .find(|c| c.id == self.model && super::super::medium::supports(c));
            ComboBox::from_id_salt("benchmark_model")
                .width(245.)
                .truncate()
                .selected_text(
                    current
                        .map(config_label)
                        .unwrap_or_else(|| "Choose model config…".into()),
                )
                .show_ui(ui, |ui| {
                    for c in configs.iter().filter(|c| super::super::medium::supports(c)) {
                        ui.selectable_value(&mut self.model, c.id.clone(), config_label(c));
                    }
                });
            if let Some(s) = current.and_then(|c| c.snapshot_time()) {
                ui.label(crate::i18n::msg("Snapshot · {0} UTC", &[&s.format("%Y-%m-%d %H:%M:%S")]));
            } else {
                ui.label(tr("Time (UTC)"));
                if let Some(t) = &mut self.utc {
                    ui.add(
                        egui::TextEdit::singleline(t)
                            .desired_width(170.)
                            .hint_text("YYYY-MM-DD HH:MM"),
                    );
                    if ui.button(tr("Use current time")).clicked() {
                        *t = utc_input(Utc::now());
                    }
                } else {
                    ui.label(tr("Now (on save)"));
                    if ui.button(tr("Set time")).clicked() {
                        self.utc = Some(utc_input(Utc::now()));
                    }
                }
            }
        });
        if !configs.iter().any(super::super::medium::supports) {
            crate::i18n::small(ui, "Save or generate a compatible configuration under Ionosphere models.");
        }
        for (slot, label) in ["Station A", "Station B"].into_iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                let loc = locations
                    .items()
                    .iter()
                    .find(|l| l.id == self.stations[slot]);
                ComboBox::from_id_salt(("station", slot))
                    .width(245.)
                    .truncate()
                    .selected_text(loc.map_or("Choose saved location…", |l| &l.name))
                    .show_ui(ui, |ui| {
                        for l in locations.items() {
                            if ui
                                .selectable_value(&mut self.stations[slot], l.id.clone(), &l.name)
                                .changed()
                            {
                                self.placements[slot] = None;
                            }
                        }
                    });
                if let Some(l) = loc {
                    let name = |p: &crate::locations::Placement| {
                        crate::library::placement_label(p, antennas)
                    };
                    let current = self.placements[slot]
                        .as_ref()
                        .and_then(|id| l.placement(id))
                        .map(|i| name(&l.placements[i]));
                    ComboBox::from_id_salt(("placement", slot))
                        .width(225.)
                        .truncate()
                        .selected_text(current.unwrap_or_else(|| "Isotropic · 0 dBi".into()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.placements[slot],
                                None,
                                tr("Isotropic · 0 dBi"),
                            );
                            for p in &l.placements {
                                ui.selectable_value(
                                    &mut self.placements[slot],
                                    Some(p.id.clone()),
                                    name(p),
                                );
                            }
                        });
                    ui.small(format!("{:.3}°, {:.3}°", l.center.lat, l.center.lon));
                }
            });
        }
        if locations.len() < 2 {
            ui.small(tr("Add two stations under Locations."));
        }
        ui.checkbox(
            &mut self.terrain,
            tr("Use saved terrain horizons when available"),
        );
        crate::i18n::small(ui, "Saving fixes the UTC time for future runs. Snapshots use their saved density time. Archived grids use fixed quiet indices.");
    }
}

fn routes(ui: &mut Ui, route: &mut Route, threshold: &mut f64, map: bool) {
    ui.horizontal_wrapped(|ui| {
        for choice in [Route::GreatCircle, Route::OffCircle, Route::Either] {
            ui.radio_value(route, choice, tr(choice.label()));
        }
    });
    if map || *route != Route::GreatCircle {
        ui.horizontal(|ui|{
            ui.label(tr("Cross-track threshold"));
            ui.add(DragValue::new(threshold).speed(0.1).range(0.01..=2000.).max_decimals(2).suffix(" km"))
                .on_hover_text(tr("A path counts as non-great-circle if its sideways displacement reaches this distance."));
        });
    }
}

impl Tests {
    fn settings_ui(&mut self, ui: &mut Ui, kind: Kind, shared: config::Methods) {
        let i = kind as usize;
        ui.push_id(kind, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr(kind.label()));
                if !self.enabled[i] {
                    ui.weak(tr("Off"));
                }
            });
            if let Some(mode) = kind.mode() {
                self.slice_ui(ui, mode);
            } else {
                self.map_ui(ui, kind == Kind::Sweep);
            }
            let methods = &mut self.method_overrides[i];
            let mut custom = methods.is_some();
            if ui
                .checkbox(&mut custom, tr("Choose raytracers just for this type"))
                .changed()
            {
                *methods = custom.then_some(shared);
                self.python_overrides[i] = self.python.clone();
            }
            if let Some(methods) = methods {
                Plan::methods_ui(ui, methods, &mut self.python_overrides[i]);
            }
        });
    }

    fn slice_ui(&mut self, ui: &mut Ui, mode: RunMode) {
        let slice = &mut self.slices[Self::slice_index(mode)];
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Station A to B"));
            ui.radio_value(&mut slice.long, false, tr("Short path"));
            ui.radio_value(&mut slice.long, true, tr("Long path"));
        });
        routes(ui, &mut slice.route, &mut slice.threshold_km, false);
        if slice.route != Route::GreatCircle {
            crate::i18n::small(ui, "The slice shows a spatial trace projected onto the selected arc.");
        }
        egui::Grid::new("slice_settings")
            .spacing([14., 5.])
            .show(ui, |ui| {
                let fixed = mode != RunMode::Ranges;
                if !fixed {
                    self.ranges.controls(ui);
                }
                slice
                    .launch
                    .controls(ui, fixed, fixed, mode == RunMode::Fan, false);
                super::super::ui::target_tolerance(ui, &mut slice.miss_km);
            });
        if mode == RunMode::Fan {
            crate::i18n::small(ui, "Tolerance counts returns near station B. The full fan stays visible.");
        }
    }

    fn map_ui(&mut self, ui: &mut Ui, sweep: bool) {
        let map = &mut self.maps[usize::from(sweep)];
        ui.small(tr("Station A · Short path · Average land / sea"));
        routes(ui, &mut map.route, &mut map.threshold_km, true);
        egui::Grid::new("map_settings")
            .spacing([14., 5.])
            .show(ui, |ui| {
                if sweep {
                    self.sweep.frequency_controls(ui);
                }
                map.launch.controls(ui, !sweep, true, true, true);
                ui.label(tr("Launch bearings"));
                ui.add(DragValue::new(&mut map.bearings).range(4..=720));
                ui.end_row();
                ui.label(tr("Map radius"));
                ui.add(
                    DragValue::new(&mut map.radius)
                        .range(0.01..=180.)
                        .suffix("°"),
                );
                ui.end_row();
                ui.label(tr("Raster columns × ranges"));
                ui.horizontal(|ui| {
                    ui.add(DragValue::new(&mut map.columns).range(4..=360));
                    ui.label("×");
                    ui.add(DragValue::new(&mut map.rows).range(1..=240));
                });
                ui.end_row();
            });
        if sweep {
            crate::i18n::small(ui, "Only the requested frequencies are traced. Each cell uses its best frequency.");
        }
    }
}

impl Launch {
    fn controls(&mut self, ui: &mut Ui, frequency: bool, power: bool, fan: bool, map: bool) {
        if frequency {
            ui.label(tr("Frequency"));
            ui.add(
                DragValue::new(&mut self.mhz)
                    .speed(0.05)
                    .range(0.01..=70.)
                    .max_decimals(6)
                    .suffix(" MHz"),
            );
            ui.end_row();
        }
        if power {
            ui.label(tr("Transmit power"));
            ui.add(
                DragValue::new(&mut self.watts)
                    .range(if map { 0.000001..=1500. } else { 0.0..=1500. })
                    .max_decimals(6)
                    .suffix(" W"),
            );
            ui.end_row();
        }
        ui.label(tr("Max hops"));
        ui.add(DragValue::new(&mut self.hops).range(1..=32));
        ui.end_row();
        if fan {
            for (label, value, min) in [
                ("Start elevation", &mut self.start, 0.),
                ("End elevation", &mut self.end, 0.),
                (
                    if map {
                        "Elevation step"
                    } else {
                        "Launch interval"
                    },
                    &mut self.interval,
                    0.5,
                ),
            ] {
                ui.label(label);
                ui.add(
                    DragValue::new(value)
                        .speed(0.1)
                        .range(min..=90.)
                        .suffix("°"),
                );
                ui.end_row();
            }
        }
        if !fan {
            super::super::ui::homing_elevations(
                ui,
                &mut self.start,
                &mut self.end,
                &mut self.search,
            );
            return;
        }
        ui.label(tr("Homing search interval"));
        ui.add(
            DragValue::new(&mut self.search)
                .speed(0.05)
                .range(0.05..=10.)
                .suffix("°"),
        );
        ui.end_row();
    }
}

#[cfg(test)]
#[test]
fn homing_editors_show_one_set_of_elevation_controls() {
    for mode in [RunMode::Homing, RunMode::Ranges] {
        for benchmark in [false, true] {
            let ctx = egui::Context::default();
            let mut plan = Plan::default();
            let mut options = plan.options(Method::C, mode);
            let mut render = || {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(430., 1900.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        if benchmark {
                            plan.tests.slice_ui(ui, mode);
                        } else {
                            options.controls(ui, None);
                        }
                    },
                )
            };
            render().textures_delta.clear();
            let mut output = render();
            output.textures_delta.clear();
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            for label in ["Elevation start", "Elevation stop", "Elevation increment"] {
                assert_eq!(
                    labels.iter().filter(|&&s| s == label).count(),
                    1,
                    "{mode:?}, {benchmark}, {labels:?}"
                );
            }
            assert!(
                !labels.contains(&"Search interval") && !labels.contains(&"Homing search interval")
            );
        }
    }
}
