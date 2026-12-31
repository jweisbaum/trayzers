//! Benchmark map outputs and compatibility with older saved setups.
use crate::dropdown::DropdownUi;
use super::*;
use crate::i18n::tr;
use crate::raytraces::benchmark::{Plan, Step};

impl Plan {
    pub(in crate::raytraces) fn map_settings(&self, method: Method, sweep: bool) -> Settings {
        let (map, range) = self.coverage(sweep);
        let mut settings = Settings::default();
        let mut o = map.launch.options(method, &self.model, self.terrain);
        o.miss_km = settings.options.miss_km;
        o.max_seeds = settings.options.max_seeds;
        if let Some(r) = range {
            o.ranges = r.clone();
        }
        settings.options = o;
        settings.geometry = Geometry::Volume;
        settings.off_gc.policy = map.route.policy();
        settings.off_gc.threshold_km = map.threshold_km;
        settings.long_path = false;
        settings.launch_bearings = map.bearings;
        // Keep the same receiver grid even for methods with no fan.
        settings.auto_grid = false;
        settings.columns = map.columns;
        settings.ranges = map.rows;
        settings.sweep = if sweep { Sweep::Custom } else { Sweep::Off };
        // A custom benchmark contains exactly the requested samples.
        settings.best_frequency = sweep;
        settings
    }

    pub(in crate::raytraces) fn validate_map(&self, sweep: bool) -> Result<(), String> {
        let map = self.coverage(sweep).0;
        let settings = self.map_settings(Method::A, sweep);
        settings.grid(map.radius)?;
        if map.columns > 360 || map.rows > 240 {
            return Err("Choose up to 360 columns and 240 ranges.".into());
        }
        settings.frequencies()?;
        Ok(())
    }

    pub(in crate::raytraces) fn map_panel(
        &self,
        method: Method,
        sweep: bool,
        profile: Profile,
    ) -> State {
        let mut state = State::default();
        state.editor = Some(Editor {
            settings: self.map_settings(method, sweep),
            replace: None,
        });
        state.profile = profile;
        state
    }
}

impl State {
    pub(in crate::raytraces) fn profiled(profile: Profile) -> Self {
        let mut state = Self::default();
        state.profile = profile;
        state
    }

    pub(in crate::raytraces) fn submit(&mut self) {
        self.queued_submit = true;
    }

    pub(in crate::raytraces) fn cancel(&self) {
        if let Some(job) = &self.job {
            job.ctl.cancel();
        }
    }

    pub(in crate::raytraces) fn report(&self, step: &mut Step) {
        let Some(run) = self.runs.first() else {
            step.failed = true;
            step.result = "Failed".into();
            step.details = self
                .error
                .clone()
                .unwrap_or_else(|| "Raytrace editor could not submit these inputs.".into());
            return;
        };
        let rasters = &run.methods[0].1;
        let cells = run.settings.columns * run.settings.ranges;
        let covered = rasters
            .iter()
            .find(|r| r.metric == Metric::Snr)
            .map_or(0, |r| r.values.iter().filter(|v| v.is_finite()).count());
        step.result = format!("{covered}/{cells} cells · {} rasters", rasters.len());
        step.details = format!(
            "{}\n{}\n{}",
            run.caption,
            step.result,
            run.warnings.join("\n")
        );
    }
}

// JSON represents absent raster cells as null. Restore the viewer's NaN sentinel.
pub(super) fn values<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
    use serde::Deserialize;
    Ok(Vec::<Option<f32>>::deserialize(d)?
        .into_iter()
        .map(|v| v.unwrap_or(f32::NAN))
        .collect())
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::raytraces) struct MapResult {
    center: [f64; 2],
    radius: f64,
    columns: usize,
    rows: usize,
    caption: String,
    rasters: Vec<Raster>,
}

impl State {
    pub(in crate::raytraces) fn take_result(&mut self) -> Option<MapResult> {
        let mut run = self.runs.pop()?;
        Some(MapResult {
            center: [run.center.lat, run.center.lon],
            radius: run.radius_deg,
            columns: run.settings.columns,
            rows: run.settings.ranges,
            caption: run.caption,
            rasters: run.methods.pop()?.1,
        })
    }
}

pub(in crate::raytraces) struct MapPreview {
    state: State,
    base: Option<egui::TextureHandle>,
    rings: bool,
}

