//! Pick in screen space from the same clipped segments as the displayed fan.
//! Only a change of geometry or camera needs to rebuild the spatial index.
use super::*;
use egui::{vec2, Pos2, Rect, Response};
use gpu::{Batch, Camera};
use hf_raytracers::Vec3;
use std::sync::Weak;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct RayId {
    layer: u32,
    pub(super) track: u32,
}

impl RayId {
    pub(super) fn new(layer: usize, track: usize) -> Self {
        Self {
            layer: layer as u32,
            track: track as u32,
        }
    }
    pub(super) fn layer(self) -> usize {
        self.layer as usize
    }
}

#[derive(Clone, Copy)]
struct Part {
    id: RayId,
    tint: Color32,
    points: [Pos2; 2],
}

struct Hit {
    part: Part,
    at: Pos2,
    marker: bool,
}

const CELL: f32 = 24.;
const REACH: f32 = 7.;
const TOOLTIP_WIDTH: f32 = 312.;

pub(in crate::app::map_rays) struct Index {
    rect: Rect,
    columns: usize,
    cells: Vec<Vec<u32>>,
    // Lines are grouped by layer and track. Returns are drawn last.
    parts: Vec<Part>,
    lines: usize,
}

impl Index {
    pub(super) fn new(rect: Rect) -> Self {
        let columns = (rect.width() / CELL).ceil().max(1.) as usize;
        let rows = (rect.height() / CELL).ceil().max(1.) as usize;
        Self {
            rect,
            columns,
            cells: vec![vec![]; columns * rows],
            parts: vec![],
            lines: 0,
        }
    }

    fn cell(&self, p: Pos2) -> (usize, usize) {
        let q = (p - self.rect.min) / CELL;
        (
            (q.x as usize).min(self.columns - 1),
            (q.y as usize).min(self.cells.len() / self.columns - 1),
        )
    }

    pub(super) fn line(&mut self, id: RayId, tint: Color32, points: [Pos2; 2]) {
        if points[0] != points[1] {
            self.insert(Part { id, tint, points });
            self.lines = self.parts.len();
        }
    }

    pub(super) fn dot(&mut self, id: RayId, tint: Color32, at: Pos2) {
        self.insert(Part {
            id,
            tint,
            points: [at; 2],
        });
    }

    fn insert(&mut self, part: Part) {
        let [a, b] = part.points;
        if part.tint.a() == 0 || !a.is_finite() || !b.is_finite() {
            return;
        }
        let bounds = Rect::from_two_pos(a, b);
        if !bounds.intersects(self.rect) {
            return;
        }
        let (_, top) = self.cell(bounds.min);
        let (_, bottom) = self.cell(bounds.max);
        let idx = self.parts.len() as u32;
        self.parts.push(part);
        for row in top..=bottom {
            // Only index the portion crossing this row. At high zoom even
            // a single segment can extend far beyond the viewport.
            let (left, right) = if top == bottom {
                (self.cell(bounds.min).0, self.cell(bounds.max).0)
            } else {
                let y = self.rect.top() + row as f32 * CELL;
                let x = |y: f32| {
                    self.cell(a.lerp(b, ((y - a.y) / (b.y - a.y)).clamp(0., 1.)))
                        .0
                };
                let (u, v) = (x(y), x(y + CELL));
                (u.min(v), u.max(v))
            };
            for column in left..=right {
                self.cells[row * self.columns + column].push(idx);
            }
        }
    }

    fn pick(&self, pos: Pos2, active: &[Active]) -> Option<Hit> {
        if !self.rect.contains(pos) {
            return None;
        }
        let (x0, y0) = self.cell(pos - egui::Vec2::splat(REACH));
        let (x1, y1) = self.cell(pos + egui::Vec2::splat(REACH));
        let mut best = None;
        let mut score = (true, f32::INFINITY, std::cmp::Reverse(0));
        for row in y0..=y1 {
            for col in x0..=x1 {
                for &i in &self.cells[row * self.columns + col] {
                    let part = self.parts[i as usize];
                    let pen = active[part.id.layer()].style.pen;
                    if pen.transparency >= 100 {
                        continue;
                    }
                    let [a, b] = part.points;
                    let d = b - a;
                    let at = a + d * ((pos - a).dot(d) / d.length_sq().max(1e-12)).clamp(0., 1.);
                    if !self.rect.contains(at) {
                        continue;
                    }
                    let distance = at.distance(pos);
                    let marker = i as usize >= self.lines;
                    let radius = if marker {
                        pen.width + 1.5
                    } else {
                        pen.width * 0.5 + 4.
                    };
                    // A point covers the path below it. For coincident paths
                    // choose the last one painted, independent of bin order.
                    let key = (!marker, distance, std::cmp::Reverse(i));
                    if distance <= radius && key < score {
                        score = key;
                        best = Some(Hit { part, at, marker });
                    }
                }
            }
        }
        best
    }

