//! Vector overlays drawn on top of the raster disc with the egui painter.

use crate::geo::{self, angular_distance, destination, AzEq, LatLon, EARTH_RADIUS_KM};
use crate::wmm::DipoleFrame;
use egui::{Align2, Color32, FontId, Painter, Pos2, Shape, Stroke, Vec2};

/// Maps geographic coordinates to screen points for the current view.
#[derive(Clone, Copy, PartialEq)]
pub struct MapView {
    pub proj: AzEq,
    pub center_px: Pos2,
    pub radius_px: f32,
    /// Angular radius of the disc, radians.
    pub max_c: f64,
    /// The full viewport for rectangular maps. Discs use their bounding box.
    pub viewport: Option<egui::Rect>,
    /// Distance outside the rim at which azimuth labels sit.
    pub rim_label_offset: f32,
    /// True azimuth drawn at the top of the disc, degrees (0 is north up).
    pub top_az_deg: f64,
    /// Set for the second map of the split view: a Mercator map or a globe
    /// instead of the azimuthal disc. `proj` then still holds station A,
    /// `center_px` is the viewport centre and `radius_px` half its longest side.
    pub alt: Option<Alt>,
}

/// Latitude at which the square Web-Mercator world ends.
pub const MERCATOR_MAX_LAT: f64 = 85.051_128_78;

/// The projection of the second map of the split view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alt {
    /// Web-Mercator. `lon0` (degrees) and `y0` (Mercator ordinate, radians:
    /// ±π at the top and bottom of the world) sit at the middle of the
    /// viewport; the world is `world_px` wide.
    Mercator { lon0: f64, y0: f64, world_px: f64 },
    /// Orthographic globe with `center` facing the viewer, north up.
    Globe { center: LatLon, radius_px: f64 },
}

impl Alt {
    /// The same projection drawn `k` times larger.
    pub fn scaled(self, k: f64) -> Self {
        match self {
            Alt::Mercator { lon0, y0, world_px } => Alt::Mercator {
                lon0,
                y0,
                world_px: world_px * k,
            },
            Alt::Globe { center, radius_px } => Alt::Globe {
                center,
                radius_px: radius_px * k,
            },
        }
    }

    /// Offset from the middle of the viewport (x right, y down) and a
    /// visibility measure: the angular distance from the globe's centre
    /// (visible up to π/2), zero on the Mercator map.
    pub fn forward(self, p: LatLon) -> ((f64, f64), f64) {
        match self {
            Alt::Mercator { lon0, y0, world_px } => {
                let s = world_px / std::f64::consts::TAU;
                let lat = p.lat.clamp(-MERCATOR_MAX_LAT, MERCATOR_MAX_LAT).to_radians();
                let y = (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln();
                let dx = geo::normalize_lon(p.lon - lon0).to_radians();
                ((dx * s, -(y - y0) * s), 0.0)
            }
            Alt::Globe { center, radius_px } => {
                let (sp, cp) = p.lat.to_radians().sin_cos();
                let (s0, c0) = center.lat.to_radians().sin_cos();
                let (sl, cl) = (p.lon - center.lon).to_radians().sin_cos();
                let x = cp * sl;
                let y = c0 * sp - s0 * cp * cl;
                let z = s0 * sp + c0 * cp * cl;
                ((x * radius_px, -y * radius_px), z.clamp(-1.0, 1.0).acos())
            }
        }
    }

    /// The place at an offset from the middle of the viewport.
    pub fn inverse(self, dx: f64, dy: f64) -> Option<LatLon> {
        match self {
            Alt::Mercator { lon0, y0, world_px } => {
                let s = world_px / std::f64::consts::TAU;
                let y = y0 - dy / s;
                if y.abs() > std::f64::consts::PI {
                    return None;
                }
                Some(LatLon::new(
                    y.sinh().atan().to_degrees(),
                    geo::normalize_lon(lon0 + (dx / s).to_degrees()),
                ))
            }
            Alt::Globe { center, radius_px } => {
                let (x, y) = (dx / radius_px, -dy / radius_px);
                let rho2 = x * x + y * y;
                if rho2 > 1.0 {
                    return None;
                }
                let z = (1.0 - rho2).sqrt();
                let (s0, c0) = center.lat.to_radians().sin_cos();
                let lat = (z * s0 + y * c0).clamp(-1.0, 1.0).asin();
                let lon = center.lon + x.atan2(z * c0 - y * s0).to_degrees();
                Some(LatLon::new(lat.to_degrees(), geo::normalize_lon(lon)))
            }
        }
    }
}

/// Uniformly downsample both axes when the longer edge hits the texture limit.
pub(crate) fn texture_size(rect: egui::Rect, dpi: f32, limit: usize) -> [usize; 2] {
    let size = rect.size();
    let scale = dpi.min(limit as f32 / size.max_elem());
    [size.x, size.y].map(|n| ((n * scale).round() as usize).clamp(1, limit))
}

impl MapView {
    /// The place the view looks at: station A on the azimuthal map, the
    /// middle of the picture on the Mercator map and the globe.
    pub fn focus(&self) -> LatLon {
        match self.alt {
            None => self.proj.center(),
            Some(Alt::Mercator { lon0, y0, .. }) => {
                LatLon::new(y0.sinh().atan().to_degrees(), geo::normalize_lon(lon0))
            }
            Some(Alt::Globe { center, .. }) => center,
        }
    }

    /// Half the angular extent in view, degrees: sets how fine the grids are.
    pub fn span_deg(&self) -> f64 {
        match self.alt {
            None => self.max_c.to_degrees(),
            Some(Alt::Mercator { y0, world_px, .. }) => {
                let h = self.radius_px as f64 * std::f64::consts::TAU / world_px;
                let lat = |y: f64| y.sinh().atan().to_degrees();
                ((lat(y0 + h) - lat(y0 - h)) / 2.0).clamp(1e-6, 90.0)
            }
            Some(Alt::Globe { radius_px, .. }) => (self.radius_px as f64 / radius_px)
                .min(1.0)
                .asin()
                .to_degrees(),
        }
    }

    pub fn bounds(&self) -> egui::Rect {
        self.viewport.unwrap_or_else(|| {
            egui::Rect::from_center_size(self.center_px, Vec2::splat(self.radius_px * 2.0))
        })
    }

    pub fn texture_size(&self, dpi: f32, limit: usize) -> [usize; 2] {
        texture_size(self.bounds(), dpi, limit)
    }

    /// Screen position and angular distance from the centre. The position is
    /// valid even outside the disc (used for clipping interpolation).
    #[inline]
    pub fn project(&self, p: LatLon) -> (Pos2, f64) {
        if let Some(alt) = self.alt {
            let ((dx, dy), c) = alt.forward(p);
            return (self.center_px + Vec2::new(dx as f32, dy as f32), c);
        }
        let (x, y) = self.proj.forward(p);
        let (st, ct) = self.top_az_deg.to_radians().sin_cos();
        let (x, y) = (x * ct - y * st, x * st + y * ct);
        let s = self.radius_px as f64 / self.max_c;
        let pos = Pos2::new(
            self.center_px.x + (x * s) as f32,
            self.center_px.y - (y * s) as f32,
        );
        (pos, (x * x + y * y).sqrt())
    }

    pub fn to_screen(self, p: LatLon) -> Option<Pos2> {
        let (pos, c) = self.project(p);
        (c <= self.max_c).then_some(pos)
    }

    pub fn unproject(self, pos: Pos2) -> Option<LatLon> {
        if let Some(alt) = self.alt {
            let d = pos - self.center_px;
            return alt.inverse(d.x as f64, d.y as f64);
        }
        let s = self.max_c / self.radius_px as f64;
        let x = (pos.x - self.center_px.x) as f64 * s;
        let y = -(pos.y - self.center_px.y) as f64 * s;
        if x * x + y * y > self.max_c * self.max_c {
            return None;
        }
        let (st, ct) = self.top_az_deg.to_radians().sin_cos();
        self.proj.inverse(x * ct + y * st, -x * st + y * ct)
    }

    /// Screen direction (unit vector) of true azimuth `az_deg` from the centre.
    pub fn dir(&self, az_deg: f64) -> Vec2 {
        screen_dir(az_deg, self.top_az_deg)
    }

    /// True azimuth of a screen offset from the centre.
    pub fn az_of(&self, v: Vec2) -> f64 {
        ((v.x.atan2(-v.y).to_degrees() as f64) + self.top_az_deg).rem_euclid(360.0)
    }

