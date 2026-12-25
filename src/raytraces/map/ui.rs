use super::super::ui::MapControls;
use super::*;
use crate::ionoconfig::IonoConfig;
use crate::wamipe;
use egui::{ComboBox, DragValue, Ui};

impl Raster {
    pub(super) fn has_data(&self) -> bool {
        self.values.iter().any(|v| v.is_finite())
    }

    fn coverage_summary(&self) -> Option<String> {
        let mut cells = self
            .values
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_finite());
        let (first, value) = cells.next()?;
        let mut uniform = true;
        let mut count = 1;
        for (_, v) in cells {
            uniform &= v == value;
            count += 1;
        }
        let mut summary = format!("{count} of {} cells", self.values.len());
        if uniform {
            summary.push_str(&format!(" · {}", display::value_text(self, first)));
        }
        Some(summary)
    }
}

impl State {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        center: LatLon,
        radius_deg: f64,
        configs: &[IonoConfig],
        wam: Option<&Arc<wamipe::Density>>,
        has_terrain: bool,
    ) -> Option<Request> {
        let submit = std::mem::take(&mut self.queued_submit);
        ui.small("Station A transmits to receivers across the map.");
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                if !self.profile.is_enabled() && ui
                    .add_enabled(!job.ctl.cancelled(), egui::Button::new("Cancel"))
                    .clicked()
                {
                    job.ctl.cancel();
                }
            });
            let progress = job.progress.lock().unwrap();
            ui.small(if job.ctl.cancelled() {
                "Cancelling…"
            } else {
                &progress.task
            });
            if progress.total > 1 {
                ui.add(
                    egui::ProgressBar::new(progress.done as f32 / progress.total as f32)
                        .text(format!("{} / {} passes", progress.done, progress.total)),
                );
            }
        }
        // Keep the populated, read-only controls visible during a benchmark.
        if self.job.is_none() || (self.profile.is_enabled() && !ui.is_enabled()) {
            if self.editor.is_none() && ui.button("+ Add raytrace map…").clicked() {
                let mut ed = Editor::default();
                if wam.is_none() {
                    ed.settings.options.source_id = configs
                        .iter()
                        .find(|c| super::super::medium::supports(c))
                        .map(|c| c.id.clone());
                }
                self.editor = Some(ed);
            }
            if let Some(ed) = &mut self.editor {
                let mut request = None;
                let mut close = false;
                ui.group(|ui| {
                    let settings = &mut ed.settings;
                    let editing = ed.replace.is_some();
                    ui.strong(if editing {
                        "Edit raytrace map"
                    } else {
                        "New raytrace map"
                    });
                    settings.options.picker(ui, true);
                    settings.geometry_ui(ui);
                    let config = settings.options.sources(ui, configs, wam);
                    settings.sweep_ui(ui);
                    let best_frequency = settings.best_frequency();
                    settings.options.controls(
                        ui,
                        Some(MapControls {
                            best_frequency,
                            launch_bearings: &mut settings.launch_bearings,
                            adaptive_launches: &mut settings.adaptive_launches,
                            refine: &mut settings.refine,
                        }),
                    );
                    if !has_terrain && settings.options.terrain {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            "Download terrain at station A for the blockage map.",
                        );
                    }
                    let adjustable_grid = config.is_some_and(|c| c.snapshot_time().is_none());
                    settings.analysis_ui(ui, radius_deg, adjustable_grid);
                    let python_problem = super::super::python::problem(
                        &settings.options, settings.geometry, self.profile.for_run().backend,
                    );
                    if submit && python_problem.is_some() {
                        self.error = python_problem.map(str::to_owned);
                    }
                    let problem = if python_problem.is_some() {
                        python_problem.map(str::to_owned)
                    } else if settings.options.source_id.is_none() && wam.is_none() {
                        Some(
                            "Waiting for WAM-IPE density. You can also choose a saved model."
                                .to_string(),
                        )
                    } else if settings.options.source_id.is_some() && config.is_none() {
                        Some("Choose an available electron density model.".to_string())
                    } else {
                        settings
                            .grid(radius_deg)
                            .err()
                            .or_else(|| settings.frequencies().err())
                    };
                    if let Some(err) = problem.as_ref().or(self.error.as_ref()) {
                        ui.colored_label(ui.visuals().warn_fg_color, err);
                    }
                    ui.horizontal(|ui| {
                        let label = if editing { "Run again" } else { "Run map" };
                        if ui
                            .add_enabled(problem.is_none(), egui::Button::new(label))
                            .clicked()
                            || (submit && problem.is_none())
                        {
                            let input = match (config, wam) {
                                (Some(c), _) => Input::Config(c.clone()),
                                (None, Some(d)) => Input::WamIpe(Arc::clone(d)),
                                _ => return,
                            };
                            request = Some(Request {
                                input,
                                settings: settings.clone(),
                                center,
                                radius_deg,
                                replace: ed.replace,
                            });
                        }
                        close = !self.profile.is_enabled() && ui.button("Cancel").clicked();
                    });
                });
                if close {
                    self.editor = None;
                    self.error = None;
                }
                if request.is_some() {
                    return request;
                }
            }
        }
        self.results_ui(ui, center);
        None
    }

    fn results_ui(&mut self, ui: &mut Ui, center: LatLon) {
        let mut remove = None;
        for run in &self.runs {
            let enabled = run.center == center;
            let selected = self.current.is_some_and(|(id, _, _)| id == run.id);
            let name = if run.settings.options.ensemble {
                "Ensemble".into()
            } else {
                super::super::ui::short_name(run.settings.options.method)
            };
            ui.push_id(("map_run", run.id), |ui| {
                ui.horizontal(|ui| {
                    let mut on = selected && !self.hidden && enabled;
                    if ui
                        .add_enabled(
                            enabled,
                            egui::Checkbox::new(&mut on, format!("{name} · Map #{}", run.id)),
                        )
                        .on_hover_text(&run.caption)
                        .changed()
                    {
                        self.hidden = !on;
                        if !selected {
                            self.current = Some((run.id, 0, 0));
                            self.texture = None;
                        }
                    }
                    if ui
                        .add_enabled(self.editor.is_none(), egui::Button::new("Edit").small())
                        .clicked()
                    {
                        self.editor = Some(Editor {
                            settings: run.settings.clone(),
                            replace: Some(run.id),
                        });
                        self.error = None;
                    }
                    if ui
                        .add_enabled(
                            !self
                                .editor
                                .as_ref()
                                .is_some_and(|e| e.replace == Some(run.id)),
                            egui::Button::new("×").small(),
                        )
                        .on_hover_text("Delete this run and its raster layers.")
                        .clicked()
                    {
                        remove = Some(run.id);
                    }
                });
                if !enabled {
                    ui.small("Station A moved. Edit and run again to update.");
                }
                if !selected || !enabled {
                    return;
                }
                ui.small(&run.caption);
                let (_, mut m, mut r) = self.current.unwrap();
                if run.settings.options.ensemble {
                    ComboBox::from_id_salt("map_method")
                        .width(ui.available_width())
                        .truncate()
                        .selected_text(super::super::ui::method_name(run.methods[m].0))
                        .show_ui(ui, |ui| {
                            for (i, (method, _)) in run.methods.iter().enumerate() {
                                ui.selectable_value(
                                    &mut m,
                                    i,
                                    super::super::ui::method_name(*method),
                                );
                            }
                        });
                }
                let rasters = &run.methods[m].1;
                ComboBox::from_id_salt("map_quantity")
                    .width(ui.available_width())
                    .truncate()
                    .height(440.)
                    .selected_text(rasters[r].metric.label())
                    .show_ui(ui, |ui| {
                        for (i, raster) in rasters.iter().enumerate() {
                            let label = raster.metric.label();
                            let text = if raster.has_data() {
                                egui::RichText::new(label)
                            } else {
                                egui::RichText::new(format!("{label} · empty")).weak()
                            };
                            ui.selectable_value(&mut r, i, text)
                                .on_hover_text(&raster.note);
                        }
                    });
                let choice = Some((run.id, m, r));
                if choice != self.current {
                    self.current = choice;
                    self.texture = None;
                    self.hidden = false;
                }
                let raster = &rasters[r];
                let coverage = raster.coverage_summary();
                if let Some(summary) = &coverage {
                    ui.small(summary);
                }
                ui.small(&raster.note);
                if raster.metric == Metric::Failure && coverage.is_some() {
                    ui.collapsing("Failure counts by reason", |ui| {
                        for (reason, count) in failure::Reason::counts(raster) {
                            ui.horizontal(|ui| {
                                ui.colored_label(display::category_color(raster, reason as usize), "■");
                                ui.label(format!("{} · {count}", reason.label()));
                            }).response.on_hover_text(reason.hint());
                        }
                    });
                }
                if !rasters.iter().any(|r| r.metric == Metric::Snr && r.has_data()) {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "No unblocked ray reached a receiver at the operating frequency. Check the path, frequency, hop limit and Run notes.",
                    );
                }
                if coverage.is_none() {
                    match raster.metric {
                        Metric::Blocked | Metric::TerrainPct => {} // The layer note explains the horizon.
                        Metric::GroundBounces => {
                            ui.small("No intermediate ground reflections in this area.");
                        }
                        Metric::SkyBounces => {
                            ui.small("No qualifying turning points in this area.");
                        }
                        Metric::Failure => {
                            ui.small("No cells missed the target.");
                        }
                        Metric::LongAdvantage => {
                            ui.small("No cell had both a short and long return.");
                        }
                        Metric::IonoPct | Metric::SignalPct => {
                            ui.small("No sampled frequencies missed the target.");
                        }
                        _ => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                "No data for this layer in the completed run.",
                            );
                        }
                    }
                }
                if ui
                    .add(
                        egui::Slider::new(self.opacity.get_or_insert(0.78), 0.05..=1.0)
                            .text("Opacity"),
                    )
                    .changed()
                {
                    self.texture = None;
                }
                if !run.warnings.is_empty() {
                    ui.collapsing("Run notes", |ui| {
                        for msg in &run.warnings {
                            ui.small(msg);
                        }
                    });
                }
            });
        }
        if let Some(id) = remove {
            self.runs.retain(|r| r.id != id);
            if self.current.is_some_and(|(selected, _, _)| selected == id) {
                self.current = None;
                self.texture = None;
            }
        }
    }
}

