use crate::dropdown::DropdownUi;
use crate::units::WithUnit;
use crate::i18n::tr;
use super::super::{details, ui::MapControls};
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
    pub(super) fn progress_ui(&self, ui: &mut Ui) {
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                if !self.profile.is_enabled() && ui
                    .add_enabled(!job.ctl.cancelled(), egui::Button::new(tr("Cancel")))
                    .clicked()
                {
                    job.ctl.cancel();
                }
            });
            let progress = job.progress.lock().unwrap();
            ui.small(if job.ctl.cancelled() {
                tr("Cancelling…")
            } else {
                &progress.task
            });
            if progress.total > 1 {
                ui.add(
                    egui::ProgressBar::new(progress.done as f32 / progress.total as f32)
                        .text(crate::i18n::msg("{0} / {1} passes", &[&progress.done, &progress.total])),
                );
            }
        }
    }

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
        self.progress_ui(ui);
        // Keep the populated, read-only controls visible during a benchmark.
        if self.job.is_none() || (self.profile.is_enabled() && !ui.is_enabled()) {
            if self.editor.is_none() && ui.button(tr("New raytrace raster")).clicked() {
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
                        tr("Edit raytrace raster")
                    } else {
                        tr("New raytrace raster")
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
                            azimuth_increment: None,
                            remote_power: &mut settings.reverse_w,
                            launch_bearings: &mut settings.launch_bearings,
                            adaptive_launches: &mut settings.adaptive_launches,
                            refine: &mut settings.refine,
                        }),
                    );
                    if !has_terrain && settings.options.terrain {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            tr("Download terrain at station A to check for blockage."),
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
                        ui.colored_label(ui.visuals().warn_fg_color, tr(err));
                    }
                    ui.horizontal(|ui| {
                        let label = if editing { "Run again" } else { "Run raytrace" };
                        if ui
                            .add_enabled(problem.is_none(), egui::Button::new(tr(label)))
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
                        close = !self.profile.is_enabled() && ui.button(tr("Cancel")).clicked();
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

    pub(super) fn results_ui(&mut self, ui: &mut Ui, center: LatLon) {
        let mut remove = None;
        for run in &self.runs {
            let enabled = run.center == center;
            let selected = self.current.is_some_and(|(id, _, _)| id == run.id);
            ui.push_id(("map_run", run.id), |ui| {
                let editing = self.editor.as_ref().is_some_and(|e| e.replace == Some(run.id));
                let (expanded, delete) = details::header(
                    ui, !editing, tr("Delete this run and its raster layers."), |ui| {
                        ui.strong(run.settings.options.run_title(run.id, true));
                    },
                );
                if delete {
                    remove = Some(run.id);
                }
                if !expanded { return; }
                details::body(ui, |ui| {
                    run.details(ui);
                    if !enabled {
                        ui.small(tr("Station A moved."));
                    }
                    if run.methods.is_empty() {
                        ui.small(tr("Rays only"));
                        return;
                    }
                    if !selected || !enabled {
                        return;
                    }
                    let (_, m, r) = self.current.unwrap();
                    let rasters = &run.methods[m].1;
                    let raster = &rasters[r];
                    if let Some(hz) = raster.carrier_hz {
                        ui.small(format!("{} MHz", f64::from(hz)/1e6));
                    }
                    let coverage = raster.coverage_summary();
                    if let Some(summary) = &coverage {
                        ui.small(summary);
                    }
                    ui.small(&raster.note);
                    if raster.metric == Metric::Failure && coverage.is_some() {
                        ui.strong(tr("Failure counts by reason"));
                        for (reason, count) in failure::Reason::counts(raster) {
                            ui.horizontal(|ui| {
                                ui.colored_label(display::category_color(raster, reason as usize), "■");
                                ui.label(format!("{} · {count}", reason.label()));
                            }).response.on_hover_text(tr(reason.hint()));
                        }
                    }
                    if !rasters.iter().any(|r| r.carrier_hz == raster.carrier_hz && r.metric == Metric::Snr && r.has_data()) {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            tr("No unblocked ray reached a receiver at the operating frequency. Check the path, frequency and hop limit."),
                        );
                    }
                    if coverage.is_none() {
                        match raster.metric {
                            Metric::Blocked | Metric::TerrainPct => {} // The layer note explains the horizon.
                            Metric::GroundBounces => {
                                crate::i18n::small(ui, "No intermediate ground reflections in this area.");
                            }
                            Metric::SkyBounces => {
                                ui.small(tr("No qualifying turning points in this area."));
                            }
                            Metric::Failure => {
                                ui.small(tr("No cells missed the target."));
                            }
                            Metric::LongAdvantage => {
                                ui.small(tr("No cell had both a short and long return."));
                            }
                            Metric::IonoPct | Metric::SignalPct => {
                                ui.small(tr("No sampled frequencies missed the target."));
                            }
                            _ => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    tr("No data for this layer in the completed run."),
                                );
                            }
                        }
                    }
                });
            });
        }
        if let Some(id) = remove {
            self.remove(id);
        }
    }
}

