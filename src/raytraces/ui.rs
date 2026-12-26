use super::{
    medium, ranges, ColorBy, Editor, Input, Layer, Method, Options, Request, Run, RunMode, Section,
    SoilSource, State,
};
use crate::ionoconfig::{IonoConfig, ModelType};
use crate::ionomodel::config_label;
use crate::layers::fmt_deg;
use crate::wamipe;
use egui::{Color32, ComboBox, DragValue, Ui};
use hf_raytracers::PathPolicy;
use std::sync::Arc;

/// A single layer swatch only applies when rays use their layer color.
pub fn swatch(ui: &mut Ui, color: Color32, by: ColorBy) {
    if by != ColorBy::Layer {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14., 12.), egui::Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, (3., color));
}

fn description(method: Method) -> (&'static str, &'static str) {
    match method {
        Method::External(..) => ("Python", "User-provided Python raytracer. Manage trusted interpreters and solvers in Settings."),
        Method::A => ("Quasi-parabolic", "Fits local parabolic layers and joins fast analytic ray arcs."),
        Method::B => ("Piecewise linear", "Traces through a mesh of linear density gradients. Thin layers need fine steps."),
        Method::C => ("Scalar Hamiltonian", "Follows refraction with adaptive steps. A good starting point."),
        Method::D => ("Appleton–Hartree", "Traces ordinary and extraordinary waves separately in Earth’s magnetic field."),
        Method::E => ("Ray tubes", "Tracks how neighbouring rays spread or focus along a scalar path."),
        Method::F => ("Stationary paths", "Finds paths to the receiver and verifies them by forward tracing."),
        Method::G => ("Spherical Snell", "Uses spherical layers and Snell’s law for a fast estimate. In a 3D field with horizontal variation, G uses method C."),
        Method::H => ("Adiabatic", "Averages the ray motion through gradually changing layers. Best for smooth profiles."),
        Method::I => ("Polarized branches", "Splits ordinary and extraordinary waves at ground reflections and follows polarization changes."),
        Method::J => ("Airy diffraction", "Looks for a high and low ray pair near a skip edge at the receiver. Needs both paths."),
        Method::K => ("PHaRLAP-like", "Uses the Coleman equations in vertical sections and Haselgrove equations in 3D."),
        Method::L => ("AU-Ray", "Magnetoionic rays follow the stronger reflected wave at each bounce. Independent implementation of the published model."),
        Method::M => ("IONORT", "Predicts and corrects the path of each wave using the IONORT integration scheme."),
        Method::N => ("IonoTrace", "Tracks magnetized plasma with the OT 75-76 equations, including collisions when available."),
        Method::O => ("AutoNVIS", "Follows refractive-index gradients with short steps near reflection, adapted for near-vertical paths."),
        Method::P => ("PyRayHF", "Uses the spherical gradient solver and separate phase and group indices. 3D extends the published 2D method."),
    }
}

pub(super) fn target_tolerance(ui: &mut Ui, km: &mut f64) {
    ui.label("Target tolerance");
    ui.add(
        DragValue::new(km)
            .speed(0.05)
            .range(0.0001..=500.)
            .max_decimals(4)
            .suffix(" km"),
    );
    ui.end_row();
}

pub(super) fn short_name(method: Method) -> String {
    if let Method::External(key, _) = method {
        super::python::name(key)
    } else {
        format!("{method:?}")
    }
}
pub(super) fn method_name(method: Method) -> String {
    if let Method::External(key, _) = method {
        return super::python::name(key);
    }
    format!("{method:?} · {}", description(method).0)
}

const ENSEMBLE: &str = "Ensemble";
const ENSEMBLE_HINT: &str =
    "Run all 16 methods on the same slice. Each method has its own result and visibility switch.";
const WAM: &str = "WAM-IPE";

