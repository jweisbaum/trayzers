//! Keep large plots out of the history index. Only the expanded row is decoded.
use crate::dropdown::DropdownUi;
use super::super::{ColorBy, Layer, LayerId, Ray, State};
use super::*;
use crate::i18n::tr;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
pub(super) enum Saved {
    Map(map::MapResult),
    Slice {
        center: [f64; 2],
        az_deg: f64,
        max_km: f64,
        name: String,
        color: [u8; 4],
        peak_km: f64,
        peak_cross_km: Option<f64>,
        rays: Vec<Ray>,
        report: Option<ranges::Report>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        additional: Vec<Layer>,
    },
}

impl Saved {
    pub(super) fn slice(state: &mut State) -> Option<Self> {
        let run = state.runs.pop()?;
        let section = run.section;
        let mut layers = run.layers.into_iter();
        let layer = layers.next()?;
        Some(Self::Slice {
            center: [section.center.lat, section.center.lon],
            az_deg: section.az_deg,
            max_km: section.max_km,
            name: layer.name,
            color: layer.color.to_array(),
            rays: layer.rays,
            peak_km: layer.peak_km,
            peak_cross_km: layer.peak_cross_km,
            report: layer.report,
            additional: layers.collect(),
        })
    }

    fn encode(&self) -> io::Result<Arc<[u8]>> {
        let mut zip = GzEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(&serde_json::to_vec(self)?)?;
        Ok(zip.finish()?.into())
    }

    fn preview(self, method: Method) -> Result<Preview, String> {
        match self {
            Self::Map(data) => Ok(Preview::Map(Box::new(data.preview(method)?))),
            Self::Slice {
                center,
                az_deg,
                max_km,
                name,
                color,
                peak_km,
                peak_cross_km,
                rays,
                report,
                additional,
            } => {
                if max_km <= 0.
                    || report
                        .as_ref()
                        .is_some_and(|r| r.best_index >= r.samples.len())
                {
                    return Err("Invalid saved raytrace.".into());
                }
                let section = Section {
                    center: LatLon::new(center[0], center[1]),
                    az_deg,
                    max_km,
                };
                let layer = Layer {
                    utc: None,
                    id: LayerId {
                        projected: false,
                        run: 1,
                        method,
                        carrier_hz: None,
                    },
                    name,
                    color: egui::Color32::from_rgba_premultiplied(
                        color[0], color[1], color[2], color[3],
                    ),
                    domain: Default::default(),
                    rays,
                    peak_km,
                    peak_cross_km,
                    from_b: false,
                    enabled: true,
                    details: String::new(),
                    report,
                };
                if additional.iter().any(|l| {
                    l.report
                        .as_ref()
                        .is_some_and(|r| r.best_index >= r.samples.len())
                }) {
                    return Err("Invalid saved raytrace.".into());
                }
                Ok(Preview::Slice(Box::new(SlicePreview {
                    layers: std::iter::once(layer).chain(additional).collect(),
                    selected: 0,
                    section,
                    transform: Default::default(),
                    colors: Default::default(),
                })))
            }
        }
    }
}

fn result_file(name: &str) -> bool {
    name.starts_with("result_")
        && name.ends_with(".json.gz")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_'))
}

impl Step {
    pub(super) fn capture(&mut self, saved: Option<Saved>) {
        match saved
            .ok_or_else(|| io::Error::other("No completed layer"))
            .and_then(|s| s.encode())
        {
            Ok(data) => self.data = Some(data),
            Err(e) => self
                .details
                .push_str(&format!("\nCould not archive this output. {e}")),
        }
    }

    pub(super) fn load_result(&self, dir: Option<&Path>) -> Result<Saved, String> {
        let bytes;
        let data = if let Some(data) = &self.data {
            data.as_ref()
        } else {
            let file = self.file.as_deref().ok_or(
                "This result has no saved plot. Earlier versions recorded summaries only.",
            )?;
            if !result_file(file) {
                return Err("Invalid result file name.".into());
            }
            bytes = fs::read(dir.ok_or("Result folder unavailable.")?.join(file))
                .map_err(|e| format!("Could not read the saved result. {e}"))?;
            &bytes
        };
        serde_json::from_reader(io::BufReader::new(GzDecoder::new(data)))
            .map_err(|e| format!("Could not decode the saved result. {e}"))
    }
}

impl Book {
    pub(super) fn delete_plan(&mut self, index: usize) -> Result<(), String> {
        let plan = self.plans.remove(index);
        if let Err(err) = self.save() {
            self.plans.insert(index, plan);
            return Err(err);
        }
        Ok(())
    }

    pub(super) fn delete_result(&mut self, index: usize) -> Result<Option<String>, String> {
        let record = self.history.remove(index);
        if let Err(err) = self.save() {
            self.history.insert(index, record);
            return Err(err);
        }
        // Only retire plots after the index is durable. Keep files referenced
        // by another record, including copies from older benchmark folders.
        let Some(dir) = self.output_dir() else {
            return Ok(None);
        };
        let retained: std::collections::HashSet<_> = self
            .history
            .iter()
            .flat_map(|r| &r.steps)
            .filter_map(|s| s.file.as_deref())
            .collect();
        let mut errors = Vec::new();
        for name in record.steps.iter().filter_map(|s| s.file.as_deref()) {
            if !result_file(name) || retained.contains(name) {
                continue;
            }
            if let Err(e) = fs::remove_file(dir.join(name)) {
                if e.kind() != io::ErrorKind::NotFound {
                    errors.push(format!("Could not delete plot {name}. {e}"));
                }
            }
        }
        Ok((!errors.is_empty()).then(|| errors.join("\n")))
    }

