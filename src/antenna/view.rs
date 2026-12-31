//! Far-field pattern views: polar azimuth and elevation cuts, and a
//! rotatable 3-D gain surface, all drawn with the egui painter.
//!
//! Gains are drawn on a dB scale: the outer ring is the pattern's peak
//! rounded up to a whole dBi and the centre is `SCALE_DB` below it.

use super::pattern::{Pattern, N_AZ};
use crate::terrain::heat_color;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

/// Dynamic range of the polar and 3-D plots, dB.
pub const SCALE_DB: f32 = 40.0;

/// How an azimuth plot is oriented.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orientation {
    /// Model axes: +x to the right, +y up, φ anticlockwise.
    Model,
    /// Compass: north up, bearings clockwise; the model's +x axis points at
    /// this true bearing.
    Compass { x_bearing_deg: f64 },
}

impl Orientation {
    /// Screen direction (unit vector, y down) of model azimuth `phi_deg`.
    pub fn dir(self, phi_deg: f64) -> Vec2 {
        match self {
            Orientation::Model => {
                let a = phi_deg.to_radians();
                Vec2::new(a.cos() as f32, -(a.sin() as f32))
            }
            Orientation::Compass { x_bearing_deg } => {
                let b = (x_bearing_deg - phi_deg).to_radians();
                Vec2::new(b.sin() as f32, -(b.cos() as f32))
            }
        }
    }

    /// Model azimuth of a screen direction (inverse of [`Self::dir`]).
    pub fn phi_of(self, v: Vec2) -> f64 {
        match self {
            Orientation::Model => (-v.y).atan2(v.x).to_degrees().rem_euclid(360.0) as f64,
            Orientation::Compass { x_bearing_deg } => {
                let bearing = v.x.atan2(-v.y).to_degrees() as f64;
                (x_bearing_deg - bearing).rem_euclid(360.0)
            }
        }
    }
}

/// Outer-ring gain for a pattern whose peak is `max_dbi`.
pub fn scale_top(max_dbi: f32) -> f32 {
    if max_dbi.is_finite() {
        max_dbi.ceil()
    } else {
        0.0
    }
}

/// Radius fraction (0 at the centre, 1 on the outer ring) of a gain.
#[inline]
pub fn radius_frac(g: f32, top: f32) -> f32 {
    (1.0 - (top - g) / SCALE_DB).clamp(0.0, 1.0)
}

fn grid_stroke() -> Stroke {
    Stroke::new(1.0, Color32::from_gray(80))
}

fn text_color() -> Color32 {
    Color32::from_gray(190)
}

/// Hover readout: a dot on the pattern and a boxed label beside it.
fn readout(painter: &Painter, at: Pos2, text: String) {
    painter.circle(
        at,
        4.0,
        Color32::WHITE,
        Stroke::new(1.5, Color32::from_gray(20)),
    );
    let galley = painter.layout_no_wrap(text, FontId::proportional(crate::MIN_FONT_PT), Color32::WHITE);
    let clip = painter.clip_rect();
    let size = galley.size() + Vec2::new(10.0, 6.0);
    let mut min = at + Vec2::new(12.0, -size.y - 6.0);
    if min.x + size.x > clip.right() {
        min.x = at.x - 12.0 - size.x;
    }
    min.x = min.x.max(clip.left());
    min.y = min.y.max(clip.top());
    let bg = Rect::from_min_size(min, size);
    painter.rect_filled(bg, 4.0, Color32::from_rgba_unmultiplied(10, 10, 10, 230));
    painter.galley(min + Vec2::new(5.0, 3.0), galley, Color32::WHITE);
}

/// Linearly interpolated gain of a cut at a fractional index (wrapping).
fn cut_at(cut: &[f32], idx: f64) -> f32 {
    let n = cut.len();
    let i0 = idx.floor();
    let f = (idx - i0) as f32;
    let a = cut[(i0 as usize) % n];
    let b = cut[(i0 as usize + 1) % n];
    a + (b - a) * f
}

