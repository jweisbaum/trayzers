//! Read-only metadata from a completed run. Never reopen a live setup to
//! describe a result: the stations, source and defaults may all have changed.
use super::{FrequencyPlan, Method, Options, Run, RunMode};
use crate::i18n::tr;
use egui::Ui;

/// Reserve the actions first, so a long name can't push them onto another line.
pub(super) fn header(
    ui: &mut Ui,
    can_remove: bool,
    remove_hint: &str,
    title: impl FnOnce(&mut Ui),
) -> (bool, bool) {
    let id = ui.make_persistent_id("result_details");
    let mut open = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    crate::app::action_row(ui, |ui| {
        let remove = ui
            .add_enabled(can_remove, egui::Button::new("×").small())
            .on_hover_text(remove_hint)
            .clicked();
        let (_, icon) = ui.allocate_exact_size(
            egui::Vec2::splat(ui.spacing().icon_width),
            egui::Sense::click(),
        );
        if ui.small_button(tr("Details")).clicked() || icon.clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        egui::collapsing_header::paint_default_icon(ui, if open { 1. } else { 0. }, &icon);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            title(ui);
        });
        (open, remove)
    })
}

pub(super) fn body(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    // Clear the swatch or ensemble checkbox that precedes the run title.
    ui.spacing_mut().indent = ui
        .spacing()
        .indent
        .max(ui.spacing().icon_width + ui.spacing().item_spacing.x);
    ui.indent("run_details", contents);
}

pub(super) fn lines(ui: &mut Ui, text: &str) {
    for line in text.lines() {
        ui.add(egui::Label::new(egui::RichText::new(line).small()).truncate());
    }
}

pub(super) fn field(ui: &mut Ui, label: &str, value: impl std::fmt::Display) {
    lines(ui, &format!("{} · {value}", tr(label)));
}

pub(super) fn flag(ui: &mut Ui, label: &str, enabled: bool) {
    field(ui, label, tr(if enabled { "On" } else { "Off" }));
}

#[derive(Clone, Copy, Default)]
pub(super) struct Totals {
    pub rays: usize,
    pub segments: usize,
    pub rasters: usize,
    pub bytes: u64,
}

pub(super) fn summary(
    ui: &mut Ui,
    volume: bool,
    elapsed: Option<std::time::Duration>,
    count: impl FnOnce() -> Totals,
) {
    // Keep large trajectory indexes off the frame loop. Run IDs are stable within a session.
    let id = ui.make_persistent_id("trace_totals");
    let totals = ui.data(|d| d.get_temp::<Totals>(id)).unwrap_or_else(|| {
        let totals = count();
        ui.data_mut(|d| d.insert_temp(id, totals));
        totals
    });
    let dim = if volume { "3D" } else { "2D" };
    ui.strong(format!("{dim} · {} · {}", tr("Rays"), totals.rays));
    field(
        ui,
        "Duration",
        elapsed
            .map(crate::job_log::duration)
            .unwrap_or_else(|| tr("Not recorded").to_owned()),
    );
    field(ui, "Ray segments", totals.segments);
    if totals.rasters > 0 {
        field(ui, "Rasters", totals.rasters);
    }
    let mut size = totals.bytes as f64;
    let mut unit = "B";
    for u in ["KiB", "MiB", "GiB", "TiB"] {
        if size < 1024. {
            break;
        }
        size /= 1024.;
        unit = u;
    }
    field(ui, "Sample data", format_args!("{size:.1} {unit}"));
}

