use crate::dropdown::DropdownUi;
use super::*;
use crate::i18n::tr;
use crate::raytraces::ui::EditorLayout;
use egui::{Align, Button, ComboBox, Layout, RichText, ScrollArea};

fn delete_button(ui: &mut Ui, label: &str, confirming: &mut bool) -> bool {
    if !*confirming {
        *confirming = ui.button(tr(label)).clicked();
        return false;
    }
    let confirm = ui
        .button(RichText::new(tr("Confirm delete")).color(ui.visuals().error_fg_color))
        .clicked();
    if ui.button(tr("Cancel")).clicked() || confirm {
        *confirming = false;
    }
    confirm
}

impl Page {
    fn edit(&mut self, index: Option<usize>, mut plan: Plan) {
        if index.is_none() {
            let base = plan.name.clone();
            let mut suffix = 1;
            while self.book.plans.iter().any(|p| p.name == plan.name) {
                suffix += 1;
                plan.name = format!("{base} {suffix}");
            }
        }
        self.confirm_delete = false;
        self.view = View::Editor {
            index,
            plan: Box::new(plan),
        };
        self.notice = None;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
        wam: Option<&Arc<Density>>,
        stations: StationDefaults<'_>,
        busy: bool,
    ) -> Option<usize> {
        if !self.loaded {
            self.loaded = true;
            self.book = Book::load(locations.dir());
        }
        if let Some(err) = &self.book.problem {
            ui.colored_label(ui.visuals().warn_fg_color, err);
        }
        if let Some(msg) = &self.notice {
            ui.colored_label(ui.visuals().warn_fg_color, msg);
        }
        let mut back = false;
        let mut remove = false;
        match &mut self.view {
            View::Home => return self.home(ui, locations, stations, busy),
            View::Results { index, viewer } => {
                let record = &self.book.history[*index];
                let mut copy = false;
                ui.horizontal_wrapped(|ui| {
                    back = crate::app::back_arrow(ui);
                    ui.heading(tr("Benchmark results"));
                    remove = delete_button(ui, "Delete result", &mut self.confirm_delete);
                    copy = ui.button(tr("Copy setup"))
                        .on_hover_text(tr("Start a new benchmark at the recorded UTC time with the current model and stations."))
                        .clicked();
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt(("benchmark_results", *index))
                    .show(ui, |ui| {
                        record.show(ui, viewer, self.book.output_dir().as_deref())
                    });
                if copy {
                    let mut p = record.plan.clone();
                    p.name.push_str(" copy");
                    p.utc = Some(record.utc_input());
                    self.edit(None, p);
                }
            }
            View::Editor { index, plan } => {
                ui.horizontal_wrapped(|ui| {
                    back = crate::app::back_arrow(ui);
                    ui.heading(tr(if index.is_some() {
                        "Edit benchmark"
                    } else {
                        "New benchmark"
                    }));
                    if index.is_some() {
                        remove = delete_button(ui, "Delete benchmark", &mut self.confirm_delete);
                    }
                });
                ui.separator();
                let mut column = ui.available_rect_before_wrap();
                let margin = (column.width() * 0.04).clamp(0., 80.);
                column = column.shrink2(egui::vec2(margin, 0.));
                let time = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                        ui.set_width(column.width());
                        plan.editor(ui, locations, configs, antennas, wam)
                    })
                    .inner;
                if let Some(time) = time {
                    plan.utc = Some(utc_input(time));
                    let slot = index.get_or_insert(self.book.plans.len());
                    if *slot == self.book.plans.len() {
                        self.book.plans.push((**plan).clone());
                    } else {
                        self.book.plans[*slot] = (**plan).clone();
                    }
                    self.notice = self.book.save().err();
                    back = self.notice.is_none();
                }
            }
        }
        if remove {
            let result = match self.view {
                View::Editor { index: Some(i), .. } => self.book.delete_plan(i).map(|_| None),
                View::Results { index, .. } => self.book.delete_result(index),
                _ => return None,
            };
            match result {
                Ok(warning) => {
                    self.view = View::Home;
                    self.notice = warning;
                }
                Err(err) => self.notice = Some(err),
            }
        } else if back {
            self.view = View::Home;
            self.notice = None;
            self.confirm_delete = false;
        }
        None
    }