impl State {
    pub fn editor_ui(
        &mut self,
        ui: &mut Ui,
        section: Section,
        has_target: bool,
        tx_is_a: bool,
        configs: &[IonoConfig],
        wam: Option<&Arc<wamipe::Density>>,
    ) -> Option<Request> {
        let submit = std::mem::take(&mut self.queued_submit);
        self.report_ui(ui, section, has_target && !tx_is_a);
        if !self.runs.is_empty() || self.editor.is_some() {
            ui.horizontal(|ui| {
                ui.label("Color rays by");
                ComboBox::from_id_salt("ray_color")
                    .width(ui.available_width().min(190.))
                    .truncate()
                    .selected_text(self.color_by.label())
                    .show_ui(ui, |ui| {
                        for by in ColorBy::ALL {
                            ui.selectable_value(&mut self.color_by, by, by.label())
                                .on_hover_text(by.hint());
                        }
                    })
                    .response
                    .on_hover_text(format!(
                        "{}\nApplies to all visible raytraces without rerunning them.",
                        self.color_by.hint()
                    ));
            });
        }
        if self.editor.is_none() {
            if !ui
                .button("+ Add raytrace…")
                .on_hover_text("Trace A–P in the slice. Each run adds a separate layer.")
                .clicked()
            {
                return None;
            }
            let mut editor = Editor::default();
            if let Some(s) = &self.link {
                editor.options.mode = RunMode::Homing;
                editor.set_link(Some(s));
            }
            if wam.is_none() {
                editor.options.source_id = configs
                    .iter()
                    .find(|c| medium::supports(c))
                    .map(|c| c.id.clone());
            }
            self.editor = Some(editor);
        }
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                let status = if job.progress.control.cancelled() {
                    "Cancelling"
                } else if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.options.mode() == RunMode::Ranges)
                {
                    "Scanning"
                } else if self.editor.as_ref().is_some_and(|e| e.options.is_homing()) {
                    "Finding paths"
                } else {
                    "Tracing"
                };
                ui.label(format!(
                    "{status} · {:.1} s",
                    job.started.elapsed().as_secs_f32()
                ));
                if !self.profile.is_enabled() && ui.button("Cancel").clicked() {
                    job.progress.control.cancel();
                }
            });
            if let Some(draft) = &self.editor {
                let o = &draft.options;
                if o.ensemble || o.mode() == RunMode::Ranges {
                    let freqs = if o.mode() == RunMode::Ranges {
                        o.ranges.frequencies().unwrap_or_default()
                    } else {
                        vec![o.mhz]
                    };
                    let done = job
                        .progress
                        .completed
                        .load(std::sync::atomic::Ordering::Relaxed);
                    let methods = o.methods();
                    let total = freqs.len() * methods.len();
                    let current = freqs
                        .get(done / methods.len())
                        .map(|&f| {
                            let m = methods[done % methods.len()];
                            format!(" · {} · {} MHz", short_name(m), fmt_deg(f))
                        })
                        .unwrap_or_default();
                    ui.add(
                        egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                            .text(format!("{done} / {total} complete{current}")),
                    );
                }
            }
            // A benchmark leaves the active editor visible in a disabled UI.
            if !self.profile.is_enabled() || ui.is_enabled() {
                return None;
            }
        }
        let draft = self.editor.as_mut()?;
        let mut close = false;
        let mut request = None;
        ui.group(|ui| {
            ui.strong(match draft.replace {
                Some(id) => format!("Edit raytrace #{id}"),
                None => "Add slice raytrace".to_owned(),
            });
            let o = &mut draft.options;
            let previous_mode = o.mode();
            let before = (o.ensemble, o.method, o.off_gc);
            o.picker(ui, false);
            o.slice_route_ui(ui);
            if (o.ensemble, o.method, o.off_gc) != before || o.mode() != previous_mode {
                self.error = None;
            }
            if (o.mode() == RunMode::Fan) != (previous_mode == RunMode::Fan) {
                draft.swap_radio();
            }
            let o = &mut draft.options;
            let from_b = has_target && o.is_homing() && !tx_is_a;
            let (direction, az) = if from_b {
                ("B to A", section.reversed().az_deg)
            } else if has_target {
                ("A to B", section.az_deg)
            } else {
                ("A to map edge", section.az_deg)
            };
            ui.small(format!("{direction} · {az:.1}° · {:.0} km", section.max_km));
            if let Some(s) = self.link.as_ref().filter(|_| o.mode() == RunMode::Homing) {
                let power = match s.power_w() {
                    Some(w) => format!("{} W", crate::layers::fmt_deg(w)),
                    None => "TX power unreported. Check the wattage below.".to_owned(),
                };
                ui.small(format!("{} · {} → {} · {:.6} MHz · {power}",
                    s.source.name(), s.tx, s.rx, s.frequency_mhz()));
            }
            if o.ensemble && !o.is_homing() {
                ui.small("Fourteen methods launch fans from A. F and J use the same MHz and watts to find paths to the slice endpoint.");
            }
            if o.is_homing() && (o.ensemble || o.method.splits_modes(o.slice_geometry())) {
                ui.small("Magnetic searches can take longer. A larger elevation increment tests fewer angles.");
            }
            let previous_source = o.source_id.clone();
            let config = o.sources(ui, configs, wam);
            if previous_source != o.source_id {
                self.error = None;
            }
            o.controls(ui, None);
            let radio_problem = if o.mode() == RunMode::Ranges {
                o.ranges.frequencies().err()
            } else if !(0.01..=70.).contains(&o.mhz) {
                Some("This frequency is outside the raytracer range. Choose 0.01–70 MHz.")
            } else if !(0.0..=1500.).contains(&o.power_w) {
                Some("This transmit power is outside the raytracer range. Choose 0–1,500 W.")
            } else {
                None
            };
            let python_problem = super::python::problem(o, o.slice_geometry(), self.profile.for_run().backend);
            if submit && python_problem.is_some() {
                self.error = python_problem.map(str::to_owned);
            }
            let problem = if python_problem.is_some() {
                python_problem
            } else if o.source_id.is_none() && wam.is_none() {
                Some("WAM-IPE density is unavailable. Wait for the app to refresh or choose a saved model.")
            } else if o.source_id.is_some() && config.is_none() {
                Some("This model is unavailable. Choose another density source.")
            } else if section.max_km < 0.0001 {
                Some("Choose different locations for A and B.")
            } else if o.is_homing() && (section.max_km - std::f64::consts::PI * hf_raytracers::EARTH).abs() < 0.0001 {
                Some("Select station B or zoom in. The exact antipode has no unique bearing.")
            } else if o.is_homing() && o.search_min_deg > o.search_max_deg {
                Some("Elevation start must be at or below elevation stop.")
            } else if !o.is_homing() && o.min_deg > o.max_deg {
                Some("Start elevation must be at or below the end elevation.")
            } else {
                radio_problem
            };
            if let Some(s) = problem.or(self.error.as_deref()) {
                ui.colored_label(ui.visuals().warn_fg_color, s);
            }
            ui.horizontal(|ui| {
                let label = if draft.replace.is_some() { "Run again" } else { "Run raytrace" };
                if ui.add_enabled(problem.is_none(), egui::Button::new(label)).clicked()
                    || (submit && problem.is_none())
                {
                    let input = match (config, wam) {
                        (Some(c), _) => Input::Config(c.clone()),
                        (None, Some(density)) if o.source_id.is_none() => Input::WamIpe(Arc::clone(density)),
                        _ => return,
                    };
                    request = Some(Request {
                        options: o.clone(), section, input, from_b, replace: draft.replace,
                    });
                }
                close = !self.profile.is_enabled() && ui.button("Cancel").clicked();
            });
        });
        if close {
            self.editor = None;
            self.error = None;
        }
        request
    }

    /// Share the search, scroll area and Enabled list with the other slice layers.
    pub fn rows_ui(
        &mut self,
        ui: &mut Ui,
        section: Section,
        matches: impl Fn(&str) -> bool,
    ) -> usize {
        let mut shown = 0;
        let mut remove = None;
        for run in &mut self.runs {
            let current = run.section == section;
            let ensemble = run.options.ensemble;
            let id = run.id;
            let include = |layer: &Layer| {
                let method = method_name(layer.id.method);
                let group = if ensemble { ENSEMBLE } else { "" };
                matches(&format!(
                    "raytrace {group} {} {method} {}",
                    layer.name, layer.details
                ))
            };
            if !run.layers.iter().any(&include) {
                continue;
            }
            ui.push_id(("section_run", id), |ui| {
                ui.horizontal(|ui| {
                    if ensemble {
                        let mut all = current && run.layers.iter().all(|l| l.enabled);
                        let some = current && run.layers.iter().any(|l| l.enabled);
                        let partial = some && !all;
                        let toggle = egui::Checkbox::new(&mut all, format!("Ensemble #{id}"))
                            .indeterminate(partial);
                        if ui
                            .add_enabled(current, toggle)
                            .on_hover_text("Show or hide all results from this ensemble.")
                            .changed()
                        {
                            for l in &mut run.layers {
                                l.enabled = all;
                            }
                        }
                    } else {
                        layer_toggle(ui, &mut run.layers[0], self.color_by, current);
                        shown += 1;
                    }
                    if ui
                        .add_enabled(self.editor.is_none(), egui::Button::new("Edit").small())
                        .on_hover_text(
                            "Change settings or run this trace again for the current slice.",
                        )
                        .clicked()
                    {
                        self.error = None;
                        let mut editor = Editor {
                            replace: Some(id),
                            options: run.options.clone(),
                            other_radio: None,
                        };
                        // Reopen the actual settings, including manual overrides.
                        if current && editor.options.is_homing() && self.link.is_some() {
                            let fan = Options::default();
                            editor.other_radio = Some((fan.mhz, fan.power_w));
                        } else {
                            editor.set_link(self.link.as_ref());
                        }
                        self.editor = Some(editor);
                    }
                    let editing = self.editor.as_ref().is_some_and(|d| d.replace == Some(id));
                    if ui
                        .add_enabled(!editing, egui::Button::new("×").small())
                        .on_hover_text(if ensemble {
                            "Delete this ensemble and all its layers."
                        } else {
                            "Delete this raytrace and its settings. Uncheck to hide it instead."
                        })
                        .clicked()
                    {
                        remove = Some(id);
                    }
                });
                if run.options.volume() {
                    ui.small(run.options.route_summary());
                }
                if !current {
                    ui.small("Path changed. Edit and run again to update.");
                }
                if !run.failures.is_empty() {
                    let missed = run
                        .failures
                        .iter()
                        .map(|(m, _)| format!("{m:?}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("No result for {missed}"),
                    )
                    .on_hover_text(run.failure_details());
                }
                if run.options.mode() == RunMode::Ranges {
                    ui.horizontal_wrapped(|ui| {
                        let label = if ensemble {
                            "Compare ranges"
                        } else {
                            "View ranges"
                        };
                        if ui.small_button(label).clicked() {
                            self.open_report = Some(id);
                            self.report_method = None;
                        }
                        if !ensemble {
                            if let Some(report) = &run.layers[0].report {
                                let best = report.best().link.as_ref().unwrap();
                                ui.small(power_range(best, &run.options.ranges));
                            }
                        }
                    });
                }
                if ensemble {
                    ui.indent("ensemble_members", |ui| {
                        for layer in run.layers.iter_mut().filter(|layer| include(layer)) {
                            ui.horizontal(|ui| layer_toggle(ui, layer, self.color_by, current));
                            shown += 1;
                        }
                    });
                }
            });
        }
        if let Some(id) = remove {
            self.runs.retain(|r| r.id != id);
        }
        shown
    }
}

