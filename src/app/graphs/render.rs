//! Interactive egui plots. Reuse heat textures through pan, zoom and rotation.
mod lines;
pub(super) use lines::{Scene, Buffers};
use super::figure::*;
use crate::raster::Gradient;
use egui::{
    pos2, vec2, Align2, Color32 as Color, FontId, Mesh, Painter, Pos2, Rect, Sense, Stroke,
    TextureHandle, Ui, Vec2,
};
use std::collections::HashSet;
const INK: Color = Color::from_rgb(208, 220, 233);
const GRID: Color = Color::from_rgb(53, 68, 82);
const BG: Color = Color::from_rgb(15, 22, 31);
fn fmt(x: f64) -> String {
    if x == 0. {
        "0".into()
    } else if x.abs() >= 1e5 || x.abs() < 0.001 {
        format!("{x:.2e}")
    } else {
        format!("{x:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}
fn text(p: &Painter, at: Pos2, align: Align2, label: &str, c: Color) {
    p.text(at, align, label, FontId::proportional(crate::MIN_FONT_PT), c);
}

#[derive(Clone, Copy)]
pub struct Camera {
    zoom: f32,
    pan: Vec2,
    yaw: f32,
    pitch: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: Vec2::ZERO,
            yaw: 0.60,
            pitch: 0.42,
        }
    }
}
#[derive(Default)]
pub struct View {
    pub camera: Camera,
    texture: Option<TextureHandle>,
}
struct Projection<'a> {
    p: &'a Panel,
    rect: Rect,
    cam: Camera,
}
impl Projection<'_> {
    fn project(&self, v: Point) -> Pos2 {
        let [x, y, z] = std::array::from_fn(|i| {
            let [a, b] = self.p.bounds[i];
            ((v[i] - a) / (b - a)) as f32
        });
        let (u, w) = if self.p.is3() {
            let (s, c) = self.cam.yaw.sin_cos();
            let (sp, cp) = self.cam.pitch.sin_cos();
            let (x, y, z) = (x - 0.5, y - 0.5, z - 0.5);
            (
                0.50 + 0.61 * (x * c - y * s),
                0.52 + 0.61 * ((x * s + y * c) * sp + z * cp),
            )
        } else if self.p.curved {
            // Earth-centred polar coordinates with vertical exaggeration.
            let angle = self.angle();
            let phi = angle * (x - 0.5);
            let r = 0.38 / (angle * 0.5).sin();
            let top = 1. - r * (1. - (angle * 0.5).cos());
            let rad = r + top * y;
            (
                0.5 + 0.5 * rad * phi.sin() / ((r + top) * (angle * 0.5).sin()),
                rad * phi.cos() - r * (angle * 0.5).cos(),
            )
        } else {
            (x, y)
        };
        let v = (vec2(u - 0.5, 0.5 - w) * self.cam.zoom + self.cam.pan) * self.rect.size();
        self.rect.center() + v
    }
    fn angle(&self) -> f32 {
        (((self.p.bounds[0][1] - self.p.bounds[0][0]) / crate::geo::EARTH_RADIUS_KM) as f32)
            .clamp(0.06, 2.95)
    }
    fn inverse(&self, pos: Pos2) -> [f64; 2] {
        let xy = ((pos - self.rect.center()) / self.rect.size() - self.cam.pan) / self.cam.zoom;
        let (mut u, mut v) = (xy.x + 0.5, 0.5 - xy.y);
        if self.p.curved {
            let a = self.angle();
            let r = 0.38 / (a * 0.5).sin();
            let top = 1. - r * (1. - (a * 0.5).cos());
            let x = (u - 0.5) * 2. * (r + top) * (a * 0.5).sin();
            let y = v + r * (a * 0.5).cos();
            u = x.atan2(y) / a + 0.5;
            v = (x.hypot(y) - r) / top;
        }
        let [[a, b], [c, d], _] = self.p.bounds;
        [a + u as f64 * (b - a), c + v as f64 * (d - c)]
    }
}
fn ramp(h: &Heat, t: f32) -> Color {
    if h.diverging {
        Gradient::RdBu.color(1. - t)
    } else if h.unit == "dB" {
        Gradient::Plasma.color(t)
    } else {
        Gradient::Viridis.color(t)
    }
}
fn image(ui: &Ui, p: &Painter, pr: &Projection, h: &Heat, view: &mut View) {
    let texture = view.texture.get_or_insert_with(|| {
        let pixels = h
            .data
            .iter()
            .map(|&v| {
                if !v.is_finite() {
                    if h.white {
                        Color::WHITE
                    } else {
                        Color::TRANSPARENT
                    }
                } else if !h.categories.is_empty() {
                    color(v as usize)
                } else {
                    ramp(
                        h,
                        ((v as f64 - h.range[0]) / (h.range[1] - h.range[0]).max(1e-15))
                            .clamp(0., 1.) as f32,
                    )
                }
            })
            .collect();
        ui.ctx().load_texture(
            "Graph field",
            egui::ColorImage::new([h.nx, h.ny], pixels),
            egui::TextureOptions::NEAREST,
        )
    });
    let mut mesh = Mesh::with_texture(texture.id());
    let [x0, x1, y0, y1] = h.extent;
    let count = if pr.p.curved { 128 } else { 1 };
    for i in 0..=count {
        let u = i as f64 / count as f64;
        for (y, v) in [(y0, 0.), (y1, 1.)] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pr.project(xy(x0 + u * (x1 - x0), y)),
                uv: pos2(u as f32, v),
                color: Color::WHITE,
            });
        }
        if i > 0 {
            let a = 2 * (i - 1);
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 2, a + 3)
        }
    }
    p.add(mesh);
}
fn axes(area: &Painter, plot: &Painter, pr: &Projection) {
    let p = pr.p;
    let rect = pr.rect;
    let [[x0, x1], [y0, y1], [z0, z1]] = p.bounds;
    if p.is3() {
        for (k, end) in [[x1, y0, z0], [x0, y1, z0], [x0, y0, z1]]
            .into_iter()
            .enumerate()
        {
            let a = pr.project([x0, y0, z0]);
            let b = pr.project(end);
            plot.line_segment([a, b], Stroke::new(1., INK));
            let [lo, hi] = p.bounds[k];
            for j in 0..=3 {
                let pos = a.lerp(b, j as f32 / 3.);
                plot.circle_filled(pos, 1.6, INK);
                if j != 0 || k == 2 {
                    text(
                        plot,
                        pos + vec2(3., 2.),
                        Align2::LEFT_TOP,
                        &fmt(lo + (hi - lo) * j as f64 / 3.),
                        INK,
                    )
                }
            }
            text(
                area,
                b - vec2(0., 6.),
                Align2::CENTER_BOTTOM,
                &p.axes[k],
                INK,
            );
        }
        for i in 1..=5 {
            let f = i as f64 / 5.;
            let x = x0 + f * (x1 - x0);
            let y = y0 + f * (y1 - y0);
            plot.line_segment(
                [pr.project(xy(x, y0)), pr.project(xy(x, y1))],
                Stroke::new(0.6, GRID),
            );
            plot.line_segment(
                [pr.project(xy(x0, y)), pr.project(xy(x1, y))],
                Stroke::new(0.6, GRID),
            );
        }
        return;
    }
    text(
        area,
        rect.left_top() - vec2(0., 5.),
        Align2::LEFT_BOTTOM,
        &p.axes[1],
        INK,
    );
    text(
        area,
        rect.center_bottom() + vec2(0., 24.),
        Align2::CENTER_TOP,
        &p.axes[0],
        INK,
    );
    if p.right > 0. {
        text(
            area,
            rect.right_top() - vec2(0., 5.),
            Align2::RIGHT_BOTTOM,
            "Error (%)",
            GOLD,
        );
    }
    let grid = Stroke::new(
        0.7,
        if p.heat.is_some() {
            Color::from_white_alpha(50)
        } else {
            GRID
        },
    );
    let steps = if rect.width() < 300. { 3 } else { 5 };
    let [xmin, ymin] = pr.inverse(rect.left_bottom());
    let [xmax, ymax] = pr.inverse(rect.right_top());
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = if p.curved {
            x0 + t * (x1 - x0)
        } else {
            xmin + t * (xmax - xmin)
        };
        let a = pr.project(xy(x, y0));
        let b = pr.project(xy(x, y1));
        if p.curved {
            plot.line_segment([a, b], grid);
        } else {
            plot.vline(a.x, rect.y_range(), grid);
        }
        if a.x >= rect.left() - 1. && a.x <= rect.right() + 1. {
            text(
                area,
                pos2(a.x, rect.bottom() + 3.),
                Align2::CENTER_TOP,
                &fmt(x),
                INK,
            )
        }
    }
    for j in 0..=4 {
        let t = j as f64 / 4.;
        let y = if p.curved {
            y0 + t * (y1 - y0)
        } else {
            ymin + t * (ymax - ymin)
        };
        let a = pr.project(xy(x0, y));
        if p.curved {
            plot.line(
                (0..=80)
                    .map(|i| pr.project(xy(x0 + (x1 - x0) * i as f64 / 80., y)))
                    .collect(),
                grid,
            );
        } else {
            plot.hline(rect.x_range(), a.y, grid);
        }
        if a.y >= rect.top() - 1. && a.y <= rect.bottom() + 1. {
            text(
                area,
                pos2(rect.left() - 5., a.y),
                Align2::RIGHT_CENTER,
                &fmt(y),
                INK,
            );
            if p.right > 0. {
                text(
                    area,
                    pos2(rect.right() + 5., a.y),
                    Align2::LEFT_CENTER,
                    &fmt((y - y0) / (y1 - y0) * p.right),
                    GOLD,
                )
            }
        }
    }
    if let Some(v) = p.guide {
        let x = pr.project(xy(v, y0)).x;
        plot.vline(x, rect.y_range(), Stroke::new(1.6, RED));
        text(
            plot,
            pos2(x + 3., rect.top() + 3.),
            Align2::LEFT_TOP,
            &format!("MUF {} MHz", fmt(v)),
            RED,
        );
    }
}
fn glyphs(plot: &Painter, pr: &Projection, pos: Option<Pos2>) -> Option<String> {
    let mut tip = None;
    let radius =
        (pr.rect.width() / (pr.p.wedges.len() as f32 / 8.).sqrt().max(1.) * 0.24).clamp(5., 22.);
    for &[x, y, az, el] in &pr.p.wedges {
        let center = pr.project(xy(x, y));
        let mut pts = vec![center];
        for i in 0..=7 {
            let a = (az - 22.5 + i as f64 * 45. / 7.).to_radians();
            pts.push(center + vec2(a.sin() as f32, -a.cos() as f32) * radius)
        }
        let c = Gradient::Turbo.color(((el - 35.) / 12.).clamp(0., 1.) as f32);
        plot.add(egui::Shape::convex_polygon(pts, c, Stroke::new(0.75, BG)));
        if let Some(pos) = pos {
            let q = pos - center;
            let bearing = q.x.atan2(-q.y).to_degrees() as f64;
            if q.length() <= radius && ((bearing - az + 180.).rem_euclid(360.) - 180.).abs() <= 22.5
            {
                tip = Some(format!(
                    "{y:.4}°, {x:.4}°\nAzimuth {az}° · Penetration {el:.2}°"
                ));
            }
        }
    }
    tip
}
fn traces(plot: &Painter, pr: &Projection, pos: Option<Pos2>, gpu: &mut Buffers) -> Option<String> {
    let mut nearest = 13.;
    let mut labels = HashSet::new();
    let longitude = pr.p.axes[0] == "Longitude (°)";
    let mut hit = None;
    let [[_, _], [y0, y1], _] = pr.p.bounds;
    let scene = pr.p.scene.as_ref().filter(|s| gpu.draw(plot, pr, s));
    if let (Some(scene), Some(pointer)) = (scene, pos) {
        hit = scene.pick(pr, pointer, &mut nearest);
    }
    // Sparse markers and the fallback for older GL drivers use egui.
    let count = scene.map_or(pr.p.series.len(), |s| s.other.len());
    for i in 0..count {
        let series = &pr.p.series[scene.map_or(i, |s| s.other[i])];
        let mark = series.mark;
        let c = series.color;
        let line = matches!(mark, Mark::Line | Mark::Right | Mark::Mesh | Mark::Coast);
        let project = |p: Point| {
            if mark == Mark::Right {
                pr.project(xy(p[0], y0 + (y1 - y0) * p[1] / pr.p.right))
            } else {
                pr.project(p)
            }
        };
        let mut points = Vec::new();
        // Large polar rasters have many co-located distance/MUF points.
        // Only coalesce their drawing. Hit testing still uses every point.
        let mut occupied = HashSet::new();
        let mut prev: Option<(Pos2, Point)> = None;
        for &point in &series.points {
            let pt = project(point);
            let mut distance = pos.map_or(f32::INFINITY, |m| m.distance(pt));
            let mut sample = point;
            let mut here = pt;
            if line {
                // Break a path at the longitude seam instead of drawing a
                // chord across an entire geographic plot or hitting it on hover.
                if longitude && prev.is_some_and(|(_, old)| (old[0] - point[0]).abs() > 180.) {
                    if points.len() > 1 {
                        plot.line(std::mem::take(&mut points), Stroke::new(1.65, c));
                    }
                    points.clear();
                    prev = None;
                }
                if let (Some(m), Some((last, old))) = (pos, prev) {
                    let d = pt - last;
                    let t = ((m - last).dot(d) / d.length_sq().max(1e-10)).clamp(0., 1.);
                    here = last + d * t;
                    distance = m.distance(here);
                    sample = std::array::from_fn(|i| old[i] + (point[i] - old[i]) * t as f64);
                }
                if points
                    .last()
                    .is_none_or(|q: &Pos2| q.distance_sq(pt) > 0.09)
                {
                    points.push(pt)
                }
                prev = Some((pt, point));
            } else if let Mark::Bar(w) = mark {
                let r = Rect::from_two_pos(
                    pr.project(xy(point[0] - w / 2., 0.)),
                    pr.project(xy(point[0] + w / 2., point[1])),
                );
                plot.rect_filled(r.shrink(0.4), 0., c);
                if pos.is_some_and(|m| r.contains(m)) {
                    distance = 0.
                }
            } else if pr.rect.contains(pt)
                && (series.points.len() < 5000
                    || occupied.insert(((pt.x * 0.5) as i32, (pt.y * 0.5) as i32)))
            {
                match mark {
                    Mark::Cross => {
                        for t in [-1., 1.] {
                            let a = vec2(3., t * 3.);
                            plot.line_segment([pt - a, pt + a], Stroke::new(1.6, c));
                        }
                    }
                    Mark::Circle => {
                        plot.circle_stroke(pt, 3.2, Stroke::new(1.4, c));
                    }
                    Mark::Reflection => {
                        // Keep crowded turning points accessible to the pointer
                        // and in the table without piling their labels up.
                        if !labels.insert(((pt.x / 34.) as i32, (pt.y / 16.) as i32))
                            && distance >= 6.
                        {
                            plot.circle_filled(pt, 1.6, c);
                            continue;
                        }
                        plot.circle_filled(pt, 3., c);
                        text(
                            plot,
                            pt + vec2(3., -3.),
                            Align2::LEFT_BOTTOM,
                            &series.label,
                            INK,
                        );
                    }
                    _ => {
                        plot.circle_filled(pt, 2.4, c);
                    }
                }
            }
            if mark != Mark::Coast && distance < nearest {
                nearest = distance;
                hit = Some((here, sample, series));
            }
        }
        if points.len() > 1 {
            let stroke = match mark {
                Mark::Mesh => Stroke::new(0.8, c.gamma_multiply(0.45)),
                Mark::Coast => Stroke::new(0.8, Color::from_gray(130)),
                _ => Stroke::new(1.65, c),
            };
            plot.line(points, stroke);
        } else if let Some(&pt) = points.first() {
            plot.circle_filled(pt, 3., c);
        }
    }
    hit.map(|(q, v, s)| {
        plot.circle_stroke(q, 4., Stroke::new(1.6, Color::WHITE));
        let axes = &pr.p.axes;
        let y = if s.mark == Mark::Right {
            "Error (%)"
        } else {
            &axes[1]
        };
        let mut message = format!(
            "{}\n{}  {}\n{y}  {}",
            s.label,
            axes[0],
            fmt(v[0]),
            fmt(v[1])
        );
        if pr.p.is3() {
            message.push_str(&format!("\n{}  {}", axes[2], fmt(v[2])))
        }
        message
    })
}

