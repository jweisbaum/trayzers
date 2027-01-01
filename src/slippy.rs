//! Slippy (Web Mercator) map for picking a point: OpenStreetMap tiles drawn
//! as textures, drag to pan, scroll or pinch to zoom, click to pick.
//!
//! Tiles come from the same [`TileStore`] as the azimuthal map's OSM layer
//! (background fetch, disk cache). Only the tiles covering the view are
//! requested, at the integer zoom below the fractional view zoom, and are
//! scaled up by at most 2× on screen.

use crate::geo::LatLon;
use crate::layers::fmt_deg;
use crate::osm::{TileKey, TileStore, TILE_SIZE};
use egui::{
    Align2, Color32, ColorImage, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions,
    Vec2,
};
use std::collections::HashMap;

pub const MIN_ZOOM: f64 = 1.0;
/// OpenStreetMap serves up to 19; 18 is plenty to pick a mast.
pub const MAX_ZOOM: f64 = 18.0;
const MAX_LAT: f64 = 85.0511;
/// Textures kept before the cache is emptied.
const MAX_TEXTURES: usize = 600;

/// Pixel coordinates of a point in the world image at integer zoom `z`
/// (256 × 2^z pixels square).
pub fn world_px(p: LatLon, z: u8) -> (f64, f64) {
    let n = (1u64 << z) as f64 * TILE_SIZE as f64;
    let x = (p.lon + 180.0) / 360.0 * n;
    let lat = p.lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    (x, y)
}

/// Inverse of [`world_px`].
pub fn world_to_latlon(x: f64, y: f64, z: u8) -> LatLon {
    let n = (1u64 << z) as f64 * TILE_SIZE as f64;
    let lon = x / n * 360.0 - 180.0;
    let t = std::f64::consts::PI * (1.0 - 2.0 * y / n);
    let lat = t.sinh().atan().to_degrees();
    LatLon::new(lat.clamp(-MAX_LAT, MAX_LAT), crate::geo::normalize_lon(lon))
}

pub struct SlippyMap {
    pub center: LatLon,
    /// Fractional zoom; tiles are drawn from `zoom.floor()`.
    pub zoom: f64,
    /// The picked point, drawn as a marker.
    pub marker: Option<LatLon>,
    /// Move the marker to each clicked point (the location picker does).
    pub mark_clicks: bool,
    /// Dragging pans the map. When off, the drag is only reported in
    /// `dragged`, for the caller to move something else with.
    pub drag_pans: bool,
    /// How far the pointer dragged over the map this frame, pixels.
    pub dragged: Vec2,
    textures: HashMap<TileKey, TextureHandle>,
}

impl SlippyMap {
    pub fn new(center: LatLon, zoom: f64) -> Self {
        Self {
            center,
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
            marker: None,
            mark_clicks: true,
            drag_pans: true,
            dragged: Vec2::ZERO,
            textures: HashMap::new(),
        }
    }

    pub fn zoom_by(&mut self, delta: f64) {
        self.zoom = (self.zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    fn tile_zoom(&self) -> u8 {
        self.zoom.floor().clamp(MIN_ZOOM, MAX_ZOOM) as u8
    }

    /// Draw the map into `rect`. Returns the point clicked this frame, if any.
    pub fn show(&mut self, ui: &mut egui::Ui, tiles: &TileStore, rect: Rect) -> Option<LatLon> {
        self.show_with_layers(ui, tiles, rect, 0., true, |_, _, _| {})
    }

    /// Draw overlays after the map has handled zoom and pan, below the station
    /// marker and labels. Leave space for any tab over the bottom of the map.
    pub fn show_with_layers(
        &mut self,
        ui: &mut egui::Ui,
        tiles: &TileStore,
        rect: Rect,
        bottom_inset: f32,
        show_zoom: bool,
        overlays: impl FnOnce(&egui::Ui, &Self, &egui::Response),
    ) -> Option<LatLon> {
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let mut picked = None;

        // Zoom about the pointer: the world point under it stays put.
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let delta = scroll as f64 * 0.005 + (pinch as f64).log2();
            if delta.abs() > 1e-6 {
                if let Some(pos) = response.hover_pos() {
                    let under = self.screen_to_latlon(pos, rect);
                    self.zoom_by(delta);
                    let z = self.tile_zoom();
                    let scale = 2f64.powf(self.zoom - z as f64);
                    let (ux, uy) = world_px(under, z);
                    let cx = ux - (pos.x - rect.center().x) as f64 / scale;
                    let cy = uy - (pos.y - rect.center().y) as f64 / scale;
                    self.center = world_to_latlon(cx, cy, z);
                }
            }
        }
        self.dragged = if response.dragged() {
            response.drag_delta()
        } else {
            Vec2::ZERO
        };
        if response.dragged() && self.drag_pans {
            let d = response.drag_delta();
            let z = self.tile_zoom();
            let scale = 2f64.powf(self.zoom - z as f64);
            let (cx, cy) = world_px(self.center, z);
            self.center = world_to_latlon(cx - d.x as f64 / scale, cy - d.y as f64 / scale, z);
        }
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let p = self.screen_to_latlon(pos, rect);
                if self.mark_clicks {
                    self.marker = Some(p);
                }
                picked = Some(p);
            }
        }