/// Draw the dB rings and their labels; returns (centre, outer radius).
fn rings(painter: &Painter, rect: Rect, top: f32, half: bool) -> (Pos2, f32) {
    let margin = 18.0;
    let (center, radius) = if half {
        let r = ((rect.width() - 2.0 * margin) / 2.0).min(rect.height() - 2.0 * margin);
        // The half disc is `r` tall; centre it vertically in the rect.
        let r = r.max(10.0);
        (Pos2::new(rect.center().x, rect.center().y + r / 2.0), r)
    } else {
        let r = (rect.width().min(rect.height()) - 2.0 * margin) / 2.0;
        (rect.center(), r.max(10.0))
    };
    let font = FontId::proportional(crate::MIN_FONT_PT);
    for k in 0..4 {
        let g = top - 10.0 * k as f32;
        let r = radius * radius_frac(g, top);
        if half {
            let pts: Vec<Pos2> = (0..=90)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 90.0;
                    Pos2::new(center.x + r * a.cos(), center.y - r * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, grid_stroke()));
        } else {
            painter.circle_stroke(center, r, grid_stroke());
        }
        painter.text(
            Pos2::new(center.x + 3.0, center.y - r - 1.0),
            Align2::LEFT_BOTTOM,
            format!("{g:+.0}"),
            font.clone(),
            text_color(),
        );
    }
    if half {
        painter.line_segment(
            [
                Pos2::new(center.x - radius, center.y),
                Pos2::new(center.x + radius, center.y),
            ],
            grid_stroke(),
        );
        painter.line_segment(
            [center, Pos2::new(center.x, center.y - radius)],
            grid_stroke(),
        );
    } else {
        for a in 0..12 {
            let a = std::f32::consts::TAU * a as f32 / 12.0;
            let d = Vec2::new(a.cos(), a.sin());
            painter.line_segment([center, center + d * radius], grid_stroke());
        }
    }
    (center, radius)
}

