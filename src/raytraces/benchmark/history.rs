use super::{output::Viewer, profile::Timing, Kind, Method, Plan};
use crate::i18n::tr;
use egui::Ui;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Book {
    pub plans: Vec<Plan>,
    pub history: Vec<Record>,
    #[serde(skip)]
    pub(super) path: Option<PathBuf>,
    #[serde(skip)]
    pub problem: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Record {
    pub plan: Plan,
    pub started: String,
    pub epoch: String,
    pub path: String,
    pub source: String,
    pub inputs: serde_json::Value,
    pub elapsed: f64,
    pub cancelled: bool,
    pub steps: Vec<Step>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(in crate::raytraces) struct Step {
    #[serde(default)]
    pub(super) kind: Option<Kind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) long: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) file: Option<String>,
    #[serde(skip)]
    pub(super) data: Option<Arc<[u8]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<super::super::python::Report>,
    pub method: String,
    pub test: String,
    pub frequencies: usize,
    pub result: String,
    pub details: String,
    pub failed: bool,
    pub cancelled: bool,
    pub(super) time: Timing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) compute: Option<super::profile::Usage>,
}

// Preserve sub-millisecond results, especially for small receiver grids.
fn ms(value: f64) -> String {
    if value <= 0. {
        "—".into()
    } else if value < 0.001 {
        "<0.001".into()
    } else if value < 1. {
        format!("{value:.3}")
    } else {
        format!("{value:.2}")
    }
}

/// Timings stay in milliseconds on disk. Round before splitting into units
/// so a carry across a minute or hour never prints as 60 seconds.
pub(super) fn duration(millis: f64) -> String {
    if !millis.is_finite() || millis <= 0. {
        return "—".into();
    }
    if millis < 0.001 {
        return "<0.000001s".into();
    }
    let micros = if millis < 1000. {
        (millis * 1000.).round() as u64
    } else {
        (millis.round() * 1000.) as u64
    };
    let seconds = micros / 1_000_000;
    let mut text = match seconds {
        3600.. => format!(
            "{}h {:02}m {:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        ),
        60.. => format!("{}m {:02}", seconds / 60, seconds % 60),
        _ => seconds.to_string(),
    };
    let fraction = micros % 1_000_000;
    if fraction > 0 {
        text.push_str(format!(".{fraction:06}").trim_end_matches('0'));
    }
    text.push('s');
    text
}

pub(super) fn phase_time(name: &str, millis: f64) -> String {
    if matches!(name, "Raytrace" | "Wall") || millis <= 0. {
        duration(millis)
    } else {
        format!("{} ms", ms(millis))
    }
}

impl Step {
    pub(super) const MAP: &'static str = "3D map";

    fn raster_ms(&self) -> Option<f64> {
        self.kind
            .map_or(self.test == Self::MAP, |k| k.mode().is_none())
            .then(|| self.time.raster_creation())
    }

    pub(super) fn timing_summary(&self) -> String {
        let mut summary = if self.time.raytrace() > 0. {
            format!("Raytrace   {}", duration(self.time.raytrace()))
        } else {
            "Raytrace not reached".into()
        };
        if let Some(value) = self.raster_ms() {
            if value > 0. {
                summary.push_str(&format!("   ·   Raster creation   {} ms", ms(value)));
            } else {
                summary.push_str("   ·   Raster creation not reached");
            }
        }
        summary
    }
}

impl Book {
    pub fn load(dir: Option<&Path>) -> Self {
        let Some(path) = dir.map(|p| p.join("benchmarks.json")) else {
            return Self {
                problem: Some(
                    "No configuration folder. Benchmarks will only be kept until the app exits."
                        .into(),
                ),
                ..Self::default()
            };
        };
        let read = fs::read(&path)
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(io::Error::other));
        let mut book: Self = match read {
            Ok(book) => book,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                return Self {
                    problem: Some(format!(
                    "Could not read {}. Keeping new results in memory to preserve that file. {e}",
                    path.display()
                )),
                    ..Self::default()
                }
            }
        };
        // Older setups stored "Now" as null. Run saved the setup just before
        // capturing the epoch, so the last identical run is our best record.
        // With no record, leave the time field empty for an explicit choice.
        for plan in &mut book.plans {
            if plan.utc.is_none() {
                let time = book
                    .history
                    .iter()
                    .rev()
                    .find(|r| r.plan == *plan)
                    .map(Record::utc_input)
                    .unwrap_or_default();
                plan.utc = Some(time);
            }
        }
        book.path = Some(path);
        book
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let write = || -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec(self)?)?;
            fs::rename(tmp, path)
        };
        write().map_err(|e| {
            format!(
                "Could not save {}. {e}",
                path.display()
            )
        })
    }
}