    // Follow only this branch towards the transmitter. The index contains
    // no segments for filtered hops, and no connecting lines across seams.
    fn route<'a>(
        &'a self,
        start: RayId,
        tracks: &'a [Track],
    ) -> impl Iterator<Item = &'a Part> + Clone {
        let lines = &self.parts[..self.lines];
        std::iter::successors(Some(start), move |id| {
            tracks[id.track as usize]
                .parent
                .map(|i| RayId::new(id.layer(), i))
        })
        .flat_map(move |id| {
            let rest = &lines[lines.partition_point(|p| p.id < id)..];
            &rest[..rest.partition_point(|p| p.id == id)]
        })
    }

    fn highlight(&self, painter: &Painter, hit: &Hit, layer: &Active, tracks: &[Track]) -> Rect {
        let pen = layer.style.pen;
        let selected = self.route(hit.part.id, tracks);
        let mut bounds = Rect::from_pos(hit.at);
        let dark = Color32::from_rgb(12, 16, 26);
        let width = pen.width + 1.5;
        // Outline the whole visible path before drawing its bright core.
        if !hit.marker || layer.style.ray(&tracks[hit.part.id.track as usize]) {
            for part in selected.clone() {
                bounds = bounds.union(Rect::from_two_pos(part.points[0], part.points[1]));
                painter.line_segment(part.points, Stroke::new(width + 3., dark));
            }
            for part in selected {
                painter.line_segment(part.points, Stroke::new(width, Color32::WHITE));
            }
        }
        let r = if hit.marker { pen.width + 3. } else { 4. };
        painter.circle_filled(hit.at, r + 2., dark);
        painter.circle_filled(hit.at, r, hit.part.tint);
        painter.circle_stroke(hit.at, r, Stroke::new(1.5, Color32::WHITE));
        bounds
    }

    pub(super) fn inspect(
        &self,
        painter: &Painter,
        response: &Response,
        active: &[Active],
        rows: &[Item<Key>],
    ) -> bool {
        let Some(pos) = pointer(response).filter(|&p| painter.clip_rect().contains(p)) else {
            return false;
        };
        let Some(hit) = self.pick(pos, active) else {
            return false;
        };
        let layer = &active[hit.part.id.layer()];
        let Some(tracks) = layer.tracks.as_ref() else {
            return false;
        };
        let track = &tracks[hit.part.id.track as usize];
        let path = self.highlight(painter, &hit, layer, tracks);
        // Prefer the side of the path with room for the readout. Keep it
        // near the pointer on very long paths, and let egui fit small windows.
        let area = response.ctx.content_rect();
        let mut anchor = Rect::from_pos(pos);
        if path.right() + TOOLTIP_WIDTH + 40. < area.right() {
            anchor.max.x = path.right().min(pos.x + 180.).max(pos.x);
        }
        if path.left() - TOOLTIP_WIDTH - 40. > area.left() {
            anchor.min.x = path.left().max(pos.x - 180.).min(pos.x);
        }
        let mut tip = egui::Tooltip::for_widget(response)
            .gap(20.)
            .width(TOOLTIP_WIDTH + 14.);
        tip.popup = tip
            .popup
            .anchor(anchor)
            .align(egui::emath::RectAlign::RIGHT);
        tip.show(|ui| {
            let row = rows.iter().find(|r| r.key == layer.key);
            tooltip(ui, row, track, hit.part.tint);
        });
        true
    }

    fn build(camera: Camera, batch: &Batch) -> Self {
        let mut index = Self::new(camera.rect());
        match camera {
            Camera::Station(rect, matrix) => {
                for (id, tint, a, b) in batch.instances() {
                    let dot = b[2] < -1e20;
                    if let Some(pair) = location::segment(&matrix, rect, a, if dot { a } else { b })
                    {
                        if dot {
                            index.dot(id, tint, pair[0]);
                        } else {
                            index.line(id, tint, pair);
                        }
                    }
                }
            }
            Camera::Map(view) => {
                let m = gpu::camera(&view, 1.);
                let radius = match view.alt {
                    Some(Alt::Globe { radius_px, .. }) => radius_px,
                    _ => 1.,
                };
                let transform = |[x, y, z]: [f32; 3]| {
                    let row = |i: usize| f64::from(x * m[i] + y * m[i + 3] + z * m[i + 6]);
                    Vec3(row(0) / radius, row(1) / radius, row(2))
                };
                let pixel =
                    |p: Vec3| view.center_px + vec2((p.0 * radius) as f32, (-p.1 * radius) as f32);
                for (id, tint, a, b) in batch.instances() {
                    let a = transform(a);
                    if b == [0.; 3] {
                        if a.2 >= 0. {
                            index.dot(id, tint, pixel(a));
                        }
                        continue;
                    }
                    let b = transform(b);
                    let mut line = |a, b| index.line(id, tint, [pixel(a), pixel(b)]);
                    if batch.elevated() {
                        if let Some((lo, hi)) = globe::hidden(a, b) {
                            if lo > 0. {
                                line(a, a + (b - a) * lo);
                            }
                            if hi < 1. {
                                line(a + (b - a) * hi, b);
                            }
                        } else {
                            line(a, b);
                        }
                    } else if a.2 >= 0. && b.2 >= 0. {
                        line(a, b);
                    } else if a.2 >= 0. || b.2 >= 0. {
                        let limb = a + (b - a) * (a.2 / (a.2 - b.2));
                        if a.2 >= 0. {
                            line(a, limb);
                        } else {
                            line(limb, b);
                        }
                    }
                }
            }
        }
        index
    }
}

