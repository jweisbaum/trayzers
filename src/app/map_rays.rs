//! A map overlay independent of the current raster, station pair and slice visibility.
use super::{
    find::{self, Reveal},
    layer_picker::{self, Item, Search},
};
use crate::{
    geo::LatLon,
    i18n::{msg, tr},
    layers::{self, MapView},
    raytraces::{
        self,
        map::{
            self,
            paths::{MapPaths, PathId},
        },
        ColorBy, LayerId, Ray, RayMetrics, RayScale, Section,
    },
};
use egui::{Color32, Context, Painter, Ui};
use hf_raytracers::{Geo, Mode};
use std::{sync::Arc, thread::JoinHandle, time::Duration};

mod drawing;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    Slice(LayerId),
    Map(PathId),
}
impl Key {
    fn map(m: &MapPaths) -> Self {
        Self::Map(m.id())
    }
}

fn item(
    key: Key,
    dim: &str,
    run: u64,
    solver: String,
    mhz: f64,
    at: LatLon,
    utc: Option<i64>,
    info: &str,
) -> Item<Key> {
    let when = utc
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| t.format(" · %Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default();
    let location = format!("{:.4}°, {:.4}°", at.lat, at.lon);
    let freq = layers::fmt_deg(mhz);
    let label = format!(
        "{} #{run} · {freq} MHz · {solver}",
        crate::i18n::logical(dim)
    );
    let mut row = Item::layer(
        key,
        dim,
        &solver,
        "MHz",
        format!("{info} · {location}{when}"),
    )
    .aliases(
        "raytrace",
        "rays raytrace",
        &format!("map rays {label} {}", tr("Rays")),
    );
    row.label = crate::i18n::display(&label);
    row
}

fn catalogue(slices: &raytraces::State, maps: &map::State) -> Vec<Item<Key>> {
    let mut rows = vec![];
    for (s, layer, mhz, volume) in slices.graph_layers() {
        if !layer.rays.iter().any(|r| r.points.len() >= 2) {
            continue;
        }
        let direction = if layer.from_b { "B → A" } else { "A → B" };
        let info = format!(
            "{} · {direction} · {:.1}° · {:.0} km",
            layer.name, s.az_deg, s.max_km
        );
        rows.push(item(
            Key::Slice(layer.id),
            if volume { "3D slice" } else { "2D" },
            layer.id.run(),
            layer.id.method_name(),
            mhz,
            s.center,
            layer.utc,
            &info,
        ));
    }
    for map in maps.graph_paths() {
        if map.archive.legs().iter().any(|l| l.count >= 2) {
            rows.push(item(
                Key::map(&map),
                map.dimension(),
                map.run,
                map.solver(),
                map.archive.mhz,
                map.center,
                Some(map.utc),
                tr("Map"),
            ));
        }
    }
    rows
}

struct Track {
    points: Vec<LatLon>,
    metrics: RayMetrics,
    mode: Mode,
}

enum Input {
    Slice(Section, bool, Vec<Ray>),
    Map(MapPaths),
}

impl Input {
    fn get(key: Key, slices: &raytraces::State, maps: &map::State) -> Option<Self> {
        match key {
            Key::Slice(id) => slices
                .graph_layers()
                .find(|(_, l, _, _)| l.id == id)
                .map(|(s, l, _, _)| Self::Slice(s, l.from_b, l.rays.clone())),
            Key::Map(..) => maps
                .graph_paths()
                .find(|m| Key::map(m) == key)
                .map(Self::Map),
        }
    }

    // Read the original paths on a worker. Keep the ground footprint of every
    // leg, including exits and paths outside the original raster's radius.
    fn tracks(self) -> Result<Vec<Track>, String> {
        let mut tracks = Vec::new();
        match self {
            Self::Slice(section, from_b, rays) => {
                for ray in rays {
                    if ray.points.len() >= 2 {
                        let points = ray
                            .points
                            .iter()
                            .map(|p| section.location(p, from_b))
                            .collect();
                        tracks.push(Track {
                            points,
                            metrics: ray.metrics,
                            mode: ray.mode,
                        });
                    }
                }
            }
            Self::Map(map) => {
                let mut reader = map.archive.reader().map_err(|e| e.to_string())?;
                let legs = map.archive.legs();
                let stride = legs
                    .iter()
                    .map(|l| l.count)
                    .sum::<usize>()
                    .div_ceil(400_000)
                    .max(1);
                for l in legs.iter().filter(|l| l.count >= 2) {
                    let mut points = Vec::with_capacity(l.count.div_ceil(stride) + 2);
                    let mut last = None;
                    reader
                        .points(l, |i, p| {
                            // Limit the distance between retained points as well as
                            // keeping the ends and peak, so long arcs cannot fold.
                            if i % stride == 0
                                || i == l.peak
                                || i + 1 == l.count
                                || last.is_some_and(|q: hf_raytracers::Vec3| (p - q).norm() > 350.)
                            {
                                let g = Geo::from_ecef(p);
                                points.push(LatLon::new(g.lat, g.lon));
                                last = Some(p);
                            }
                        })
                        .map_err(|e| e.to_string())?;
                    tracks.push(Track {
                        points,
                        metrics: l.metrics,
                        mode: l.mode,
                    });
                }
            }
        }
        // Short returns on the same bearing stay visible over longer ones.
        tracks.sort_by(|a, b| {
            b.metrics
                .surface_km
                .unwrap_or(f64::INFINITY)
                .total_cmp(&a.metrics.surface_km.unwrap_or(f64::INFINITY))
        });
        Ok(tracks)
    }
}

struct Active {
    key: Key,
    tint: Color32,
    tracks: Option<Arc<Vec<Track>>>,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    by: ColorBy,
    mode: bool,
    width: f32,
    transparency: u8,
    landings: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            by: ColorBy::Layer,
            mode: false,
            width: 1.4,
            transparency: 15,
            landings: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Overlay {
    rows: Vec<Item<Key>>,
    revision: (u64, u64),
    language: &'static str,
    search: Search,
    active: Vec<Active>,
    style: Style,
    scale: Option<RayScale>,
    loading: Option<(Key, JoinHandle<Result<Vec<Track>, String>>)>,
    views: [drawing::Cache; 2],
}

impl Overlay {
    pub(super) fn searchable(&self) -> impl Iterator<Item = Item<find::Target>> + '_ {
        self.rows
            .iter()
            .cloned()
            .map(|i| i.map_key(find::Target::Ray))
    }

    fn invalidate(&mut self) {
        for view in &mut self.views {
            view.invalidate();
        }
        self.scale = Some(
            self.style.by.scale(
                self.active
                    .iter()
                    .filter_map(|a| a.tracks.as_ref())
                    .flat_map(|tracks| tracks.iter().map(|t| &t.metrics)),
            ),
        );
    }

    fn toggle(&mut self, key: Key) {
        if let Some(i) = self.active.iter().position(|a| a.key == key) {
            self.active.remove(i);
        } else {
            const PALETTE: [Color32; 6] = [
                Color32::from_rgb(255, 204, 74),
                Color32::from_rgb(64, 221, 255),
                Color32::from_rgb(255, 112, 166),
                Color32::from_rgb(101, 238, 157),
                Color32::from_rgb(194, 157, 255),
                Color32::from_rgb(255, 137, 76),
            ];
            let tint = PALETTE
                .iter()
                .copied()
                .find(|c| self.active.iter().all(|a| a.tint != *c))
                .unwrap_or(PALETTE[self.active.len() % PALETTE.len()]);
            self.active.push(Active {
                key,
                tint,
                tracks: None,
                error: None,
            });
        }
        self.invalidate();
    }

    pub(super) fn poll(&mut self, ctx: &Context, slices: &raytraces::State, maps: &map::State) {
        let revision = (slices.revision, maps.revision());
        if self.revision != revision || self.language != tr("Rays") {
            self.language = tr("Rays");
            self.rows = catalogue(slices, maps);
            self.active
                .retain(|a| self.rows.iter().any(|row| row.key == a.key));
            let changed = |key| match key {
                Key::Slice(_) => self.revision.0 != revision.0,
                Key::Map(..) => self.revision.1 != revision.1,
            };
            for a in &mut self.active {
                if changed(a.key) {
                    a.tracks = None;
                    a.error = None;
                }
            }
            if self.loading.as_ref().is_some_and(|(key, _)| changed(*key)) {
                self.loading = None;
            }
            self.revision = revision;
            self.invalidate();
        }
        if self
            .loading
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
        {
            let (key, job) = self.loading.take().unwrap();
            let result = job
                .join()
                .unwrap_or_else(|_| Err("Could not load ray paths.".into()));
            if let Some(a) = self.active.iter_mut().find(|a| a.key == key) {
                match result {
                    Ok(tracks) => a.tracks = Some(Arc::new(tracks)),
                    Err(e) => a.error = Some(e),
                }
                self.invalidate();
            }
        }
        if self.loading.is_none() {
            if let Some(a) = self
                .active
                .iter_mut()
                .find(|a| a.tracks.is_none() && a.error.is_none())
            {
                if let Some(input) = Input::get(a.key, slices, maps) {
                    let label = self
                        .rows
                        .iter()
                        .find(|r| r.key == a.key)
                        .map_or("Rays", |r| &r.label)
                        .to_owned();
                    match std::thread::Builder::new()
                        .name("map-rays".into())
                        .spawn(move || {
                            crate::job_log::run(format!("Map rays · {label}"), || input.tracks())
                        }) {
                        Ok(job) => self.loading = Some((a.key, job)),
                        Err(e) => a.error = Some(e.to_string()),
                    }
                }
            }
        }
        if self.loading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    pub(super) fn ui(&mut self, ui: &mut Ui, open: bool) {
        if self.rows.is_empty() {
            find::group_header("Rays", false)
                .id_salt("no_ray_paths")
                .enabled(false)
                .show(ui, |_| {})
                .header_response
                .on_disabled_hover_text(tr("No completed raytraces with paths"))
                .reveal("Rays");
            return;
        }
        find::group(ui, "Rays", false, open, |ui| self.controls(ui));
    }

    fn controls(&mut self, ui: &mut Ui) {
        let caption = if self.active.is_empty() {
            tr("Select raytraces").to_owned()
        } else {
            msg("Enabled ({0})", &[&self.active.len()])
        };
        let mut change = None;
        let button = layer_picker::dropdown(ui, "map_ray_layers", caption, |ui, popup| {
            let (rows, results) = popup.search(
                ui,
                &mut self.search,
                &self.rows,
                "Search layers or choose a field",
            );
            results.show(
                ui,
                &mut self.search,
                rows,
                "No matching layers",
                |ui, item, selection| {
                    let mut checked = self.active.iter().any(|a| a.key == item.key);
                    let row = ui.checkbox(&mut checked, &item.label);
                    find::ray_row(&row, item.key);
                    if row.changed() || selection.activate {
                        change = Some(item.key);
                    }
                    let row = if selection.highlighted == Some(true) {
                        row.highlight()
                    } else {
                        row
                    };
                    row.on_hover_text(&item.hint)
                },
            );
        });
        find::picker_button(find::Picker::Rays, &button);
        if let Some(key) = change.take() {
            self.toggle(key);
        }
        if self.active.is_empty() {
            return;
        }
        let mut repaint = false;
        for a in &mut self.active {
            let Some(item) = self.rows.iter().find(|i| i.key == a.key) else {
                continue;
            };
            ui.push_id(&item.label, |ui| {
                ui.horizontal_top(|ui| {
                    if super::close_button(ui, &format!("Remove {}", item.label)) {
                        change = Some(a.key);
                    }
                    if self.style.by == ColorBy::Layer && !self.style.mode {
                        repaint |= ui.color_edit_button_srgba(&mut a.tint).changed();
                    }
                    if a.tracks.is_none() && a.error.is_none() {
                        ui.spinner();
                    }
                    ui.label(&item.label).on_hover_text(&item.hint);
                });
                if let Some(e) = &a.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        }
        if let Some(key) = change {
            self.toggle(key);
            if self.active.is_empty() {
                return;
            }
        }
        let old = self.style;
        egui::CollapsingHeader::new(tr("Ray options"))
            .id_salt("map_ray_options")
            .default_open(true)
            .show(ui, |ui| {
                self.options(ui);
            });
        // Width and opacity are uniforms. Dragging either slider must not
        // prepare or upload the paths again.
        if self.style.by != old.by
            || self.style.mode != old.mode
            || self.style.landings != old.landings
            || repaint
        {
            self.invalidate();
        }
        if self.loading.is_none()
            && self
                .active
                .iter()
                .any(|a| a.tracks.is_none() && a.error.is_none())
        {
            ui.ctx().request_repaint();
        }
    }

    fn options(&mut self, ui: &mut Ui) {
        let style = &mut self.style;
        ui.horizontal(|ui| {
            ui.label(tr("Color rays by"));
            let selected = if style.mode {
                "Polarization mode"
            } else {
                style.by.label()
            };
            egui::ComboBox::from_id_salt("map_ray_color")
                .width(ui.available_width().min(190.))
                .truncate()
                .selected_text(tr(selected))
                .show_ui(ui, |ui| {
                    for by in ColorBy::ALL {
                        let available = by == ColorBy::Layer
                            || self.active.iter().any(|a| {
                                a.tracks.as_ref().is_none_or(|tracks| {
                                    tracks.iter().any(|t| by.value(&t.metrics).is_some())
                                })
                            });
                        if ui
                            .add_enabled(
                                available,
                                egui::Button::selectable(
                                    !style.mode && by == style.by,
                                    tr(by.label()),
                                ),
                            )
                            .on_hover_text(tr(by.hint()))
                            .clicked()
                        {
                            style.mode = false;
                            style.by = by;
                        }
                    }
                    if ui
                        .selectable_label(style.mode, tr("Polarization mode"))
                        .clicked()
                    {
                        style.mode = true;
                        style.by = ColorBy::Layer;
                    }
                });
        });
        if style.mode {
            ui.horizontal_wrapped(|ui| {
                for (mode, text) in [
                    (Some(Mode::O), "O"),
                    (Some(Mode::X), "X"),
                    (Some(Mode::Scalar), "Scalar"),
                    (None, "N/A"),
                ] {
                    ui.colored_label(drawing::mode_color(mode), tr(text));
                }
            });
        } else if let Some(scale) = &self.scale {
            if scale.by != ColorBy::Layer && scale.by == style.by {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 21.),
                    egui::Sense::hover(),
                );
                scale.legend(
                    ui.painter(),
                    rect.shrink(3.),
                    &egui::TextStyle::Small.resolve(ui.style()),
                );
            }
        }
        ui.add(
            egui::Slider::new(&mut style.width, 0.5..=4.)
                .step_by(0.1)
                .text(tr("Line width")),
        );
        ui.add(
            egui::Slider::new(&mut style.transparency, 0..=100)
                .suffix("%")
                .text(tr("Transparency")),
        );
        ui.checkbox(&mut style.landings, tr("Show ground returns"));
    }

    pub(super) fn release_unused(&mut self, gl: &eframe::glow::Context, interactive: bool) {
        if self.active.is_empty() {
            self.views[0].release(gl);
        }
        if self.active.is_empty() || !interactive {
            self.views[1].release(gl);
        }
    }

    pub(super) fn destroy(&mut self, gl: &eframe::glow::Context) {
        for view in &mut self.views {
            view.release(gl);
        }
    }

    pub(super) fn draw(&mut self, painter: &Painter, view: &MapView) {
        if self.active.is_empty() || self.style.transparency == 100 {
            return;
        }
        let Some(scale) = self.scale else { return };
        self.views[usize::from(view.alt.is_some())].draw(
            painter,
            view,
            &self.active,
            self.style,
            scale,
        );
    }
}
