//! A map overlay independent of the current raster, station pair and slice visibility.
use crate::dropdown::DropdownUi;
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
        filters::{Domain, Filters},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    fields: Vec<(&'static str, String)>,
) -> Item<Key> {
    let when = utc
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| t.format(" · %Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default();
    let location = format!("{:.4}°, {:.4}°", at.lat, at.lon);
    let field = |key| {
        fields
            .iter()
            .find(|(k, _)| *k == key)
            .map_or("", |(_, v)| v.as_str())
    };
    let model = field("model:");
    let run_label = raytraces::run_label(dim, run, matches!(key, Key::Map(_)));
    let label = format!("{run_label} · {mhz} MHz · {solver} · {}", tr(field("path:")));
    let label = raytraces::named(field("name:"), label);
    let mut row = Item::layer(
        key,
        dim,
        &solver,
        "MHz",
        format!("{info} · {location}{when}\n{model}"),
    )
    .with_ray_fields(fields, &solver, mhz, run)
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
            if volume { "3D" } else { "2D" },
            layer.id.run(),
            layer.id.method_name(slices.settings(layer.id)),
            mhz,
            s.center,
            layer.utc,
            &info,
            slices.settings(layer.id).fields(false, s.long()),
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
                tr(raytraces::FULL_AZIMUTH_LABEL),
                maps.settings(map.run).fields(true, map.long_path),
            ));
        }
    }
    rows
}

struct Track {
    /// Prior hop of this branch, in the same layer's drawing order.
    parent: Option<usize>,
    points: Vec<LatLon>,
    /// Altitude above the raytracer's reference sphere at each retained point.
    heights_m: Vec<f32>,
    metrics: RayMetrics,
    mode: Mode,
}

struct Loaded {
    tracks: Vec<Track>,
    domain: Domain,
    ground_domain: Domain,
}

impl Loaded {
    fn new(tracks: Vec<Track>) -> Self {
        let metrics = tracks.iter().map(|t| &t.metrics);
        let domain = Domain::new(metrics.clone());
        let ground_domain = Domain::new(metrics.filter(|m| m.arrival_hop.is_some()));
        Self {
            tracks,
            domain,
            ground_domain,
        }
    }
}

enum Input {
    Slice(Section, bool, f64, Vec<Ray>),
    Map(MapPaths),
}

impl Input {
    fn get(key: Key, slices: &raytraces::State, maps: &map::State) -> Option<Self> {
        match key {
            Key::Slice(id) => {
                slices
                    .graph_layers()
                    .find(|(_, l, _, _)| l.id == id)
                    .map(|(s, l, _, _)| {
                        Self::Slice(
                            s,
                            l.from_b,
                            slices.settings(id).threshold_km(),
                            l.rays.clone(),
                        )
                    })
            }
            Key::Map(..) => maps
                .graph_paths()
                .find(|m| Key::map(m) == key)
                .map(Self::Map),
        }
    }

