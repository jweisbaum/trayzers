use crate::dropdown::DropdownUi;
use super::super::Source;
use super::*;
use crate::{
    i18n::tr,
    ionoconfig::{IonoConfig, ModelType},
    ionomodel, wamipe,
};
use egui::{Color32, RichText, Ui};
use std::sync::LazyLock;

const FILTERS: [&str; 7] = [
    "All comparisons",
    "False negatives",
    "False positives",
    "Reported",
    "Unreported",
    "True positives",
    "True negatives",
];

// Only models that can build a volume without a saved run have a built-in choice.
static BUILTINS: LazyLock<Vec<IonoConfig>> = LazyLock::new(|| {
    ModelType::ALL
        .into_iter()
        .map(IonoConfig::builtin)
        .filter(|c| medium::supports_volume(&Source::Config(c)))
        .collect()
});

fn model_options<'a>(
    configs: &'a [IonoConfig],
    wam: Option<&'a wamipe::Density>,
) -> Vec<(&'a str, String, Source<'a>)> {
    let mut options: Vec<_> = BUILTINS
        .iter()
        .map(|c| (c.id.as_str(), c.name.clone(), Source::Config(c)))
        .collect();
    if let Some(source) = wam.map(Source::WamIpe).filter(medium::supports_volume) {
        options.push(("wam", "WAM-IPE".to_owned(), source));
    }
    for config in configs {
        let source = Source::Config(config);
        if !medium::supports_volume(&source) {
            continue;
        }
        let mut label = ionomodel::config_label(config);
        if let Some(time) = config.snapshot_time() {
            label.push_str(&format!(" · {} UTC", time.format("%Y-%m-%d %H:%M")));
        }
        options.push((config.id.as_str(), label, source));
    }
    options
}

fn stamp(t: i64) -> String {
    DateTime::from_timestamp(t, 0)
        .unwrap()
        .format("%H:%M")
        .to_string()
}
fn band_label(i: usize) -> &'static str {
    if i == ALL {
        tr("All bands")
    } else {
        BANDS[i].1
    }
}

fn choices(ui: &mut Ui, title: &str, values: &mut [bool]) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(tr(title));
        if ui.small_button(tr("Select all")).clicked() {
            values.fill(true);
        }
        if ui.small_button(tr("Select none")).clicked() {
            values.fill(false);
        }
    });
}

fn ranking(
    rows: &[ResultRow],
    band: usize,
    model: Option<usize>,
    algorithm: Option<&str>,
) -> Vec<usize> {
    let mut order: Vec<_> = (0..rows.len())
        .filter(|&i| {
            model.is_none_or(|m| m == rows[i].model) && algorithm.is_none_or(|a| a == rows[i].name)
        })
        .collect();
    // All methods use exactly the same comparisons, so integer counts
    // break no ties through floating-point rounding.
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i].scores[band].correct()));
    order
}