impl Record {
    pub(super) fn utc_input(&self) -> String {
        self.epoch.trim_end_matches(" UTC").to_owned()
    }

    pub fn status(&self) -> String {
        let errors = self.steps.iter().filter(|s| s.failed).count();
        if self.cancelled {
            "Cancelled".into()
        } else if self.steps.len() < self.plan.tasks().len() {
            "Interrupted".into()
        } else if errors > 0 {
            format!("{errors} without results")
        } else {
            "Complete".into()
        }
    }

    pub(super) fn show(&self, ui: &mut Ui, viewer: &mut Viewer, dir: Option<&Path>) {
        ui.add(egui::Label::new(egui::RichText::new(&self.plan.name).heading()).truncate());
        ui.label(format!(
            "{}   ·   {}   ·   {}",
            self.started,
            tr(&self.status()),
            duration(self.elapsed)
        ));
        ui.label(format!(
            "{}   ·   {}   ·   {}",
            self.path, self.source, self.epoch
        ));
        if let Some(label) = self.inputs["compute_backend"].as_str() {
            ui.label(crate::i18n::msg(
                "Compute Backend requested · {0}",
                &[&label],
            ));
        }
        let completed = self.steps.iter().filter(|s| !s.failed && !s.cancelled);
        let count = completed.clone().count();
        let raytrace: f64 = completed.clone().map(|s| s.time.raytrace()).sum();
        let raster: f64 = completed.clone().filter_map(Step::raster_ms).sum();
        let has_maps = completed.clone().any(|s| s.raster_ms().is_some());
        let worker: f64 = completed.map(|s| s.time.worker()).sum();
        if count > 0 {
            ui.add_space(6.);
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(crate::i18n::msg("{0} completed steps", &[&count]));
                    ui.separator();
                    ui.strong(crate::i18n::msg("Raytrace   {0}", &[&duration(raytrace)]));
                    if has_maps {
                        ui.separator();
                        ui.strong(crate::i18n::msg("Raster creation   {0} ms", &[&ms(raster)]));
                    }
                    ui.separator();
                    ui.label(crate::i18n::msg("Worker total   {0} ms", &[&ms(worker)]));
                });
            });
        }
        let legacy = self.steps.iter().any(|s| s.time.solver.is_none());
        ui.small(if legacy {
            tr("Earlier recording. Raytrace includes coverage projection or path processing.")
        } else {
            tr("Raytrace measures surveys and receiver searches. Overlapping solver calls count once.")
        });
        if has_maps {
            ui.small(if legacy {
                tr("Raster creation includes final assembly.")
            } else {
                tr("Raster creation measures building all rasters after signal scoring.")
            });
        }
        ui.small(tr("Wall time includes scheduling and the first UI draw. A dash means the phase was not reached."));
        ui.collapsing(tr("Saved inputs"), |ui| {
            ui.monospace(serde_json::to_string_pretty(&self.inputs).unwrap_or_default());
            ui.monospace(serde_json::to_string_pretty(&self.plan).unwrap_or_default());
        });
        ui.separator();
        ui.small(tr("Backend shows the hardware used for tracing and link scoring. Expand a method for the breakdown and saved output."));
        ui.small(tr("Slowest phase compares worker time only. Unknown means the original run did not record hardware use."));
        let groups = Kind::ALL.into_iter().flat_map(|kind| {
            let paths: &[Option<bool>] = if self.plan.trace.is_some() {
                &[Some(false), Some(true)]
            } else {
                &[None]
            };
            paths.iter().copied().map(move |long| (kind, long))
        });
        for (kind, long) in groups {
            let rows: Vec<_> = self
                .steps
                .iter()
                .enumerate()
                .filter(|(_, step)| self.kind(step) == kind && step.long == long)
                .collect();
            if rows.is_empty() {
                continue;
            }
            ui.add_space(9.);
            ui.push_id((&self.started, kind, long), |ui| {
                ui.heading(if long.is_some() {
                    &rows[0].1.test
                } else {
                    tr(kind.label())
                });
                ui.small(self.plan.summary(kind));
                egui::ScrollArea::horizontal()
                    .id_salt("times")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let columns = [
                            Some(if rows.iter().any(|(_, s)| s.python.is_some()) {
                                185.
                            } else {
                                76.
                            }),
                            Some(94.),
                            Some(122.),
                            Some(127.),
                            Some(127.),
                            kind.mode().is_none().then_some(144.),
                            Some(127.),
                        ];
                        let min_width = columns.iter().flatten().sum::<f32>() + 35.;
                        let width = ui.available_width().max(min_width);
                        let show_result = width > min_width + 115.;
                        ui.set_min_width(width);
                        let cells = |ui: &mut Ui, values: [&str; 7], heading: bool| {
                            ui.spacing_mut().item_spacing.x = 5.;
                            for (value, w) in values.into_iter().zip(columns) {
                                let Some(w) = w else { continue };
                                let mut text = egui::RichText::new(value);
                                if heading {
                                    text = text.strong();
                                }
                                ui.add_sized([w, 23.], egui::Label::new(text).truncate())
                                    .on_hover_text(value);
                            }
                        };
                        ui.horizontal(|ui| {
                            cells(
                                ui,
                                [
                                    "Method",
                                    "Backend",
                                    "Slowest phase",
                                    "Time",
                                    "Raytrace",
                                    "Raster creation (ms)",
                                    "Wall",
                                ],
                                true,
                            );
                            if show_result {
                                ui.strong(tr("Result"));
                            }
                        });
                        ui.separator();
                        for (i, step) in rows {
                            let id = ui.scope_id().with(i);
                            let (phase, slow) = step.slowest();
                            let marker = if viewer.open(id) { "▾" } else { "▸" };
                            let method = format!(
                                "{marker}  {}{}",
                                step.method,
                                if step.cancelled {
                                    " ×"
                                } else if step.failed {
                                    " !"
                                } else {
                                    ""
                                }
                            );
                            let raster = step.raster_ms().map(ms).unwrap_or_default();
                            let row = ui.horizontal(|ui| {
                                cells(
                                    ui,
                                    [
                                        &method,
                                        step.compute.map_or("Unknown", |u| u.combined().label()),
                                        phase,
                                        &phase_time(phase, slow),
                                        &duration(step.time.raytrace()),
                                        &raster,
                                        &duration(step.time.elapsed),
                                    ],
                                    false,
                                );
                                if show_result {
                                    ui.add(egui::Label::new(&step.result).truncate());
                                }
                            });
                            let response = ui
                                .interact(row.response.rect, id, egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if response.hovered() || viewer.open(id) {
                                ui.painter().rect_filled(
                                    row.response.rect,
                                    3.,
                                    ui.visuals().selection.bg_fill.gamma_multiply(0.28),
                                );
                            }
                            if response.clicked() {
                                viewer.toggle(id);
                            }
                            if step.failed || step.cancelled {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!("{} · {}", step.method, step.result),
                                );
                            }
                            if viewer.open(id) {
                                ui.push_id(i, |ui| {
                                    ui.group(|ui| {
                                        ui.set_width((width - 20.).max(100.));
                                        let name = Method::ALL
                                            .into_iter()
                                            .find(|m| format!("{m:?}") == step.method)
                                            .map(super::super::ui::method_name)
                                            .unwrap_or_else(|| step.method.clone());
                                        let unit = if step.frequencies == 1 {
                                            "carrier"
                                        } else {
                                            "carriers"
                                        };
                                        ui.strong(format!(
                                            "{name} · {} {unit} · {}",
                                            step.frequencies, step.result
                                        ));
                                        if let Some(usage) = step.compute {
                                            let mut line =
                                                format!("Raytracing · {}", usage.trace.label());
                                            if kind.mode().is_none() {
                                                line.push_str(&format!(
                                                    "     Link scoring · {}",
                                                    usage.scoring.label()
                                                ));
                                            }
                                            ui.label(line);
                                        }
                                        ui.horizontal_wrapped(|ui| {
                                            for (phase, time) in step.phases().into_iter().chain([
                                                ("Worker", step.time.worker()),
                                                ("Draw", step.time.draw),
                                                ("Wall", step.time.elapsed),
                                            ]) {
                                                if time > 0. {
                                                    ui.label(format!(
                                                        "{phase}  {}",
                                                        phase_time(phase, time)
                                                    ));
                                                    ui.separator();
                                                }
                                            }
                                        });
                                        viewer.show(ui, step, dir);
                                        if let Some(info) = &step.python {
                                            ui.label(info.summary());
                                        }
                                        ui.label(&step.details);
                                    });
                                });
                            }
                        }
                    });
            });
        }
    }

    fn kind(&self, s: &Step) -> Kind {
        s.kind.unwrap_or_else(|| {
            if s.test == Step::MAP {
                if self.plan.tests.enabled[Kind::Sweep as usize] {
                    Kind::Sweep
                } else {
                    Kind::Single
                }
            } else if s.test.ends_with("Ranges") {
                Kind::Ranges
            } else if s.test.ends_with("Homing") {
                Kind::Homing
            } else {
                Kind::Fan
            }
        })
    }
}