    // Read the original paths on a worker. Keep the ground footprint of every
    // leg, including exits and paths outside the original raster's radius.
    fn tracks(&self) -> Result<Loaded, String> {
        let mut tracks = Vec::new();
        let count;
        match self {
            Self::Slice(section, from_b, threshold, rays) => {
                count = rays.len();
                // Directed runs store projected legs without parent IDs.
                // Only follow a unique ground contact from the same launch.
                let mut ends = std::collections::HashMap::new();
                for (i, ray) in rays.iter().enumerate() {
                    let mut metrics = ray.metrics;
                    metrics.off_circle.get_or_insert_with(|| {
                        ray.points.iter().any(|p| p.cross_km.abs() >= *threshold)
                    });
                    if ray.points.len() >= 2 {
                        // A slice can end in mid-air at its distance limit.
                        if ray.points.last().is_some_and(|p| p.height_km > 0.01) {
                            metrics.arrival_hop = None;
                        }
                        let points = ray
                            .points
                            .iter()
                            .map(|p| section.location(p, *from_b))
                            .collect();
                        let contact = |p: &raytraces::RayPoint, hop| {
                            (
                                metrics.launch_az_deg.map(f64::to_bits),
                                metrics.elevation_deg.to_bits(),
                                hop,
                                (p.distance_km * 1e6).round() as i64,
                                (p.cross_km * 1e6).round() as i64,
                            )
                        };
                        let parent = if metrics.hop > 1 && ray.points[0].height_km.abs() < 0.01 {
                            ends.get(&contact(&ray.points[0], metrics.hop - 1))
                                .copied()
                                .flatten()
                        } else {
                            None
                        };
                        let end = ray.points.last().unwrap();
                        if metrics.hop > 0 && end.height_km.abs() < 0.01 {
                            ends.entry(contact(end, metrics.hop))
                                .and_modify(|p| *p = None)
                                .or_insert(Some(i));
                        }
                        tracks.push((
                            i,
                            Track {
                                parent,
                                points,
                                heights_m: ray
                                    .points
                                    .iter()
                                    .map(|p| (p.height_km * 1000.) as f32)
                                    .collect(),
                                metrics,
                                mode: ray.mode,
                            },
                        ));
                    }
                }
            }
            Self::Map(map) => {
                let mut reader = map.archive.reader().map_err(|e| e.to_string())?;
                let legs = map.archive.legs();
                count = legs.len();
                let stride = legs
                    .iter()
                    .map(|l| l.count)
                    .sum::<usize>()
                    .div_ceil(400_000)
                    .max(1);
                for (i, l) in legs.iter().enumerate().filter(|(_, l)| l.count >= 2) {
                    let capacity = l.count.div_ceil(stride) + 4;
                    let mut points = Vec::with_capacity(capacity);
                    let mut heights_m = Vec::with_capacity(capacity);
                    let mut last = None;
                    let metrics = map
                        .read_leg(&mut reader, l, |i, p| {
                            // Limit the distance between retained points as well as
                            // keeping the ends and peak, so long arcs cannot fold.
                            if i % stride == 0
                                || i == l.peak
                                // Preserve the launch and arrival angles in the local view.
                                || i == 1
                                || i + 2 >= l.count
                                || last.is_some_and(|q: hf_raytracers::Vec3| (p - q).norm() > 350.)
                            {
                                let g = Geo::from_ecef(p);
                                points.push(LatLon::new(g.lat, g.lon));
                                heights_m.push(
                                    ((p.norm() - hf_raytracers::EARTH).max(0.) * 1000.) as f32,
                                );
                                last = Some(p);
                            }
                        })
                        .map_err(|e| e.to_string())?;
                    tracks.push((
                        i,
                        Track {
                            parent: l.parent.filter(|&prior| prior < i),
                            points,
                            heights_m,
                            metrics,
                            mode: l.mode,
                        },
                    ));
                }
            }
        }
        // Short returns on the same bearing stay visible over longer ones.
        tracks.sort_by(|(_, a), (_, b)| {
            b.metrics
                .surface_km
                .unwrap_or(f64::INFINITY)
                .total_cmp(&a.metrics.surface_km.unwrap_or(f64::INFINITY))
        });
        let mut order = vec![None; count];
        for (index, &(source, _)) in tracks.iter().enumerate() {
            order[source] = Some(index);
        }
        Ok(Loaded::new(
            tracks
                .into_iter()
                .map(|(_, mut track)| {
                    track.parent = track.parent.and_then(|i| order[i]);
                    track
                })
                .collect(),
        ))
    }
}

struct Active {
    key: Key,
    tint: Color32,
    style: Style,
    domain: Domain,
    ground_domain: Domain,
    scale: RayScale,
    ground_scale: RayScale,
    has_rays: bool,
    has_visible_tracks: bool,
    tracks: Option<Arc<Vec<Track>>>,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Pen {
    width: f32,
    transparency: u8,
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            width: 1.4,
            transparency: 15,
        }
    }
}

impl Pen {
    fn opacity(self) -> f32 {
        1. - self.transparency as f32 / 100.
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Style {
    by: ColorBy,
    mode: bool,
    ground_by: ColorBy,
    ground_mode: bool,
    #[serde(flatten)]
    pen: Pen,
    rays: bool,
    landings: bool,
    #[serde(flatten)]
    filter: Filters,
    ground_filter: Filters,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            by: ColorBy::Layer,
            mode: false,
            ground_by: ColorBy::Layer,
            ground_mode: false,
            pen: Pen::default(),
            rays: true,
            landings: false,
            filter: Filters::default(),
            ground_filter: Filters::default(),
        }
    }
}