fn legend(ui: &mut Ui, p: &Panel) {
    if let Some(h) = &p.heat {
        if h.categories.is_empty() {
            bar(ui, &format!("{} ({})", h.name, h.unit), h.range, |t| {
                ramp(h, t)
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                for (i, label) in h.categories.iter().enumerate() {
                    ui.colored_label(color(i), label);
                }
            });
        }
    }
    if !p.wedges.is_empty() {
        bar(ui, "Lowest elevation (°)", [35., 47.], |t| {
            Gradient::Turbo.color(t)
        });
    }
    ui.horizontal_wrapped(|ui| {
        for (label, color) in &p.legend {
            let (r, _) = ui.allocate_exact_size(vec2(13., 7.), Sense::hover());
            ui.painter().rect_filled(r, 2., *color);
            ui.small(label);
        }
    });
    if !p.notes.is_empty() {
        egui::CollapsingHeader::new(format!("Turning points ({})", p.notes.len())).show(ui, |ui| {
            ui.small("Index   Mode   Longitude   Latitude   Apex   Virtual height (km)");
            let height = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::vertical().max_height(220.).show_rows(
                ui,
                height,
                p.notes.len(),
                |ui, range| {
                    for note in &p.notes[range] {
                        ui.monospace(note);
                    }
                },
            );
        });
    }
}
fn bar(ui: &mut Ui, label: &str, range: [f64; 2], color: impl Fn(f32) -> Color) {
    ui.horizontal_wrapped(|ui| {
        ui.small(label);
        ui.small(fmt(range[0]));
        let (r, _) = ui.allocate_exact_size(
            vec2((ui.available_width() - 55.).clamp(45., 170.), 9.),
            Sense::hover(),
        );
        for i in 0..70 {
            let x = r.left() + r.width() * i as f32 / 70.;
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(x, r.top()), vec2(r.width() / 70. + 1., r.height())),
                0.,
                color(i as f32 / 69.),
            );
        }
        ui.small(fmt(range[1]));
    });
}