impl super::Task {
    pub(super) fn label(&self, plan: &Plan) -> String {
        let Some(trace) = &plan.trace else {
            return self.kind.label().into();
        };
        let o = &trace.settings.options;
        let geometry = if o.volume() { "3D" } else { "2D" };
        let mode = if trace.map() {
            crate::raytraces::FULL_AZIMUTH_LABEL
        } else if o.is_homing() {
            "Homing"
        } else {
            "Ray Fan"
        };
        let path = if self.long { "Long Path" } else { "Short Path" };
        format!("{geometry} · {} · {}", tr(mode), tr(path))
    }
}

impl Plan {
    pub(super) fn summary(&self, kind: Kind) -> String {
        if let Some(trace) = &self.trace {
            use crate::raytraces::FrequencyPlan;
            let o = &trace.settings.options;
            let band = match &o.plan {
                FrequencyPlan::Single => format!("{} MHz", o.mhz),
                FrequencyPlan::List(list) => format!(
                    "{} MHz",
                    list.iter()
                        .map(|&hz| (hz as f64 / 1e6).to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                FrequencyPlan::Range => format!(
                    "{}–{} MHz every {} MHz",
                    o.ranges.start_mhz, o.ranges.stop_mhz, o.ranges.step_mhz
                ),
            };
            let power = if kind == Kind::Ranges {
                o.ranges.max_w
            } else {
                o.power_w
            };
            return format!(
                "{band} · {power} W · {} hops · {} · {}",
                o.max_hops,
                tr(o.route_label()),
                tr(o.soil.label())
            );
        }
        let tests = &self.tests;
        let (launch, path) = if let Some(mode) = kind.mode() {
            let slice = tests.slice(mode);
            (
                &slice.launch,
                format!(
                    "{} · {} path · {} km target tolerance",
                    slice.route.label(),
                    if slice.long { "Long" } else { "Short" },
                    slice.miss_km
                ),
            )
        } else {
            let map = tests.map(kind == Kind::Sweep);
            (
                &map.launch,
                format!(
                    "{} · {} km cross-track · {} × {} grid",
                    map.route.label(),
                    map.threshold_km,
                    map.columns,
                    map.rows
                ),
            )
        };
        let band = tests.frequencies(kind).map_or_else(
            || format!("{} MHz", launch.mhz),
            |s| {
                format!(
                    "{}–{} MHz every {} MHz",
                    s.start_mhz, s.stop_mhz, s.step_mhz
                )
            },
        );
        let power = if kind == Kind::Ranges {
            tests.ranges.max_w
        } else {
            launch.watts
        };
        format!("{band} · {power} W · {} hops · {path}", launch.hops)
    }
}

impl Step {
    fn phases(&self) -> [(&'static str, f64); 7] {
        let t = self.time;
        let raster = self.raster_ms().unwrap_or(0.);
        [
            ("Density", t.density),
            ("Stations", t.sites),
            ("Raytrace", t.raytrace()),
            ("Processing", t.trace - t.raytrace()),
            ("Signal scoring", t.score),
            ("Raster creation", raster),
            (
                if self.raster_ms().is_some() {
                    "Raster assembly"
                } else {
                    "Path assembly"
                },
                t.layers - raster,
            ),
        ]
    }

    pub(super) fn slowest(&self) -> (&'static str, f64) {
        self.phases()
            .into_iter()
            .filter(|(_, ms)| *ms > 0.)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or(("—", 0.))
    }
}