impl Style {
    fn ray(&self, t: &Track) -> bool {
        self.rays && self.filter.includes(&t.metrics, t.mode)
    }

    fn landing(&self, t: &Track) -> bool {
        self.landings
            && t.metrics.arrival_hop.is_some()
            && self.ground_filter.includes(&t.metrics, t.mode)
    }
}

// Old menus stored a single style. Use it to initialize each new layer, never
// to propagate edits between results. Job IDs only live for this session.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    heat: bool,
    #[serde(flatten)]
    defaults: Style,
}

impl Active {
    fn load(&mut self, data: Loaded) {
        self.domain = data.domain;
        self.ground_domain = data.ground_domain;
        self.tracks = Some(Arc::new(data.tracks));
        self.refresh();
    }

    fn refresh(&mut self) {
        let tracks = self.tracks.as_ref().map_or(&[][..], |t| t.as_slice());
        let style = &self.style;
        self.has_rays = tracks.iter().any(|t| style.ray(t));
        self.has_visible_tracks = self.has_rays || tracks.iter().any(|t| style.landing(t));
        self.scale = style
            .by
            .scale(tracks.iter().filter(|t| style.ray(t)).map(|t| &t.metrics));
        self.ground_scale = style.ground_by.scale(
            tracks
                .iter()
                .filter(|t| style.landing(t))
                .map(|t| &t.metrics),
        );
    }

    fn visible(&self) -> bool {
        self.has_visible_tracks && self.style.pen.transparency < 100
    }

    fn rays_visible(&self) -> bool {
        self.has_rays && self.style.pen.transparency < 100
    }
}

#[derive(Default)]
pub(crate) struct Overlay {
    rows: Vec<Item<Key>>,
    revision: (u64, u64),
    language: &'static str,
    search: Search,
    active: Vec<Active>,
    disabled: std::collections::HashMap<Key, (Color32, Style)>,
    pub(super) preferences: Preferences,
    loading: Option<(Key, JoinHandle<Result<Loaded, String>>)>,
    views: [drawing::Cache; 2],
    globe_3d: bool,
    local: drawing::location::Cache,
}