impl Settings {
    fn geometry_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Geometry");
            ui.radio_value(&mut self.geometry, Geometry::Sweep, "2.5D")
                .on_hover_text("Sweep vertical great-circle planes around station A.");
            if ui
                .radio_value(&mut self.geometry, Geometry::Volume, "3D")
                .on_hover_text("Trace rays through the full geographic density volume.")
                .changed()
            {
                self.off_gc.policy = PathPolicy::Automatic;
            }
        });
        let spatial = self.geometry == Geometry::Volume;
        if !spatial {
            self.off_gc.policy = PathPolicy::GreatCircleOnly;
        }
        ui.label("Paths to each cell");
        let choices = [
            (PathPolicy::GreatCircleOnly, "Great-circle only"),
            (PathPolicy::OffGreatCircleOnly, "Non-great-circle only"),
            (PathPolicy::Automatic, "Either"),
        ];
        ui.add_enabled_ui(spatial, |ui| {
            ComboBox::from_id_salt("map_path_policy")
                .width(ui.available_width())
                .selected_text(
                    choices
                        .iter()
                        .find(|(value, _)| *value == self.off_gc.policy)
                        .unwrap()
                        .1,
                )
                .show_ui(ui, |ui| {
                    for (value, label) in choices {
                        ui.selectable_value(&mut self.off_gc.policy, value, label);
                    }
                });
        });
        if spatial {
            ui.horizontal(|ui| {
                ui.label("Cross-track threshold");
                let threshold = DragValue::new(&mut self.off_gc.threshold_km)
                    .speed(0.5).range(0.01..=2000.).suffix(" km");
                ui.add(threshold).on_hover_text("A path is off the great circle if its maximum sideways excursion reaches this distance.");
            });
            if self.options.requires_endpoint() || self.options.ensemble || self.refine {
                ui.collapsing("3D bearing search", |ui| {
                    for (label, v) in [
                        ("Initial span", &mut self.off_gc.initial_span_deg),
                        ("Maximum span", &mut self.off_gc.max_span_deg),
                        ("Azimuth step", &mut self.off_gc.az_step_deg),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            ui.add(DragValue::new(v).range(0.1..=180.).suffix("°"));
                        });
                    }
                    self.off_gc.initial_span_deg =
                        self.off_gc.initial_span_deg.min(self.off_gc.max_span_deg);
                    ui.checkbox(&mut self.off_gc.adaptive, "Refine bearings");
                });
            }
        } else {
            ui.small("Choose 3D for non-great-circle paths.");
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.long_path, false, "Short path");
            ui.radio_value(&mut self.long_path, true, "Long path");
        });
        if self.options.max_hops < 5 {
            ui.small("Long paths often need many hops. The advantage map requires a return on both arcs.");
            if self.long_path && ui.small_button("Set max hops to 16").clicked() {
                self.options.max_hops = 16;
            }
        }
        if self.options.ensemble {
            ui.small("F and J use endpoint searches. The other fourteen methods launch fans.");
        } else if self.options.requires_endpoint() {
            ui.small("This method searches for paths to each receiver automatically.");
        }
    }

    fn sweep_ui(&mut self, ui: &mut Ui) {
        ui.strong("Frequency sweep");
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.sweep, Sweep::Off, "Off")
                .on_hover_text("Trace only the operating frequency.");
            ui.radio_value(&mut self.sweep, Sweep::HfBands, "HF bands")
                .on_hover_text(
                "Sample 160 through 10 metres, plus the fixed operating frequency when selected.",
            );
            ui.radio_value(&mut self.sweep, Sweep::Custom, "Custom")
                .on_hover_text("Test both endpoints and every step in between. The sample budget depends on available memory.");
        });
        if self.sweep == Sweep::Custom {
            egui::Grid::new("map_sweep").show(ui, |ui| {
                self.options.ranges.frequency_controls(ui);
            });
        }
        if self.scanned() {
            ui.checkbox(&mut self.best_frequency, "Use best frequency per cell")
                .on_hover_text("Use the highest-SNR frequency at each receiver for signal, path and reliability maps.");
            if self.best_frequency() {
                ui.small("Each receiver uses the frequency with the highest SNR.");
            } else {
                ui.small("Signal and path maps use the operating frequency. The sweep supplies MUF, FOT, best band and usable window.");
            }
        } else {
            ui.small("Single frequency. Only layers for this frequency will appear.");
        }
    }

    fn analysis_ui(&mut self, ui: &mut Ui, radius_deg: f64, adjustable_grid: bool) {
        let o = &mut self.options;
        egui::Grid::new("map_radio").show(ui, |ui| {
            ui.label("Target reliability");
            ui.add(
                DragValue::new(&mut o.ranges.target_pct)
                    .range(1..=99)
                    .suffix("%"),
            );
            ui.end_row();
            ui.label("Required SNR");
            ui.add(
                DragValue::new(&mut o.ranges.required_snr_db)
                    .speed(0.5)
                    .range(-60.0..=60.)
                    .suffix(" dB"),
            );
            ui.end_row();
        });
        ui.horizontal(|ui| {
            ui.label("Remote power");
            ui.add(
                DragValue::new(&mut self.reverse_w)
                    .range(0.001..=1500.)
                    .speed(1.)
                    .suffix(" W"),
            )
            .on_hover_text("Used for the return signal in the asymmetry estimate.");
        });
        ui.strong("Raster grid");
        let endpoints = o.requires_endpoint() || o.ensemble;
        ui.checkbox(&mut self.auto_grid, "Automatic grid size");
        if self.auto_grid {
            (self.columns, self.ranges) = if endpoints { (8, 4) } else { (48, 48) };
        }
        ui.add_enabled_ui(!self.auto_grid, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    DragValue::new(&mut self.columns)
                        .range(4..=360)
                        .suffix(" bearings"),
                );
                ui.label("×");
                ui.add(
                    DragValue::new(&mut self.ranges)
                        .range(1..=240)
                        .suffix(" ranges"),
                );
            });
        });
        if adjustable_grid {
            ui.horizontal(|ui| {
                ui.label("Density grid");
                ComboBox::from_id_salt("density_spacing")
                    .selected_text(format!("{}°", self.spacing_deg))
                    .show_ui(ui, |ui| {
                        for v in [10, 5, 3, 2, 1] {
                            ui.selectable_value(&mut self.spacing_deg, v, format!("{v}°"));
                        }
                    });
            });
        }
        if !o.requires_endpoint() {
            let legs = if o.ensemble || o.method == Method::I {
                o.max_legs.max(2 * o.max_hops)
            } else {
                2 * o.max_hops
            };
            if let Ok(g) = self.grid(radius_deg) {
                ui.small(format!(
                    "{} launches per fan · {:.2}° between bearings",
                    g.elevations.len() * g.bearings,
                    360. / g.bearings as f64,
                ));
                let extra = self.sampling(&g).max_extra;
                if extra > 0 {
                    ui.small(format!(
                        "Adaptive sampling can add up to {extra} launches per fan."
                    ));
                }
                if (g.elevations.len() * g.bearings + extra) * legs > 500_000 {
                    ui.colored_label(ui.visuals().warn_fg_color, "This fan can use several GB of memory. Fewer bearings, wider launch intervals or lower hop and leg limits reduce memory use.");
                }
            }
            if self.refine {
                ui.small("Gap refinement adds receiver searches near fan returns.");
            }
        }
        let cells = self.columns * self.ranges;
        if let Ok(freqs) = self.frequencies() {
            let frequency_count = freqs.len();
            let passes = self.pass_count(frequency_count);
            ui.small(format!(
                "{cells} cells to {:.0} km · {frequency_count} {} · {passes} {}",
                radius_deg.to_radians() * EARTH_RADIUS_KM,
                if frequency_count == 1 {
                    "frequency"
                } else {
                    "frequencies"
                },
                if passes == 1 { "pass" } else { "passes" }
            ));
            if endpoints {
                ui.small("Endpoint searches run at each cell and can take much longer than fans.");
            }
        }
    }
}