fn layer_toggle(ui: &mut Ui, layer: &mut Layer, by: ColorBy, current: bool) {
    swatch(ui, layer.color, by);
    let mut on = current && layer.enabled;
    let method = method_name(layer.id.method);
    if ui
        .add_enabled(current, egui::Checkbox::new(&mut on, &layer.name))
        .on_hover_text(format!("{method}\n{}", layer.details))
        .on_disabled_hover_text(&layer.details)
        .changed()
    {
        layer.enabled = on;
    }
}

pub(super) struct MapControls<'a> {
    pub best_frequency: bool,
    pub launch_bearings: &'a mut usize,
    pub adaptive_launches: &'a mut bool,
    pub refine: &'a mut bool,
}

impl Options {
    fn slice_route_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Path type");
            ComboBox::from_id_salt("slice_path_policy")
                .width(ui.available_width())
                .selected_text(self.route_label())
                .show_ui(ui, |ui| {
                    for (policy, label, hint) in [
                        (
                            PathPolicy::GreatCircleOnly,
                            "Great-circle only",
                            "Trace rays in the vertical plane of the slice.",
                        ),
                        (
                            PathPolicy::OffGreatCircleOnly,
                            "Non-great-circle only",
                            "Keep only 3D paths that reach the cross-track threshold.",
                        ),
                        (
                            PathPolicy::Automatic,
                            "Either",
                            "Allow both great-circle and non-great-circle paths in 3D.",
                        ),
                    ] {
                        ui.selectable_value(&mut self.off_gc.policy, policy, label)
                            .on_hover_text(hint);
                    }
                });
        });
        if !self.volume() {
            return;
        }
        let homing = self.is_homing();
        ui.small(if homing {
            "The slice shows 3D paths projected onto the great circle."
        } else {
            "Fans launch along the slice bearing. The slice shows projected 3D paths."
        });
        let route = &mut self.off_gc;
        ui.horizontal(|ui| {
            ui.label("Cross-track threshold");
            ui.add(
                DragValue::new(&mut route.threshold_km)
                    .range(0.01..=2000.)
                    .speed(0.1)
                    .max_decimals(2)
                    .suffix(" km"),
            )
            .on_hover_text("A path counts as non-great-circle if it reaches this distance to either side of the slice.");
        });
        if !homing && !self.ensemble {
            return;
        }
        let stationary = !self.ensemble && self.method == Method::F;
        egui::CollapsingHeader::new("3D bearing search")
            .id_salt("slice_bearing_search")
            .show(ui, |ui| {
                ui.small(if homing {
                    "Spans apply to each side of the slice bearing."
                } else {
                    "Only F and J search for the receiver in a fan ensemble."
                });
                egui::Grid::new("slice_bearing_limits").show(ui, |ui| {
                    let angle = |ui: &mut Ui, label, value: &mut f64| {
                        ui.label(label);
                        ui.add(
                            DragValue::new(value)
                                .range(0.1..=180.)
                                .speed(0.1)
                                .suffix("°"),
                        );
                        ui.end_row();
                    };
                    angle(ui, "Maximum span", &mut route.max_span_deg);
                    if !stationary {
                        angle(ui, "Initial span", &mut route.initial_span_deg);
                        angle(ui, "Azimuth step", &mut route.az_step_deg);
                    }
                    route.initial_span_deg = route.initial_span_deg.min(route.max_span_deg);
                });
                if !stationary {
                    ui.checkbox(&mut route.adaptive, "Refine bearings");
                }
            });
    }

    pub(super) fn picker(&mut self, ui: &mut Ui, map: bool) {
        let hint = if map {
            "Run all 16 methods on the same geographic grid and compare their rasters."
        } else {
            ENSEMBLE_HINT
        };
        let o = self;
        let width = (ui.available_width() - 4.).max(120.);

        ComboBox::from_id_salt("section_method")
            .width(width)
            .height(460.)
            .truncate()
            .selected_text(if o.ensemble {
                ENSEMBLE.to_owned()
            } else {
                method_name(o.method)
            })
            .show_ui(ui, |ui| {
                // Fit the ensemble and all sixteen rows in the popup's
                // initial 400-point viewport at the default text size.
                ui.spacing_mut().item_spacing.y = 2.;
                if ui
                    .selectable_label(o.ensemble, ENSEMBLE)
                    .on_hover_text(hint)
                    .clicked()
                {
                    o.ensemble = true;
                }
                ui.separator();
                for m in Method::ALL
                    .into_iter()
                    .chain(super::python::registered().iter().map(|r| r.method()))
                {
                    if ui
                        .selectable_label(!o.ensemble && o.method == m, method_name(m))
                        .on_hover_text(description(m).1)
                        .clicked()
                    {
                        o.ensemble = false;
                        o.method = m;
                    }
                }
            });
        ui.small(if o.ensemble {
            hint
        } else {
            description(o.method).1
        });
        if map {
            return;
        }
        if o.ensemble || o.method.splits_modes(o.slice_geometry()) {
            ui.small("O returns are solid, X returns dashed.");
        }
        ui.horizontal_wrapped(|ui| {
                let fixed = o.requires_endpoint();
                if ui.add_enabled(!fixed, egui::RadioButton::new(!o.is_homing(), "Ray fan"))
                    .on_hover_text("Launch rays across the selected range of elevations.")
                    .on_disabled_hover_text("F and J need an endpoint. Choose A–E, G–I or K–P for a ray fan.")
                    .clicked() {
                    o.mode = RunMode::Fan;
                }
                if ui.radio(o.mode() == RunMode::Homing, "Homing solver")
                    .on_hover_text("Find launch angles that reach each target within the specified tolerance.").clicked() {
                    o.mode = RunMode::Homing;
                }
                ui.radio_value(&mut o.mode, RunMode::Ranges, "Homing Ranges")
                    .on_hover_text("Scan frequencies for verified paths and find the power needed at each frequency.");
            });
    }

    pub(super) fn sources<'a>(
        &mut self,
        ui: &mut Ui,
        configs: &'a [IonoConfig],
        wam: Option<&Arc<wamipe::Density>>,
    ) -> Option<&'a IonoConfig> {
        let width = (ui.available_width() - 4.).max(120.);
        let o = self;
        ui.label("Electron density");
        let source = |o: &Options| {
            configs
                .iter()
                .find(|c| Some(&c.id) == o.source_id.as_ref() && medium::supports(c))
        };
        let source_name = match (&o.source_id, source(o)) {
            (None, _) => WAM.to_owned(),
            (_, Some(c)) => config_label(c),
            _ => "Choose another source".to_owned(),
        };
        ComboBox::from_id_salt("section_source")
                .width(width).truncate()
                .selected_text(source_name)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut o.source_id, None, WAM)
                        .on_hover_text("Uses the same WAM-IPE density profile as the raster layers. Trayzers refreshes it automatically.");
                    for c in configs.iter().filter(|c| medium::supports(c)) {
                        ui.selectable_value(&mut o.source_id, Some(c.id.clone()), config_label(c));
                    }
                }).response.on_hover_text("Choose live WAM-IPE or a density profile saved in the Library. SAMI3 requires a generated model.");
        let config = source(o);
        if o.source_id.is_none() {
            if let Some(density) = wam {
                ui.small(format!(
                    "{} · {} UTC",
                    density.label,
                    density.valid.format("%d %b %H:%M")
                ));
            }
        } else if let Some(a) = config.and_then(|c| c.archive.as_ref()) {
            ui.small(a.description());
        } else if let Some(w) = config.and_then(|c| c.capture.as_ref()) {
            ui.small(w.times());
        } else if config.is_some_and(|c| matches!(c.model, ModelType::EChaim | ModelType::Sami3)) {
            ui.small("Coverage gaps use a background density profile.");
        }
        ui.label("Ground conductivity source");
        ComboBox::from_id_salt("raytrace_soil")
                .width(width).truncate()
                .selected_text(o.soil.label())
                .show_ui(ui, |ui| {
                    for source in SoilSource::ALL {
                        ui.selectable_value(&mut o.soil, source, source.label());
                    }
                }).response.on_hover_text("Controls loss at intermediate ground reflections. SoilGrids uses the nearest saved or cached sample within 30 km, then ECMWF moisture. Missing land data use average ground. Water always uses sea constants.");
        config
    }

    pub(super) fn controls(&mut self, ui: &mut Ui, mut coverage: Option<MapControls<'_>>) {
        let map = coverage.is_some();
        let endpoint = if map {
            self.requires_endpoint()
        } else {
            self.is_homing()
        };
        let scanning = !map && self.mode() == RunMode::Ranges;
        egui::Grid::new("trace_params")
            .num_columns(2)
            .show(ui, |ui| {
                if scanning {
                    self.ranges.controls(ui);
                } else {
                    if !coverage.as_ref().is_some_and(|m| m.best_frequency) {
                        ui.label(if map { "Operating frequency" } else { "Frequency" });
                        ui.add(
                            DragValue::new(&mut self.mhz)
                                .speed(0.05)
                                .range(0.01..=70.)
                                .clamp_existing_to_range(false)
                                .max_decimals(6)
                                .suffix(" MHz"),
                        );
                        ui.end_row();
                    }
                    ui.label("Transmit power");
                    ui.add(DragValue::new(&mut self.power_w).speed(1.).range(if map { 0.000001..=1500. } else { 0.0..=1500. })
                        .clamp_existing_to_range(false).max_decimals(6).suffix(" W"))
                        .on_hover_text(if map {
                            "Use station A’s selected antenna and an isotropic receiver at each cell. An unassigned antenna has 0 dBi gain."
                        } else {
                            "Homing uses the antenna placements at both stations. Fans use A’s antenna and isotropic receivers. An unassigned station has 0 dBi gain. At 0 W the transmitter is silent."
                        });
                    ui.end_row();
                }
                ui.label("Max hops");
                ui.add(DragValue::new(&mut self.max_hops).range(1..=32));
                ui.end_row();
                if !endpoint {
                    for (name, v) in [
                        ("Start elevation", &mut self.min_deg),
                        ("End elevation", &mut self.max_deg),
                    ] {
                        ui.label(name);
                        ui.add(DragValue::new(v).speed(0.25).range(0.0..=90.).suffix("°"));
                        ui.end_row();
                    }
                    ui.label(if map { "Elevation step" } else { "Launch interval" });
                    ui.add(
                        DragValue::new(&mut self.step_deg)
                            .speed(0.1)
                            .range(0.5..=90.)
                            .suffix("°"),
                    );
                    ui.end_row();
                    if let Some(m) = &mut coverage {
                        ui.label("Launch bearings");
                        ui.add(DragValue::new(m.launch_bearings).range(4..=720))
                            .on_hover_text("Number of equally spaced launch directions around A. Raster resolution is set separately.");
                        ui.end_row();
                    }
                }
                if self.ensemble || endpoint {
                    self.search_controls(ui, !map && endpoint);
                } else if !map {
                    target_tolerance(ui, &mut self.miss_km);
                }
                if self.ensemble || self.method == Method::J {
                    ui.label(if self.ensemble { "J averaging width" } else { "Averaging width" });
                    ui.add(
                        DragValue::new(&mut self.width_km)
                            .speed(0.1)
                            .range(0.0..=500.)
                            .suffix(" km"),
                    );
                    ui.end_row();
                }
                if map || scanning || self.ensemble || self.method == Method::J {
                    ui.label("Bandwidth");
                    ui.add(
                        DragValue::new(&mut self.bandwidth_hz)
                            .speed(10.)
                            .range(1.0..=100_000.)
                            .suffix(" Hz"),
                    );
                    ui.end_row();
                }
            });
        if scanning {
            if let Ok(freqs) = self.ranges.frequencies() {
                if self.ensemble {
                    ui.small(format!("{} frequencies × {} methods · {} solves. The slice shows each method’s best frequency.", freqs.len(), Method::ALL.len(), freqs.len() * Method::ALL.len()));
                } else {
                    ui.small(format!(
                        "{} frequencies · the slice will show the best result at the power limit.",
                        freqs.len()
                    ));
                }
            }
        }
        if !map && !endpoint && self.min_deg <= self.max_deg {
            let count = ((self.max_deg - self.min_deg) / self.step_deg + 1e-9).floor() as usize + 1;
            ui.small(if count == 1 {
                "1 launch".to_owned()
            } else {
                format!("{count} launches")
            });
        }
        ui.checkbox(&mut self.terrain, "Use terrain horizons")
            .on_hover_text("Check station A’s launch angle against the terrain horizon. Slice homing also checks the receiver horizon.");
        ui.collapsing("Advanced options", |ui| {
            let mut refine = false;
            if let Some(m) = coverage.filter(|_| !endpoint) {
                ui.checkbox(m.adaptive_launches, "Adaptive launch sampling")
                    .on_hover_text("Add launch directions where neighboring rays land far apart or differ in signal strength. Keeps the receiver grid fixed.");
                ui.checkbox(m.refine, "Refine coverage gaps")
                    .on_hover_text("Search for arrivals in selected gaps near fan returns. This can add substantial time at each frequency.");
                refine = *m.refine;
            }
            egui::Grid::new("trace_limits")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Step size");
                    ui.add(
                        DragValue::new(&mut self.step_km)
                            .speed(0.5)
                            .range(1.0..=100.)
                            .suffix(" km"),
                    );
                    ui.end_row();
                    ui.label("Solver tolerance");
                    powers(ui, "tolerance", &mut self.tolerance, 3..=9);
                    ui.end_row();
                    if refine && !self.ensemble {
                        self.search_controls(ui, false);
                    }
                    if self.ensemble || endpoint || refine {
                        ui.label(if map { "Seeds per arc" } else { "Search seeds" });
                        ui.add(DragValue::new(&mut self.max_seeds).range(1..=256));
                        ui.end_row();
                    }
                    if self.ensemble || self.method == Method::I {
                        ui.label("Max legs per launch");
                        ui.add(DragValue::new(&mut self.max_legs).range(2..=128));
                        ui.end_row();
                        ui.label("Branch power floor");
                        powers(ui, "branch_floor", &mut self.branch_floor, 1..=9);
                        ui.end_row();
                    }
                });
        });
    }

    fn search_controls(&mut self, ui: &mut Ui, slice_homing: bool) {
        if self.ensemble || self.method != Method::J {
            target_tolerance(ui, &mut self.miss_km);
        }
        if slice_homing {
            homing_elevations(
                ui,
                &mut self.search_min_deg,
                &mut self.search_max_deg,
                &mut self.search_step_deg,
            );
        } else if self.ensemble || self.method != Method::F {
            ui.label("Search interval");
            ui.add(
                DragValue::new(&mut self.search_step_deg)
                    .speed(0.05)
                    .range(0.05..=10.)
                    .suffix("°"),
            );
            ui.end_row();
        }
    }
}