impl Overlay {
    pub(super) fn visible_keys(&self) -> impl Iterator<Item = Key> + '_ {
        self.active.iter().filter(|a| a.visible()).map(|a| a.key)
    }

    pub(super) fn searchable(&self) -> impl Iterator<Item = Item<find::Target>> + '_ {
        self.rows
            .iter()
            .cloned()
            .map(|i| i.map_key(find::Target::Ray))
    }

    fn invalidate(&mut self) {
        for a in &mut self.active {
            a.refresh();
        }
        self.invalidate_views();
    }

    fn invalidate_views(&mut self) {
        for view in &mut self.views {
            view.invalidate();
        }
        self.local.invalidate();
    }

    pub(super) fn show_imported(&mut self, paths: Vec<PathId>) {
        for id in paths {
            let key = Key::Map(id);
            if !self.active.iter().any(|active| active.key == key) {
                self.add(key);
            }
        }
        self.invalidate();
    }

    fn toggle(&mut self, key: Key) {
        if let Some(i) = self.active.iter().position(|a| a.key == key) {
            let a = self.active.remove(i);
            self.disabled.insert(key, (a.tint, a.style));
        } else {
            self.add(key);
        }
        self.invalidate();
    }

    pub(super) fn toggle_rays(&mut self) {
        let show = !self.active.iter().any(|a| a.style.rays);
        for layer in &mut self.active {
            layer.style.rays = show;
        }
        self.invalidate();
    }

    pub(super) fn toggle_returns(&mut self) {
        let show = !self.active.iter().any(|a| a.style.landings);
        for layer in &mut self.active {
            layer.style.landings = show;
        }
        self.invalidate();
    }

    fn add(&mut self, key: Key) {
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
        let (tint, style) = self
            .disabled
            .remove(&key)
            .unwrap_or_else(|| (tint, self.preferences.defaults.clone()));
        self.active.push(Active {
            key,
            tint,
            scale: style.by.scale(std::iter::empty()),
            ground_scale: style.ground_by.scale(std::iter::empty()),
            style,
            domain: Domain::default(),
            ground_domain: Domain::default(),
            has_rays: false,
            has_visible_tracks: false,
            tracks: None,
            error: None,
        });
    }

    pub(super) fn poll(&mut self, ctx: &Context, slices: &raytraces::State, maps: &map::State) {
        let revision = (slices.revision, maps.revision());
        if self.revision != revision || self.language != tr("Rays") {
            self.language = tr("Rays");
            self.rows = catalogue(slices, maps);
            self.disabled
                .retain(|key, _| self.rows.iter().any(|row| row.key == *key));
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
                    Ok(tracks) => a.load(tracks),
                    Err(e) => a.error = Some(e),
                }
                self.invalidate_views();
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
                    match crate::priority::spawn_render("map-rays", move || {
                        crate::job_log::run(format!("Rays · {label}"), || input.tracks())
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
                    super::row_hint(row, &item.label, &item.hint)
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
        let heat = &mut self.preferences.heat;
        let previous = *heat;
        ui.horizontal(|ui| {
            super::control_label(ui, tr("Ground returns"));
            egui::ComboBox::from_id_salt("ground_return_style")
                .width(ui.available_width().min(130.))
                .truncate()
                .selected_text(tr(if *heat { "Heat map" } else { "Points" }))
                .show_ui(ui, |ui| {
                    ui.dropdown_value(heat, false, tr("Points"));
                    ui.dropdown_value(heat, true, tr("Heat map"));
                });
        });
        let mut rebuild = previous != *heat;
        for a in &mut self.active {
            let Some(item) = self.rows.iter().find(|i| i.key == a.key) else {
                continue;
            };
            ui.push_id(a.key, |ui| {
                ui.separator();
                let mut old = a.style.clone();
                let tint = a.tint;
                super::action_row(ui, |ui| {
                    if super::close_button(ui, &format!("Remove {}", item.label)) {
                        change = Some(a.key);
                    }
                    if (!a.style.mode && a.style.by == ColorBy::Layer)
                        || (!*heat
                            && a.style.landings
                            && !a.style.ground_mode
                            && a.style.ground_by == ColorBy::Layer)
                    {
                        ui.color_edit_button_srgba(&mut a.tint);
                    }
                    if a.tracks.is_none() && a.error.is_none() {
                        ui.spinner();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        layer_picker::layer_name(ui, &item.label, &item.hint);
                    });
                });
                if let Some(e) = &a.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                egui::CollapsingHeader::new(tr("Ray options"))
                    .id_salt("map_ray_options")
                    .show(ui, |ui| a.options(ui, *heat));
                // Width and opacity are uniforms. Neither requires projecting
                // the geometry again while dragging a slider.
                old.pen = a.style.pen;
                if old != a.style || tint != a.tint {
                    a.refresh();
                    rebuild = true;
                }
            });
        }
        if let Some(key) = change {
            self.toggle(key);
        } else if rebuild {
            self.invalidate_views();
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

    pub(super) fn release_unused(
        &mut self,
        gl: &eframe::glow::Context,
        interactive: bool,
        location: bool,
    ) {
        if self.active.is_empty() {
            self.views[0].release(gl);
        }
        if self.active.is_empty() || !interactive {
            self.views[1].release(gl);
        }
        if self.active.is_empty() || !location {
            self.local.release(gl);
        }
    }

    pub(super) fn destroy(&mut self, gl: &eframe::glow::Context) {
        self.local.release(gl);
        for view in &mut self.views {
            view.release(gl);
        }
    }

    fn ray_globe_radius(&self, alt: Option<layers::Alt>) -> Option<f32> {
        let layers::Alt::Globe { radius_px, .. } = alt? else {
            return None;
        };
        self.active
            .iter()
            .any(Active::rays_visible)
            .then_some(radius_px as f32)
    }

    pub(super) fn shade_globe(&self, painter: &Painter, view: &MapView) {
        if self.globe_3d {
            if let Some(radius) = self.ray_globe_radius(view.alt) {
                painter.add(drawing::globe::surface(view.center_px, radius));
            }
        }
    }

    /// Leave the drag tab below the toggle and the map readouts above it.
    pub(super) fn globe_toggle(&mut self, ui: &mut Ui, alt: layers::Alt, readout: &mut egui::Rect) {
        if self.ray_globe_radius(Some(alt)).is_none() {
            return;
        }
        let label = tr("3D rays");
        let font = egui::TextStyle::Button.resolve(ui.style());
        let text = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::WHITE);
        let size = egui::vec2(
            (text.size().x.ceil() + 24.).min(readout.width() - 8.),
            (text.size().y.ceil() + 6.).max(24.),
        );
        let bottom = readout.bottom() - 5.;
        let rect = egui::Rect::from_center_size(
            egui::pos2(readout.center().x, bottom - size.y / 2.),
            size,
        );
        readout.max.y = rect.top();
        if ui.put(rect, egui::Button::new(label).selected(self.globe_3d).truncate())
            .on_hover_text(tr("Show ray paths at their recorded heights above the globe."))
            .clicked()
        {
            self.globe_3d = !self.globe_3d;
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn draw(
        &mut self,
        painter: &Painter,
        view: &MapView,
        response: &egui::Response,
    ) -> bool {
        let slot = usize::from(view.alt.is_some());
        if !self.active.iter().any(Active::visible) {
            return false;
        }
        let elevated = self.globe_3d && self.ray_globe_radius(view.alt).is_some();
        self.views[slot].draw(
            painter,
            view,
            &self.active,
            self.preferences.heat,
            elevated,
            response,
            &self.rows,
        )
    }
}

impl Active {
    fn options(&mut self, ui: &mut Ui, heat: bool) {
        let style = &mut self.style;
        ui.checkbox(&mut style.rays, tr("Show rays"));
        color_options(
            ui,
            "Color rays by",
            &mut style.by,
            &mut style.mode,
            &self.domain,
            &self.scale,
        );
        style.filter.ui(ui, "Filters", &self.domain);
        crate::units::slider(
            ui, egui::Slider::new(&mut style.pen.width, 0.5..=4.).step_by(0.1),
            "", tr("Line width"),
        );
        crate::units::slider(
            ui,
            egui::Slider::new(&mut style.pen.transparency, 0..=100),
            "%",
            tr("Transparency"),
        );
        ui.checkbox(&mut style.landings, tr("Show ground returns"));
        if !heat {
            color_options(
                ui,
                "Color ground returns by",
                &mut style.ground_by,
                &mut style.ground_mode,
                &self.ground_domain,
                &self.ground_scale,
            );
        }
        style
            .ground_filter
            .ui(ui, "Ground return filters", &self.ground_domain);
    }
}

fn color_options(
    ui: &mut Ui,
    label: &'static str,
    by: &mut ColorBy,
    mode: &mut bool,
    data: &Domain,
    scale: &RayScale,
) {
    ui.horizontal(|ui| {
        super::control_label(ui, tr(label));
        let selected = if *mode {
            "Polarization mode"
        } else {
            by.label()
        };
        egui::ComboBox::from_id_salt(label)
            .width(ui.available_width().min(190.))
            .truncate()
            .selected_text(tr(selected))
            .show_ui(ui, |ui| {
                for choice in ColorBy::ALL {
                    let active = !*mode && choice == *by;
                    let row = ui
                        .add_enabled(
                            data.max_hop == 0 || data.has(choice),
                            egui::Button::selectable(active, tr(choice.label())),
                        )
                        .on_hover_text(tr(choice.hint()));
                    crate::dropdown::reveal_selected(&row, active);
                    if row.clicked() {
                        *mode = false;
                        *by = choice;
                    }
                }
                if ui
                    .dropdown_label(*mode, tr("Polarization mode"))
                    .clicked()
                {
                    *mode = true;
                    *by = ColorBy::Layer;
                }
            })
            .response.on_hover_text(tr(selected));
    });
    if *mode {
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
    } else if *by == ColorBy::Propagation && scale.by == *by {
        let key = scale.mode_key(&egui::TextStyle::Small.resolve(ui.style()));
        if !key.text.is_empty() {
            ui.add(egui::Label::new(key).wrap());
        }
    } else if scale.by != ColorBy::Layer && scale.by == *by {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 21.), egui::Sense::hover());
        scale.legend(
            ui.painter(),
            rect.shrink(3.),
            &egui::TextStyle::Small.resolve(ui.style()),
        );
    }
}