fn pointer(response: &Response) -> Option<Pos2> {
    if response.dragged() || response.ctx.input(|i| i.pointer.any_down()) {
        return None;
    }
    crate::app::map_hover(response)
}

struct Frame {
    camera: Camera,
    geometry: Weak<Batch>,
    index: Index,
}

#[derive(Default)]
pub(super) struct Cache {
    ready: Option<Frame>,
    worker: Option<JoinHandle<Frame>>,
}

impl Cache {
    pub(super) fn invalidate(&mut self) {
        self.ready = None;
    }

    pub(super) fn index(
        &mut self,
        response: &Response,
        camera: Camera,
        batch: &Arc<Batch>,
    ) -> Option<&Index> {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.ready = self.worker.take().unwrap().join().ok();
        }
        let pos = pointer(response)?;
        if !camera.rect().contains(pos) {
            return None;
        }
        if self.ready.as_ref().is_none_or(|frame| {
            frame.camera != camera || frame.geometry.as_ptr() != Arc::as_ptr(batch)
        }) {
            self.ready = None;
            if self.worker.is_none() {
                let small = batch.small();
                let batch = batch.clone();
                let build = move || Frame {
                    camera,
                    geometry: Arc::downgrade(&batch),
                    index: Index::build(camera, &batch),
                };
                if small {
                    self.ready = Some(build());
                } else if !crate::priority::active() {
                    self.worker = std::thread::Builder::new()
                        .name("ray-hover".into())
                        .spawn(move || crate::priority::background(build))
                        .ok();
                }
            }
            if self.ready.is_none() {
                response
                    .ctx
                    .request_repaint_after(Duration::from_millis(16));
            }
        }
        self.ready.as_ref().map(|frame| &frame.index)
    }
}