fn draw(ui: &mut Ui, p: &Panel, view: &mut View, h: f32, gpu: &mut Buffers) -> bool {
    if !p.title.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(&p.title).strong()).truncate());
    }
    let width = ui.available_width().max(155.);
    let size = vec2(
        if p.polar.is_some() {
            width.min(h + 17.)
        } else {
            width
        },
        h,
    );
    let (outer, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if !ui.is_rect_visible(outer) {
        legend(ui, p);
        return false;
    }
    let mut rect = outer.shrink2(vec2(12., 18.));
    if !p.is3() {
        rect.min += vec2(53., 11.);
        rect.max -= vec2(if p.right > 0. { 50. } else { 18. }, 29.);
    }
    let area = ui.painter_at(outer);
    area.rect_filled(outer, 5., BG);
    let plot = area.with_clip_rect(area.clip_rect().intersect(rect));
    let pos = response.hover_pos().filter(|pt| rect.contains(*pt));
    let mut changed = false;
    let cam = &mut view.camera;
    if response.double_clicked() {
        *cam = Camera::default();
        changed = true
    }
    if response.dragged() {
        if p.is3() && !ui.input(|i| i.modifiers.shift) {
            cam.yaw += response.drag_delta().x * 0.009;
            cam.pitch = (cam.pitch - response.drag_delta().y * 0.009).clamp(-1.55, 1.55);
        } else {
            cam.pan += response.drag_delta() / rect.size();
        }
        changed = true;
    }
    if let Some(m) = pos {
        let factor = ui.input_mut(|i| {
            let wheel = std::mem::take(&mut i.smooth_scroll_delta.y);
            (wheel * 0.006).exp() * i.zoom_delta()
        });
        if (factor - 1.).abs() > 1e-5 {
            let old = cam.zoom;
            cam.zoom = (old * factor).clamp(0.6, 120.);
            let delta = (m - rect.center()) / rect.size();
            cam.pan = delta - (delta - cam.pan) * cam.zoom / old;
            changed = true
        }
    }
    let pr = Projection { p, rect, cam: *cam };
    if let Some(h) = &p.heat {
        image(ui, &plot, &pr, h, view)
    }
    axes(&area, &plot, &pr);
    let hit = traces(&plot, &pr, pos.filter(|_| !changed), gpu);
    let mut tip = glyphs(&plot, &pr, pos).or(hit);
    if let Some(m) = pos.filter(|_| !p.is3()) {
        let [x, y] = pr.inverse(m);
        let hair = Stroke::new(0.7, Color::from_white_alpha(96));
        plot.vline(m.x, rect.y_range(), hair);
        plot.hline(rect.x_range(), m.y, hair);
        let tip = tip
            .get_or_insert_with(|| format!("{}  {}\n{}  {}", p.axes[0], fmt(x), p.axes[1], fmt(y)));
        if let Some(v) = p.heat.as_ref().and_then(|h| h.value(x, y)) {
            tip.push('\n');
            tip.push_str(&v);
        }
    }
    if let Some(tip) = tip {
        response.on_hover_ui_at_pointer(|ui| {
            ui.label(tip);
        });
    }
    legend(ui, p);
    changed
}