/// Azimuth cut (360 gains by model azimuth) as a polar plot. `highlight_phi`
/// marks one direction (e.g. the path to the other station).
pub fn draw_azimuth(
    painter: &Painter,
    rect: Rect,
    cut: &[f32],
    top: f32,
    orientation: Orientation,
    highlight_phi: Option<f64>,
    hover: Option<Pos2>,
) {
    let (center, radius) = rings(painter, rect, top, false);
    let font = FontId::proportional(crate::MIN_FONT_PT);
    // Direction labels.
    match orientation {
        Orientation::Model => {
            for (phi, label) in [(0.0, "+x"), (90.0, "+y"), (180.0, "−x"), (270.0, "−y")] {
                let d = orientation.dir(phi);
                painter.text(
                    center + d * (radius + 9.0),
                    Align2::CENTER_CENTER,
                    label,
                    font.clone(),
                    text_color(),
                );
            }
        }
        Orientation::Compass { x_bearing_deg } => {
            for (bearing, label) in [(0.0, "N"), (90.0, "E"), (180.0, "S"), (270.0, "W")] {
                let d = orientation.dir(x_bearing_deg - bearing);
                painter.text(
                    center + d * (radius + 9.0),
                    Align2::CENTER_CENTER,
                    label,
                    font.clone(),
                    text_color(),
                );
            }
            // The model's +x axis, so the rotation is visible.
            let d = orientation.dir(0.0);
            painter.line_segment(
                [center, center + d * radius],
                Stroke::new(1.0, Color32::from_rgb(230, 170, 60)),
            );
            painter.text(
                center + d * (radius * 0.5) + Vec2::new(4.0, 0.0),
                Align2::LEFT_CENTER,
                "+x",
                FontId::proportional(crate::MIN_FONT_PT),
                Color32::from_rgb(230, 170, 60),
            );
        }
    }
    if cut.len() < 2 {
        return;
    }
    let pts: Vec<Pos2> = (0..cut.len())
        .map(|i| {
            let phi = 360.0 * i as f64 / cut.len() as f64;
            let r = radius * radius_frac(cut[i], top);
            center + orientation.dir(phi) * r
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(
        Vec::new(),
        Color32::TRANSPARENT,
        Stroke::NONE,
    ));
    let fill = Color32::from_rgba_unmultiplied(80, 200, 255, 40);
    // A pattern is not convex in general; fill it as a fan from the centre.
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, fill);
    for p in &pts {
        mesh.colored_vertex(*p, fill);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
    let mut closed = pts.clone();
    closed.push(pts[0]);
    painter.add(egui::Shape::line(
        closed,
        Stroke::new(2.0, Color32::from_rgb(80, 200, 255)),
    ));
    if let Some(phi) = highlight_phi {
        let d = orientation.dir(phi);
        painter.line_segment(
            [center, center + d * radius],
            Stroke::new(1.5, Color32::from_rgb(255, 215, 80)),
        );
    }
    if let Some(p) = hover.filter(|p| {
        let d = (*p - center).length();
        d > 2.0 && d < radius + 20.0
    }) {
        let phi = orientation.phi_of(p - center);
        let g = cut_at(cut, phi / 360.0 * cut.len() as f64);
        let d = orientation.dir(phi);
        painter.line_segment(
            [center, center + d * radius],
            Stroke::new(1.0, Color32::from_gray(200)),
        );
        let text = match orientation {
            Orientation::Model => format!("{g:+.1} dBi at {phi:.0}° azimuth"),
            Orientation::Compass { x_bearing_deg } => format!(
                "{g:+.1} dBi at bearing {:.0}°",
                (x_bearing_deg - phi).rem_euclid(360.0)
            ),
        };
        readout(painter, center + d * (radius * radius_frac(g, top)), text);
    }
}

/// Elevation cut (360 gains indexed by angle from the +az horizon up over
/// the zenith) as a half (over ground) or full (free space) polar plot.
pub fn draw_elevation(
    painter: &Painter,
    rect: Rect,
    cut: &[f32],
    top: f32,
    over_ground: bool,
    highlight_el: Option<f64>,
    hover: Option<Pos2>,
) {
    let (center, radius) = rings(painter, rect, top, over_ground);
    let font = FontId::proportional(crate::MIN_FONT_PT);
    for (ang, label) in [(0.0f32, "0°"), (30.0, "30°"), (60.0, "60°"), (90.0, "90°")] {
        let a = ang.to_radians();
        let d = Vec2::new(a.cos(), -a.sin());
        painter.text(
            center + d * (radius + 10.0),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            text_color(),
        );
        if over_ground && ang > 0.0 && ang < 90.0 {
            painter.line_segment([center, center + d * radius], grid_stroke());
            let d2 = Vec2::new(-a.cos(), -a.sin());
            painter.line_segment([center, center + d2 * radius], grid_stroke());
        }
    }
    if cut.len() < 2 {
        return;
    }
    let n = if over_ground { 181 } else { 360 };
    let pts: Vec<Pos2> = (0..n)
        .map(|i| {
            let k = (i % 360) as usize;
            let ang = (i as f32).to_radians();
            let r = radius * radius_frac(cut[k.min(cut.len() - 1)], top);
            center + Vec2::new(ang.cos(), -ang.sin()) * r
        })
        .collect();
    let fill = Color32::from_rgba_unmultiplied(80, 200, 255, 40);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, fill);
    for p in &pts {
        mesh.colored_vertex(*p, fill);
    }
    let m = pts.len() as u32;
    let tris = if over_ground { m - 1 } else { m };
    for i in 0..tris {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % m);
    }
    painter.add(egui::Shape::mesh(mesh));
    let mut line = pts.clone();
    if !over_ground {
        line.push(pts[0]);
    }
    painter.add(egui::Shape::line(
        line,
        Stroke::new(2.0, Color32::from_rgb(80, 200, 255)),
    ));
    if let Some(el) = highlight_el {
        let a = (el as f32).to_radians();
        let d = Vec2::new(a.cos(), -a.sin());
        painter.line_segment(
            [center, center + d * radius],
            Stroke::new(1.5, Color32::from_rgb(255, 215, 80)),
        );
    }
    if let Some(p) = hover.filter(|p| {
        let d = (*p - center).length();
        d > 2.0 && d < radius + 20.0 && (!over_ground || p.y <= center.y + 12.0)
    }) {
        let v = p - center;
        let mut ang = (-v.y).atan2(v.x).to_degrees().rem_euclid(360.0) as f64;
        if over_ground {
            // Just below the baseline snaps to the nearer horizon.
            ang = if ang > 270.0 { 0.0 } else { ang.min(180.0) };
        }
        let g = cut_at(cut, ang / 360.0 * cut.len() as f64);
        let a = (ang as f32).to_radians();
        let d = Vec2::new(a.cos(), -a.sin());
        painter.line_segment(
            [center, center + d * radius],
            Stroke::new(1.0, Color32::from_gray(200)),
        );
        // Angle from the horizon on whichever side the pointer is.
        let (el, side) = if ang <= 90.0 {
            (ang, "")
        } else if ang <= 270.0 {
            (180.0 - ang, ", back side")
        } else {
            (ang - 360.0, "")
        };
        readout(
            painter,
            center + d * (radius * radius_frac(g, top)),
            format!("{g:+.1} dBi at {el:.0}° elevation{side}"),
        );
    }
}