fn tooltip(ui: &mut Ui, row: Option<&Item<Key>>, track: &Track, tint: Color32) {
    use crate::app::layer_picker::Field;
    let m = &track.metrics;
    ui.set_width(
        TOOLTIP_WIDTH
            .min(ui.ctx().content_rect().width() - 32.)
            .max(100.),
    );
    ui.spacing_mut().item_spacing.y = 2.;
    ui.spacing_mut().interact_size.y = 16.;
    if let Some(row) = row {
        let field = |name| row.value(Field::Ray(name));
        let (run, full) = match row.key {
            Key::Slice(id) => (id.run(), false),
            Key::Map(id) => (id.slice_id().run(), true),
        };
        let title = format!(
            "{} · {} · {}",
            raytraces::run_label(&row.parameter, run, full),
            field("frequency:"),
            field("raytracer:")
        );
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(11., 11.), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 5., tint);
            ui.add(
                egui::Label::new(egui::RichText::new(title).strong())
                    .truncate()
                    .show_tooltip_when_elided(false),
            );
        });
        let name = field("name:");
        if !name.is_empty() {
            ui.add(
                egui::Label::new(name)
                    .truncate()
                    .show_tooltip_when_elided(false),
            );
        }
        ui.separator();
    }
    let polarization = match (m.unreported_mode, track.mode) {
        (true, _) => "N/A",
        (_, Mode::Scalar) => "Scalar",
        (_, Mode::O) => "O",
        (_, Mode::X) => "X",
    };
    let hop = match m.arrival_hop {
        Some(n) if n > m.hop => format!("{} / {n}", m.hop),
        _ => m.hop.to_string(),
    };
    let label = ui
        .visuals()
        .text_color()
        .lerp_to_gamma(ui.visuals().strong_text_color(), 0.32);
    let mut field = |key: &str, value: String| {
        ui.allocate_ui_with_layout(
            vec2(
                ui.available_width(),
                ui.text_style_height(&egui::TextStyle::Body),
            ),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.strong(value);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(tr(key)).color(label))
                            .truncate()
                            .show_tooltip_when_elided(false),
                    );
                });
            },
        );
    };
    if m.hop > 0 {
        field("Hop number", hop);
    }
    field("Propagation mode", tr(&m.propagation.label()).to_owned());
    field("Polarization mode", tr(polarization).to_owned());
    if let Some(off) = m.off_circle {
        field(
            "Path type",
            tr(if off {
                "Non-great-circle"
            } else {
                "Great-circle"
            })
            .to_owned(),
        );
    }
    if let Some(az) = m.launch_az_deg.filter(|v| v.is_finite()) {
        field("Azimuth", format!("{:.2}°", az.rem_euclid(360.)));
    }
    if m.elevation_deg.is_finite() {
        field("Elevation", format!("{:.2}°", m.elevation_deg));
    }
    if let Some(height) = track
        .heights_m
        .iter()
        .copied()
        .filter(|h| h.is_finite())
        .reduce(f32::max)
    {
        field("Peak altitude", format!("{:.1} km", height / 1000.));
    }
    for (key, value, unit, digits) in [
        ("Ground distance", m.surface_km, "km", 1),
        ("Signal strength", m.signal_dbm, "dBm", 1),
        ("Path loss", m.loss_db, "dB", 1),
        ("Absorption", m.absorption_db, "dB", 1),
        ("Group delay", m.delay_ms, "ms", 2),
        ("Takeoff gain", m.takeoff_gain_dbi, "dBi", 1),
        ("Arrival gain", m.arrival_gain_dbi, "dBi", 1),
    ] {
        if let Some(value) = value.filter(|v| v.is_finite()) {
            field(key, format!("{value:.digits$} {unit}"));
        }
    }
    if m.escaped {
        ui.strong(tr("No ground return"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geo::AzEq, raytraces::filters::Propagation};
    use egui::pos2;

    fn track(lons: [f64; 3]) -> Track {
        Track {
            parent: None,
            points: lons.map(|lon| LatLon::new(0., lon)).to_vec(),
            heights_m: vec![0., 320_000., 0.],
            metrics: RayMetrics {
                launch_az_deg: Some(91.5),
                elevation_deg: 12.25,
                hop: 2,
                arrival_hop: Some(2),
                propagation: Propagation::F2(2),
                signal_dbm: Some(-82.3),
                loss_db: Some(125.6),
                absorption_db: Some(4.2),
                delay_ms: Some(8.34),
                surface_km: Some(2380.5),
                takeoff_gain_dbi: Some(6.7),
                ..Default::default()
            },
            mode: Mode::X,
        }
    }

    fn overlay(tracks: Vec<Track>) -> Overlay {
        let slices = raytraces::State::test_slice_rays();
        let key = Key::Slice(slices.graph_layers().next().unwrap().1.id);
        let mut overlay = Overlay::default();
        overlay.add(key);
        overlay.active[0].load(Loaded::new(tracks));
        overlay.rows.push(item(
            key,
            "3D",
            1,
            "K".into(),
            14.,
            LatLon::new(0., 0.),
            None,
            "",
            vec![("name:", "Nova Scotia".into())],
        ));
        overlay
    }

    fn map(alt: Option<Alt>) -> MapView {
        MapView {
            proj: AzEq::new(LatLon::new(0., 0.)),
            center_px: pos2(300., 300.),
            radius_px: 240.,
            max_c: std::f64::consts::FRAC_PI_2,
            viewport: Some(Rect::from_min_size(Pos2::ZERO, vec2(600., 600.))),
            rim_label_offset: 0.,
            top_az_deg: 35.,
            alt,
        }
    }

    #[test]
    fn picks_displayed_rays_and_returns_across_projections_and_backends() {
        let mut rays = overlay(vec![track([0., 10., 20.])]);
        for alt in [
            None,
            Some(Alt::Mercator {
                lon0: 0.,
                y0: 0.,
                world_px: 900.,
            }),
            Some(Alt::Globe {
                center: LatLon::new(0., 0.),
                radius_px: 240.,
            }),
        ] {
            let view = map(alt);
            let on_line = view.to_screen(LatLon::new(0., 8.)).unwrap();
            let end = view.to_screen(LatLon::new(0., 20.)).unwrap();
            for cpu in [false, true] {
                for (lines, dots, heat) in [
                    (true, true, false),
                    (false, true, false),
                    (false, true, true),
                    (true, false, true),
                ] {
                    let style = &mut rays.active[0].style;
                    style.landings = dots;
                    style.filter.hop_limit = (!lines).then_some(1);
                    rays.invalidate();
                    let sets = sets(&rays.active);
                    let index = if cpu {
                        project(view, 2., &sets, heat, &pens(&rays.active), false).1
                    } else {
                        let data = if matches!(alt, Some(Alt::Globe { .. })) {
                            Batch::globe(&sets, heat, false)
                        } else {
                            Batch::plane(view, &sets, heat)
                        };
                        Index::build(Camera::Map(view), &data)
                    };
                    assert_eq!(index.pick(on_line, &rays.active).is_some(), lines);
                    assert_eq!(
                        index.pick(end, &rays.active).is_some_and(|h| h.marker),
                        dots && !heat
                    );
                    assert!(index.pick(on_line + vec2(0., 15.), &rays.active).is_none());
                }
            }
        }
    }

    #[test]
    fn far_side_picking_follows_raised_arc_outside_the_globe() {
        let rays = overlay(vec![track([80., 95., 110.])]);
        let sets = sets(&rays.active);
        let view = map(Some(Alt::Globe {
            center: LatLon::new(0., 0.),
            radius_px: 240.,
        }));
        let high = pos2(550., 300.);
        assert!(view.unproject(high).is_none());
        let flat = Index::build(Camera::Map(view), &Batch::globe(&sets, false, false));
        assert!(flat.pick(high, &rays.active).is_none());
        for index in [
            Index::build(Camera::Map(view), &Batch::globe(&sets, false, true)),
            project(view, 1., &sets, false, &pens(&rays.active), true).1,
        ] {
            assert!(index.pick(high, &rays.active).is_some());
            assert!(index.pick(pos2(526., 300.), &rays.active).is_none());
        }
        let hidden = map(Some(Alt::Globe {
            center: LatLon::new(0., -90.),
            radius_px: 240.,
        }));
        assert!(
            Index::build(Camera::Map(hidden), &Batch::globe(&sets, false, true))
                .parts
                .is_empty()
        );
    }

    #[test]
    fn nearest_path_wins_and_overlapping_paths_follow_paint_order() {
        let mut rays = overlay(vec![track([1., 2., 3.]), track([1., 2., 3.])]);
        let mut index = Index::new(map(None).bounds());
        let line = [pos2(2., 2.), pos2(590., 590.)];
        let first = RayId::new(0, 0);
        let last = RayId::new(0, 1);
        index.line(first, Color32::BLUE, line);
        index.line(last, Color32::GOLD, line.map(|p| p + vec2(0., 3.)));
        let p = pos2(240., 240.);
        assert_eq!(index.pick(p, &rays.active).unwrap().part.id, first);
        assert_eq!(
            index.pick(p + vec2(0., 3.), &rays.active).unwrap().part.id,
            last
        );
        index.line(last, Color32::GOLD, line);
        assert_eq!(index.pick(p, &rays.active).unwrap().part.id, last);
        rays.active[0].style.pen.transparency = 100;
        assert!(index.pick(p, &rays.active).is_none());
    }

    #[test]
    fn a_later_hop_highlights_its_unique_visible_prefix_after_distance_sorting() {
        let leg = |start, end, hop| Ray {
            points: [start, end]
                .map(|distance_km| raytraces::RayPoint {
                    distance_km,
                    ..Default::default()
                })
                .to_vec(),
            metrics: RayMetrics {
                surface_km: Some(end),
                launch_az_deg: Some(90.),
                elevation_deg: 12.,
                hop,
                ..Default::default()
            },
            mode: Mode::O,
            ionosphere: None,
            label: String::new(),
        };
        let section = Section {
            center: LatLon::new(0., 0.),
            az_deg: 90.,
            max_km: 4000.,
        };
        let load = |rays| {
            Input::Slice(section, false, 20., rays)
                .tracks()
                .unwrap()
                .tracks
        };
        let tracks = load(vec![
            leg(0., 1000., 1),
            leg(0., 1100., 1),
            leg(1000., 2000., 2),
        ]);
        assert_eq!(tracks[0].parent, Some(2));
        let mut index = Index::new(map(None).bounds());
        let id = |i| RayId::new(0, i);
        let route = |index: &Index| {
            index
                .route(id(0), &tracks)
                .map(|part| part.id)
                .collect::<Vec<_>>()
        };
        let line = [pos2(0., 0.), pos2(20., 20.)];
        index.line(id(0), Color32::GOLD, line);
        index.line(id(1), Color32::GOLD, line);
        assert_eq!(route(&index), [id(0)]);
        index.line(id(2), Color32::GOLD, line);
        assert_eq!(route(&index), [id(0), id(2)]);
        let ambiguous = load(vec![
            leg(0., 1000., 1),
            leg(0., 1000., 1),
            leg(1000., 2000., 2),
        ]);
        assert_eq!(ambiguous[0].parent, None);
    }

    #[test]
    fn station_camera_clips_to_view_and_leaves_no_spurious_link_at_the_seam() {
        let rays = overlay(vec![track([1., 2., 3.])]);
        let mut batch = Batch::default();
        let id = RayId::new(0, 0);
        batch.push([-2., 0., 0.], [-0.5, 0., 0.], Color32::GOLD, id);
        batch.push([0.5, 0., 0.], [2., 0., 0.], Color32::GOLD, id);
        batch.push([0., -1., 2.], [0., 1., 2.], Color32::GOLD, id);
        let matrix = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        let index = Index::build(Camera::Station(map(None).bounds(), matrix), &batch);
        assert!(index.pick(pos2(100., 300.), &rays.active).is_some());
        assert!(index.pick(pos2(300., 300.), &rays.active).is_none());
        assert!(index.pick(pos2(500., 300.), &rays.active).is_some());
    }

    #[test]
    fn pointer_highlights_only_the_hit_and_displays_its_measurements() {
        let mut other = track([0., 10., 20.]);
        other.metrics.signal_dbm = Some(-40.);
        let rays = overlay(vec![other, track([0., 10., 20.])]);
        let mut index = Index::new(map(None).bounds());
        for (i, y) in [170., 210.].into_iter().enumerate() {
            index.line(
                RayId::new(0, i),
                Color32::GOLD,
                [pos2(20., y), pos2(540., y)],
            );
        }
        let ctx = Context::default();
        let frame = |p| {
            let mut hit = false;
            let events = vec![egui::Event::PointerMoved(p)];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(index.rect, egui::Sense::click_and_drag());
                    hit = index.inspect(ui.painter(), &response, &rays.active, &rays.rows);
                },
            );
            out.textures_delta.clear();
            (hit, out.shapes)
        };
        let target = pos2(120., 210.);
        frame(target);
        frame(target);
        let (hit, shapes) = frame(target);
        assert!(hit);
        let text: Vec<_> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        for expected in [
            "Nova Scotia",
            "91.50°",
            "12.25°",
            "2F2",
            "X",
            "320.0 km",
            "-82.3 dBm",
            "125.6 dB",
            "4.2 dB",
            "8.34 ms",
            "6.7 dBi",
        ] {
            assert!(text.contains(&expected), "{expected} missing from {text:?}");
        }
        assert!(!text.contains(&"-40.0 dBm") && !text.contains(&"Arrival gain"));
        let labels: Vec<_> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.visual_bounding_rect()),
                _ => None,
            })
            .collect();
        assert!(labels.iter().all(|r| !r.contains(target)));
        assert!(
            labels
                .iter()
                .fold(Rect::NOTHING, |r, label| r.union(*label))
                .height()
                < 350.
        );
        let lines: Vec<_> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::LineSegment { points, .. } if points[0].x == 20. => Some(points[0].y),
                _ => None,
            })
            .collect();
        assert_eq!(lines, [210., 210.]);
        assert!(!frame(pos2(180., 330.)).0);
    }
}