/// Shared by the slice editor and each of the two homing benchmarks.
pub(super) fn homing_elevations(ui: &mut Ui, start: &mut f64, stop: &mut f64, step: &mut f64) {
    for (label, value, min, hint) in [
        ("Elevation start", start, 0., "Lowest transmitter launch angle to search."),
        ("Elevation stop", stop, 0., "Highest transmitter launch angle to search. Set equal to start for a single elevation."),
        ("Elevation increment", step, 0.05, "Initial spacing between launch angles. The solver can refine inside the selected range."),
    ] {
        ui.label(label).on_hover_text(hint);
        ui.add(
            DragValue::new(value)
                .speed(0.05)
                .range(min..=90.)
                .max_decimals(4)
                .suffix("°"),
        ).on_hover_text(hint);
        ui.end_row();
    }
}

fn powers(ui: &mut Ui, key: &str, value: &mut f64, exponents: std::ops::RangeInclusive<i32>) {
    ComboBox::from_id_salt(key)
        .width(70.)
        .selected_text(format!("{value:e}"))
        .show_ui(ui, |ui| {
            for exponent in exponents {
                ui.selectable_value(value, 10.0_f64.powi(-exponent), format!("1e-{exponent}"));
            }
        });
}

impl ranges::Settings {
    pub(super) fn frequency_controls(&mut self, ui: &mut Ui) {
        for (label, value, min) in [
            ("Start frequency", &mut self.start_mhz, 0.01),
            ("End frequency", &mut self.stop_mhz, 0.01),
            ("Frequency step", &mut self.step_mhz, 0.000001),
        ] {
            ui.label(label);
            ui.add(
                DragValue::new(value)
                    .range(min..=70.)
                    .speed(0.05)
                    .max_decimals(6)
                    .suffix(" MHz"),
            );
            ui.end_row();
        }
    }