    pub(super) fn output_dir(&self) -> Option<PathBuf> {
        self.path
            .as_ref()?
            .parent()
            .map(|p| p.join("benchmark_results"))
    }
    pub(super) fn archive(&self, step: &mut Step) {
        let (Some(data), Some(dir)) = (&step.data, self.output_dir()) else {
            return;
        };
        let file = format!("{}.json.gz", crate::antenna::store::new_id("result"));
        let path = dir.join(&file);
        let save = || -> io::Result<()> {
            fs::create_dir_all(&dir)?;
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            if let Err(e) = f.write_all(data) {
                let _ = fs::remove_file(&path);
                return Err(e);
            }
            Ok(())
        };
        match save() {
            Ok(()) => {
                step.file = Some(file);
                step.data = None;
            }
            Err(e) => step.details.push_str(&format!(
                "\nPlot available in memory only. Could not save it. {e}"
            )),
        }
    }
}

#[derive(Default)]
pub(super) struct Viewer {
    row: Option<egui::Id>,
    preview: Option<Result<Preview, String>>,
}

enum Preview {
    Map(Box<map::MapPreview>),
    Slice(Box<SlicePreview>),
}

impl Viewer {
    pub(super) fn open(&self, id: egui::Id) -> bool {
        self.row == Some(id)
    }
    pub(super) fn toggle(&mut self, id: egui::Id) {
        self.row = (!self.open(id)).then_some(id);
        self.preview = None;
    }
    pub(super) fn show(&mut self, ui: &mut Ui, step: &Step, dir: Option<&Path>) {
        if step.failed || step.cancelled {
            return;
        }
        let preview = self.preview.get_or_insert_with(|| {
            let method = Method::ALL
                .into_iter()
                .find(|m| format!("{m:?}") == step.method)
                .or_else(|| {
                    step.python
                        .as_ref()
                        .map(|r| Method::External(r.key, r.split))
                })
                .ok_or("Unknown raytracer.")?;
            step.load_result(dir)?.preview(method)
        });
        match preview {
            Ok(Preview::Map(map)) => map.show(ui),
            Ok(Preview::Slice(slice)) => slice.show(ui),
            Err(e) => {
                ui.weak(e.as_str());
            }
        }
    }
}

struct SlicePreview {
    layers: Vec<Layer>,
    selected: usize,
    section: Section,
    transform: crate::slice::SliceTransform,
    colors: ColorBy,
}

impl SlicePreview {
    fn show(&mut self, ui: &mut Ui) {
        if self.layers.len() > 1 {
            egui::ComboBox::from_label(tr("Frequency"))
                .selected_text(&self.layers[self.selected].name)
                .show_ui(ui, |ui| {
                    for (index, layer) in self.layers.iter().enumerate() {
                        ui.dropdown_value(&mut self.selected, index, &layer.name);
                    }
                });
        }
        let layer = &self.layers[self.selected];
        if let Some(report) = &layer.report {
            ui.strong(crate::i18n::msg(
                "Best path at {0} MHz",
                &[&report.best().mhz],
            ));
            egui::ScrollArea::both()
                .id_salt("frequencies")
                .max_height(185.)
                .show(ui, |ui| {
                    egui::Grid::new("links").striped(true).show(ui, |ui| {
                        for h in ["MHz", "SNR (dB)", "Likelihood", "Min power (W)", "Status"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for (i, s) in report.samples.iter().enumerate() {
                            if i == report.best_index {
                                ui.strong(format!("{} ★", s.mhz));
                            } else {
                                ui.label(s.mhz.to_string());
                            }
                            match &s.link {
                                Ok(l) => {
                                    ui.label(format!("{:+.1}", l.snr_db));
                                    ui.label(format!("{:.1}%", 100. * l.reliability));
                                    ui.label(l.min_w.map_or("—".into(), |w| w.to_string()));
                                    ui.label(if l.min_w.is_some() {
                                        tr("Meets target")
                                    } else {
                                        tr("Below target")
                                    });
                                }
                                Err(e) => {
                                    ui.label("—");
                                    ui.label("—");
                                    ui.label("—");
                                    ui.label(tr("No path")).on_hover_text(e);
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr("Color rays by"));
            egui::ComboBox::from_id_salt("history_colors")
                .selected_text(tr(self.colors.label()))
                .show_ui(ui, |ui| {
                    for c in ColorBy::ALL {
                        ui.dropdown_value(&mut self.colors, c, tr(c.label()));
                    }
                });
            ui.label(crate::i18n::msg(
                "{0} km · {1}° bearing",
                &[
                    &format_args!("{:.1}", self.section.max_km),
                    &format_args!("{:.1}", self.section.az_deg),
                ],
            ));
        });
        let size = egui::vec2(
            ui.available_width(),
            (ui.available_width() * 0.5).clamp(300., 475.),
        );
        let (area, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let traces = [layer];
        let half = crate::slice::cross_track_extent(&traces);
        if let Some(at) = response.hover_pos() {
            let zoom = ui.input_mut(|i| {
                let scroll = std::mem::take(&mut i.smooth_scroll_delta.y);
                (scroll * 0.0025).exp() * i.zoom_delta()
            });
            if zoom != 1. {
                self.transform.zoom_about(zoom, at, area.center());
            }
        }
        self.transform.interact(&response, half.is_some());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 4., egui::Color32::from_rgb(14, 18, 26));
        let mut hover = crate::slice::Hover::new(response.hover_pos());
        crate::slice::draw(
            &painter,
            area,
            &crate::slice::trace_axes(self.section),
            true,
            &Default::default(),
            &mut hover,
            None,
            &[],
            &[],
            &traces,
            self.colors,
            None,
            None,
            self.transform,
            None,
        );
        hover.show(response);
        self.transform.controls(ui, area, false, half);
    }
}