    fn home(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        stations: StationDefaults<'_>,
        busy: bool,
    ) -> Option<usize> {
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr("Back"))
                .on_hover_text(tr("Return to the map"))
                .clicked()
            {
                self.open = false;
            }
            ui.separator();
            ui.heading(tr("Benchmark"));
        });
        ui.separator();
        if busy {
            ui.colored_label(ui.visuals().warn_fg_color, tr(BUSY));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("New benchmark")).clicked() {
                let mut plan = Plan {
                    name: crate::i18n::logical("New benchmark").to_owned(),
                    ..Plan::default()
                };
                for (i, station) in stations.into_iter().enumerate() {
                    if let Some((location, placement)) = station {
                        plan.stations[i] = location.to_owned();
                        plan.placements[i] = placement.map(str::to_owned);
                    }
                }
                self.edit(None, plan);
            }
        });
        ui.heading(tr("Benchmark Configs"));
        let h = ui
            .spacing()
            .interact_size
            .y
            .max(ui.text_style_height(&egui::TextStyle::Body))
            + 12.;
        let gap = ui.spacing().item_spacing.y;
        let half = ((ui.available_height()
            - ui.text_style_height(&egui::TextStyle::Heading)
            - 6. * gap
            - 12.)
            * 0.5)
            .max(h);
        let mut launch = None;
        let mut edit = None;
        let n = self.book.plans.len();
        // Stable scroll state across visits. A new item changes the list ID
        // and starts at the newest row without disturbing the other list.
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let list = ScrollArea::vertical()
                .id_salt(("benchmarks", n))
                .max_height(half)
                .auto_shrink([false, false]);
            if n == 0 {
                list.show(ui, |ui| {
                    ui.label(tr("No saved benchmarks yet."));
                });
            } else {
                list.show_rows(ui, h, n, |ui, rows| {
                    for row in rows {
                        let i = n - 1 - row;
                        let plan = &self.book.plans[i];
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), h),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                let run =
                                    Button::new(tr("Run")).fill(ui.visuals().selection.bg_fill);
                                if ui
                                    .add_enabled(!busy, run)
                                    .on_disabled_hover_text(tr(BUSY))
                                    .clicked()
                                {
                                    launch = Some(i);
                                }
                                if ui.button(tr("Edit")).clicked() {
                                    edit = Some(i);
                                }
                                let name = RichText::new(&plan.name).strong();
                                let detail = plan.list_detail(locations);
                                let button = Button::selectable(
                                    false,
                                    (name, " · ", detail, egui::Atom::grow()),
                                )
                                .truncate();
                                if ui.add_sized([ui.available_width(), h], button).clicked() {
                                    edit = Some(i);
                                }
                            },
                        );
                    }
                });
            }
        });
        if let Some(i) = edit {
            self.edit(Some(i), self.book.plans[i].clone());
        }

        ui.add_space(gap);
        ui.heading(tr("Results"));
        let n = self.book.history.len();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let list = ScrollArea::vertical()
                .id_salt(("benchmark_history", n))
                .auto_shrink([false, false]);
            if n == 0 {
                list.show(ui, |ui| {
                    ui.label(tr("No benchmark runs yet."));
                });
            } else {
                list.show_rows(ui, h, n, |ui, rows| {
                    for row in rows {
                        let i = n - 1 - row;
                        let run = &self.book.history[i];
                        let title = RichText::new(&run.plan.name).strong();
                        let when = run.started.as_str();
                        let status = format!(
                            "{}  ·  {}",
                            tr(&run.status()),
                            history::duration(run.elapsed)
                        );
                        let button = Button::selectable(
                            false,
                            (title, " · ", when, egui::Atom::grow(), status),
                        )
                        .truncate();
                        if ui.add_sized([ui.available_width(), h], button).clicked() {
                            self.confirm_delete = false;
                            self.view = View::Results {
                                index: i,
                                viewer: Default::default(),
                            };
                            self.notice = None;
                        }
                    }
                });
            }
        });
        launch
    }
}

impl Plan {
    fn list_detail(&self, locations: &LocationStore) -> String {
        let Some(t) = &self.trace else {
            return self
                .tests
                .enabled()
                .map(|kind| tr(kind.label()))
                .collect::<Vec<_>>()
                .join(", ");
        };
        let station = |id: &str| {
            locations
                .find_id(id)
                .map_or("—", |i| locations.items()[i].name.as_str())
        };
        let o = &t.settings.options;
        let target = if t.map() {
            tr(crate::raytraces::FULL_AZIMUTH_LABEL)
        } else {
            station(&self.stations[1])
        };
        let solvers = o
            .methods()
            .iter()
            .copied()
            .map(crate::raytraces::ui::short_name)
            .collect::<Vec<_>>()
            .join(", ");
        let mode = tr(if o.is_homing() { "Homing" } else { "Ray Fan" });
        format!(
            "{} / {target}  ·  {mode}  ·  {solvers}",
            station(&self.stations[0])
        )
    }