pub fn show(ui: &mut Ui, figure: &Figure, views: &mut Vec<View>, fullscreen: bool, gpu: &mut Buffers) {
    views.resize_with(figure.panels.len(), View::default);
    let cols = figure
        .cols
        .min((ui.available_width() / 310.) as usize)
        .max(1);
    let width = ui.available_width() / cols as f32;
    let height = if fullscreen {
        let rows = figure.panels.len().div_ceil(cols).max(1);
        (ui.clip_rect().height() / rows as f32 - 66.).max(175.)
    } else {
        (width * 0.63).clamp(252., 435.)
    };
    for (row, chunk) in figure.panels.chunks(cols).enumerate() {
        ui.columns(cols, |columns| {
            for (j, p) in chunk.iter().enumerate() {
                let i = row * cols + j;
                let h = if !fullscreen && p.polar.is_some() {
                    width.min(height + 80.)
                } else {
                    height
                };
                if columns[j]
                    .push_id(i, |ui| draw(ui, p, &mut views[i], h, gpu))
                    .inner
                    && p.link != 0
                {
                    let camera = views[i].camera;
                    for (k, other) in figure.panels.iter().enumerate() {
                        if p.link == other.link {
                            views[k].camera = camera
                        }
                    }
                    columns[j].ctx().request_repaint();
                }
            }
        });
        ui.add_space(6.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curved_and_flat_projections_round_trip_after_zoom_and_pan() {
        let mut p = Panel::new("", "Ground range (km)", "Altitude (km)");
        p.bounds = [[0., 4100.], [0., 700.], [0., 1.]];
        for curved in [true, false] {
            p.curved = curved;
            let pr = Projection {
                p: &p,
                rect: Rect::from_min_size(pos2(120., 70.), vec2(900., 410.)),
                cam: Camera {
                    zoom: 2.6,
                    pan: vec2(0.3, -0.1),
                    ..Camera::default()
                },
            };
            for point in [xy(0., 0.), xy(1700., 280.), xy(4000., 700.)] {
                let [x, y] = pr.inverse(pr.project(point));
                assert!((x - point[0]).abs() < 0.01 && (y - point[1]).abs() < 0.01);
            }
        }
    }
}