impl Maps {
    fn details(&self, ui: &mut Ui) {
        let s = &self.settings;
        details::summary(ui, s.geometry == Geometry::Volume, self.elapsed, || {
            let mut totals = details::Totals::default();
            for archive in &self.paths {
                let legs = archive.legs();
                totals.segments += legs.len();
                totals.rays += legs.chunk_by(|a, b| a.launch == b.launch).count();
                totals.bytes += archive.data_bytes();
            }
            for (_, layers) in &self.methods {
                totals.rasters += layers.len();
                for raster in layers {
                    totals.bytes += std::mem::size_of_val(raster.values.as_slice()) as u64;
                }
            }
            if let Some(samples) = &self.path_samples {
                for sample in samples.iter().flatten().flatten() {
                    totals.bytes += sample.data_bytes() as u64;
                }
            }
            totals
        });
        details::field(ui, "Station A", format_args!("{:.4}°, {:.4}°", self.center.lat, self.center.lon));
        if let Some(valid) = self.valid {
            ui.small(valid.format("%Y-%m-%d %H:%M UTC").to_string());
        }
        details::options(ui, &s.options, true, s.refine);
        if s.launch_bearings > 0 {
            details::field(ui, "Azimuth Increment", format_args!("{}°", crate::layers::fmt_deg(360. / s.launch_bearings as f64)));
        }
        details::field(ui, "Remote power", format_args!("{} W", s.reverse_w));
        details::flag(ui, "Adaptive launch sampling", s.adaptive_launches);
        details::flag(ui, "Refine coverage gaps", s.refine);
        if s.spacing_deg > 0 && s.options.source_id.is_some() {
            details::field(ui, "Density grid", format_args!("{}°", s.spacing_deg));
        }
        if s.columns > 0 {
            details::field(ui, "Raster grid", format_args!("{} × {}", s.columns, s.ranges));
        }
        if !s.options.native_methods {
            details::lines(ui, &self.caption);
        }
    }
}