    pub fn px_per_degree(&self) -> f64 {
        match self.alt {
            Some(Alt::Mercator { world_px, .. }) => {
                return world_px / 360.0 / self.focus().lat.to_radians().cos().max(0.05)
            }
            Some(Alt::Globe { radius_px, .. }) => return radius_px.to_radians(),
            None => {}
        }
        self.radius_px as f64 / self.max_c.to_degrees()
    }
}

/// Screen direction of true azimuth `az_deg` when `top_az_deg` points up.
pub fn screen_dir(az_deg: f64, top_az_deg: f64) -> Vec2 {
    let a = (az_deg - top_az_deg).to_radians();
    Vec2::new(a.sin() as f32, -(a.cos() as f32))
}

/// Azimuths labelled around the rim and where each label sits.
pub fn radial_labels(view: &MapView) -> Vec<(f64, Pos2)> {
    let step = if view.radius_px > 350.0 { 10.0 } else { 15.0 };
    let mut out = Vec::new();
    let mut az: f64 = 0.0;
    while az < 360.0 {
        if (az as i32) % 30 == 0 || view.radius_px > 450.0 {
            out.push((
                az,
                view.center_px + view.dir(az) * (view.radius_px + view.rim_label_offset),
            ));
        }
        az += step;
    }
    out
}

/// Visual style shared by the layers.
pub struct Style {
    pub radial: Stroke,
    pub radial_major: Stroke,
    pub graticule: Stroke,
    pub rings: Stroke,
    pub maidenhead_field: Stroke,
    pub maidenhead_square: Stroke,
    pub terminator: Stroke,
    pub geomag: Stroke,
    pub mlt: Stroke,
    pub sza: Stroke,
    pub term_d: Stroke,
    pub term_e: Stroke,
    pub term_f: Stroke,
    pub dip: Stroke,
    pub dip_equator: Stroke,
    pub gyro: Stroke,
    pub conjugate: Color32,
    pub hop_e: Stroke,
    pub hop_f: Color32,
    pub long_path: Color32,
    pub label: Color32,
    pub label_font: FontId,
    pub small_font: FontId,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            radial: Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
            radial_major: Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 170)),
            graticule: Stroke::new(0.8, Color32::from_rgba_unmultiplied(70, 90, 140, 160)),
            rings: Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 230, 120, 190)),
            maidenhead_field: Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 120, 200, 200)),
            maidenhead_square: Stroke::new(
                0.6,
                Color32::from_rgba_unmultiplied(255, 120, 200, 110),
            ),
            terminator: Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 170, 40, 230)),
            geomag: Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 230, 120, 200)),
            mlt: Stroke::new(1.0, Color32::from_rgba_unmultiplied(190, 150, 255, 210)),
            sza: Stroke::new(0.9, Color32::from_rgba_unmultiplied(255, 220, 120, 170)),
            term_d: Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 120, 60, 220)),
            term_e: Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 180, 60, 220)),
            term_f: Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 240, 90, 220)),
            dip: Stroke::new(0.9, Color32::from_rgba_unmultiplied(255, 140, 110, 190)),
            dip_equator: Stroke::new(2.2, Color32::from_rgba_unmultiplied(255, 60, 60, 240)),
            gyro: Stroke::new(0.9, Color32::from_rgba_unmultiplied(90, 220, 255, 200)),
            conjugate: Color32::from_rgb(255, 110, 255),
            hop_e: Stroke::new(1.2, Color32::from_rgba_unmultiplied(120, 255, 220, 220)),
            hop_f: Color32::from_rgba_unmultiplied(255, 140, 255, 30),
            long_path: Color32::from_rgba_unmultiplied(255, 210, 160, 220),
            label: Color32::WHITE,
            label_font: FontId::proportional(crate::MIN_FONT_PT),
            small_font: FontId::proportional(crate::MIN_FONT_PT),
        }
    }
}

/// Draw text with a dark halo so it reads over any basemap.
pub fn label(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: &FontId,
    color: Color32,
) {
    let halo = Color32::from_rgba_unmultiplied(0, 0, 0, 180);
    for d in [
        Vec2::new(1.0, 0.0),
        Vec2::new(-1.0, 0.0),
        Vec2::new(0.0, 1.0),
        Vec2::new(0.0, -1.0),
    ] {
        painter.text(pos + d, anchor, text, font.clone(), halo);
    }
    painter.text(pos, anchor, text, font.clone(), color);
}

/// Places labels while skipping any that would overlap one already placed this frame.
#[derive(Default)]
pub struct Labeler {
    placed: Vec<egui::Rect>,
    stations: Vec<egui::Rect>,
}

impl Labeler {
    pub fn reserve_stations(&mut self, view: &MapView, a: LatLon, b: Option<LatLon>) {
        for point in [Some(a), b].into_iter().flatten() {
            if let Some(at) = view.to_screen(point) {
                self.stations.push(egui::Rect::from_center_size(at, Vec2::splat(14.)));
            }
        }
    }


    pub fn overlaps(&self, rect: egui::Rect) -> bool {
        self.placed.iter().chain(&self.stations).any(|r| r.intersects(rect))
    }

    /// Station and path labels are always shown. Try both sides of their
    /// markers and wrap long names before letting them leave the pane.
    pub fn near(&mut self, painter: &Painter, at: Pos2, text: &str, font: &FontId, color: Color32) {
        let bounds = painter.clip_rect().shrink(5.);
        if bounds.width() < 1. || !bounds.expand(5.).contains(at) { return; }
        let galley = painter.layout(text.to_owned(), font.clone(), color, bounds.width().min(460.));
        let size = galley.size();
        let mut best = None;
        for offset in [
            Vec2::new(9., 10.),
            Vec2::new(9., -size.y - 10.),
            Vec2::new(-size.x - 9., 10.),
            Vec2::new(-size.x - 9., -size.y - 10.),
            Vec2::new(-size.x / 2., size.y + 16.),
            Vec2::new(-size.x / 2., -2. * size.y - 16.),
            Vec2::new(-size.x / 2., 2. * size.y + 22.),
            Vec2::new(-size.x / 2., -3. * size.y - 22.),
        ] {
            let point = (at + offset).min(bounds.max - size).max(bounds.min);
            let rect = egui::Rect::from_min_size(point, size).expand(2.);
            let overlap: f32 = self.placed.iter().map(|r| r.intersect(rect))
                .filter(|r| r.is_positive()).map(|r| r.area()).sum();
            // Station markers and their captions take priority over grid ticks.
            let collisions = self.stations.iter().filter(|r| r.intersects(rect)).count();
            let score = (collisions, overlap);
            if best.is_none_or(|(old, _)| score < old) {
                best = Some((score, point));
                if score == (0, 0.) { break; }
            }
        }
        let (_, point) = best.unwrap();
        self.stations.push(egui::Rect::from_min_size(point, size).expand(2.));
        for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            painter.galley_with_override_text_color(point + d, galley.clone(), Color32::from_black_alpha(180));
        }
        painter.galley(point, galley, color);
    }

    pub fn place(
        &mut self,
        painter: &Painter,
        pos: Pos2,
        anchor: Align2,
        text: &str,
        font: &FontId,
        color: Color32,
    ) -> bool {
        let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
        let rect = anchor.anchor_size(pos, galley.size()).expand(2.0);
        if !painter.clip_rect().contains_rect(rect) || self.overlaps(rect) {
            return false;
        }
        self.placed.push(rect);
        label(painter, pos, anchor, text, font, color);
        true
    }
}

/// Densify a geographic polyline so that no segment exceeds `step_deg` of arc.
pub(crate) fn densify(pts: &[LatLon], step_deg: f64) -> Vec<LatLon> {
    let mut out = Vec::with_capacity(pts.len() * 2);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        out.push(a);
        let d = angular_distance(a, b).to_degrees();
        if d > step_deg {
            let n = (d / step_deg).ceil() as usize;
            let brg = geo::bearing(a, b);
            let d_rad = d.to_radians();
            for k in 1..n {
                out.push(destination(a, brg, d_rad * k as f64 / n as f64));
            }
        }
    }
    if let Some(last) = pts.last() {
        out.push(*last);
    }
    out
}

/// A projected vertex: screen position, angular distance from centre, and location.
#[derive(Clone, Copy)]
struct Vtx {
    pos: Pos2,
    c: f64,
    ll: LatLon,
}

struct PathBuilder<'a> {
    view: &'a MapView,
    current: Vec<Pos2>,
    strokes: Vec<Vec<Pos2>>,
}

impl PathBuilder<'_> {
    fn flush(&mut self) {
        if self.current.len() >= 2 {
            self.strokes.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
    }

    fn vtx(&self, ll: LatLon) -> Vtx {
        let (pos, c) = self.view.project(ll);
        Vtx { pos, c, ll }
    }

    /// Emit the segment a→b, subdividing where the projection stretches it
    /// (near the antipode) and breaking where it truly wraps through the antipode.
    fn segment(&mut self, a: Vtx, b: Vtx, depth: u8) {
        if let Some(alt) = self.view.alt {
            self.segment_alt(alt, a, b);
            return;
        }
        let max_c = self.view.max_c;
        let arc = angular_distance(a.ll, b.ll);
        // Entirely outside the disc: along the segment the angular distance from
        // the centre can change by at most `arc`, so nothing here is visible and
        // subdividing it (expensive near the antipode) would be wasted work.
        if a.c.min(b.c) - arc > max_c {
            self.flush();
            return;
        }
        let expected_px = arc * self.view.radius_px as f64 / max_c;
        let actual_px = (b.pos - a.pos).length() as f64;
        let stretched = actual_px > expected_px * 1.5 + 2.0;
        if stretched && actual_px > 6.0 && arc > 1e-5 && depth < 14 {
            let mid = self.vtx(destination(a.ll, geo::bearing(a.ll, b.ll), arc / 2.0));
            self.segment(a, mid, depth + 1);
            self.segment(mid, b, depth + 1);
            return;
        }
        let wraps = actual_px > expected_px * 3.0 + 4.0;
        let a_in = a.c <= max_c;
        let b_in = b.c <= max_c;
        if wraps {
            self.flush();
            if b_in {
                self.current.push(b.pos);
            }
        } else if a_in && b_in {
            if self.current.is_empty() {
                self.current.push(a.pos);
            }
            self.current.push(b.pos);
        } else if b_in {
            // Entering the disc: start at the rim.
            let t = ((max_c - a.c) / (b.c - a.c)).clamp(0.0, 1.0) as f32;
            self.flush();
            self.current.push(a.pos + (b.pos - a.pos) * t);
            self.current.push(b.pos);
        } else if a_in {
            // Leaving the disc: end at the rim.
            let t = ((max_c - a.c) / (b.c - a.c)).clamp(0.0, 1.0) as f32;
            if self.current.is_empty() {
                self.current.push(a.pos);
            }
            self.current.push(a.pos + (b.pos - a.pos) * t);
            self.flush();
        }
    }
}