pub(super) fn options(ui: &mut Ui, o: &Options, map: bool, refine: bool) {
    let homing = o.is_homing();
    let search = homing || refine;
    let mode = if homing { "Homing" } else { "Ray Fan" };
    field(ui, "Mode", tr(mode));
    if !homing {
        field(
            ui,
            "Azimuth Range",
            tr(if map {
                super::FULL_AZIMUTH_LABEL
            } else {
                "Restrict to Station B Azimuth"
            }),
        );
    }
    field(ui, "Great-Circle Restrictions", tr(o.route_label()));
    field(
        ui,
        "Raytracer",
        o.methods()
            .iter()
            .copied()
            .map(|m| o.result_method(m))
            .collect::<Vec<_>>()
            .join(", "),
    );
    field(ui, "Electron density", o.density_name());
    field(ui, "Ground conductivity source", tr(o.soil.label()));
    let r = &o.ranges;
    match &o.plan {
        FrequencyPlan::List(hz) => {
            field(ui, "Frequency Mode", tr("List"));
            field(
                ui,
                "Frequencies (MHz)",
                hz.iter()
                    .map(|h| (f64::from(*h) / 1e6).to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        FrequencyPlan::Single if o.mode() != RunMode::Ranges => {
            field(ui, "Frequency Mode", tr("Single Frequency"));
            field(ui, "Operating frequency", format_args!("{} MHz", o.mhz));
        }
        _ => {
            field(ui, "Frequency Mode", tr("Range"));
            field(
                ui,
                "Frequency",
                format_args!("{}–{} MHz", r.start_mhz, r.stop_mhz),
            );
            field(ui, "Frequency step", format_args!("{} MHz", r.step_mhz));
        }
    }
    let scanning = !map && o.mode() == RunMode::Ranges;
    if scanning {
        field(ui, "Power limit", format_args!("{} W", r.max_w));
    } else {
        field(ui, "Transmit power", format_args!("{} W", o.power_w));
    }
    field(ui, "Max hops", o.max_hops);
    let (lo, hi, step) = if homing {
        (o.search_min_deg, o.search_max_deg, o.search_step_deg)
    } else {
        (o.min_deg, o.max_deg, o.step_deg)
    };
    field(ui, "Elevation", format_args!("{lo}°–{hi}°"));
    field(ui, "Elevation increment", format_args!("{step}°"));
    if !map && !homing && o.volume() && o.fan_azimuths.half_deg > 0. {
        field(
            ui,
            "Azimuth range",
            format_args!("±{}°", o.fan_azimuths.half_deg),
        );
        field(
            ui,
            "Azimuth step",
            format_args!("{}°", o.fan_azimuths.step_deg),
        );
    }
    if o.methods().contains(&Method::J) {
        field(ui, "Averaging width", format_args!("{} km", o.width_km));
    }
    if map || scanning || o.methods().contains(&Method::J) {
        field(ui, "Bandwidth", format_args!("{} Hz", o.bandwidth_hz));
    }
    if map || scanning {
        field(ui, "Target reliability", format_args!("{}%", r.target_pct));
        field(ui, "Required SNR", format_args!("{} dB", r.required_snr_db));
    }
    if o.volume() {
        field(
            ui,
            "Cross-track threshold",
            format_args!("{} km", o.threshold_km()),
        );
        if search {
            let route = &o.off_gc;
            field(ui, "Maximum span", format_args!("{}°", route.max_span_deg));
            if o.ensemble || o.method != Method::F {
                field(
                    ui,
                    "Initial span",
                    format_args!("{}°", route.initial_span_deg),
                );
                field(ui, "Azimuth step", format_args!("{}°", route.az_step_deg));
                flag(ui, "Refine bearings", route.adaptive);
            }
        }
    }
    field(ui, "Step size", format_args!("{} km", o.step_km));
    field(ui, "Solver tolerance", format_args!("{:e}", o.tolerance));
    if search {
        if o.ensemble || o.method != Method::J {
            field(ui, "Target tolerance", format_args!("{} km", o.miss_km));
        }
        if refine {
            field(
                ui,
                "Search interval",
                format_args!("{}°", o.search_step_deg),
            );
        }
        field(
            ui,
            if map { "Seeds per arc" } else { "Search seeds" },
            o.max_seeds,
        );
    }
    if o.methods().contains(&Method::I) {
        field(ui, "Max legs per launch", o.max_legs);
        field(
            ui,
            "Branch power floor",
            format_args!("{:e}", o.branch_floor),
        );
    }
    flag(ui, "Use terrain horizons", o.terrain);
}

impl Run {
    pub(super) fn details(&self, ui: &mut Ui) {
        summary(ui, self.options.volume(), self.elapsed, || {
            let mut totals = Totals::default();
            for ray in self.layers.iter().flat_map(|l| &l.rays) {
                totals.rays += usize::from(ray.metrics.hop <= 1);
                totals.segments += 1;
                totals.bytes += std::mem::size_of_val(ray.points.as_slice()) as u64;
                if let Some(samples) = &ray.ionosphere {
                    totals.bytes += samples.data_bytes() as u64;
                }
            }
            totals
        });
        let arc = if self.section.long() {
            "Long Path"
        } else {
            "Short Path"
        };
        field(ui, "Path Options", tr(arc));
        let p = self.section.center;
        field(
            ui,
            "Station A",
            format_args!("{:.4}°, {:.4}°", p.lat, p.lon),
        );
        let section = if self.from_b {
            self.section.reversed()
        } else {
            self.section
        };
        ui.small(format!(
            "{} · {:.2}° · {:.1} km",
            if self.from_b { "B → A" } else { "A → B" },
            section.az_deg,
            section.max_km
        ));
        options(ui, &self.options, false, false);
        if self.layers.len() == 1 {
            lines(ui, &self.layers[0].details);
        } else {
            for layer in &self.layers {
                ui.push_id(layer.id, |ui| {
                    egui::CollapsingHeader::new(&layer.name)
                        .wrap_mode(egui::TextWrapMode::Truncate)
                        .show(ui, |ui| lines(ui, &layer.details))
                        .header_response
                        .on_hover_text(&layer.name);
                });
            }
        }
    }
}