    fn editor(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
        wam: Option<&Arc<Density>>,
    ) -> Option<DateTime<Utc>> {
        if self.trace.is_none() {
            let ctx = self.context(locations, configs, wam);
            let mut trace = if self.model.is_empty() {
                map::Draft::new(&ctx)
            } else {
                self.legacy_draft(&ctx)
            };
            trace.normalize(ctx.target);
            // A menu setup is self-contained. Discard obsolete type
            // selections in the draft, leaving archived reports untouched.
            *self = Plan {
                name: self.name.clone(),
                stations: self.stations.clone(),
                placements: self.placements.clone(),
                utc: self.utc.clone(),
                trace: Some(trace),
                ..Plan::default()
            };
        }
        let mut save_time = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut self.name);
            let valid = self.resolve_with(locations, configs, wam);
            let save = ui
                .add_enabled(valid.is_ok(), Button::new(tr("Save benchmark")))
                .clicked();
            match valid {
                Ok(selection) if save => save_time = Some(selection.time),
                Err(reason) => {
                    ui.colored_label(ui.visuals().warn_fg_color, reason);
                }
                _ => {}
            }
        });
        ScrollArea::vertical()
            .id_salt("benchmark_form")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    self.inputs(ui, locations, configs, antennas, wam);
                });
                ui.add_space(6.);
                let ctx = self.context(locations, configs, wam);
                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.strong(tr("Raytracing"));
                    self.trace
                        .as_mut()
                        .unwrap()
                        .editor(ui, &ctx, EditorLayout::Benchmark);
                });
            });
        save_time
    }

    fn inputs(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
        wam: Option<&Arc<Density>>,
    ) {
        ui.horizontal_wrapped(|ui| {
            let snapshot = self
                .model_id()
                .and_then(|id| configs.iter().find(|c| c.id == id))
                .and_then(IonoConfig::snapshot_time);
            if self.model_id().is_none() {
                ui.label("WAM-IPE");
                if let Some(d) = wam {
                    ui.label(crate::i18n::msg(
                        "Snapshot · {0} UTC",
                        &[&d.valid.format("%Y-%m-%d %H:%M:%S")],
                    ));
                }
            } else if let Some(s) = snapshot {
                ui.label(crate::i18n::msg(
                    "Snapshot · {0} UTC",
                    &[&s.format("%Y-%m-%d %H:%M:%S")],
                ));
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
        for (slot, label) in ["Station A", "Station B"].into_iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr(label));
                let loc = locations
                    .items()
                    .iter()
                    .find(|l| l.id == self.stations[slot]);
                ComboBox::from_id_salt(("station", slot))
                    .width(245.)
                    .truncate()
                    .selected_text(loc.map_or_else(
                        || {
                            if slot == 1 {
                                tr("None")
                            } else {
                                tr("Choose saved location…")
                            }
                        },
                        |l| l.name.as_str(),
                    ))
                    .show_ui(ui, |ui| {
                        if slot == 1
                            && ui
                                .dropdown_value(
                                    &mut self.stations[slot],
                                    String::new(),
                                    tr("None"),
                                )
                                .changed()
                        {
                            self.placements[slot] = None;
                        }
                        for l in locations.items() {
                            if ui
                                .dropdown_value(&mut self.stations[slot], l.id.clone(), &l.name)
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
                            ui.dropdown_value(
                                &mut self.placements[slot],
                                None,
                                tr("Isotropic · 0 dBi"),
                            );
                            for p in &l.placements {
                                ui.dropdown_value(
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
        if self.model_id().is_some() {
            crate::i18n::small(ui, "Saving fixes the UTC time for future runs. Snapshots use their saved density time. Archived grids use fixed quiet indices.");
        }
    }

    fn legacy_draft(&self, ctx: &map::SetupContext<'_>) -> map::Draft {
        let Some(kind) = self.tests.enabled().next() else {
            return map::Draft::new(ctx);
        };
        let methods = self.methods_for(kind).collect::<Vec<_>>();
        let method = methods
            .first()
            .copied()
            .unwrap_or(super::super::DEFAULT_METHOD);
        let mut draft = if let Some(mode) = kind.mode() {
            let mut base = map::Draft::new(ctx);
            base.settings.options = self.options(method, mode);
            let mut t = map::Draft::from_settings(base.settings, false, None);
            if self.tests.slice(mode).long {
                t = t.for_job(method, true);
            }
            t
        } else {
            map::Draft::from_settings(self.map_settings(method, kind == Kind::Sweep), true, None)
        };
        draft.settings.options.select_methods(methods);
        draft
    }
}