impl PathBuilder<'_> {
    /// The segment a→b on the Mercator map or the globe.
    fn segment_alt(&mut self, alt: Alt, a: Vtx, b: Vtx) {
        // Nothing of it in the picture.
        let sq = self.view.bounds();
        if (a.pos.x < sq.left() && b.pos.x < sq.left())
            || (a.pos.x > sq.right() && b.pos.x > sq.right())
            || (a.pos.y < sq.top() && b.pos.y < sq.top())
            || (a.pos.y > sq.bottom() && b.pos.y > sq.bottom())
        {
            self.flush();
            return;
        }
        match alt {
            Alt::Mercator { world_px, .. } => {
                // Past the end of the world, top or bottom.
                if a.ll.lat.abs().min(b.ll.lat.abs()) > MERCATOR_MAX_LAT {
                    self.flush();
                    return;
                }
                let dx = b.pos.x - a.pos.x;
                let w = world_px as f32;
                if self.current.is_empty() {
                    self.current.push(a.pos);
                }
                if dx.abs() > w / 2.0 {
                    // Across the seam: finish on one side, resume on the other.
                    let shift = Vec2::new(if dx > 0.0 { -w } else { w }, 0.0);
                    self.current.push(b.pos + shift);
                    self.flush();
                    self.current.push(a.pos - shift);
                }
                self.current.push(b.pos);
            }
            Alt::Globe { .. } => {
                let limb = std::f64::consts::FRAC_PI_2;
                let (a_in, b_in) = (a.c <= limb, b.c <= limb);
                let cut = || {
                    let (ca, cb) = (a.c.cos(), b.c.cos());
                    let t = (ca / (ca - cb)).clamp(0.0, 1.0) as f32;
                    a.pos + (b.pos - a.pos) * t
                };
                if a_in && b_in {
                    if self.current.is_empty() {
                        self.current.push(a.pos);
                    }
                    self.current.push(b.pos);
                } else if b_in {
                    self.flush();
                    self.current.push(cut());
                    self.current.push(b.pos);
                } else if a_in {
                    if self.current.is_empty() {
                        self.current.push(a.pos);
                    }
                    self.current.push(cut());
                    self.flush();
                } else {
                    self.flush();
                }
            }
        }
    }
}