    pub(super) fn controls(&mut self, ui: &mut Ui) {
        self.frequency_controls(ui);
        ui.label("Power limit");
        ui.add(
            DragValue::new(&mut self.max_w)
                .range(0.000001..=1500.)
                .speed(1.)
                .max_decimals(6)
                .suffix(" W"),
        )
        .on_hover_text("Find the minimum power that meets the target, up to this limit.");
        ui.end_row();
        ui.label("Target likelihood");
        ui.add(DragValue::new(&mut self.target_pct).range(1..=99).suffix("%"))
            .on_hover_text("Chance of reaching the required signal-to-noise ratio given the modeled path and 8 dB signal variability.");
        ui.end_row();
        ui.label("Required SNR");
        ui.add(
            DragValue::new(&mut self.required_snr_db)
                .range(-60.0..=60.)
                .speed(0.5)
                .suffix(" dB"),
        )
        .on_hover_text("Minimum signal-to-noise ratio at the receiver in the chosen bandwidth.");
        ui.end_row();
    }
}

fn power_range(link: &ranges::Link, settings: &ranges::Settings) -> String {
    match link.min_w {
        Some(w) if w == settings.max_w => format!("{} W", fmt_deg(w)),
        Some(w) => format!("{}–{} W", fmt_deg(w), fmt_deg(settings.max_w)),
        None => "Below target".into(),
    }
}