impl Settings {
    fn geometry_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(tr("Geometry"));
            ui.radio_value(&mut self.geometry, Geometry::Sweep, "2.5D")
                .on_hover_text(tr("Sweep vertical great-circle planes around station A."));
            if ui
                .radio_value(&mut self.geometry, Geometry::Volume, "3D")
                .on_hover_text(tr("Trace rays through the full geographic density volume."))
                .changed()
            {
                self.off_gc.policy = PathPolicy::Automatic;
            }
        });
        let spatial = self.geometry == Geometry::Volume;
        if !spatial {
            self.off_gc.policy = PathPolicy::GreatCircleOnly;
        }
        ui.label(tr("Paths to each cell"));
        let choices = [
            (PathPolicy::GreatCircleOnly, tr("Great-circle only")),
            (PathPolicy::OffGreatCircleOnly, tr("Non-great-circle only")),
            (PathPolicy::Automatic, tr("Either")),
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
                        ui.dropdown_value(&mut self.off_gc.policy, value, label);
                    }
                });
        });
        if spatial {
            ui.horizontal(|ui| {
                ui.label(tr("Cross-track threshold"));
                let threshold = DragValue::new(&mut self.off_gc.threshold_km)
                    .speed(0.5).range(0.01..=2000.).with_unit(" km");
                ui.add(threshold).on_hover_text(tr("A path is off the great circle if its maximum sideways excursion reaches this distance."));
            });
            if self.options.requires_endpoint() || self.options.ensemble || self.refine {
                ui.collapsing(tr("3D bearing search"), |ui| {
                    for (label, v) in [
                        ("Initial span", &mut self.off_gc.initial_span_deg),
                        ("Maximum span", &mut self.off_gc.max_span_deg),
                        ("Azimuth step", &mut self.off_gc.az_step_deg),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(tr(label));
                            ui.add(DragValue::new(v).range(0.1..=180.).with_unit("°"));
                        });
                    }
                    self.off_gc.initial_span_deg =
                        self.off_gc.initial_span_deg.min(self.off_gc.max_span_deg);
                    ui.checkbox(&mut self.off_gc.adaptive, tr("Refine bearings"));
                });
            }
        } else {
            ui.small(tr("Choose 3D for non-great-circle paths."));
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.long_path, false, tr("Short path"));
            ui.radio_value(&mut self.long_path, true, tr("Long path"));
        });
        if self.options.max_hops < 5 {
            crate::i18n::small(ui, "Long paths often need many hops. Comparing the two arcs requires a return on each.");
            if self.long_path && ui.small_button(tr("Set max hops to 16")).clicked() {
                self.options.max_hops = 16;
            }
        }
        if self.options.ensemble {
            crate::i18n::small(ui, "F and J use endpoint searches. The other fourteen methods launch fans.");
        } else if self.options.requires_endpoint() {
            crate::i18n::small(ui, "This method searches for paths to each receiver automatically.");
        }
    }

    fn sweep_ui(&mut self, ui: &mut Ui) {
        ui.strong(tr("Frequency sweep"));
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.sweep, Sweep::Off, tr("Off"))
                .on_hover_text(tr("Trace only the operating frequency."));
            ui.radio_value(&mut self.sweep, Sweep::HfBands, tr("HF bands"))
                .on_hover_text(
                tr("Sample 160 through 10 metres, plus the fixed operating frequency when selected."),
            );
            ui.radio_value(&mut self.sweep, Sweep::Custom, tr("Custom"))
                .on_hover_text(tr("Test both endpoints and every step in between. The sample budget depends on available memory."));
        });
        if self.sweep == Sweep::Custom {
            egui::Grid::new("map_sweep").show(ui, |ui| {
                self.options.ranges.frequency_controls(ui);
            });
        }
        if self.scanned() {
            ui.checkbox(&mut self.best_frequency, tr("Use best frequency per cell"))
                .on_hover_text(tr("Use the highest-SNR frequency at each receiver for signal, path and reliability results."));
            if self.best_frequency() {
                crate::i18n::small(ui, "Each receiver uses the frequency with the highest SNR.");
            } else {
                crate::i18n::small(ui, "Signal and path results use the operating frequency. The sweep supplies MUF, FOT, best band and usable window.");
            }
        } else {
            crate::i18n::small(ui, "Single frequency. Only layers for this frequency will appear.");
        }
    }

    pub(super) fn analysis_ui(&mut self, ui: &mut Ui, radius_deg: f64, adjustable_grid: bool) {
        // Library benchmarks keep their fixed receiver grids for comparability.
        if !self.options.native_methods && self.auto_grid {
            (self.columns, self.ranges) = if self.options.requires_endpoint() || self.options.ensemble {
                (8,4)
            } else {
                (48,48)
            };
        }
        let o = &mut self.options;
        if adjustable_grid {
            ui.horizontal(|ui| {
                ui.label(tr("Density grid"));
                ComboBox::from_id_salt("density_spacing")
                    .selected_text(format!("{}°", self.spacing_deg))
                    .show_ui(ui, |ui| {
                        for v in [10, 5, 3, 2, 1] {
                            ui.dropdown_value(&mut self.spacing_deg, v, format!("{v}°"));
                        }
                    });
            });
        }
        if !o.requires_endpoint() {
            let legs = if o.methods().contains(&Method::I) {
                o.max_legs.max(2 * o.max_hops)
            } else {
                2 * o.max_hops
            };
            if let Ok(g) = self.grid(radius_deg) {
                if !self.options.native_methods {
                    ui.small(crate::i18n::msg("{0} launches per fan · {1}° between bearings", &[&(g.elevations.len() * g.bearings), &format_args!("{:.2}", 360. / g.bearings as f64)]));
                }
                let extra = self.sampling(&g).max_extra;
                if extra > 0 {
                    ui.small(crate::i18n::msg("Adaptive sampling can add up to {0} launches per fan.", &[&extra]));
                }
                if (g.elevations.len() * g.bearings + extra) * legs > 500_000 {
                    ui.colored_label(ui.visuals().warn_fg_color, tr("This fan can use several GB of memory. Fewer bearings, wider launch intervals or lower hop and leg limits reduce memory use."));
                }
            }
            if self.refine {
                crate::i18n::small(ui, "Gap refinement adds receiver searches near fan returns.");
            }
        }
        if self.options.native_methods {
            return;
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
            if self.options.requires_endpoint() || (self.options.ensemble && !self.options.fan_only) {
                crate::i18n::small(ui, "Endpoint searches run at each cell and can take much longer than fans.");
            }
        }
    }
}