/// A filled quad on the Mercator map or the globe, from its projected
/// corners (position, visible) in the order near-left, near-right, far-left,
/// far-right. Skipped when part of it is behind the globe; drawn on both
/// sides when it straddles the Mercator seam.
pub fn fill_quad_alt(
    view: &MapView,
    mesh: &mut egui::Mesh,
    corners: [(Pos2, bool); 4],
    color: Color32,
    uv: Option<[Pos2; 4]>,
) {
    if corners.iter().any(|c| !c.1) {
        return;
    }
    let mut q = corners.map(|c| c.0);
    let sq = view.bounds();
    let mut shifts = [0.0f32; 3];
    let mut n_shifts = 1;
    if let Some(Alt::Mercator { world_px, .. }) = view.alt {
        let w = world_px as f32;
        let x0 = q[0].x;
        for p in &mut q[1..] {
            if p.x - x0 > w / 2.0 {
                p.x -= w;
            } else if p.x - x0 < -w / 2.0 {
                p.x += w;
            }
        }
        let (lo, hi) = q
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
        // Around a pole: no sensible quad.
        if hi - lo > w * 0.4 {
            return;
        }
        shifts = [0.0, -w, w];
        n_shifts = 3;
    }
    for shift in &shifts[..n_shifts] {
        let q = q.map(|p| p + Vec2::new(*shift, 0.0));
        let (mut lo, mut hi) = (q[0], q[0]);
        for p in &q[1..] {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        if !egui::Rect::from_min_max(lo, hi).intersects(sq) {
            continue;
        }
        let k = mesh.vertices.len() as u32;
        for (n, p) in q.into_iter().enumerate() {
            match uv {
                Some(uv) => mesh.vertices.push(egui::epaint::Vertex {
                    pos: p,
                    uv: uv[n],
                    color,
                }),
                None => mesh.colored_vertex(p, color),
            }
        }
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
}

/// Station A's bearings on the Mercator map or the globe: great circles out
/// to the range of the azimuthal map.
pub fn draw_radials_alt(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    labels: &mut Labeler,
    range_deg: f64,
) {
    let center = view.proj.center();
    let range = range_deg.min(179.5);
    let n = (range / 2.0).ceil().max(1.0) as usize;
    let mut az: f64 = 0.0;
    while az < 360.0 {
        let major = (az as i32) % 30 == 0;
        let pts: Vec<LatLon> = (0..=n)
            .map(|k| destination(center, az, (range * k as f64 / n as f64).to_radians()))
            .collect();
        draw_path(
            painter,
            view,
            &pts,
            if major { style.radial_major } else { style.radial },
            2.0,
        );
        if major {
            if let Some(p) = view.to_screen(pts[n]) {
                labels.place(
                    painter,
                    p,
                    Align2::CENTER_CENTER,
                    &format!("{}°", az as i32),
                    &style.small_font,
                    style.label,
                );
            }
        }
        az += 15.0;
    }
}

/// Distance rings around station A on the Mercator map or the globe, with
/// the same spacing as on the azimuthal map.
pub fn draw_distance_rings_alt(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    labels: &mut Labeler,
    range_deg: f64,
) {
    let center = view.proj.center();
    let max_km = range_deg.to_radians() * EARTH_RADIUS_KM;
    let step = ring_step_km(max_km, 6.0);
    let mut d = step;
    while d < max_km - 1e-6 {
        let deg = (d / EARTH_RADIUS_KM).to_degrees();
        draw_path(painter, view, &small_circle(center, deg, 180), style.rings, 2.0);
        let text = if step >= 1000.0 {
            format!("{} km", (d / 1000.0).round() as i64 * 1000)
        } else {
            format!("{} km", d.round() as i64)
        };
        if let Some(p) = view.to_screen(destination(center, 35.0, deg.to_radians())) {
            labels.place(
                painter,
                p,
                Align2::LEFT_BOTTOM,
                &text,
                &style.small_font,
                style.rings.color,
            );
        }
        d += step;
    }
}

/// E and F2 hop distances around station A on the Mercator map or the globe.
/// The terrain gating of the azimuthal map is not applied here.
pub fn draw_hop_rings_alt(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    labels: &mut Labeler,
    range_deg: f64,
) {
    let center = view.proj.center();
    let max_km = range_deg.to_radians() * EARTH_RADIUS_KM;
    let at = |az: f64, km: f64| destination(center, az, km / EARTH_RADIUS_KM);
    let mut n = 1;
    while n <= 3 && (n as f64) * F2_HOP_KM.0 < max_km {
        let (lo, hi) = (n as f64 * F2_HOP_KM.0, (n as f64 * F2_HOP_KM.1).min(max_km));
        let edge = |km: f64| -> Vec<(Pos2, bool)> {
            (0..=120)
                .map(|k| {
                    let (pos, c) = view.project(at(k as f64 * 3.0, km));
                    (pos, c <= view.max_c)
                })
                .collect()
        };
        let (inner, outer) = (edge(lo), edge(hi));
        let mut mesh = egui::Mesh::default();
        for k in 0..120 {
            fill_quad_alt(
                view,
                &mut mesh,
                [inner[k], inner[k + 1], outer[k], outer[k + 1]],
                style.hop_f,
                None,
            );
        }
        painter.add(Shape::mesh(mesh));
        if let Some(p) = view.to_screen(at(125.0, (lo + hi) / 2.0)) {
            labels.place(
                painter,
                p,
                Align2::CENTER_CENTER,
                &format!(
                    "{n} F2 hop{} {}–{} km",
                    if n > 1 { "s" } else { "" },
                    lo as i64,
                    (n as f64 * F2_HOP_KM.1) as i64
                ),
                &style.small_font,
                Color32::from_rgb(255, 170, 255),
            );
        }
        n += 1;
    }
    let mut n = 1;
    while n <= 4 && (n as f64) * E_HOP_KM < max_km {
        let d_km = n as f64 * E_HOP_KM;
        let ring = small_circle(center, (d_km / EARTH_RADIUS_KM).to_degrees(), 180);
        draw_path(painter, view, &ring, style.hop_e, 2.0);
        if let Some(p) = view.to_screen(at(215.0, d_km)) {
            labels.place(
                painter,
                p,
                Align2::CENTER_CENTER,
                &format!("{n} E hop{} {} km", if n > 1 { "s" } else { "" }, d_km as i64),
                &style.small_font,
                style.hop_e.color,
            );
        }
        n += 1;
    }
}

/// Project and stroke a geographic polyline, clipping to the disc and breaking
/// where the path wraps around the antipode.
///
/// Raw segments that cannot touch the disc are skipped before densification,
/// so a world-spanning line costs almost nothing when the map is zoomed in.
pub fn draw_path(painter: &Painter, view: &MapView, pts: &[LatLon], stroke: Stroke, step_deg: f64) {
    painter.extend(path_shapes(view, pts, stroke, step_deg));
}

/// Project the path once so repeated frames can reuse the clipped lines.
pub fn path_shapes(
    view: &MapView,
    pts: &[LatLon],
    stroke: Stroke,
    step_deg: f64,
) -> impl Iterator<Item = Shape> {
    let to_shape = move |line| Shape::line(line, stroke);
    if pts.len() < 2 {
        return Vec::new().into_iter().map(to_shape);
    }
    let mut pb = PathBuilder {
        view,
        current: Vec::new(),
        strokes: Vec::new(),
    };
    let mut prev = pb.vtx(pts[0]);
    for &p in &pts[1..] {
        let v = pb.vtx(p);
        let arc = angular_distance(prev.ll, v.ll);
        if prev.c.min(v.c) - arc > view.max_c {
            pb.flush();
        } else if arc.to_degrees() > step_deg {
            let dense = densify(&[prev.ll, v.ll], step_deg);
            let mut a = prev;
            for &q in &dense[1..] {
                let b = pb.vtx(q);
                pb.segment(a, b, 0);
                a = b;
            }
        } else {
            pb.segment(prev, v, 0);
        }
        prev = v;
    }
    pb.flush();
    pb.strokes.into_iter().map(to_shape)
}

/// Pick a round spacing (degrees) giving a readable graticule for the current zoom.
pub fn graticule_spacing(max_c_deg: f64) -> f64 {
    match max_c_deg {
        x if x > 60.0 => 15.0,
        x if x > 25.0 => 10.0,
        x if x > 12.0 => 5.0,
        x if x > 6.0 => 2.0,
        _ => 1.0,
    }
}

pub fn draw_radials(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    labels: &mut Labeler,
    long_path: bool,
) {
    let step = if view.radius_px > 350.0 { 10.0 } else { 15.0 };
    let mut az: f64 = 0.0;
    while az < 360.0 {
        let dir = view.dir(az);
        let major = (az as i32) % 30 == 0;
        let stroke = if major {
            style.radial_major
        } else {
            style.radial
        };
        painter.line_segment(
            [view.center_px, view.center_px + dir * view.radius_px],
            stroke,
        );
        if major || view.radius_px > 450.0 {
            let lp = view.center_px + dir * (view.radius_px + view.rim_label_offset);
            label(
                painter,
                lp,
                Align2::CENTER_CENTER,
                &format!("{}°", az as i32),
                &style.small_font,
                if (az - view.top_az_deg).rem_euclid(360.0) < 1e-6 && view.top_az_deg != 0.0 {
                    Color32::from_rgb(255, 230, 150)
                } else {
                    style.label
                },
            );
            if long_path && major {
                let inner = view.center_px + dir * (view.radius_px - 12.0);
                let lp_az = (az as i32 + 180) % 360;
                labels.place(
                    painter,
                    inner,
                    Align2::CENTER_CENTER,
                    &format!("LP {lp_az}°"),
                    &style.small_font,
                    style.long_path,
                );
            }
        }
        az += step;
    }
    // Centre marker.
    let c = view.center_px;
    painter.circle_stroke(c, 4.0, Stroke::new(1.5, Color32::WHITE));
    painter.line_segment(
        [c - Vec2::new(8.0, 0.0), c + Vec2::new(8.0, 0.0)],
        Stroke::new(1.0, Color32::WHITE),
    );
    painter.line_segment(
        [c - Vec2::new(0.0, 8.0), c + Vec2::new(0.0, 8.0)],
        Stroke::new(1.0, Color32::WHITE),
    );
}

/// A map pin with its tip on `p`: the point a right-click menu is open for.
pub fn draw_pin(painter: &Painter, view: &MapView, p: LatLon) {
    let (tip, _) = view.project(p);
    let fill = Color32::from_rgb(235, 60, 60);
    let outline = Stroke::new(1.5, Color32::from_rgb(90, 10, 10));
    let head = tip - Vec2::new(0.0, 22.0);
    let r = 9.0;
    // Teardrop: a round head tapering to the tip.
    painter.add(Shape::convex_polygon(
        vec![
            tip,
            head + Vec2::new(-r * 0.87, r * 0.5),
            head + Vec2::new(r * 0.87, r * 0.5),
        ],
        fill,
        Stroke::NONE,
    ));
    painter.line_segment([tip, head + Vec2::new(-r * 0.87, r * 0.5)], outline);
    painter.line_segment([tip, head + Vec2::new(r * 0.87, r * 0.5)], outline);
    painter.circle(head, r, fill, outline);
    // Cover the outline where the head meets the taper.
    painter.circle_filled(head + Vec2::new(0.0, 2.5), r - 2.5, fill);
    painter.circle_filled(head, 3.2, Color32::WHITE);
}

/// The place found by the location search: its outline when it has one
/// (grid square, H3 cell), a ringed marker and its name.
pub fn draw_search_highlight(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    found: &crate::places::Found,
) {
    let color = Color32::from_rgb(255, 70, 220);
    if !found.outline.is_empty() {
        draw_path(
            painter,
            view,
            &found.outline,
            Stroke::new(4.0, Color32::BLACK),
            0.5,
        );
        draw_path(painter, view, &found.outline, Stroke::new(2.0, color), 0.5);
    }
    // A country is shown by its boundary: every ring, islands included.
    let rings = found
        .country
        .and_then(crate::borders::country_outline)
        .unwrap_or(&[]);
    for width_color in [(4.5, Color32::BLACK), (2.5, color)] {
        for ring in rings {
            draw_path(
                painter,
                view,
                ring,
                Stroke::new(width_color.0, width_color.1),
                0.5,
            );
        }
    }
    let Some(pos) = view.to_screen(found.center) else {
        return;
    };
    let offset = if rings.is_empty() {
        for (r, w) in [(13.0, 2.5), (5.0, 2.0)] {
            painter.circle_stroke(pos, r, Stroke::new(w + 1.5, Color32::BLACK));
            painter.circle_stroke(pos, r, Stroke::new(w, color));
        }
        Vec2::new(17.0, -10.0)
    } else {
        // The name sits at the country's centre, with no placemark.
        painter.circle_filled(pos, 3.0, Color32::BLACK);
        painter.circle_filled(pos, 2.0, color);
        Vec2::new(7.0, 0.0)
    };
    label(
        painter,
        pos + offset,
        Align2::LEFT_CENTER,
        &found.label,
        &style.label_font,
        color,
    );
}

/// Saved library locations as named pin markers.
pub fn draw_saved_locations(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    marks: &[(LatLon, &str)],
    labels: &mut Labeler,
) {
    let fill = Color32::from_rgb(255, 170, 60);
    for (p, name) in marks {
        let Some(pos) = view.to_screen(*p) else {
            continue;
        };
        let r = 4.5;
        painter.add(Shape::convex_polygon(
            vec![
                pos + Vec2::new(0.0, -r),
                pos + Vec2::new(r, 0.0),
                pos + Vec2::new(0.0, r),
                pos + Vec2::new(-r, 0.0),
            ],
            fill,
            Stroke::new(1.0, Color32::BLACK),
        ));
        labels.place(
            painter,
            pos + Vec2::new(7.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            &style.small_font,
            fill,
        );
    }
}

/// Draw a geographic path and repeat a label along its visible length.
#[allow(clippy::too_many_arguments)]
pub fn draw_labeled_path(
    painter: &Painter,
    view: &MapView,
    pts: &[LatLon],
    stroke: Stroke,
    step_deg: f64,
    labels: &mut Labeler,
    text: &str,
    color: Color32,
    font: &FontId,
    spacing_px: f32,
) {
    draw_path(painter, view, pts, stroke, step_deg);
    let mut acc = spacing_px * 0.6; // first label fairly early
    let mut prev: Option<Pos2> = None;
    for &p in pts {
        match view.to_screen(p) {
            Some(pos) => {
                if let Some(pp) = prev {
                    let d = (pos - pp).length();
                    if d < view.radius_px {
                        acc += d;
                    }
                }
                if acc >= spacing_px
                    && labels.place(painter, pos, Align2::CENTER_CENTER, text, font, color)
                {
                    acc = 0.0;
                }
                prev = Some(pos);
            }
            None => prev = None,
        }
    }
}

/// Small circle of angular radius `radius_deg` around `center`.
pub fn small_circle(center: LatLon, radius_deg: f64, n: usize) -> Vec<LatLon> {
    (0..=n)
        .map(|k| destination(center, 360.0 * k as f64 / n as f64, radius_deg.to_radians()))
        .collect()
}

fn parallel(lat: f64, lon_from: f64, lon_to: f64, step: f64) -> Vec<LatLon> {
    let n = ((lon_to - lon_from) / step).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| LatLon::new(lat, lon_from + (lon_to - lon_from) * k as f64 / n as f64))
        .collect()
}

fn meridian(lon: f64, lat_from: f64, lat_to: f64, step: f64) -> Vec<LatLon> {
    let n = ((lat_to - lat_from) / step).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| LatLon::new(lat_from + (lat_to - lat_from) * k as f64 / n as f64, lon))
        .collect()
}

fn fmt_lat(lat: f64) -> String {
    if lat == 0.0 {
        "0°".into()
    } else if lat > 0.0 {
        format!("{}°N", trim(lat))
    } else {
        format!("{}°S", trim(-lat))
    }
}

fn fmt_lon(lon: f64) -> String {
    let l = geo::normalize_lon(lon);
    if l == 0.0 || l == 180.0 {
        format!("{}°", trim(l))
    } else if l > 0.0 {
        format!("{}°E", trim(l))
    } else {
        format!("{}°W", trim(-l))
    }
}

fn trim(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

pub fn draw_latitude_lines(painter: &Painter, view: &MapView, style: &Style, labels: &mut Labeler) {
    let max_deg = view.span_deg();
    let spacing = graticule_spacing(max_deg);
    let center = view.focus();
    let mut lat = -90.0 + spacing;
    while lat < 90.0 - 1e-9 {
        if (lat - 0.0f64).abs() < 1e-9
            || angular_distance(center, LatLon::new(lat, center.lon)).to_degrees() <= max_deg + 90.0
        {
            let stroke = if lat.abs() < 1e-9 {
                Stroke::new(style.graticule.width * 1.6, style.graticule.color)
            } else {
                style.graticule
            };
            draw_path(
                painter,
                view,
                &parallel(lat, -180.0, 180.0, 2.0),
                stroke,
                2.0,
            );
            if let Some(p) = view.to_screen(LatLon::new(lat, center.lon)) {
                labels.place(
                    painter,
                    p + Vec2::new(3.0, 0.0),
                    Align2::LEFT_CENTER,
                    &fmt_lat(lat),
                    &style.small_font,
                    style.label,
                );
            }
        }
        lat += spacing;
    }
}

pub fn draw_longitude_lines(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    labels: &mut Labeler,
) {
    let max_deg = view.span_deg();
    let spacing = graticule_spacing(max_deg);
    let center = view.focus();
    let mut lon: f64 = -180.0;
    while lon < 180.0 - 1e-9 {
        let stroke = if lon.abs() < 1e-9 || (lon - 180.0).abs() < 1e-9 {
            Stroke::new(style.graticule.width * 1.6, style.graticule.color)
        } else {
            style.graticule
        };
        draw_path(painter, view, &meridian(lon, -90.0, 90.0, 2.0), stroke, 2.0);
        if let Some(p) = view.to_screen(LatLon::new(center.lat, lon)) {
            labels.place(
                painter,
                p + Vec2::new(0.0, -3.0),
                Align2::CENTER_BOTTOM,
                &fmt_lon(lon),
                &style.small_font,
                style.label,
            );
        }
        lon += spacing;
    }
}

/// Nice round ring spacing in km for roughly `target` rings.
pub fn ring_step_km(max_km: f64, target: f64) -> f64 {
    let raw = max_km / target;
    let mag = 10f64.powf(raw.log10().floor());
    let candidates = [1.0, 2.0, 2.5, 5.0, 10.0];
    let mut best = mag;
    for c in candidates {
        let v = c * mag;
        if (v - raw).abs() < (best - raw).abs() {
            best = v;
        }
    }
    best
}

pub fn draw_distance_rings(painter: &Painter, view: &MapView, style: &Style, labels: &mut Labeler) {
    let max_km = view.max_c * EARTH_RADIUS_KM;
    let step = ring_step_km(max_km, 6.0);
    let px_per_km = view.radius_px as f64 / max_km;
    // Labels sit on a bearing between the radials, clear of the lat/lon labels.
    let az = 35f64.to_radians();
    let dir = Vec2::new(az.sin() as f32, -(az.cos() as f32));
    let mut d = step;
    while d < max_km - 1e-6 {
        let r = (d * px_per_km) as f32;
        if r > view.radius_px - 10.0 {
            break;
        }
        painter.circle_stroke(view.center_px, r, style.rings);
        let text = if step >= 1000.0 {
            format!("{} km", (d / 1000.0).round() as i64 * 1000)
        } else {
            format!("{} km", d.round() as i64)
        };
        labels.place(
            painter,
            view.center_px + dir * (r + 2.0),
            Align2::LEFT_BOTTOM,
            &text,
            &style.small_font,
            style.rings.color,
        );
        d += step;
    }
    // Rim.
    painter.circle_stroke(
        view.center_px,
        view.radius_px,
        Stroke::new(1.5, Color32::from_gray(200)),
    );
}

pub fn draw_maidenhead(painter: &Painter, view: &MapView, style: &Style, labels: &mut Labeler) {
    let max_deg = view.span_deg();
    let center = view.focus();
    let ppd = view.px_per_degree();

    // Fields: 20 x 10 degrees.
    let mut lon = -180.0;
    while lon <= 180.0 {
        draw_path(
            painter,
            view,
            &meridian(lon, -90.0, 90.0, 2.0),
            style.maidenhead_field,
            2.0,
        );
        lon += 20.0;
    }
    let mut lat = -80.0;
    while lat <= 80.0 {
        draw_path(
            painter,
            view,
            &parallel(lat, -180.0, 180.0, 2.0),
            style.maidenhead_field,
            2.0,
        );
        lat += 10.0;
    }
    // Field labels where the cell is large enough on screen.
    for fi in 0..18 {
        for fj in 0..18 {
            let lon_c = -180.0 + fi as f64 * 20.0 + 10.0;
            let lat_c = -90.0 + fj as f64 * 10.0 + 5.0;
            let cell = LatLon::new(lat_c, lon_c);
            let cell_px = 20.0 * lat_c.to_radians().cos() * ppd;
            if cell_px < 30.0 {
                continue;
            }
            if view.alt.is_none() && angular_distance(center, cell).to_degrees() > max_deg - 2.0 {
                continue;
            }
            if let Some(p) = view.to_screen(cell) {
                let font = if max_deg < 60.0 {
                    &style.label_font
                } else {
                    &style.small_font
                };
                labels.place(
                    painter,
                    p,
                    Align2::CENTER_CENTER,
                    &geo::maidenhead::encode(cell, 2),
                    font,
                    style.maidenhead_field.color,
                );
            }
        }
    }

    // Squares: 2 x 1 degrees, only when zoomed in enough.
    if max_deg <= 25.0 {
        let span = max_deg + 2.0;
        let lat_lo = (center.lat - span).max(-90.0).floor();
        let lat_hi = (center.lat + span).min(90.0).ceil();
        let lon_span = if center.lat.abs() > 80.0 {
            180.0
        } else {
            (span / center.lat.to_radians().cos()).min(180.0)
        };
        let lon_lo = ((center.lon - lon_span) / 2.0).floor() * 2.0;
        let lon_hi = ((center.lon + lon_span) / 2.0).ceil() * 2.0;
        let mut lon = lon_lo;
        while lon <= lon_hi {
            if (lon.rem_euclid(20.0)).abs() > 1e-9 {
                draw_path(
                    painter,
                    view,
                    &meridian(geo::normalize_lon(lon), lat_lo, lat_hi, 1.0),
                    style.maidenhead_square,
                    1.0,
                );
            }
            lon += 2.0;
        }
        let mut lat = lat_lo;
        while lat <= lat_hi {
            if (lat.rem_euclid(10.0)).abs() > 1e-9 {
                draw_path(
                    painter,
                    view,
                    &parallel(lat, lon_lo, lon_hi, 1.0),
                    style.maidenhead_square,
                    1.0,
                );
            }
            lat += 1.0;
        }
        if max_deg <= 12.0 {
            let mut lat = lat_lo;
            while lat < lat_hi {
                let mut lon = lon_lo;
                while lon < lon_hi {
                    let cell = LatLon::new(lat + 0.5, geo::normalize_lon(lon + 1.0));
                    let cell_px = 2.0 * cell.lat.to_radians().cos() * ppd;
                    if cell_px >= 34.0 {
                        if let Some(p) = view.to_screen(cell) {
                            labels.place(
                                painter,
                                p,
                                Align2::CENTER_CENTER,
                                &geo::maidenhead::encode(cell, 4),
                                &style.small_font,
                                style.maidenhead_square.color,
                            );
                        }
                    }
                    lon += 2.0;
                }
                lat += 1.0;
            }
        }
    }
}

pub fn draw_terminator(painter: &Painter, view: &MapView, style: &Style, subsolar: LatLon) {
    let pts: Vec<LatLon> = (0..=360)
        .map(|b| destination(subsolar, b as f64, std::f64::consts::FRAC_PI_2))
        .collect();
    draw_path(painter, view, &pts, style.terminator, 0.5);
    // Sun marker.
    if let Some(p) = view.to_screen(subsolar) {
        painter.circle_filled(p, 5.0, Color32::from_rgb(255, 210, 60));
        painter.circle_stroke(p, 7.5, Stroke::new(1.0, Color32::from_rgb(255, 150, 0)));
    }
}

pub fn draw_geomagnetic(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    frame: &DipoleFrame,
    labels: &mut Labeler,
) {
    let max_deg = view.span_deg();
    let spacing = graticule_spacing(max_deg).max(5.0);
    let center = view.focus();
    let (c_mlat, c_mlon) = frame.to_magnetic(center);

    // Geomagnetic parallels (small circles around the dipole pole).
    let mut mlat = -90.0 + spacing;
    while mlat < 90.0 - 1e-9 {
        let pts: Vec<LatLon> = (0..=180)
            .map(|k| frame.to_geographic(mlat, -180.0 + 2.0 * k as f64))
            .collect();
        let stroke = if mlat.abs() < 1e-9 {
            Stroke::new(style.geomag.width * 1.8, style.geomag.color)
        } else {
            style.geomag
        };
        draw_path(painter, view, &pts, stroke, 2.0);
        if let Some(p) = view.to_screen(frame.to_geographic(mlat, c_mlon)) {
            labels.place(
                painter,
                p + Vec2::new(3.0, 0.0),
                Align2::LEFT_CENTER,
                &format!("{} mag", fmt_lat(mlat)),
                &style.small_font,
                style.geomag.color,
            );
        }
        mlat += spacing;
    }
    // Geomagnetic meridians.
    let mut mlon = -180.0;
    while mlon < 180.0 - 1e-9 {
        let pts: Vec<LatLon> = (0..=90)
            .map(|k| frame.to_geographic(-90.0 + 2.0 * k as f64, mlon))
            .collect();
        draw_path(painter, view, &pts, style.geomag, 2.0);
        if let Some(p) = view.to_screen(frame.to_geographic(c_mlat, mlon)) {
            labels.place(
                painter,
                p + Vec2::new(0.0, -3.0),
                Align2::CENTER_BOTTOM,
                &format!("{} mag", fmt_lon(mlon)),
                &style.small_font,
                style.geomag.color,
            );
        }
        mlon += spacing;
    }
    // Poles.
    for (p, name) in [
        (frame.north_pole, "Geomagnetic N pole"),
        (frame.to_geographic(-90.0, 0.0), "Geomagnetic S pole"),
    ] {
        if let Some(s) = view.to_screen(p) {
            painter.circle_stroke(s, 5.0, Stroke::new(1.5, style.geomag.color));
            painter.circle_filled(s, 2.0, style.geomag.color);
            labels.place(
                painter,
                s + Vec2::new(8.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                &style.small_font,
                style.geomag.color,
            );
        }
    }
}

/// Solar zenith angle contours: small circles around the sub-solar point.
/// D-layer absorption scales roughly with cos(χ)^0.75, so cos χ is shown too.
pub fn draw_solar_zenith(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    subsolar: LatLon,
    labels: &mut Labeler,
) {
    for chi in [15.0f64, 30.0, 45.0, 60.0, 75.0] {
        let pts = small_circle(subsolar, chi, 360);
        let text = format!("χ {}°  cos {:.2}", chi as i32, chi.to_radians().cos());
        draw_labeled_path(
            painter,
            view,
            &pts,
            style.sza,
            1.0,
            labels,
            &text,
            style.sza.color,
            &style.small_font,
            420.0,
        );
    }
    if let Some(p) = view.to_screen(subsolar) {
        labels.place(
            painter,
            p + Vec2::new(10.0, 0.0),
            Align2::LEFT_CENTER,
            "sub-solar",
            &style.small_font,
            style.sza.color,
        );
    }
}

/// Ionospheric layer heights (km) used for the altitude terminators.
pub const LAYER_HEIGHTS_KM: [(&str, f64); 3] =
    [("D 70 km", 70.0), ("E 110 km", 110.0), ("F 300 km", 300.0)];

/// Angular radius from the sub-solar point of the sunset line at altitude `h_km`.
pub fn terminator_radius_deg(h_km: f64) -> f64 {
    90.0 + (EARTH_RADIUS_KM / (EARTH_RADIUS_KM + h_km))
        .acos()
        .to_degrees()
}

/// Terminators at D, E and F layer heights. The band between the ground
/// terminator and the F line is the real grey line.
pub fn draw_altitude_terminators(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    subsolar: LatLon,
    labels: &mut Labeler,
) {
    let strokes = [style.term_d, style.term_e, style.term_f];
    for ((name, h), stroke) in LAYER_HEIGHTS_KM.iter().zip(strokes) {
        let pts = small_circle(subsolar, terminator_radius_deg(*h), 720);
        draw_labeled_path(
            painter,
            view,
            &pts,
            stroke,
            0.5,
            labels,
            name,
            stroke.color,
            &style.small_font,
            500.0,
        );
    }
}

/// Magnetic local time meridians in the centred-dipole frame. MLT 12 is the
/// geomagnetic meridian through the sub-solar point.
pub fn draw_mlt_grid(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    frame: &DipoleFrame,
    subsolar: LatLon,
    labels: &mut Labeler,
) {
    let (_, sub_mlon) = frame.to_magnetic(subsolar);
    let (c_mlat, _) = frame.to_magnetic(view.focus());
    let label_lat = c_mlat.clamp(-70.0, 70.0);
    for hour in 0..24 {
        let mlon = sub_mlon + (hour as f64 - 12.0) * 15.0;
        let pts: Vec<LatLon> = (0..=85)
            .map(|k| frame.to_geographic(-85.0 + 2.0 * k as f64, mlon))
            .collect();
        let bold = hour % 6 == 0;
        let stroke = if bold {
            Stroke::new(style.mlt.width * 1.8, style.mlt.color)
        } else {
            style.mlt
        };
        draw_path(painter, view, &pts, stroke, 2.0);
        if bold || view.radius_px > 450.0 {
            if let Some(p) = view.to_screen(frame.to_geographic(label_lat, mlon)) {
                labels.place(
                    painter,
                    p + Vec2::new(0.0, -3.0),
                    Align2::CENTER_BOTTOM,
                    &format!("{hour:02} MLT"),
                    &style.small_font,
                    style.mlt.color,
                );
            }
        }
    }
    // Magnetic equator for reference.
    let eq: Vec<LatLon> = (0..=180)
        .map(|k| frame.to_geographic(0.0, -180.0 + 2.0 * k as f64))
        .collect();
    draw_path(painter, view, &eq, Stroke::new(0.7, style.mlt.color), 2.0);
}

/// Iso-lines of a scalar field, with per-level stroke and label.
pub fn draw_contours(
    painter: &Painter,
    view: &MapView,
    contours: &[(f64, Vec<Vec<LatLon>>)],
    stroke_for: impl Fn(f64) -> Stroke,
    text_for: impl Fn(f64) -> String,
    font: &FontId,
    labels: &mut Labeler,
) {
    for (level, lines) in contours {
        let stroke = stroke_for(*level);
        let text = text_for(*level);
        for line in lines {
            draw_labeled_path(
                painter,
                view,
                line,
                stroke,
                1.0,
                labels,
                &text,
                stroke.color,
                font,
                380.0,
            );
        }
    }
}

/// Mark the magnetic conjugate point of the map centre and the path to it.
pub fn draw_conjugate(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    conjugate: LatLon,
    labels: &mut Labeler,
) {
    let path = [view.proj.center(), conjugate];
    if view.alt.is_some() {
        // The great circle to it, and a mark where it is in view.
        draw_path(painter, view, &path, Stroke::new(1.2, style.conjugate), 1.0);
        if let Some(end) = view.to_screen(conjugate) {
            painter.circle_stroke(end, 6.0, Stroke::new(1.5, style.conjugate));
            labels.place(
                painter,
                end + Vec2::new(10.0, 0.0),
                Align2::LEFT_CENTER,
                &format!("Conjugate {:.1}°, {:.1}°", conjugate.lat, conjugate.lon),
                &style.small_font,
                style.conjugate,
            );
        }
        return;
    }
    let (end, c) = view.project(conjugate);
    let visible = c <= view.max_c;
    let end_px = if visible {
        end
    } else {
        let d = end - view.center_px;
        view.center_px + d * (view.radius_px / d.length().max(1.0))
    };
    let pts = [view.center_px, end_px];
    for shape in Shape::dashed_line(&pts, Stroke::new(1.2, style.conjugate), 8.0, 6.0) {
        painter.add(shape);
    }
    let _ = path;
    if visible {
        let s = 7.0;
        painter.add(Shape::convex_polygon(
            vec![
                end + Vec2::new(0.0, -s),
                end + Vec2::new(s, 0.0),
                end + Vec2::new(0.0, s),
                end + Vec2::new(-s, 0.0),
            ],
            Color32::from_rgba_unmultiplied(255, 110, 255, 90),
            Stroke::new(1.5, style.conjugate),
        ));
        let text = format!("Conjugate {:.1}°, {:.1}°", conjugate.lat, conjugate.lon);
        labels.place(
            painter,
            end + Vec2::new(10.0, 0.0),
            Align2::LEFT_CENTER,
            &text,
            &style.small_font,
            style.conjugate,
        );
    } else {
        let dir = (end_px - view.center_px).normalized();
        labels.place(
            painter,
            end_px - dir * 14.0,
            Align2::CENTER_CENTER,
            "to conjugate",
            &style.small_font,
            style.conjugate,
        );
    }
}

/// Typical single-hop ranges in km.
pub const E_HOP_KM: f64 = 2000.0;
pub const F2_HOP_KM: (f64, f64) = (3000.0, 4000.0);

/// E and F2 hop-distance rings plus the antipode.
/// Reflection heights used for the hop geometry, km. 350 km for F2 is the
/// height at which a single hop reaches the band's 4000 km edge at a 0° take-off.
pub const E_LAYER_KM: f64 = 110.0;
pub const F2_LAYER_KM: f64 = 350.0;

/// Elevation (take-off) angle in degrees needed to reach ground range
/// `range_km` in `hops` equal hops via a mirror layer at `layer_km`.
/// Negative when the range exceeds what that layer can span in that many hops.
pub fn takeoff_angle_deg(range_km: f64, hops: u32, layer_km: f64) -> f64 {
    let d = range_km / hops.max(1) as f64;
    let half = d / (2.0 * EARTH_RADIUS_KM);
    let ratio = EARTH_RADIUS_KM / (EARTH_RADIUS_KM + layer_km);
    ((half.cos() - ratio) / half.sin()).atan().to_degrees()
}

/// Per-azimuth test of whether a path with the given take-off angle clears the terrain.
struct TerrainGate<'a> {
    top_az_deg: f64,
    t: &'a crate::terrain::TerrainResult,
}

impl TerrainGate<'_> {
    const BINS: usize = 720;

    /// Highest terrain horizon within one 0.5° bin (conservative).
    fn horizon_deg(&self, bin: usize) -> f32 {
        use crate::terrain::N_AZ;
        let per = N_AZ / Self::BINS;
        let start = bin * per;
        (start..start + per)
            .map(|i| self.t.horizon_angle_deg[i % N_AZ])
            .fold(f32::MIN, f32::max)
    }

    fn clear(&self, bin: usize, takeoff_deg: f64) -> bool {
        takeoff_deg >= 0.0 && takeoff_deg >= f64::from(self.horizon_deg(bin))
    }

    fn dir(&self, bin_edge: usize) -> Vec2 {
        screen_dir(360.0 * bin_edge as f64 / Self::BINS as f64, self.top_az_deg)
    }
}

/// E and F2 hop-distance rings plus the antipode. With `terrain`, parts of the
/// rings whose required take-off angle is below the terrain horizon at that
/// azimuth are left transparent.
pub fn draw_hop_rings(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    labels: &mut Labeler,
    terrain: Option<&crate::terrain::TerrainResult>,
) {
    let max_km = view.max_c * EARTH_RADIUS_KM;
    let px_per_km = view.radius_px as f64 / max_km;
    // Label direction between the ring labels (35°) and the east radial.
    let az = 125f64.to_radians();
    let dir = Vec2::new(az.sin() as f32, -(az.cos() as f32));
    let gate = terrain.map(|t| TerrainGate {
        t,
        top_az_deg: view.top_az_deg,
    });

    // F2 bands: n hops span n*3000 .. n*4000 km (beyond three hops the bands merge).
    let mut n = 1;
    while n <= 3 && (n as f64) * F2_HOP_KM.0 < max_km {
        let (lo, hi) = (n as f64 * F2_HOP_KM.0, (n as f64 * F2_HOP_KM.1).min(max_km));
        let r_lo = (lo * px_per_km) as f32;
        let r_hi = (hi * px_per_km) as f32;
        let width = r_hi - r_lo;
        if width > 0.5 {
            match &gate {
                None => {
                    painter.circle_stroke(
                        view.center_px,
                        (r_lo + r_hi) / 2.0,
                        Stroke::new(width, style.hop_f),
                    );
                }
                Some(g) => {
                    // Radial sub-bands so the possible/impossible edge follows the geometry.
                    const SUB: usize = 10;
                    let mut mesh = egui::Mesh::default();
                    for s in 0..SUB {
                        let d0 = lo + (hi - lo) * s as f64 / SUB as f64;
                        let d1 = lo + (hi - lo) * (s + 1) as f64 / SUB as f64;
                        let takeoff = takeoff_angle_deg((d0 + d1) / 2.0, n, F2_LAYER_KM);
                        let (p0, p1) = ((d0 * px_per_km) as f32, (d1 * px_per_km) as f32);
                        for b in 0..TerrainGate::BINS {
                            if !g.clear(b, takeoff) {
                                continue;
                            }
                            let (e0, e1) = (g.dir(b), g.dir(b + 1));
                            let k = mesh.vertices.len() as u32;
                            mesh.colored_vertex(view.center_px + e0 * p0, style.hop_f);
                            mesh.colored_vertex(view.center_px + e0 * p1, style.hop_f);
                            mesh.colored_vertex(view.center_px + e1 * p0, style.hop_f);
                            mesh.colored_vertex(view.center_px + e1 * p1, style.hop_f);
                            mesh.add_triangle(k, k + 1, k + 2);
                            mesh.add_triangle(k + 1, k + 3, k + 2);
                        }
                    }
                    painter.add(Shape::mesh(mesh));
                }
            }
            let text = format!(
                "{n} F2 hop{} {}–{} km",
                if n > 1 { "s" } else { "" },
                lo as i64,
                (n as f64 * F2_HOP_KM.1) as i64
            );
            labels.place(
                painter,
                view.center_px + dir * ((r_lo + r_hi) / 2.0),
                Align2::CENTER_CENTER,
                &text,
                &style.small_font,
                Color32::from_rgb(255, 170, 255),
            );
        }
        n += 1;
    }
    // E hops: dashed circles at multiples of 2000 km.
    let mut n = 1;
    while n <= 4 && (n as f64) * E_HOP_KM < max_km {
        let d_km = n as f64 * E_HOP_KM;
        let r = (d_km * px_per_km) as f32;
        match &gate {
            None => {
                let pts = circle_points(view.center_px, r, 180);
                for shape in Shape::dashed_line(&pts, style.hop_e, 6.0, 5.0) {
                    painter.add(shape);
                }
            }
            Some(g) => {
                let takeoff = takeoff_angle_deg(d_km, n, E_LAYER_KM);
                let mut run: Vec<Pos2> = Vec::new();
                for b in 0..=TerrainGate::BINS {
                    let open = b < TerrainGate::BINS && g.clear(b, takeoff);
                    if open {
                        if run.is_empty() {
                            run.push(view.center_px + g.dir(b) * r);
                        }
                        run.push(view.center_px + g.dir(b + 1) * r);
                    } else if run.len() >= 2 {
                        for shape in
                            Shape::dashed_line(&std::mem::take(&mut run), style.hop_e, 6.0, 5.0)
                        {
                            painter.add(shape);
                        }
                    } else {
                        run.clear();
                    }
                }
            }
        }
        let text = format!(
            "{n} E hop{} {} km",
            if n > 1 { "s" } else { "" },
            d_km as i64
        );
        let az2 = 215f64.to_radians();
        let dir2 = Vec2::new(az2.sin() as f32, -(az2.cos() as f32));
        labels.place(
            painter,
            view.center_px + dir2 * r,
            Align2::CENTER_CENTER,
            &text,
            &style.small_font,
            style.hop_e.color,
        );
        n += 1;
    }
    // Antipode.
    let c = view.proj.center();
    let antipode = LatLon::new(-c.lat, geo::normalize_lon(c.lon + 180.0));
    if view.max_c >= std::f64::consts::PI - 1e-9 {
        let top = view.center_px + Vec2::new(0.0, -view.radius_px);
        painter.circle_stroke(
            view.center_px,
            view.radius_px,
            Stroke::new(2.5, Color32::from_rgba_unmultiplied(255, 90, 90, 200)),
        );
        labels.place(
            painter,
            top + Vec2::new(0.0, 16.0),
            Align2::CENTER_TOP,
            &format!(
                "antipode rim: {}°, {}°",
                fmt_deg(antipode.lat),
                fmt_deg(antipode.lon)
            ),
            &style.small_font,
            Color32::from_rgb(255, 120, 120),
        );
    }
}

fn circle_points(center: Pos2, r: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / n as f32;
            center + Vec2::new(a.sin() * r, -a.cos() * r)
        })
        .collect()
}