fn start_time(info: &RunInfo) -> String {
    DateTime::from_timestamp_millis(info.started_ms)
        .map(|time| time.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_default()
}

fn run_settings(info: &RunInfo) -> String {
    let bands = info
        .bands
        .iter()
        .enumerate()
        .filter(|(_, on)| **on)
        .map(|(i, _)| band_label(i))
        .collect::<Vec<_>>()
        .join(", ");
    let models = info
        .models
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let methods = if info.methods.len() == 1 {
        info.methods[0].clone()
    } else {
        format!("{} ({})", tr("Raytracers"), info.methods.len())
    };
    format!(
        "{bands}    ·    {} min    ·    {models}    ·    {methods}",
        u16::from(info.slots) * u16::from(data::SLOT_MINUTES)
    )
}

impl Page {
    pub fn new(open: bool) -> Self {
        Self {
            open,
            history: history::History::new(
                crate::locations::config_dir().map(|dir| dir.join("live_verify/v1")),
            ),
            ..Default::default()
        }
    }

    pub(crate) fn expanded(&self) -> bool {
        self.open && !self.setup && self.report.data.is_some() && self.map.expanded
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        configs: &[IonoConfig],
        wam: Option<Arc<wamipe::Density>>,
        sources: LocationSources<'_>,
    ) -> Option<Vec<Input>> {
        if self.expanded() {
            self.results(ui);
            return None;
        }
        ui.horizontal(|ui| {
            if self.setup {
                if ui
                    .button(tr("Back"))
                    .on_hover_text(tr("Return to the map"))
                    .clicked()
                {
                    self.open = false;
                }
                ui.separator();
            } else if !self.running() {
                // Draw the arrow so navigation works with every bundled font.
                let back = ui
                    .add(egui::Button::new("").min_size(egui::vec2(34., 24.)))
                    .on_hover_text(tr("Back to Live Verify"));
                let stroke = ui.style().interact(&back).fg_stroke;
                let center = back.rect.center();
                for (a, b) in [
                    ([7., 0.], [-7., 0.]),
                    ([-7., 0.], [-1., -6.]),
                    ([-7., 0.], [-1., 6.]),
                ] {
                    ui.painter().line_segment(
                        [center + egui::Vec2::from(a), center + egui::Vec2::from(b)],
                        egui::Stroke::new(1.8, stroke.color),
                    );
                }
                if back.clicked() {
                    self.back_to_setup();
                }
                ui.separator();
            }
            ui.heading(tr("Live Verify"));
            if !self.setup {
                ui.separator();
                ui.label(start_time(&self.report.info));
            }
        });
        ui.separator();
        if self.running() {
            self.status(ui);
        }
        let mut submit = None;
        let width = ui.available_width();
        egui::ScrollArea::vertical()
            .id_salt(("verify_page", self.setup, self.report.info.started_ms))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(width.min(ui.available_width()));
                if self.setup {
                    ui.strong(tr("New verification"));
                    submit = self.setup_ui(ui, configs, wam, sources);
                    self.history_ui(ui);
                } else {
                    self.report_ui(ui, sources);
                }
            });
        submit
    }

    fn history_ui(&mut self, ui: &mut Ui) {
        self.history.load();
        ui.add_space(12.);
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(tr("Verification history"));
            ui.weak(format!("({})", self.history.entries.len()));
        });
        if let Some(problem) = &self.history.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if self.history.entries.is_empty() {
            ui.weak(tr("No verifications yet."));
            return;
        }
        let mut selected = None;
        for (index, entry) in self.history.entries.iter().enumerate() {
            let info = &entry.info;
            let mut label = format!(
                "{}    ·    {}    ·    {:.1} s    ·    {}",
                start_time(info),
                tr(&info.stage),
                info.elapsed.as_secs_f64(),
                run_settings(info),
            );
            if !info.description.is_empty() {
                label.push_str("    ·    ");
                label.push_str(&info.description);
            }
            let response = ui.add(
                egui::Button::new(&label)
                    .right_text(tr("Open…"))
                    .min_size(egui::vec2(ui.available_width(), 30.))
                    .truncate(),
            );
            if crate::app::row_hint(response, &label, &info.methods.join("\n")).clicked() {
                selected = Some(index);
            }
        }
        if let Some(index) = selected {
            self.open_history(index);
        }
    }

    fn report_ui(&mut self, ui: &mut Ui, sources: LocationSources<'_>) {
        let info = &self.report.info;
        if !self.running() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr(&info.stage));
                ui.label(format!("{:.1} s", info.elapsed.as_secs_f64()));
                if self.loading.is_some() {
                    ui.spinner();
                }
            });
        }
        ui.label(run_settings(info))
            .on_hover_text(info.methods.join("\n"));
        if self.report.data.is_none() && !info.description.is_empty() {
            ui.small(&info.description);
        }
        for e in &self.report.errors {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if self.report.data.is_some() {
            if !self.running() && !self.report.ranked.is_empty() {
                egui::CollapsingHeader::new(tr("Filter results by location and path length"))
                    .id_salt("verify_result_filters")
                    .show(ui, |ui| {
                        self.result_filters.ui(ui, sources);
                        ui.horizontal(|ui| {
                            let filters = self.result_filters.resolve();
                            if ui
                                .add_enabled(filters.is_some(), egui::Button::new(tr("Apply")))
                                .clicked()
                            {
                                self.filter_results(filters.unwrap());
                            }
                            if ui.button(tr("Clear")).clicked() {
                                self.result_filters = Default::default();
                                self.filter_results(LinkFilters::default());
                            }
                        });
                    });
                if let Some(filtered) = &self.filtered {
                    ui.strong(filtered.filters.summary());
                }
            }
            self.results(ui);
        }
    }

    fn setup_ui(
        &mut self,
        ui: &mut Ui,
        configs: &[IonoConfig],
        wam: Option<Arc<wamipe::Density>>,
        sources: LocationSources<'_>,
    ) -> Option<Vec<Input>> {
        let mut submit = None;
        let options = model_options(configs, wam.as_deref());
        let mut selected = options
            .iter()
            .map(|(id, _, _)| self.models.contains(*id))
            .collect::<Vec<_>>();
        ui.add_space(5.);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("WSPR slots"));
            for count in 1..=data::MAX_SLOTS {
                ui.selectable_value(&mut self.slots, count, count.to_string());
            }
            ui.small(format!("{} min", self.slots * data::SLOT_MINUTES));
            ui.separator();
            let enabled =
                selected.contains(&true) && self.bands.contains(&true) && !self.chosen().is_empty();
            if ui
                .add_enabled(
                    enabled && self.filters.resolve().is_some(),
                    egui::Button::new(RichText::new(tr("Verify")).strong())
                        .min_size(egui::vec2(100., 26.)),
                )
                .clicked()
            {
                submit = Some(
                    options
                        .iter()
                        .zip(&selected)
                        .filter(|(_, on)| **on)
                        .filter_map(|((_, _, source), _)| match source {
                            Source::Config(c) => Some(Input::Config((*c).clone())),
                            Source::WamIpe(_) => wam.clone().map(Input::WamIpe),
                        })
                        .collect(),
                );
            }
            if !enabled {
                ui.small(tr("Choose at least one model, raytracer and band."));
            }
        });
        ui.add_space(6.);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            self.filters.ui(ui, sources);
            ui.small(tr(
                "Only links with 6- or 8-character Maidenhead locators at both ends are used.",
            ));
        });
        ui.add_space(6.);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            choices(ui, "Ionosphere models", &mut selected);
            let columns = (ui.available_width() / 212.).floor().clamp(1., 4.) as usize;
            ui.columns(columns, |cols| {
                for (i, ((_, label, _), on)) in options.iter().zip(&mut selected).enumerate() {
                    cols[i % columns].checkbox(on, label);
                }
            });
        });
        // A temporary feed gap hides WAM-IPE without losing the user's selection.
        for ((id, _, _), on) in options.into_iter().zip(selected) {
            if on {
                self.models.insert(id.to_owned());
            } else {
                self.models.remove(id);
            }
        }
        ui.add_space(6.);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let external = python::registered();
            let backend = crate::compute::current().rays();
            let mut all = self.methods.to_vec();
            all.extend(external.iter().map(|r| self.external.contains(&r.key)));
            choices(ui, "Raytracers", &mut all);
            let columns = (ui.available_width() / 212.).floor().clamp(1., 4.) as usize;
            ui.columns(columns, |cols| {
                for (i, on) in all.iter_mut().enumerate() {
                    let (method, problem) = if let Some(&m) = Method::ALL.get(i) {
                        (m, None)
                    } else {
                        let r = &external[i - Method::ALL.len()];
                        (r.method(), r.backend_problem(backend))
                    };
                    if problem.is_some() { *on = false; }
                    cols[i % columns].add_enabled(problem.is_none(), egui::Checkbox::new(on, method_name(method)))
                        .on_disabled_hover_text(tr(problem.unwrap_or_default()))
                        .on_hover_text(if super::super::uses_fan(method) {
                            tr("Ray fan")
                        } else {
                            tr("Endpoint search")
                        });
                }
            });
            self.methods.copy_from_slice(&all[..Method::ALL.len()]);
            self.external = external
                .iter()
                .zip(&all[Method::ALL.len()..])
                .filter_map(|(r, on)| on.then_some(r.key))
                .collect();
        });
        ui.add_space(6.);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            choices(ui, "WSPR bands", &mut self.bands);
            let columns = (ui.available_width() / 102.).floor().clamp(1., 8.) as usize;
            ui.columns(columns, |cols| {
                for (i, on) in self.bands.iter_mut().enumerate() {
                    cols[i % columns].checkbox(on, BANDS[i].1);
                }
            });
        });
        ui.add_space(5.);
        ui.small(tr("Only listeners reporting WSPR on the same band in the same two-minute slot count. A missing report is an inferred miss."));
        ui.small(tr("Any return counts. Fans cover up to three hops on the short path. F and J require endpoint searches."));
        if self.methods[5] || self.methods[9] {
            ui.small(tr(
                "Endpoint searches can take considerably longer on busy bands.",
            ));
        }
        submit
    }

    fn status(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spinner();
            if ui.button(tr("Cancel")).clicked() {
                self.cancel();
                ui.ctx().request_repaint();
            }
            ui.strong(tr(&self.report.info.stage));
            ui.label(format!("{:.1} s", self.report.info.elapsed.as_secs_f64()));
        });
        if let Some(f) = self.progress() {
            ui.add(egui::ProgressBar::new(f).show_percentage());
        }
    }

    fn results(&mut self, ui: &mut Ui) {
        let (data, rows) = match &self.filtered {
            Some(filtered) => (&filtered.data, &filtered.ranked),
            None => (self.report.data.as_deref().unwrap(), &self.report.ranked),
        };
        if self.map.expanded {
            let order = ranking(rows, self.band, self.model_filter, self.algorithm_filter.as_deref());
            self.map.show(ui, data, rows, &order, self.band);
            return;
        }
        ui.add_space(6.);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if !self.report.info.description.is_empty() {
                ui.strong(&self.report.info.description);
                ui.separator();
            }
            ui.label(format!(
                "WSPR  {}–{} UTC",
                stamp(data.start),
                stamp(data.end)
            ));
            if data.excluded > 0 {
                ui.small(format!("{} {}", data.excluded, tr("excluded reports")));
            }
        });
        let prev = self.band;
        ui.horizontal_wrapped(|ui| {
            for i in std::iter::once(ALL).chain((0..ALL).filter(|&i| data.selected[i])) {
                ui.selectable_value(
                    &mut self.band,
                    i,
                    format!("{}  ·  {}", band_label(i), data.stats[i].stations),
                )
                .on_hover_text(tr("Unique stations"));
            }
        });
        let stats = data.stats[self.band];
        ui.horizontal_wrapped(|ui| {
            for (label, count) in [
                ("Unique stations", stats.stations),
                ("Transmitters", stats.transmitters),
                ("Listeners", stats.listeners),
                ("Transmissions", stats.transmissions),
                ("Comparisons", stats.comparisons),
                ("Reported", stats.heard),
                ("Unreported", stats.comparisons - stats.heard),
            ] {
                ui.group(|ui| {
                    ui.small(tr(label));
                    ui.strong(count.to_string());
                });
            }
        });
        if stats.comparisons == 0 {
            ui.label(tr("No eligible WSPR comparisons on this band."));
            return;
        }
        if rows.is_empty() {
            return;
        }
        let models = &self.report.info.models;
        let mut changed = prev != self.band;
        ui.add_space(5.);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("verify_filter_model")
                .width(205.)
                .selected_text(self.model_filter.map_or(tr("All models"), |m| &models[m].0))
                .show_ui(ui, |ui| {
                    changed |= ui
                        .dropdown_value(&mut self.model_filter, None, tr("All models"))
                        .changed();
                    for (i, (model, _)) in models.iter().enumerate() {
                        changed |= ui
                            .dropdown_value(&mut self.model_filter, Some(i), model)
                            .changed();
                    }
                });
            egui::ComboBox::from_id_salt("verify_filter_algorithm")
                .width(220.)
                .selected_text(
                    self.algorithm_filter
                        .as_deref()
                        .unwrap_or(tr("All raytracers")),
                )
                .show_ui(ui, |ui| {
                    changed |= ui
                        .dropdown_value(&mut self.algorithm_filter, None, tr("All raytracers"))
                        .changed();
                    let names = rows
                        .iter()
                        .map(|r| &r.name)
                        .collect::<std::collections::BTreeSet<_>>();
                    for name in names {
                        changed |= ui
                            .dropdown_value(&mut self.algorithm_filter, Some(name.clone()), name)
                            .changed();
                    }
                });
        });
        let order = ranking(
            rows,
            self.band,
            self.model_filter,
            self.algorithm_filter.as_deref(),
        );
        if order.is_empty() {
            ui.small(tr("No completed results for this selection."));
            return;
        }
        if changed || !order.contains(&self.selected) {
            self.selected = order[0];
            self.refresh = true;
        }
        self.map.show(ui, data, rows, &order, self.band);
        ui.add_space(7.);
        ui.strong(tr("Accuracy ranking"));
        let old = self.selected;
        egui::ScrollArea::horizontal()
            .id_salt("verify_ranks")
            .show(ui, |ui| {
                egui::Grid::new("verify_ranking")
                    .striped(true)
                    .spacing([15., 4.])
                    .show(ui, |ui| {
                        for label in [
                            "#",
                            "Raytracer",
                            "Model",
                            "Accuracy",
                            "False negatives",
                            "False positives",
                            "TP",
                            "TN",
                            "Limited",
                            "Duration",
                        ] {
                            ui.strong(tr(label));
                        }
                        ui.end_row();
                        let mut rank = 1;
                        for (pos, &idx) in order.iter().enumerate() {
                            let r = &rows[idx];
                            let s = r.scores[self.band];
                            if pos > 0
                                && rows[order[pos - 1]].scores[self.band].correct() != s.correct()
                            {
                                rank = pos + 1;
                            }
                            ui.label(rank.to_string());
                            ui.selectable_value(&mut self.selected, idx, &r.name);
                            ui.selectable_value(&mut self.selected, idx, &models[r.model].0)
                                .on_hover_text(format!("{} UTC", models[r.model].1));
                            ui.strong(format!("{:.2}%", s.accuracy()));
                            for n in [s.missed, s.fp, s.tp, s.tn] {
                                ui.label(n.to_string());
                            }
                            ui.label(s.limited.to_string()).on_hover_text(tr(
                                "Comparisons where the solver reported a search or tracing limit.",
                            ));
                            ui.label(format!("{:.1} s", r.elapsed.as_secs_f64()));
                            ui.end_row();
                        }
                    });
            });
        self.refresh |= old != self.selected;
        ui.separator();
        let row = &rows[self.selected];
        ui.horizontal_wrapped(|ui| {
            let title = format!("{} · {}", row.name, models[row.model].0);
            ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
            ui.small(format!("{} UTC", models[row.model].1));
            let before = self.comparison;
            egui::ComboBox::from_id_salt("verify_outcomes")
                .width(140.)
                .selected_text(tr(FILTERS[self.comparison]))
                .show_ui(ui, |ui| {
                    for (i, f) in FILTERS.iter().enumerate() {
                        ui.dropdown_value(&mut self.comparison, i, tr(f));
                    }
                });
            self.refresh |= before != self.comparison;
            self.refresh |= ui
                .add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(168.)
                        .hint_text(tr("Search callsigns")),
                )
                .changed();
        });
        let refresh = std::mem::take(&mut self.refresh);
        if refresh {
            let query = self.search.trim().to_ascii_uppercase();
            self.visible.clear();
            self.visible
                .extend(data.rows.iter().enumerate().filter_map(|(i, r)| {
                    if self.band != ALL && r.band != self.band {
                        return None;
                    }
                    let reached = row.predictions[r.route].reached;
                    let ok = match self.comparison {
                        1 => r.heard && !reached,
                        2 => !r.heard && reached,
                        3 => r.heard,
                        4 => !r.heard,
                        5 => r.heard && reached,
                        6 => !r.heard && !reached,
                        _ => true,
                    };
                    (ok && (query.is_empty()
                        || data.calls[r.tx].contains(&query)
                        || data.calls[r.rx].contains(&query)))
                    .then_some(i)
                }));
        }
        ui.small(format!("{} {}", self.visible.len(), tr("Comparisons")));
        let h = ui.text_style_height(&egui::TextStyle::Body) + 4.;
        let widths = [45., 48., 94., 76., 90., 76., 77., 70., 64., 92., 90., 55.];
        egui::ScrollArea::horizontal()
            .id_salt("verify_x")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let cell = |ui: &mut Ui, i: usize, label: RichText| {
                    ui.add_sized(
                        [widths[i], h],
                        egui::Label::new(label).truncate().halign(egui::Align::Min),
                    );
                };
                ui.horizontal(|ui| {
                    for (i, label) in [
                        "UTC",
                        "Band",
                        "Transmitter",
                        "TX grid",
                        "Listener",
                        "RX grid",
                        "MHz",
                        "Azimuth",
                        "km",
                        "Observation",
                        "Prediction",
                        "Result",
                    ]
                    .iter()
                    .enumerate()
                    {
                        cell(ui, i, RichText::new(tr(label)).strong());
                    }
                });
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("verify_y")
                    .max_height(ui.available_height().clamp(210., 580.))
                    .auto_shrink([false, false]);
                if refresh {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show_rows(ui, h, self.visible.len(), |ui, range| {
                    for i in range {
                        let r = &data.rows[self.visible[i]];
                        let p = row.predictions[r.route];
                        let result = match (r.heard, p.reached) {
                            (true, true) => "TP",
                            (false, false) => "TN",
                            (true, false) => "FN",
                            (false, true) => "FP",
                        };
                        ui.horizontal(|ui| {
                            for (idx, text) in [
                                stamp(r.slot),
                                band_label(r.band).to_owned(),
                                data.calls[r.tx].clone(),
                                data.grids[&data.routes[r.route].from].clone(),
                                data.calls[r.rx].clone(),
                                data.grids[&data.routes[r.route].to].clone(),
                                format!("{:.6}", data.routes[r.route].hz as f64 / 1e6),
                                format!("{:.2}°", r.bearing),
                                format!("{:.0}", r.km),
                                tr(if r.heard { "Reported" } else { "Unreported" }).into(),
                                tr(if p.reached { "Reached" } else { "Skip zone" }).into(),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                cell(ui, idx, RichText::new(text));
                            }
                            let color = if r.heard == p.reached {
                                if ui.visuals().dark_mode {
                                    Color32::from_rgb(125, 210, 155)
                                } else {
                                    Color32::DARK_GREEN
                                }
                            } else {
                                ui.visuals().error_fg_color
                            };
                            cell(
                                ui,
                                widths.len() - 1,
                                RichText::new(format!(
                                    "{result}{}",
                                    if p.limited { " *" } else { "" }
                                ))
                                .strong()
                                .color(color),
                            );
                        });
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        page: &mut Page,
        events: Vec<egui::Event>,
    ) -> (Vec<(String, egui::Rect)>, Option<Vec<Input>>) {
        thread_local! {static CTX: egui::Context = egui::Context::default();}
        let mut input = None;
        let mut out = CTX.with(|ctx| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1180., 840.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| input = page.show(ui, &[], None, LocationSources::default()),
            )
        });
        out.textures_delta.clear();
        let labels = out
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect();
        (labels, input)
    }

    fn click(page: &mut Page, key: &str) -> Option<Vec<Input>> {
        frame(page, vec![]);
        let labels = frame(page, vec![]).0;
        let pos = labels
            .iter()
            .find(|(s, _)| s == key)
            .unwrap_or_else(|| panic!("missing {key} in {labels:?}"))
            .1
            .center();
        click_at(page, pos)
    }

    fn click_at(page: &mut Page, pos: egui::Pos2) -> Option<Vec<Input>> {
        let mut result = None;
        for pressed in [true, false] {
            let (_, input) = frame(
                page,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            if input.is_some() {
                result = input;
            }
        }
        result
    }

    fn fake_run() -> (Page, mpsc::Sender<()>) {
        let (stop, wait) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let mut page = Page {
            open: true,
            ..Page::default()
        };
        page.enter_report(Report {
            info: RunInfo {
                started_ms: 1234567890,
                models: vec![("Test".into(), "2026-12-29 10:00".into())],
                stage: "Running".into(),
                slots: 1,
                bands: page.bands,
                ..Default::default()
            },
            ..Default::default()
        });
        let data = Arc::new(data::sample());
        tx.send(Event::Loaded(data.clone())).unwrap();
        tx.send(Event::Ranked(ResultRow::new(
            "C".into(),
            0,
            &data,
            vec![Prediction::default(); data.routes.len()],
            Duration::ZERO,
        )))
        .unwrap();
        page.active = Some(Active {
            attempt: Default::default(),
            started: Instant::now(),
            ctl: Control::default(),
            done: Arc::new(AtomicUsize::new(0)),
            total: 1,
            events,
            worker: Some(std::thread::spawn(move || {
                let _ = wait.recv_timeout(Duration::from_secs(10));
                Ok(())
            })),
        });
        page.poll(&egui::Context::default());
        (page, stop)
    }

    fn click_arrow(page: &mut Page) {
        frame(page, vec![]);
        let labels = frame(page, vec![]).0;
        let heading = labels.iter().find(|(s, _)| s == "Live Verify").unwrap().1;
        click_at(page, egui::pos2(17., heading.center().y));
    }

    #[test]
    fn running_pins_progress_and_cancelling_reveals_history_navigation() {
        let (mut page, stop) = fake_run();
        let control = page.active.as_ref().unwrap().ctl.clone();
        page.toggle();
        page.toggle();
        page.back_to_setup();
        assert!(page.open && page.running() && !page.setup);
        let labels = frame(&mut page, vec![]).0;
        assert!(!labels.iter().any(|(s, _)| matches!(
            s.as_str(),
            "Back" | "New verification" | "Verification history" | "Verification setup"
        )));
        click(&mut page, "Cancel");
        assert!(control.cancelled() && !page.running() && !page.setup);
        let _ = stop.send(());
        assert_eq!(page.report.info.stage, "Cancelled");
        assert_eq!(page.report.ranked.len(), 1);
        assert_eq!(page.history.entries.len(), 1);
        click_arrow(&mut page);
        assert!(page.open && page.setup);
        let labels = frame(&mut page, vec![]).0;
        let y = |label| {
            labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap()
                .1
                .center()
                .y
        };
        assert!(y("New verification") < y("Verify") && y("Verify") < y("Verification history"));
        assert!(!labels
            .iter()
            .any(|(s, _)| s == "Results map" || s == "Accuracy ranking"));
        click(&mut page, "Open…");
        assert!(!page.setup && !page.running());
        assert_eq!(page.report.info.stage, "Cancelled");
        assert_eq!(page.report.ranked[0].scores[ALL].count(), 5);
        page.toggle();
        page.toggle();
        assert!(page.setup && page.open && page.history.entries.len() == 1);
    }

    #[test]
    fn finished_run_stays_open_until_back_and_is_recorded_once() {
        let (mut page, stop) = fake_run();
        stop.send(()).unwrap();
        let ctx = egui::Context::default();
        let start = Instant::now();
        while page.running() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
            page.poll(&ctx);
        }
        page.poll(&ctx);
        assert_eq!(page.report.info.stage, "Completed");
        assert_eq!(page.history.entries.len(), 1);
        assert!(!page.setup);
        click_arrow(&mut page);
        assert!(page.setup && page.history.entries.len() == 1);
        click(&mut page, "Open…");
        assert_eq!(page.report.info.stage, "Completed");
        assert!(!page.setup);
    }

    #[test]
    fn slot_selector_updates_duration_and_keeps_the_choice() {
        let mut page = Page::new(true);
        assert_eq!(page.slots, 5);
        for count in [1, 2, 3, 4, 5] {
            click(&mut page, &count.to_string());
            assert_eq!(page.slots, count);
            let labels = frame(&mut page, vec![]).0;
            let minutes = format!("{} min", count * 2);
            assert!(labels.iter().any(|(s, _)| s == &minutes));
        }
        click(&mut page, "1");
        assert!(click(&mut page, "Verify").is_some());
        assert_eq!(page.slots, 1);
    }

    #[test]
    fn unavailable_wam_is_hidden_and_cannot_start_a_run() {
        let mut page = Page::new(true);
        page.models = ["wam".to_owned()].into();
        let labels = frame(&mut page, vec![]).0;
        assert!(labels.iter().any(|(s, _)| s == "IRI-2026"));
        assert!(!labels.iter().any(|(s, _)| s == "WAM-IPE"));
        assert!(click(&mut page, "Verify").is_none());
        click(&mut page, "Select all");
        let inputs = click(&mut page, "Verify").unwrap();
        assert_eq!(inputs.len(), 3);
        assert!(inputs.iter().all(|input| matches!(input, Input::Config(_))));
    }

    #[test]
    fn model_choices_require_usable_three_dimensional_density() {
        use crate::ionoconfig::{archive, Val};
        let mut iri = IonoConfig::builtin(ModelType::Iri2026);
        iri.id = "density-off".into();
        iri.values.insert("ne".into(), Val::Toggle(false));
        let mut incomplete = archive::tests::fixture(archive::Source::Wam);
        incomplete.id = "incomplete".into();
        Arc::get_mut(incomplete.archive.as_mut().unwrap())
            .unwrap()
            .density
            .levels
            .clear();
        let configs = [
            iri,
            IonoConfig::builtin(ModelType::Nedm),
            IonoConfig::builtin(ModelType::Sami3),
            IonoConfig::builtin(ModelType::WamCapture),
            incomplete,
            archive::tests::fixture(archive::Source::Gis),
        ];
        let now = wamipe::capture_fixture();
        let grid = now.profiles.as_ref().unwrap().density.as_ref().unwrap();
        let options = model_options(&configs, Some(grid));
        assert_eq!(
            options.iter().map(|o| o.0).collect::<Vec<_>>(),
            [
                "default-iri-2026",
                "default-nequick-2",
                "default-e-chaim",
                "wam",
                "archive-test"
            ]
        );
        let single_layer = Arc::new(wamipe::Density {
            valid: grid.valid,
            label: grid.label.clone(),
            heights: vec![grid.heights[0]],
            levels: vec![grid.levels[0].clone()],
        });
        assert!(!model_options(&[], Some(&single_layer))
            .iter()
            .any(|o| o.0 == "wam"));
    }

    #[test]
    fn verify_requires_bands_and_methods_and_back_returns_to_map() {
        let mut page = Page::new(true);
        assert!(
            matches!(click(&mut page,"Verify").as_deref(), Some([Input::Config(c)]) if c.model==ModelType::Iri2026)
        );
        click(&mut page, ModelType::NeQuick2.label());
        assert_eq!(click(&mut page, "Verify").unwrap().len(), 2);
        click(&mut page, "Select none");
        assert!(page.models.is_empty());
        assert!(click(&mut page, "Verify").is_none());
        click(&mut page, "Select all");
        assert_eq!(click(&mut page, "Verify").unwrap().len(), 3);
        page.methods.fill(false);
        assert!(click(&mut page, "Verify").is_none());
        page.methods.fill(true);
        page.bands.fill(false);
        assert!(click(&mut page, "Verify").is_none());
        click(&mut page, "Back");
        assert!(!page.open);
    }

    #[test]
    fn location_controls_require_valid_areas_at_both_ends() {
        let mut page = Page::new(true);
        click(&mut page, "Anywhere");
        click(&mut page, "Maidenhead square");
        assert!(click(&mut page, "Verify").is_none());
        click(&mut page, "FM19 or FM19pj");
        frame(&mut page, vec![egui::Event::Text("fm19".into())]);
        assert_eq!(
            page.filters.resolve().unwrap().send,
            filters::Area::Grid("FM19".into())
        );
        click(&mut page, "Anywhere");
        click(&mut page, "Radius");
        assert!(click(&mut page, "Verify").is_none());
        click(&mut page, "Location search");
        frame(&mut page, vec![egui::Event::Text("40, -74".into())]);
        let selected = page.filters.resolve().unwrap();
        assert_eq!(selected.send, filters::Area::Grid("FM19".into()));
        assert!(
            matches!(selected.receive,filters::Area::Radius {center,km:100,..} if center==crate::geo::LatLon::new(40.,-74.))
        );
        assert!(click(&mut page, "Verify").is_some());
    }

    #[test]
    fn path_length_controls_are_optional_and_inclusive() {
        let mut page = Page::new(true);
        let length = |page: &Page| page.filters.resolve().unwrap().length;
        assert_eq!(length(&page), filters::PathLength::default());
        click(&mut page, "≤");
        assert!(length(&page).contains(3000.));
        assert!(!length(&page).contains(3000.01));
        click(&mut page, "Between");
        assert!(length(&page).contains(1000.) && length(&page).contains(3000.));
        assert!(!length(&page).contains(999.99) && !length(&page).contains(3000.01));
        click(&mut page, "≥");
        assert!(length(&page).contains(1000.) && length(&page).contains(4000.));
        assert!(!length(&page).contains(999.99));
        click(&mut page, "Off");
        assert_eq!(length(&page), filters::PathLength::default());
    }

    #[test]
    fn verification_needs_no_azimuth_settings() {
        let mut page = Page::new(true);
        let labels = frame(&mut page, vec![]).0;
        assert!(labels.iter().any(|(s, _)| s == "Verify"));
        assert!(!labels.iter().any(|(s, _)| matches!(
            s.as_str(),
            "Adaptive azimuths" | "Fixed increment" | "Exact listener bearings"
        )));
        assert!(click(&mut page, "Verify").is_some());
    }

    #[test]
    fn model_and_algorithm_filters_intersect() {
        let data = data::sample();
        let mut rows = vec![];
        for model in 0..2 {
            for name in ["C", "P"] {
                rows.push(ResultRow::new(
                    name.into(),
                    model,
                    &data,
                    vec![Prediction::default(); data.routes.len()],
                    Duration::ZERO,
                ));
            }
        }
        assert_eq!(ranking(&rows, ALL, None, None), [0, 1, 2, 3]);
        assert_eq!(ranking(&rows, ALL, Some(1), None), [2, 3]);
        assert_eq!(ranking(&rows, ALL, None, Some("P")), [1, 3]);
        assert_eq!(ranking(&rows, ALL, Some(1), Some("P")), [3]);
    }

    #[test]
    fn result_filter_rescores_the_original_predictions_and_clears() {
        let data = Arc::new(data::sample());
        let mut page = Page::new(true);
        page.setup = false;
        page.report.info.models = vec![("Test".into(), "2026-12-29 10:00".into())];
        page.report.data = Some(data.clone());
        for reached in [true, false] {
            page.report.ranked.push(ResultRow::new(
                format!("{reached}"),
                0,
                &data,
                vec![
                    Prediction {
                        reached,
                        limited: false
                    };
                    data.routes.len()
                ],
                Duration::ZERO,
            ));
        }
        frame(&mut page, vec![]);
        assert_eq!(page.visible.len(), 5);
        page.filter_results(LinkFilters {
            send: filters::Area::Grid("JN51".into()),
            receive: filters::Area::Grid("JN46".into()),
            ..Default::default()
        });
        frame(&mut page, vec![]);
        let filtered = page.filtered.as_ref().unwrap();
        assert_eq!(filtered.data.stats[ALL].stations, 2);
        assert_eq!(ranking(&filtered.ranked, ALL, None, None), [1, 0]);
        assert_eq!(filtered.ranked[0].scores[ALL].fp, 1);
        assert_eq!(filtered.ranked[1].scores[ALL].tn, 1);
        assert_eq!(page.visible.len(), 1);
        assert!(Arc::ptr_eq(
            &filtered.ranked[0].predictions,
            &page.report.ranked[0].predictions
        ));
        page.filter_results(LinkFilters::default());
        frame(&mut page, vec![]);
        assert_eq!(page.visible.len(), 5);
        assert_eq!(ranking(&page.report.ranked, ALL, None, None), [0, 1]);
    }

    #[test]
    fn changing_band_reranks_and_filters_comparisons() {
        let data = Arc::new(data::sample());
        let mut page = Page::new(true);
        page.setup = false;
        page.report.data = Some(data.clone());
        page.report.info.models = vec![("Test".into(), "2026-12-29 10:00".into())];
        for name in ["First", "Second"] {
            let mut answers = vec![Prediction::default(); data.routes.len()];
            for r in &data.rows {
                answers[r.route].reached = if name == "First" {
                    r.band == 5 && r.heard
                } else {
                    true
                };
            }
            page.report.ranked.push(ResultRow::new(
                name.into(),
                0,
                &data,
                answers,
                Duration::ZERO,
            ));
        }
        assert_eq!(ranking(&page.report.ranked, ALL, None, None), [0, 1]);
        assert_eq!(ranking(&page.report.ranked, 8, None, None), [1, 0]);
        frame(&mut page, vec![]);
        assert_eq!(page.visible.len(), 5);
        click(&mut page, "20 m  ·  2");
        assert_eq!((page.band, page.selected, page.visible.len()), (8, 1, 1));
        click(&mut page, "All bands  ·  4");
        click(&mut page, "Second");
        page.comparison = 2;
        page.refresh = true;
        frame(&mut page, vec![]);
        assert_eq!(page.visible.len(), 2);
        page.search = "rx2".into();
        page.refresh = true;
        frame(&mut page, vec![]);
        assert_eq!(page.visible.len(), 1);
        let case = &data.rows[page.visible[0]];
        assert_eq!(
            (&*data.calls[case.tx], &*data.calls[case.rx]),
            ("A1", "RX2")
        );
        assert!(!case.heard);
    }
}