fn likelihood(p: f64) -> String {
    if p > 0.999 {
        ">99.9%".into()
    } else if p < 0.001 {
        "<0.1%".into()
    } else {
        format!("{:.1}%", 100. * p)
    }
}

impl State {
    fn report_ui(&mut self, panel: &mut Ui, section: Section, from_b: bool) {
        let ctx = panel.ctx();
        let Some(id) = self.open_report else { return };
        let Some(run) = self
            .runs
            .iter()
            .find(|r| r.id == id && r.options.mode() == RunMode::Ranges)
        else {
            self.open_report = None;
            return;
        };
        let mut open = true;
        let mut selection = None;
        let current = run.section == section && run.from_b == from_b;
        let method = if run.options.ensemble {
            self.report_method
        } else {
            Some(run.options.method)
        };
        let title = method.map_or_else(|| ENSEMBLE.to_owned(), short_name);
        egui::Window::new(format!("Homing Ranges · {title}  #{id}"))
            .id(egui::Id::unique("homing_ranges"))
            .open(&mut open)
            .default_pos(egui::pos2(panel.max_rect().right() + 24., 16.))
            .default_width(470.)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(470.);
                ui.small(run.options.route_summary());
                let Some(layer) = run.layers.iter().find(|l| Some(l.id.method) == method) else {
                    self.report_method = run.comparison_ui(ui, self.color_by);
                    if !current {
                        ui.colored_label(ui.visuals().warn_fg_color, "Path or direction changed. Run again to update this result.");
                    }
                    return;
                };
                if run.options.ensemble && ui.small_button("All methods").clicked() {
                    self.report_method = None;
                }
                let Some(report) = &layer.report else { return };
                let settings = &run.options.ranges;
                let best = report.best();
                let link = best.link.as_ref().unwrap();
                let allow_use = current && self.editor.is_none();
                let cap = fmt_deg(settings.max_w);
                let target = settings.target_pct;
                ui.horizontal_wrapped(|ui| {
                    ui.heading(format!("Best sample · {} MHz", fmt_deg(best.mhz)))
                        .on_hover_text(&layer.details);
                    ui.strong(format!("{} at {cap} W", likelihood(link.reliability)));
                    if ui.add_enabled(allow_use, egui::Button::new("Use best")).clicked() {
                        selection = Some((best.mhz, link.min_w.unwrap_or(settings.max_w)));
                    }
                });
                if link.min_w.is_some() {
                    let spans: Vec<_> = report.spans().map(|(a, b)| {
                        if a == b { fmt_deg(a) } else { format!("{}–{}", fmt_deg(a), fmt_deg(b)) }
                    }).collect();
                    ui.label(format!("For ≥{target}% at {} MHz, use {}.", fmt_deg(best.mhz), power_range(link, settings)));
                    ui.label(format!("Samples reaching {target}% at {cap} W · {} MHz", spans.join(", ")));
                } else {
                    ui.colored_label(ui.visuals().warn_fg_color,
                        format!("No sample reached {target}% within the power limit."));
                }
                ui.small(format!("{} samples · {} MHz step · frequencies between samples are untested.",
                    report.samples.len(), fmt_deg(settings.step_mhz)));
                ui.separator();
                let height = (ctx.content_rect().height() * 0.39).min(340.);
                egui::ScrollArea::vertical().id_salt(("range_samples", id)).max_height(height)
                    .show(ui, |ui| {
                        egui::Grid::new(("range_links", id)).striped(true).spacing([14., 5.])
                            .show(ui, |ui| {
                                if let Some(row) = report.table(ui, settings, allow_use) {
                                    selection = Some(row);
                                }
                            });
                    });
                ui.separator();
                ui.small(format!("{} · SNR ≥ {:+} dB in {} Hz · {} dB signal variability",
                    if run.from_b { "B → A" } else { "A → B" }, settings.required_snr_db,
                    fmt_deg(run.options.bandwidth_hz), hf_raytracers::Service::default().sigma_db));
                ui.small("Likelihood estimates assume the strongest verified path and the modeled receiver noise. The slice shows the best frequency at the power limit.");
                if !current {
                    ui.colored_label(ui.visuals().warn_fg_color, "Path or direction changed. Run again to update this result.");
                }
            });
        if let (Some(method), Some((mhz, power_w))) = (method, selection) {
            let mut options = run.options.for_method(method);
            options.mode = RunMode::Homing;
            options.mhz = mhz;
            options.power_w = power_w;
            self.editor = Some(Editor {
                replace: None,
                options,
                other_radio: self.link.as_ref().map(|_| {
                    let fan = Options::default();
                    (fan.mhz, fan.power_w)
                }),
            });
            self.error = None;
            panel.scroll_to_cursor(Some(egui::Align::TOP));
            open = false;
        }
        if !open {
            self.open_report = None;
        }
    }
}