impl MapResult {
    pub(in crate::raytraces) fn preview(self, method: Method) -> Result<MapPreview, String> {
        if !(4..=720).contains(&self.columns)
            || !(1..=240).contains(&self.rows)
            || !(0.01..=180.).contains(&self.radius)
            || self.rasters.is_empty()
            || self
                .rasters
                .iter()
                .any(|r| r.values.len() != self.columns * self.rows)
        {
            return Err("Invalid saved raster dimensions.".into());
        }
        let settings = Settings {
            columns: self.columns,
            ranges: self.rows,
            ..Default::default()
        };
        let index = self
            .rasters
            .iter()
            .position(|r| r.metric == Metric::Snr && r.has_data())
            .or_else(|| {
                self.rasters
                    .iter()
                    .position(|r| r.metric == Metric::Failure)
            })
            .unwrap_or(0);
        let run = Maps {
            elapsed: None,
            valid: None,
            method_ids: Vec::new(),
            path_samples: None,
            paths: vec![],
            id: 1,
            center: LatLon::new(self.center[0], self.center[1]),
            radius_deg: self.radius,
            settings,
            caption: self.caption,
            methods: vec![(method, self.rasters)],
            warnings: vec![],
        };
        let mut state = State::default();
        state.runs.push(run);
        state.current = Some((1, 0, index));
        Ok(MapPreview {
            state,
            base: None,
            rings: false,
        })
    }
}

impl MapPreview {
    pub(in crate::raytraces) fn show(&mut self, ui: &mut egui::Ui) {
        let state = &mut self.state;
        let run = &state.runs[0];
        let (center, radius) = (run.center, run.radius_deg);
        let rasters = &run.methods[0].1;
        let mut choice = state.current.unwrap().2;
        let sweep = rasters.iter().any(|r| r.carrier_hz.is_some());
        let label = |r: &Raster| {
            let name = tr(r.metric.label());
            match r.carrier_hz {
                Some(hz) => format!("{name} · {} MHz", f64::from(hz) / 1e6),
                None if sweep => format!("{name} · {}", tr("Sweep")),
                None => name.into(),
            }
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr("Raster layer"));
            egui::ComboBox::from_id_salt("saved_raster")
                .width(238.)
                .height(360.)
                .selected_text(label(&rasters[choice]))
                .show_ui(ui, |ui| {
                    for (i, r) in rasters.iter().enumerate() {
                        let name = if r.has_data() {
                            label(r)
                        } else {
                            format!("{} · empty", label(r))
                        };
                        ui.dropdown_value(&mut choice, i, name)
                            .on_hover_text(&r.note);
                    }
                });
            ui.checkbox(&mut self.rings, tr("Distance rings"));
        });
        if state.current != Some((1, 0, choice)) {
            state.current = Some((1, 0, choice));
            state.texture = None;
        }
        ui.small(&rasters[choice].note);
        let size = egui::vec2(ui.available_width(), ui.available_width().clamp(300., 490.));
        let (area, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter_at(area);
        let ink = egui::Color32::from_rgb(14, 20, 30);
        painter.rect_filled(area, 4., ink);
        let view = MapView {
            proj: crate::geo::AzEq::new(center),
            center_px: area.center(),
            radius_px: area.height().min(area.width()) * 0.45,
            max_c: radius.to_radians(),
            viewport: None,
            rim_label_offset: 0.,
            top_az_deg: 0.,
            alt: None,
        };
        let base = self.base.get_or_insert_with(|| {
            let mask = crate::raster::LandMask::embedded();
            let image = egui::ColorImage::new(
                [512, 512],
                (0..512 * 512)
                    .map(|idx| {
                        let x = (idx % 512) as f64 - 255.5;
                        let y = 255.5 - (idx / 512) as f64;
                        if x * x + y * y > 256. * 256. {
                            return ink;
                        }
                        let k = view.max_c / 256.;
                        if view
                            .proj
                            .inverse(x * k, y * k)
                            .is_some_and(|p| mask.is_land(p.lat as f32, p.lon as f32))
                        {
                            egui::Color32::from_rgb(88, 103, 101)
                        } else {
                            egui::Color32::from_rgb(24, 49, 74)
                        }
                    })
                    .collect(),
            );
            ui.ctx()
                .load_texture("benchmark_basemap", image, egui::TextureOptions::LINEAR)
        });
        let disc = Rect::from_center_size(area.center(), egui::Vec2::splat(2. * view.radius_px));
        painter.image(
            base.id(),
            disc,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        state.draw(ui.ctx(), &painter, &view, center, true, false);
        if self.rings {
            crate::layers::draw_distance_rings(
                &painter,
                &view,
                &Default::default(),
                &mut Default::default(),
            );
        }
        painter.circle_stroke(
            view.center_px,
            view.radius_px,
            egui::Stroke::new(1., egui::Color32::GRAY),
        );
        painter.circle_filled(view.center_px, 3., egui::Color32::WHITE);
        state.legend(&painter, area, &Default::default(), center, true);
        if let Some(point) = response.hover_pos().and_then(|p| view.unproject(p)) {
            state.hover(&response, point, center, true);
        }
        ui.small(crate::i18n::msg(
            "North up · Station A at center · {0}° radius · Hover for cell values",
            &[&format_args!("{:.1}", radius)],
        ));
    }
}