/// Format a latitude or longitude without rounding away typed precision
/// (up to six decimals, trailing zeros trimmed).
pub fn fmt_deg(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// Height of the horizon ring band outside the disc, in points.
pub const HORIZON_RING_HEIGHT: f32 = 64.0;
/// Gap between the disc rim and the 0° horizon circle.
pub const HORIZON_RING_GAP: f32 = 6.0;

/// Screen geometry of the horizon ring for one result and disc size.
pub struct RingGeometry {
    /// Radius of the 0° horizon circle.
    pub r0: f32,
    pub px_per_deg: f32,
    /// Angular step between rings and the top of the scale, degrees.
    pub step: f32,
    pub top: f32,
}

impl RingGeometry {
    pub fn new(disc_radius_px: f32, t: &crate::terrain::TerrainResult) -> Self {
        let r0 = disc_radius_px + HORIZON_RING_GAP;
        let max_angle = t.horizon_angle_deg.iter().cloned().fold(0.0f32, f32::max);
        // Ring step and scale: at most four rings so the labels stay readable.
        let step = [0.25f32, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0]
            .into_iter()
            .find(|s| max_angle.max(0.5) / s <= 4.0)
            .unwrap_or(15.0);
        let top = ((max_angle.max(0.5) / step).ceil() * step).max(step);
        Self {
            r0,
            px_per_deg: HORIZON_RING_HEIGHT / top,
            step,
            top,
        }
    }

    /// Screen radius for a horizon angle (slightly negative angles dip inward).
    pub fn radius_of(&self, angle: f32) -> f32 {
        let dip_px = HORIZON_RING_GAP - 1.0;
        self.r0 + (angle * self.px_per_deg).clamp(-dip_px, HORIZON_RING_HEIGHT + 4.0)
    }

    /// Outer edge of the band, for hit testing.
    pub fn outer_radius(&self) -> f32 {
        self.r0 + HORIZON_RING_HEIGHT + 6.0
    }

    /// Screen direction of true azimuth `az_deg` with `top_az_deg` at the top.
    pub fn dir_of_deg(az_deg: f64, top_az_deg: f64) -> Vec2 {
        screen_dir(az_deg, top_az_deg)
    }
}

/// Terrain horizon drawn as a panorama around the rim: the 0° horizon is a
/// fixed circle just outside the disc and the obstruction angle of the terrain
/// rises outward from it, with rings at round angular steps. Screen-space
/// only, so it does not change with the map zoom.
#[allow(clippy::too_many_arguments)]
pub fn draw_horizon_ring(
    painter: &Painter,
    center_px: Pos2,
    disc_radius_px: f32,
    t: &crate::terrain::TerrainResult,
    scale: &crate::terrain::RingScale,
    style: &Style,
    show_terrain: bool,
    show_lines: bool,
    top_az_deg: f64,
) {
    use crate::terrain::{AZ_STEP_DEG, N_AZ};
    let g = RingGeometry::new(disc_radius_px, t);
    let (r0, step, top) = (g.r0, g.step, g.top);
    let radius_of = |angle: f32| g.radius_of(angle);
    let dir_of = |ai: usize| RingGeometry::dir_of_deg(ai as f64 * AZ_STEP_DEG, top_az_deg);

    // Background band.
    painter.circle_stroke(
        center_px,
        r0 + HORIZON_RING_HEIGHT / 2.0,
        Stroke::new(
            HORIZON_RING_HEIGHT,
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        ),
    );

    if show_lines {
        // Grey angular-elevation rings and their labels.
        let mut a = step;
        while a <= top + 1e-6 {
            painter.circle_stroke(
                center_px,
                radius_of(a),
                Stroke::new(0.6, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
            );
            let lp = center_px + dir_of(20) * radius_of(a);
            let txt = if step < 1.0 {
                format!("{a}°")
            } else {
                format!("{a:.0}°")
            };
            label(
                painter,
                lp + Vec2::new(4.0, 0.0),
                Align2::LEFT_CENTER,
                &txt,
                &style.small_font,
                Color32::from_gray(210),
            );
            a += step;
        }
    }
    if !show_terrain {
        return;
    }

    // Terrain silhouette as a triangle strip between the horizon circle and the
    // profile, coloured per azimuth by the selected quantity.
    let mut mesh = egui::Mesh::default();
    for ai in 0..=N_AZ {
        let i = ai % N_AZ;
        let d = dir_of(ai);
        let a = t.horizon_angle_deg[i];
        let c = scale.color(scale.value(t, i));
        let fill = Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, 210);
        mesh.colored_vertex(center_px + d * r0, fill);
        mesh.colored_vertex(center_px + d * radius_of(a), fill);
        if ai > 0 {
            let k = (ai * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    painter.add(Shape::mesh(mesh));

    // Profile line and the fixed 0° horizon circle.
    let pts: Vec<Pos2> = (0..=N_AZ)
        .map(|ai| center_px + dir_of(ai) * radius_of(t.horizon_angle_deg[ai % N_AZ]))
        .collect();
    painter.add(Shape::line(
        pts,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 160)),
    ));
    painter.circle_stroke(
        center_px,
        r0,
        Stroke::new(1.4, Color32::from_rgb(120, 220, 255)),
    );
}

/// Take-off angle ring inside the disc, fixed in size relative to the map:
/// green where no terrain reaches `threshold_deg` or above at that azimuth,
/// red where it does. Screen-space only, so it does not change with zoom.
pub fn draw_takeoff_ring(
    painter: &Painter,
    center_px: Pos2,
    disc_radius_px: f32,
    t: &crate::terrain::TerrainResult,
    threshold_deg: f32,
    top_az_deg: f64,
) {
    use crate::terrain::{AZ_STEP_DEG, N_AZ};
    let r_in = disc_radius_px * 0.10;
    let r_out = r_in + (disc_radius_px * 0.025).max(5.0);
    let clear = Color32::from_rgba_unmultiplied(40, 210, 90, 230);
    let blocked = Color32::from_rgba_unmultiplied(235, 50, 50, 230);
    let mut mesh = egui::Mesh::default();
    for i in 0..N_AZ {
        let color = if t.horizon_angle_deg[i] >= threshold_deg {
            blocked
        } else {
            clear
        };
        let d0 = RingGeometry::dir_of_deg((i as f64 - 0.5) * AZ_STEP_DEG, top_az_deg);
        let d1 = RingGeometry::dir_of_deg((i as f64 + 0.5) * AZ_STEP_DEG, top_az_deg);
        let k = mesh.vertices.len() as u32;
        mesh.colored_vertex(center_px + d0 * r_in, color);
        mesh.colored_vertex(center_px + d0 * r_out, color);
        mesh.colored_vertex(center_px + d1 * r_in, color);
        mesh.colored_vertex(center_px + d1 * r_out, color);
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(Shape::mesh(mesh));
    let outline = Stroke::new(0.8, Color32::from_rgba_unmultiplied(0, 0, 0, 160));
    painter.circle_stroke(center_px, r_in, outline);
    painter.circle_stroke(center_px, r_out, outline);
}

/// Ionosonde stations coloured by MUF(3000); stale soundings are skipped.
pub fn draw_stations(
    painter: &Painter,
    view: &MapView,
    style: &Style,
    stations: &[crate::realtime::Station],
    labels: &mut Labeler,
) {
    for s in stations.iter().filter(|s| s.age_min <= 180.0) {
        let Some(p) = view.to_screen(s.pos) else {
            continue;
        };
        let muf = s.muf3000_mhz;
        let col = match muf {
            Some(m) => {
                let c = crate::realtime::spectral(((m - 5.0) / 35.0).clamp(0.0, 1.0));
                Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
            }
            None => Color32::from_gray(170),
        };
        let confident = s.confidence >= 50.0;
        if confident {
            painter.circle_filled(p, 5.0, col);
            painter.circle_stroke(p, 5.0, Stroke::new(1.0, Color32::BLACK));
        } else {
            painter.circle_stroke(p, 5.0, Stroke::new(2.0, col));
        }
        let text = match (muf, s.fof2_mhz) {
            (Some(m), Some(f)) => format!("{} MUF {m:.1} foF2 {f:.1}", s.code),
            (Some(m), None) => format!("{} MUF {m:.1}", s.code),
            (None, Some(f)) => format!("{} foF2 {f:.1}", s.code),
            (None, None) => s.code.clone(),
        };
        labels.place(
            painter,
            p + Vec2::new(8.0, 0.0),
            Align2::LEFT_CENTER,
            &text,
            &style.small_font,
            col,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_map_projections_round_trip() {
        let views = [
            Alt::Mercator {
                lon0: 170.0,
                y0: 0.4,
                world_px: 900.0,
            },
            Alt::Globe {
                center: LatLon::new(35.0, -100.0),
                radius_px: 400.0,
            },
        ];
        for alt in views {
            for p in [
                LatLon::new(40.0, -75.0),
                LatLon::new(-10.0, -140.0),
                LatLon::new(60.0, -179.0),
            ] {
                let ((x, y), c) = alt.forward(p);
                assert!(c < std::f64::consts::FRAC_PI_2, "{alt:?} {p:?}");
                let q = alt.inverse(x, y).expect("in view");
                assert!(angular_distance(p, q) < 1e-9, "{alt:?} {p:?} {q:?}");
                // Twice the size, twice the offsets.
                let ((x2, y2), _) = alt.scaled(2.0).forward(p);
                assert!((x2 - 2.0 * x).abs() < 1e-6 && (y2 - 2.0 * y).abs() < 1e-6);
            }
        }
        // East is right and north is up on both.
        for alt in views {
            let f = match alt {
                Alt::Mercator { lon0, .. } => LatLon::new(0.4f64.sinh().atan().to_degrees(), lon0),
                Alt::Globe { center, .. } => center,
            };
            let ((x0, y0), _) = alt.forward(f);
            assert!(x0.abs() < 1e-6 && y0.abs() < 1e-6, "{alt:?}");
            assert!(alt.forward(LatLon::new(f.lat, f.lon + 1.0)).0 .0 > 0.0);
            assert!(alt.forward(LatLon::new(f.lat + 1.0, f.lon)).0 .1 < 0.0);
        }
        // The far side of the globe and beyond the Mercator world are not there.
        assert!(views[1].forward(LatLon::new(-35.0, 80.0)).1 > std::f64::consts::FRAC_PI_2);
        assert!(views[1].inverse(500.0, 0.0).is_none());
        assert!(views[0].inverse(0.0, -900.0).is_none());
    }

    #[test]
    fn ring_steps_are_round() {
        assert_eq!(ring_step_km(20015.0, 6.0), 2500.0);
        assert_eq!(ring_step_km(556.0, 6.0), 100.0);
        assert_eq!(ring_step_km(3000.0, 6.0), 500.0);
    }

    #[test]
    fn densify_keeps_endpoints_and_bounds_segments() {
        let pts = [LatLon::new(0.0, 0.0), LatLon::new(0.0, 30.0)];
        let d = densify(&pts, 2.0);
        assert_eq!(d.first().copied(), Some(pts[0]));
        assert_eq!(d.last().copied(), Some(pts[1]));
        for w in d.windows(2) {
            assert!(angular_distance(w[0], w[1]).to_degrees() <= 2.0 + 1e-9);
        }
    }

    #[test]
    fn takeoff_angles_match_hop_geometry() {
        // One E hop of 2000 km needs a low angle, about 1.7 degrees.
        let e = takeoff_angle_deg(2000.0, 1, E_LAYER_KM);
        assert!((e - 1.7).abs() < 0.3, "E hop angle {e}");
        // One F2 hop of 3000 km via 350 km is about 6 degrees; 4000 km is near the 0° limit.
        let f3 = takeoff_angle_deg(3000.0, 1, F2_LAYER_KM);
        assert!((f3 - 6.0).abs() < 0.5, "F2 3000 km angle {f3}");
        let f4 = takeoff_angle_deg(4000.0, 1, F2_LAYER_KM);
        assert!((0.0..1.5).contains(&f4), "F2 4000 km angle {f4}");
        // Two hops of 6000 km equal one hop of 3000 km.
        assert!((takeoff_angle_deg(6000.0, 2, F2_LAYER_KM) - f3).abs() < 1e-9);
        // Beyond the single-hop limit the angle goes negative.
        assert!(takeoff_angle_deg(4500.0, 1, F2_LAYER_KM) < 0.0);
        // Short ranges need steep angles.
        assert!(takeoff_angle_deg(500.0, 1, F2_LAYER_KM) > 40.0);
    }

    #[test]
    fn altitude_terminator_radii() {
        assert!((terminator_radius_deg(70.0) - 98.46).abs() < 0.05);
        assert!((terminator_radius_deg(300.0) - 107.24).abs() < 0.05);
    }

    #[test]
    fn graticule_spacing_shrinks_with_zoom() {
        assert_eq!(graticule_spacing(180.0), 15.0);
        assert_eq!(graticule_spacing(5.0), 1.0);
    }
}

#[cfg(test)]
mod perf_tests {
    use super::*;
    use std::time::Instant;

    fn test_painter() -> (egui::Context, Painter) {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let painter = Painter::new(
            ctx.clone(),
            egui::LayerId::background(),
            egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(2000.0, 2000.0)),
        );
        (ctx, painter)
    }

    #[test]
    fn layers_are_cheap_when_zoomed_in() {
        let (_ctx, painter) = test_painter();
        let style = Style::default();
        let frame =
            crate::wmm::DipoleFrame::new(crate::wmm::Wmm::embedded().dipole_north_pole(2026.9));
        let sub = LatLon::new(-23.0, -110.0);
        for radius_deg in [180.0f64, 2.0, 0.5] {
            let view = MapView {
                proj: AzEq::new(LatLon::new(39.3984, -76.6803)),
                center_px: Pos2::new(1000.0, 1000.0),
                radius_px: 900.0,
                max_c: radius_deg.to_radians(),
                viewport: None,
                rim_label_offset: 11.0,
                top_az_deg: 0.0,
                alt: None,
            };
            // Wall-clock budget; the suite runs in parallel, so take the best of three
            // attempts to filter out scheduling noise rather than loosening the budget.
            let mut best = f64::INFINITY;
            for _attempt in 0..3 {
                let mut labels = Labeler::default();
                let timed = |name: &str, f: &mut dyn FnMut()| {
                    let t0 = Instant::now();
                    f();
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    eprintln!("{name} at radius {radius_deg}°: {ms:.1} ms");
                    ms
                };
                let mut total = 0.0;
                total += timed("latitude", &mut || {
                    draw_latitude_lines(&painter, &view, &style, &mut labels)
                });
                total += timed("longitude", &mut || {
                    draw_longitude_lines(&painter, &view, &style, &mut labels)
                });
                total += timed("maidenhead", &mut || {
                    draw_maidenhead(&painter, &view, &style, &mut labels)
                });
                total += timed("geomag", &mut || {
                    draw_geomagnetic(&painter, &view, &style, &frame, &mut labels)
                });
                total += timed("mlt", &mut || {
                    draw_mlt_grid(&painter, &view, &style, &frame, sub, &mut labels)
                });
                total += timed("terminator", &mut || {
                    draw_terminator(&painter, &view, &style, sub)
                });
                total += timed("sza", &mut || {
                    draw_solar_zenith(&painter, &view, &style, sub, &mut labels)
                });
                total += timed("altterm", &mut || {
                    draw_altitude_terminators(&painter, &view, &style, sub, &mut labels)
                });
                total += timed("rings", &mut || {
                    draw_distance_rings(&painter, &view, &style, &mut labels)
                });
                total += timed("hops", &mut || {
                    draw_hop_rings(&painter, &view, &style, &mut labels, None)
                });
                eprintln!("TOTAL at radius {radius_deg}°: {total:.1} ms");
                best = best.min(total);
                if best < 250.0 {
                    break;
                }
            }
            assert!(
                best < 250.0,
                "vector layers took {best:.0} ms at radius {radius_deg}°"
            );
        }
    }
}