impl ranges::Report {
    fn table(
        &self,
        ui: &mut Ui,
        settings: &ranges::Settings,
        allow_use: bool,
    ) -> Option<(f64, f64)> {
        let mut selected = None;
        ui.strong("MHz");
        ui.strong(format!("At {} W", fmt_deg(settings.max_w)));
        ui.strong("SNR")
            .on_hover_text("Signal-to-noise ratio at the power limit.");
        ui.strong(format!("Power for ≥{}%", settings.target_pct));
        ui.end_row();
        for (i, sample) in self.samples.iter().enumerate() {
            let freq = fmt_deg(sample.mhz);
            if i == self.best_index {
                ui.strong(format!("{freq} ★"));
            } else {
                ui.label(freq);
            }
            match &sample.link {
                Ok(link) => {
                    let color = if link.min_w.is_some() {
                        Color32::from_rgb(31, 115, 101)
                    } else {
                        Color32::from_rgb(104, 83, 54)
                    };
                    // Rounded ends impose a minimum fill width, even at 0%.
                    ui.add(
                        egui::ProgressBar::new(link.reliability as f32)
                            .desired_width(102.)
                            .corner_radius(0)
                            .fill(color)
                            .text(likelihood(link.reliability)),
                    );
                    ui.label(format!("{:+.1} dB", link.snr_db));
                    ui.label(power_range(link, settings));
                    if ui.add_enabled(allow_use, egui::Button::new("Use").small())
                        .on_hover_text("Open a new Homing solver draft at this frequency and the lowest listed power. Below target, use the power limit.")
                        .on_disabled_hover_text("Return to this path and finish editing the current trace first.")
                        .clicked() {
                        selected = Some((sample.mhz, link.min_w.unwrap_or(settings.max_w)));
                    }
                }
                Err(reason) => {
                    ui.weak("Unavailable").on_hover_text(reason);
                    ui.weak("—");
                    ui.weak("—");
                }
            }
            ui.end_row();
        }
        selected
    }
}