        self.paint_tiles(ui.ctx(), &painter, tiles, rect);

        overlays(ui, self, &response);

        // Marker and readouts.
        if let Some(m) = self.marker {
            let p = self.latlon_to_screen(m, rect);
            if rect.contains(p) {
                painter.circle_stroke(p, 9.0, Stroke::new(2.5, Color32::from_rgb(255, 80, 80)));
                painter.circle_stroke(p, 9.0, Stroke::new(0.8, Color32::BLACK));
                painter.line_segment(
                    [p - Vec2::new(0.0, 14.0), p + Vec2::new(0.0, 14.0)],
                    Stroke::new(1.0, Color32::from_rgb(255, 80, 80)),
                );
                painter.line_segment(
                    [p - Vec2::new(14.0, 0.0), p + Vec2::new(14.0, 0.0)],
                    Stroke::new(1.0, Color32::from_rgb(255, 80, 80)),
                );
            }
        }
        let font = FontId::proportional(crate::MIN_FONT_PT);
        let text_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 150);
        let label = |pos: Pos2, anchor: Align2, text: String| {
            let galley = painter.layout(text, font.clone(), Color32::WHITE, (rect.width() - 18.).max(1.));
            let r = anchor.anchor_size(pos, galley.size() + Vec2::splat(6.0));
            painter.rect_filled(r, 3.0, text_bg);
            painter.galley(r.min + Vec2::splat(3.0), galley, Color32::WHITE);
            r
        };
        if let Some(pos) = response.hover_pos() {
            let p = self.screen_to_latlon(pos, rect);
            label(
                rect.left_top() + Vec2::new(6.0, 6.0),
                Align2::LEFT_TOP,
                format!(
                    "{}°, {}°  {}",
                    fmt_deg(p.lat),
                    fmt_deg(p.lon),
                    crate::geo::maidenhead::encode(p, 6)
                ),
            );
        }
        let credit = label(
            rect.right_bottom() - Vec2::new(6., 6. + bottom_inset),
            Align2::RIGHT_BOTTOM,
            "© OpenStreetMap contributors".to_string(),
        );
        if show_zoom {
            let zoom = format!("zoom {:.1}", self.zoom);
            let zoom_width = painter.layout_no_wrap(zoom.clone(), font.clone(), Color32::WHITE).size().x;
            let bottom = if credit.left() < rect.left() + zoom_width + 18. {
                credit.top() - 3.
            } else {
                credit.bottom()
            };
            label(Pos2::new(rect.left() + 6., bottom), Align2::LEFT_BOTTOM, zoom);
        }
        picked
    }

    /// Paint the tiles covering `rect` (no interaction, no overlays), asking
    /// the store for any that are missing.
    pub fn paint_tiles(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        tiles: &TileStore,
        rect: Rect,
    ) {
        let z = self.tile_zoom();
        let scale = 2f64.powf(self.zoom - z as f64);
        let n = 1u64 << z;
        let (cx, cy) = world_px(self.center, z);
        let tile_px = TILE_SIZE as f64 * scale;
        let half_w = rect.width() as f64 / 2.0 / scale;
        let half_h = rect.height() as f64 / 2.0 / scale;
        let x0 = ((cx - half_w) / TILE_SIZE as f64).floor() as i64;
        let x1 = ((cx + half_w) / TILE_SIZE as f64).floor() as i64;
        let y0 = (((cy - half_h) / TILE_SIZE as f64).floor() as i64).max(0);
        let y1 = (((cy + half_h) / TILE_SIZE as f64).floor() as i64).min(n as i64 - 1);
        let mut wanted: Vec<(TileKey, Rect)> = Vec::new();
        for ty in y0..=y1 {
            for tx in x0..=x1 {
                let wx = tx.rem_euclid(n as i64) as u32;
                let min = Pos2::new(
                    rect.center().x + ((tx as f64 * TILE_SIZE as f64 - cx) * scale) as f32,
                    rect.center().y + ((ty as f64 * TILE_SIZE as f64 - cy) * scale) as f32,
                );
                let r = Rect::from_min_size(min, Vec2::splat(tile_px as f32));
                wanted.push(((z, wx, ty as u32), r));
            }
        }
        tiles.request(wanted.iter().map(|(k, _)| *k));
        let loaded = tiles.snapshot(z);
        if self.textures.len() > MAX_TEXTURES {
            self.textures.clear();
        }
        painter.rect_filled(rect, 0.0, Color32::from_gray(40));
        for (key, r) in &wanted {
            if !self.textures.contains_key(key) {
                if let Some(rgb) = loaded.get(key) {
                    let image = ColorImage::from_rgb([TILE_SIZE, TILE_SIZE], rgb);
                    let tex = ctx.load_texture(
                        format!("osm/{}/{}/{}", key.0, key.1, key.2),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.textures.insert(*key, tex);
                }
            }
            match self.textures.get(key) {
                Some(tex) => painter.image(
                    tex.id(),
                    *r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                ),
                None => painter.rect_stroke(
                    r.shrink(0.5),
                    0.0,
                    Stroke::new(1.0, Color32::from_gray(60)),
                    egui::StrokeKind::Inside,
                ),
            };
        }
        if tiles.pending_count() > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Paint the tiles around `center`, out to `half_m` metres east, west,
    /// north and south, as a ground layer seen through `project` (a 3-D
    /// view's mapping of a place to the screen, None behind the camera).
    /// Each tile is drawn as a grid of small quads, so perspective bends it
    /// about right.
    pub fn paint_tiles_on_ground(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        tiles: &TileStore,
        center: LatLon,
        half_m: f64,
        project: &dyn Fn(LatLon) -> Option<Pos2>,
    ) {
        const ACROSS: f64 = 5.0;
        const PARTS: usize = 6;
        let m_per_deg = 111_320.0;
        let cos = center.lat.to_radians().cos().max(0.01);
        // The deepest zoom at which about `ACROSS` tiles span the ground.
        let world_m = 360.0 * m_per_deg * cos;
        let z = (ACROSS * world_m / (2.0 * half_m.max(1.0)))
            .log2()
            .floor()
            .clamp(MIN_ZOOM, MAX_ZOOM) as u8;
        let n = 1i64 << z;
        let (dlat, dlon) = (half_m / m_per_deg, half_m / (m_per_deg * cos));
        let nw = LatLon::new((center.lat + dlat).min(MAX_LAT), center.lon - dlon);
        let se = LatLon::new((center.lat - dlat).max(-MAX_LAT), center.lon + dlon);
        let ((x0, y0), (x1, y1)) = (world_px(nw, z), world_px(se, z));
        let t = TILE_SIZE as f64;
        let (tx0, tx1) = ((x0 / t).floor() as i64, (x1 / t).floor() as i64);
        let (ty0, ty1) = (((y0 / t).floor() as i64).max(0), ((y1 / t).floor() as i64).min(n - 1));
        if tx1 - tx0 > 12 || ty1 - ty0 > 12 {
            return;
        }
        let mut wanted: Vec<(TileKey, i64, i64)> = Vec::new();
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                wanted.push(((z, tx.rem_euclid(n) as u32, ty as u32), tx, ty));
            }
        }
        tiles.request(wanted.iter().map(|(k, _, _)| *k));
        let loaded = tiles.snapshot(z);
        if self.textures.len() > MAX_TEXTURES {
            self.textures.clear();
        }
        for (key, tx, ty) in &wanted {
            if !self.textures.contains_key(key) {
                if let Some(rgb) = loaded.get(key) {
                    let image = ColorImage::from_rgb([TILE_SIZE, TILE_SIZE], rgb);
                    let tex = ctx.load_texture(
                        format!("osm/{}/{}/{}", key.0, key.1, key.2),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.textures.insert(*key, tex);
                }
            }
            let Some(tex) = self.textures.get(key) else {
                continue;
            };
            let mut mesh = egui::Mesh::with_texture(tex.id());
            let mut index = vec![None; (PARTS + 1) * (PARTS + 1)];
            for j in 0..=PARTS {
                for i in 0..=PARTS {
                    let (u, v) = (i as f64 / PARTS as f64, j as f64 / PARTS as f64);
                    let at = world_to_latlon((*tx as f64 + u) * t, (*ty as f64 + v) * t, z);
                    if let Some(pos) = project(at) {
                        index[j * (PARTS + 1) + i] = Some(mesh.vertices.len() as u32);
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos,
                            uv: Pos2::new(u as f32, v as f32),
                            color: Color32::WHITE,
                        });
                    }
                }
            }
            for j in 0..PARTS {
                for i in 0..PARTS {
                    let k = j * (PARTS + 1) + i;
                    if let (Some(a), Some(b), Some(c), Some(d)) =
                        (index[k], index[k + 1], index[k + PARTS + 2], index[k + PARTS + 1])
                    {
                        mesh.indices.extend([a, b, c, a, c, d]);
                    }
                }
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        if tiles.pending_count() > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    pub fn screen_to_latlon(&self, pos: Pos2, rect: Rect) -> LatLon {
        let z = self.tile_zoom();
        let scale = 2f64.powf(self.zoom - z as f64);
        let (cx, cy) = world_px(self.center, z);
        world_to_latlon(
            cx + (pos.x - rect.center().x) as f64 / scale,
            cy + (pos.y - rect.center().y) as f64 / scale,
            z,
        )
    }

    pub fn latlon_to_screen(&self, p: LatLon, rect: Rect) -> Pos2 {
        let z = self.tile_zoom();
        let scale = 2f64.powf(self.zoom - z as f64);
        let (cx, cy) = world_px(self.center, z);
        let (x, y) = world_px(p, z);
        // Take the copy of the world nearest to the centre.
        let n = (1u64 << z) as f64 * TILE_SIZE as f64;
        let mut dx = x - cx;
        if dx > n / 2.0 {
            dx -= n;
        } else if dx < -n / 2.0 {
            dx += n;
        }
        Pos2::new(
            rect.center().x + (dx * scale) as f32,
            rect.center().y + ((y - cy) * scale) as f32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_pixels_round_trip() {
        for z in [1u8, 5, 12, 18] {
            for p in [
                LatLon::new(39.3984, -76.6803),
                LatLon::new(-33.87, 151.21),
                LatLon::new(0.0, 0.0),
                LatLon::new(80.0, 179.0),
            ] {
                let (x, y) = world_px(p, z);
                let back = world_to_latlon(x, y, z);
                assert!((back.lat - p.lat).abs() < 1e-6, "z{z} {p:?} -> {back:?}");
                assert!((back.lon - p.lon).abs() < 1e-6, "z{z} {p:?} -> {back:?}");
            }
        }
        // The origin of the world image is the north-west corner.
        let (x, y) = world_px(LatLon::new(MAX_LAT, -180.0), 0);
        assert!(x.abs() < 1e-6 && y.abs() < 1e-3);
    }

    #[test]
    fn screen_mapping_round_trips_and_pans() {
        let mut m = SlippyMap::new(LatLon::new(39.3984, -76.6803), 10.5);
        let rect = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 600.0));
        let p = LatLon::new(39.5, -76.5);
        let s = m.latlon_to_screen(p, rect);
        let back = m.screen_to_latlon(s, rect);
        assert!((back.lat - p.lat).abs() < 1e-5 && (back.lon - p.lon).abs() < 1e-5);
        // The centre maps to the middle of the rect.
        let c = m.latlon_to_screen(m.center, rect);
        assert!((c - rect.center()).length() < 1e-3);
        m.zoom_by(100.0);
        assert_eq!(m.zoom, MAX_ZOOM);
    }
}