/// Terrain horizon as a band around a north-up azimuth plot drawn in `rect`
/// by [`draw_azimuth`]: the band's inner edge is the 0° horizon and the
/// terrain rises outward from it. `horizon` is the horizon angle per true
/// bearing (evenly spaced from north, clockwise), degrees.
pub fn draw_terrain_rim(painter: &Painter, rect: Rect, horizon: &[f32], hover: Option<Pos2>) {
    if horizon.is_empty() {
        return;
    }
    const GAP: f32 = 18.0;
    const HEIGHT: f32 = 20.0;
    let center = rect.center();
    let radius = ((rect.width().min(rect.height()) - 36.0) / 2.0).max(10.0);
    let r0 = radius + GAP;
    let n = horizon.len();
    let top = horizon.iter().cloned().fold(1.0f32, f32::max).ceil();
    let dir = |k: usize| {
        let b = std::f32::consts::TAU * k as f32 / n as f32;
        Vec2::new(b.sin(), -b.cos())
    };
    let r_of = |h: f32| r0 + (h / top).clamp(0.0, 1.0) * HEIGHT;
    painter.circle_stroke(
        center,
        r0 + HEIGHT / 2.0,
        Stroke::new(HEIGHT, Color32::from_rgba_unmultiplied(0, 0, 0, 110)),
    );
    let fill = Color32::from_rgba_unmultiplied(170, 130, 80, 230);
    let mut mesh = egui::Mesh::default();
    for k in 0..=n {
        let d = dir(k);
        mesh.colored_vertex(center + d * r0, fill);
        mesh.colored_vertex(center + d * r_of(horizon[k % n]), fill);
        if k > 0 {
            let i = (k * 2) as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.add(egui::Shape::line(
        (0..=n)
            .map(|k| center + dir(k) * r_of(horizon[k % n]))
            .collect(),
        Stroke::new(1.0, Color32::from_rgb(255, 235, 200)),
    ));
    painter.circle_stroke(
        center,
        r0,
        Stroke::new(1.0, Color32::from_rgb(120, 220, 255)),
    );
    painter.circle_stroke(
        center,
        r0 + HEIGHT,
        Stroke::new(0.6, Color32::from_gray(120)),
    );
    painter.text(
        rect.right_top() + Vec2::new(18.0, -20.0),
        Align2::RIGHT_TOP,
        crate::i18n::msg("terrain horizon 0…{0}°", &[&format_args!("{:.0}", top)]),
        FontId::proportional(crate::MIN_FONT_PT),
        Color32::from_gray(210),
    );
    if let Some(p) = hover {
        let v = p - center;
        if v.length() >= r0 - 3.0 && v.length() <= r0 + HEIGHT + 4.0 {
            let bearing = v.x.atan2(-v.y).to_degrees().rem_euclid(360.0);
            let k = ((bearing / 360.0 * n as f32).round() as usize) % n;
            readout(
                painter,
                center + dir(k) * r_of(horizon[k]),
                format!(
                    "terrain horizon {:+.1}° at bearing {bearing:.0}°",
                    horizon[k]
                ),
            );
        }
    }
}

/// Camera of the 3-D view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View3d {
    /// Rotation about the vertical axis, degrees.
    pub yaw_deg: f32,
    /// Tilt of the camera above the horizon, degrees.
    pub pitch_deg: f32,
    pub zoom: f32,
}

impl Default for View3d {
    fn default() -> Self {
        Self {
            yaw_deg: 35.0,
            pitch_deg: 28.0,
            zoom: 1.0,
        }
    }
}

impl View3d {
    /// Project a model-space point (x, y, z in units of the plot radius) to
    /// screen; returns the position and the depth (larger = further away).
    fn project(&self, p: [f32; 3], center: Pos2, radius: f32) -> (Pos2, f32) {
        let (sy, cy) = self.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = self.pitch_deg.to_radians().sin_cos();
        // Yaw about z.
        let x1 = p[0] * cy - p[1] * sy;
        let y1 = p[0] * sy + p[1] * cy;
        let z1 = p[2];
        // Pitch: the camera looks along +y1 from `pitch` above the horizon,
        // so far points on the ground are higher on screen and high points
        // are nearer.
        let depth = y1 * cp - z1 * sp;
        let up = z1 * cp + y1 * sp;
        let r = radius * self.zoom;
        (Pos2::new(center.x + x1 * r, center.y - up * r), depth)
    }
}

/// Angular step of the 3-D surface, degrees.
const STEP_3D: usize = 3;
/// Spacing of the 3-D surface's wireframe lines, degrees: meridians every
/// `WIRE_AZ_DEG`, elevation rings every `WIRE_EL_DEG`. Both are multiples of
/// `STEP_3D`.
const WIRE_AZ_DEG: usize = 12;
const WIRE_EL_DEG: usize = 6;

/// Rotatable 3-D gain surface. Colour is gain (heat ramp over the dynamic
/// range); the surface radius is gain on the same dB scale. `horizon` is the
/// terrain horizon angle per degree of model azimuth: the surface below it is
/// greyed and the terrain is drawn as a rim on the outer sphere.
#[allow(clippy::too_many_arguments)]
pub fn draw_3d(
    painter: &Painter,
    rect: Rect,
    pattern: &Pattern,
    top: f32,
    view: &View3d,
    orientation: Orientation,
    horizon: Option<&[f32]>,
    hover: Option<Pos2>,
) {
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.42;
    let over_ground = pattern.el_min_deg >= 0;
    // Model azimuth φ → the direction's angle in the plot's x-y plane. In
    // compass mode x points east and y north on screen, so a bearing b is at
    // angle 90° − b from +x.
    let plane_angle = |phi: f64| -> f32 {
        match orientation {
            Orientation::Model => phi.to_radians() as f32,
            Orientation::Compass { x_bearing_deg } => {
                (90.0 - (x_bearing_deg - phi)).to_radians() as f32
            }
        }
    };
    let n_az = N_AZ / STEP_3D;
    let el_start = pattern.el_min_deg;
    let n_el = ((90 - el_start) as usize) / STEP_3D + 1;
    // With terrain, each azimuth column is split at its terrain horizon:
    // `n_block + 1` greyed rows from the bottom of the pattern, clipped at the
    // horizon, then the usual `n_el` rows, raised to the horizon where they
    // would be below it. The seam is exactly on the horizon, whatever the
    // grid step, and the rows above it stay at constant elevation.
    let col_horizon: Option<Vec<f32>> = horizon.filter(|h| !h.is_empty()).map(|h| {
        (0..n_az)
            .map(|ai| {
                let az = (ai * STEP_3D) as i32;
                let half = (STEP_3D / 2) as i32;
                (az - half..=az + half)
                    .map(|a| h[a.rem_euclid(h.len() as i32) as usize])
                    .fold(f32::MIN, f32::max)
                    .clamp(el_start as f32, 89.0)
            })
            .collect()
    });
    let n_block = col_horizon.as_ref().map_or(0, |h| {
        let top_h = h.iter().cloned().fold(el_start as f32, f32::max);
        (((top_h - el_start as f32) / STEP_3D as f32).ceil() as usize).max(1)
    });
    let row0 = if col_horizon.is_some() {
        n_block + 1
    } else {
        0
    };
    let n_rows = row0 + n_el;
    // Per vertex: elevation, gain, and whether terrain blocks it.
    let mut info: Vec<(f32, f32, bool)> = Vec::with_capacity(n_rows * n_az);
    let mut verts: Vec<(Pos2, f32, Color32)> = Vec::with_capacity(n_rows * n_az);
    for ei in 0..n_rows {
        for ai in 0..n_az {
            let az = (ai * STEP_3D) as i32;
            let (el, blocked) = match &col_horizon {
                None => ((el_start + (ei * STEP_3D) as i32).min(90) as f32, false),
                Some(h) if ei < row0 => {
                    (((el_start + (ei * STEP_3D) as i32) as f32).min(h[ai]), true)
                }
                Some(h) => (
                    ((el_start + ((ei - row0) * STEP_3D) as i32).min(90) as f32).max(h[ai]),
                    false,
                ),
            };
            let g = pattern.gain(el as f64, az as f64);
            let r = radius_frac(g, top);
            let (se, ce) = el.to_radians().sin_cos();
            let (sa, ca) = plane_angle(az as f64).sin_cos();
            let p = [r * ce * ca, r * ce * sa, r * se];
            let (pos, depth) = view.project(p, center, radius);
            let t = ((g - (top - SCALE_DB)) / SCALE_DB).clamp(0.0, 1.0);
            let c = if blocked {
                [95.0, 95.0, 100.0]
            } else {
                heat_color(t)
            };
            // Fade with depth so the far side reads as further away.
            let shade = 1.0 - 0.35 * ((depth + 1.0) * 0.5).clamp(0.0, 1.0);
            let col = Color32::from_rgb(
                (c[0] * shade) as u8,
                (c[1] * shade) as u8,
                (c[2] * shade) as u8,
            );
            verts.push((pos, depth, col));
            info.push((el, g, blocked));
        }
    }
    let n_el = n_rows;
    // Triangles, sorted far to near so nearer ones paint over.
    let mut tris: Vec<([u32; 3], f32)> = Vec::with_capacity(2 * n_el * n_az);
    for ei in 0..n_el - 1 {
        for ai in 0..n_az {
            let a = (ei * n_az + ai) as u32;
            let b = (ei * n_az + (ai + 1) % n_az) as u32;
            let c = ((ei + 1) * n_az + ai) as u32;
            let d = ((ei + 1) * n_az + (ai + 1) % n_az) as u32;
            let depth = |i: u32| verts[i as usize].1;
            tris.push(([a, b, c], (depth(a) + depth(b) + depth(c)) / 3.0));
            tris.push(([b, d, c], (depth(b) + depth(d) + depth(c)) / 3.0));
        }
    }
    tris.sort_by(|x, y| y.1.total_cmp(&x.1));
    // Wireframe: lines of constant elevation and azimuth every WIRE_DEG,
    // emitted as thin quads into the same depth-sorted mesh so the surface
    // hides the lines behind it.
    let az_every = WIRE_AZ_DEG / STEP_3D;
    let el_every = WIRE_EL_DEG / STEP_3D;
    // Over ground the gain climbs most of the scale in the first few degrees
    // above the horizon, so that stretch gets a ring at every grid step.
    // Blocked rows get no rings; the first row above them is the horizon.
    let el_ring = |ei: usize| {
        ei >= row0 && {
            let k = ei - row0;
            k.is_multiple_of(el_every) || (over_ground && k * STEP_3D < WIRE_EL_DEG)
        }
    };
    let wire_color = Color32::from_rgba_unmultiplied(0, 0, 0, 150);
    let seam_color = Color32::from_rgb(255, 235, 200);
    // Depth of one of the two faces of grid cell (ei, ai), as built above.
    let face_depth = |ei: usize, ai: usize, second: bool| -> f32 {
        let d = |e: usize, a: usize| verts[e * n_az + a % n_az].1;
        if second {
            (d(ei, ai + 1) + d(ei + 1, ai + 1) + d(ei + 1, ai)) / 3.0
        } else {
            (d(ei, ai) + d(ei, ai + 1) + d(ei + 1, ai)) / 3.0
        }
    };
    // Each line takes the depth of the nearer face it borders, so it is
    // painted straight after both of them.
    let mut wires: Vec<([u32; 2], f32, Color32)> = Vec::new();
    for ei in 0..n_el {
        for ai in 0..n_az {
            let a = (ei * n_az + ai) as u32;
            let prev_ai = (ai + n_az - 1) % n_az;
            if el_ring(ei) {
                let b = (ei * n_az + (ai + 1) % n_az) as u32;
                let mut depth = f32::INFINITY;
                if ei + 1 < n_el {
                    depth = depth.min(face_depth(ei, ai, false));
                }
                if ei > 0 {
                    depth = depth.min(face_depth(ei - 1, ai, true));
                }
                let seam = row0 > 0 && ei == row0;
                // A ring raised onto the horizon at both ends lies along the
                // seam, which is drawn once in its own colour.
                let on_seam = |i: u32| {
                    col_horizon
                        .as_ref()
                        .is_some_and(|h| info[i as usize].0 <= h[i as usize % n_az])
                };
                if seam {
                    wires.push(([a, b], depth, seam_color));
                } else if !(on_seam(a) && on_seam(b)) {
                    wires.push(([a, b], depth, wire_color));
                }
            }
            if ai % az_every == 0 && ei + 1 < n_el {
                let c = ((ei + 1) * n_az + ai) as u32;
                let depth = face_depth(ei, ai, false).min(face_depth(ei, prev_ai, true));
                wires.push(([a, c], depth, wire_color));
            }
        }
    }
    // Terrain silhouette: a curtain on the outer sphere from the 0° horizon
    // up to the terrain horizon, degree by degree, in the same depth sort.
    let mut curtain: Vec<([u32; 3], f32)> = Vec::new();
    if let Some(h) = horizon.filter(|h| !h.is_empty()) {
        let fill = Color32::from_rgba_unmultiplied(150, 115, 70, 170);
        let base = verts.len() as u32;
        let n = h.len();
        for (k, hk) in h.iter().enumerate() {
            let a = plane_angle(360.0 * k as f64 / n as f64);
            let (sa, ca) = a.sin_cos();
            let (se, ce) = hk.clamp(0.0, 89.0).to_radians().sin_cos();
            for p in [[ca, sa, 0.0], [ce * ca, ce * sa, se]] {
                let (pos, depth) = view.project(p, center, radius);
                verts.push((pos, depth, fill));
            }
        }
        for k in 0..n as u32 {
            let k1 = (k + 1) % n as u32;
            let (a, b, c, d) = (
                base + 2 * k,
                base + 2 * k + 1,
                base + 2 * k1,
                base + 2 * k1 + 1,
            );
            let depth = (verts[a as usize].1 + verts[c as usize].1) / 2.0;
            curtain.push(([a, b, c], depth));
            curtain.push(([b, d, c], depth));
            wires.push(([b, d], depth, seam_color));
        }
    }
    enum Item {
        Tri([u32; 3]),
        Wire([u32; 2], Color32),
    }
    let mut items: Vec<(Item, f32)> = tris
        .iter()
        .chain(curtain.iter())
        .map(|(t, d)| (Item::Tri(*t), *d))
        .chain(
            wires
                .iter()
                .map(|(w, d, c)| (Item::Wire(*w, *c), *d - 1e-4)),
        )
        .collect();
    items.sort_by(|x, y| y.1.total_cmp(&x.1));
    let mut mesh = egui::Mesh::default();
    for (pos, _, col) in &verts {
        mesh.colored_vertex(*pos, *col);
    }
    for (item, _) in &items {
        match item {
            Item::Tri(t) => mesh.add_triangle(t[0], t[1], t[2]),
            Item::Wire(w, color) => {
                let (p0, p1) = (verts[w[0] as usize].0, verts[w[1] as usize].0);
                let along = p1 - p0;
                if along.length_sq() < 1e-6 {
                    continue;
                }
                let n = along.normalized().rot90() * 0.6;
                let base = mesh.vertices.len() as u32;
                for p in [p0 + n, p0 - n, p1 - n, p1 + n] {
                    mesh.colored_vertex(p, *color);
                }
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
        }
    }
    // Ground disc / equator and axes behind the surface.
    let ring: Vec<Pos2> = (0..=72)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / 72.0;
            view.project([a.cos(), a.sin(), 0.0], center, radius).0
        })
        .collect();
    painter.add(egui::Shape::line(
        ring,
        Stroke::new(1.0, Color32::from_gray(if over_ground { 110 } else { 70 })),
    ));
    painter.add(egui::Shape::mesh(mesh));
    // Axes drawn on top: x (or east) orange, y (or north) green, z blue.
    let axis = |dir: [f32; 3], label: &str, color: Color32| {
        let (end, _) = view.project(dir, center, radius);
        painter.line_segment([center, end], Stroke::new(1.5, color));
        painter.text(
            end + (end - center).normalized() * 8.0,
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(crate::MIN_FONT_PT),
            color,
        );
    };
    let (lx, ly) = match orientation {
        Orientation::Model => ("+x", "+y"),
        Orientation::Compass { .. } => ("E", "N"),
    };
    axis([1.15, 0.0, 0.0], lx, Color32::from_rgb(230, 170, 60));
    axis([0.0, 1.15, 0.0], ly, Color32::from_rgb(120, 220, 120));
    axis([0.0, 0.0, 1.15], "z", Color32::from_rgb(120, 160, 255));
    if let Orientation::Compass { x_bearing_deg } = orientation {
        // Where the model's +x axis points.
        let a = plane_angle(0.0);
        let (end, _) = view.project([a.cos() * 1.05, a.sin() * 1.05, 0.0], center, radius);
        painter.line_segment(
            [center, end],
            Stroke::new(1.0, Color32::from_rgb(255, 215, 80)),
        );
        painter.text(
            end,
            Align2::LEFT_BOTTOM,
            crate::i18n::msg("model +x axis {0}°", &[&format_args!("{:.0}", x_bearing_deg)]),
            FontId::proportional(crate::MIN_FONT_PT),
            Color32::from_rgb(255, 215, 80),
        );
    }
    // Hover: the nearest face under the pointer, read at its closest corner.
    if let Some(p) = hover {
        let hit = tris.iter().rev().find_map(|(t, _)| {
            let [a, b, c] = t.map(|i| verts[i as usize].0);
            let area = (b - a).x * (c - a).y - (b - a).y * (c - a).x;
            if area.abs() < 1e-6 {
                return None;
            }
            let w1 = ((p - a).x * (c - a).y - (p - a).y * (c - a).x) / area;
            let w2 = ((b - a).x * (p - a).y - (b - a).y * (p - a).x) / area;
            let w0 = 1.0 - w1 - w2;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                return None;
            }
            let k = if w0 >= w1 && w0 >= w2 {
                0
            } else if w1 >= w2 {
                1
            } else {
                2
            };
            Some(t[k] as usize)
        });
        if let Some(i) = hit {
            let (el, g, blocked) = info[i];
            let az = ((i % n_az) * STEP_3D) as i32;
            let dir = match orientation {
                Orientation::Model => format!("{az}° azimuth"),
                Orientation::Compass { x_bearing_deg } => format!(
                    "bearing {:.0}°",
                    (x_bearing_deg - az as f64).rem_euclid(360.0)
                ),
            };
            readout(
                painter,
                verts[i].0,
                format!(
                    "{g:+.1} dBi at {el:.0}° elevation, {dir}{}",
                    if blocked {
                        ", below the terrain horizon"
                    } else {
                        ""
                    }
                ),
            );
        }
    }
    // Colour legend.
    let legend = Rect::from_min_size(
        Pos2::new(rect.right() - 16.0, rect.top() + 12.0),
        Vec2::new(8.0, (rect.height() - 24.0).max(10.0)),
    );
    let steps = 32;
    for k in 0..steps {
        let t0 = k as f32 / steps as f32;
        let t1 = (k + 1) as f32 / steps as f32;
        let c = heat_color(1.0 - (t0 + t1) * 0.5);
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(legend.left(), legend.top() + legend.height() * t0),
                Pos2::new(legend.right(), legend.top() + legend.height() * t1),
            ),
            0.0,
            Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8),
        );
    }
    painter.text(
        Pos2::new(legend.left() - 3.0, legend.top()),
        Align2::RIGHT_TOP,
        format!("{top:+.0} dBi"),
        FontId::proportional(crate::MIN_FONT_PT),
        text_color(),
    );
    painter.text(
        Pos2::new(legend.left() - 3.0, legend.bottom()),
        Align2::RIGHT_BOTTOM,
        format!("{:+.0}", top - SCALE_DB),
        FontId::proportional(crate::MIN_FONT_PT),
        text_color(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_round_trips() {
        for o in [
            Orientation::Model,
            Orientation::Compass { x_bearing_deg: 0.0 },
            Orientation::Compass {
                x_bearing_deg: 123.5,
            },
        ] {
            for phi in [0.0, 45.0, 90.0, 200.0, 359.0] {
                let back = o.phi_of(o.dir(phi));
                let diff = ((back - phi + 180.0).rem_euclid(360.0) - 180.0).abs();
                assert!(diff < 1e-3, "{o:?} {phi} -> {back}");
            }
        }
        // Compass: with +x pointing at bearing 90 (east), model φ = 0 is east (screen +x).
        let d = Orientation::Compass {
            x_bearing_deg: 90.0,
        }
        .dir(0.0);
        assert!((d.x - 1.0).abs() < 1e-6 && d.y.abs() < 1e-6);
        // Model orientation: φ = 90 is up on screen.
        let d = Orientation::Model.dir(90.0);
        assert!(d.x.abs() < 1e-6 && (d.y + 1.0).abs() < 1e-6);
    }

    #[test]
    fn scale_maps_gain_to_radius() {
        assert_eq!(scale_top(7.3), 8.0);
        assert!((radius_frac(8.0, 8.0) - 1.0).abs() < 1e-6);
        assert!((radius_frac(-12.0, 8.0) - 0.5).abs() < 1e-6);
        assert_eq!(radius_frac(-100.0, 8.0), 0.0);
    }

    #[test]
    fn projection_keeps_the_zenith_up() {
        let v = View3d::default();
        let c = Pos2::new(100.0, 100.0);
        let (top, _) = v.project([0.0, 0.0, 1.0], c, 50.0);
        let (origin, _) = v.project([0.0, 0.0, 0.0], c, 50.0);
        assert!(top.y < origin.y);
        assert!((top.x - origin.x).abs() < 1e-4);
    }

    #[test]
    fn camera_looks_down_from_above() {
        let v = View3d {
            yaw_deg: 0.0,
            pitch_deg: 30.0,
            zoom: 1.0,
        };
        let c = Pos2::new(100.0, 100.0);
        let (origin, d0) = v.project([0.0, 0.0, 0.0], c, 50.0);
        let (x, _) = v.project([1.0, 0.0, 0.0], c, 50.0);
        let (y, dy) = v.project([0.0, 1.0, 0.0], c, 50.0);
        let (_, dz) = v.project([0.0, 0.0, 1.0], c, 50.0);
        // +x to the right, +y away and so higher on screen (not mirrored),
        // and the zenith nearer the camera than the origin.
        assert!(x.x > origin.x);
        assert!(y.y < origin.y && dy > d0);
        assert!(dz < d0);
    }
}