impl Run {
    fn comparison_ui(&self, ui: &mut Ui, by: ColorBy) -> Option<Method> {
        let settings = &self.options.ranges;
        ui.heading(format!(
            "{} of {} methods found paths",
            self.layers.len(),
            Method::ALL.len()
        ));
        ui.label(format!(
            "{}–{} MHz · {} MHz step · {} W limit",
            fmt_deg(settings.start_mhz),
            fmt_deg(settings.stop_mhz),
            fmt_deg(settings.step_mhz),
            fmt_deg(settings.max_w)
        ));
        ui.small(
            "Each row shows that method’s best sample. Open a row for the full frequency scan.",
        );
        ui.separator();
        let mut selected = None;
        egui::ScrollArea::vertical()
            .max_height(ui.ctx().content_rect().height() * 0.6)
            .show(ui, |ui| {
                egui::Grid::new(("ensemble_comparison", self.id))
                    .striped(true)
                    .spacing([12., 5.])
                    .show(ui, |ui| {
                        ui.strong("Method");
                        ui.strong("MHz");
                        ui.strong("At limit");
                        ui.strong(format!("Power for ≥{}%", settings.target_pct));
                        ui.end_row();
                        for method in Method::ALL {
                            if let Some(layer) = self.layers.iter().find(|l| l.id.method == method)
                            {
                                let Some(report) = &layer.report else {
                                    continue;
                                };
                                let best = report.best();
                                let link = best.link.as_ref().unwrap();
                                ui.horizontal(|ui| {
                                    swatch(ui, layer.color, by);
                                    ui.strong(format!("{method:?}"))
                                        .on_hover_text(method_name(method));
                                });
                                ui.label(fmt_deg(best.mhz));
                                ui.label(likelihood(link.reliability));
                                ui.label(power_range(link, settings));
                                if ui.small_button("View ranges").clicked() {
                                    selected = Some(method);
                                }
                            } else if let Some((_, reason)) =
                                self.failures.iter().find(|(m, _)| *m == method)
                            {
                                ui.weak(format!("{method:?}"))
                                    .on_hover_text(method_name(method));
                                ui.weak("—");
                                ui.weak("—");
                                ui.weak("Unavailable").on_hover_text(reason);
                            }
                            ui.end_row();
                        }
                    });
            });
        ui.separator();
        ui.small(format!(
            "{} · SNR ≥ {:+} dB in {} Hz · {} dB signal variability",
            if self.from_b { "B → A" } else { "A → B" },
            settings.required_snr_db,
            fmt_deg(self.options.bandwidth_hz),
            hf_raytracers::Service::default().sigma_db
        ));
        ui.small("Estimates are conditional on each method’s strongest verified path.");
        selected
    }
}
