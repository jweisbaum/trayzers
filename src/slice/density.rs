//! Electron density on the same distance/height axes as the rays.
use super::{Hover, SliceView, Style};
use crate::slice_density::Grid;
use egui::{
    epaint::Vertex, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, Vec2,
};

/// Fixed logarithmic scale across models, time steps and zoom levels.
const COLORS: [Color32; 8] = [
    Color32::from_rgb(21, 25, 46),
    Color32::from_rgb(33, 39, 81),
    Color32::from_rgb(54, 55, 123),
    Color32::from_rgb(95, 63, 144),
    Color32::from_rgb(157, 66, 127),
    Color32::from_rgb(207, 85, 87),
    Color32::from_rgb(238, 141, 72),
    Color32::from_rgb(251, 208, 124),
];

fn fraction(n: f32) -> f32 {
    (n.clamp(1e9, 3e12).log10() - 9.) / (3e12_f32.log10() - 9.)
}

fn color(n: f32) -> Color32 {
    if !n.is_finite() || n <= 0. {
        return Color32::TRANSPARENT;
    }
    let t = fraction(n) * (COLORS.len() - 1) as f32;
    let i = (t as usize).min(COLORS.len() - 2);
    COLORS[i].lerp_to_gamma(COLORS[i + 1], t - i as f32)
}

/// Retain the original linear values for the cursor, independently of the
/// logarithmic colour mapping, clipping and filtering used for display.
pub struct Layer {
    name: String,
    grid: Grid,
    texture: TextureHandle,
}

impl Layer {
    pub fn new(ctx: &egui::Context, name: String, grid: Grid) -> Self {
        let pixels = grid.values.iter().copied().map(color).collect();
        let image = egui::ColorImage::new([grid.nx, grid.nz], pixels);
        let texture = ctx.load_texture("slice-density", image, egui::TextureOptions::LINEAR);
        Self {
            name,
            grid,
            texture,
        }
    }

    pub(super) fn paint(
        &self,
        painter: &Painter,
        view: &SliceView,
        at: Option<(f64, f64)>,
        hover: &mut Hover,
    ) {
        let mesh = project(&self.grid, view, self.texture.id());
        painter.add(Shape::mesh(mesh));
        if let Some((d, h)) = at {
            if let Some(n) = sample(&self.grid, d, h).filter(|_| h <= view.h_max_km) {
                let mhz = 8.98e-6 * n.sqrt();
                hover.details.push(format!(
                    "{} · {n:.2e} electrons/m³ · plasma frequency {mhz:.2} MHz",
                    self.name
                ));
            }
        }
    }

    /// Use the right axis margin for the key. Reserve the space left of the
    /// source name for the trace labels, even with a long configuration name.
    pub(super) fn legend(&self, painter: &Painter, mut rect: Rect, style: &Style) -> Rect {
        let area = rect;
        let ink = Color32::from_gray(223);
        let font = &style.small_font;
        let title = format!("Electron density · {}", self.name);
        let galley = painter.layout_no_wrap(title, style.label_font.clone(), ink);
        if galley.size().x < rect.width() * 0.48 {
            let pos = rect.right_top() + Vec2::new(-36. - galley.size().x, 4.);
            painter.rect_filled(
                Rect::from_min_size(pos, galley.size()).expand(2.),
                2.,
                Color32::from_black_alpha(120),
            );
            painter.galley(pos, galley, ink);
            rect.max.x = pos.x;
        }
        // Clear the header and the reset control at the bottom.
        let bar = Rect::from_min_max(
            area.right_top() + Vec2::new(-58., 48.),
            area.right_bottom() + Vec2::new(-49., -44.),
        );
        if bar.height() < 30. {
            return rect;
        }
        let mut mesh = Mesh::default();
        let y = |t: f32| bar.bottom() - t * bar.height();
        for (i, &col) in COLORS.iter().enumerate() {
            let height = y(i as f32 / (COLORS.len() - 1) as f32);
            let k = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(bar.left(), height), col);
            mesh.colored_vertex(Pos2::new(bar.right(), height), col);
            if i > 0 {
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
            }
        }
        painter.rect_filled(
            Rect::from_min_max(
                bar.left_top() - Vec2::new(6., 23.),
                area.right_bottom() - Vec2::new(3., 33.),
            ),
            3.,
            Color32::from_black_alpha(130),
        );
        painter.add(Shape::mesh(mesh));
        painter.text(
            bar.left_top() - Vec2::new(0., 8.),
            Align2::LEFT_BOTTOM,
            "el/m³",
            font.clone(),
            ink,
        );
        let mut prev = bar.top() - 20.;
        for (n, text) in [
            (3e12, "3×10¹²"),
            (1e12, "10¹²"),
            (1e11, "10¹¹"),
            (1e10, "10¹⁰"),
            (1e9, "10⁹"),
        ] {
            let tick = y(fraction(n));
            if n != 1e9 && (tick - prev < 14. || bar.bottom() - tick < 14.) {
                continue;
            }
            let p = Pos2::new(bar.right(), tick);
            painter.line_segment([p, p + Vec2::new(3., 0.)], (1., ink));
            painter.text(
                p + Vec2::new(6., 0.),
                Align2::LEFT_CENTER,
                text,
                font.clone(),
                ink,
            );
            prev = tick;
        }
        rect
    }
}

/// The grid includes both endpoints. Register the edges with texel centres
/// so the cursor and the picture agree even at maximum zoom.
fn project(grid: &Grid, view: &SliceView, texture: egui::TextureId) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    let top = grid.top_km.min(view.h_max_km);
    let span = grid.max_km.min(view.max_km);
    let uv = |t: f64, size: usize| ((0.5 + t * (size - 1) as f64) / size as f64) as f32;
    // A flat slice needs one quad. Subdivide a curved one radially as
    // well as along the arc to limit distortion from triangle interpolation.
    let (cols, rows) = if view.curved { (super::N, 4) } else { (1, 1) };
    let stride = (rows + 1) as u32;
    for i in 0..=cols {
        let d = span * i as f64 / cols as f64;
        let base = view.to_screen(d, 0.);
        let peak = view.to_screen(d, top);
        for j in 0..=rows {
            let t = j as f64 / rows as f64;
            let k = mesh.vertices.len() as u32;
            mesh.vertices.push(Vertex {
                pos: base.lerp(peak, t as f32),
                uv: Pos2::new(
                    uv(d / grid.max_km, grid.nx),
                    uv(t * top / grid.top_km, grid.nz),
                ),
                color: Color32::WHITE,
            });
            if i > 0 && j > 0 {
                mesh.add_triangle(k - stride - 1, k - 1, k);
                mesh.add_triangle(k - stride - 1, k, k - stride);
            }
        }
    }
    mesh
}

fn sample(grid: &Grid, d: f64, h: f64) -> Option<f64> {
    if !(0.0..=grid.max_km).contains(&d) || !(0.0..=grid.top_km).contains(&h) {
        return None;
    }
    let x = d / grid.max_km * (grid.nx - 1) as f64;
    let z = h / grid.top_km * (grid.nz - 1) as f64;
    let mut sum = 0.;
    for (j, wz) in [(z.floor(), 1. - z.fract()), (z.ceil(), z.fract())] {
        for (i, wx) in [(x.floor(), 1. - x.fract()), (x.ceil(), x.fract())] {
            if wx * wz > 0. {
                let n = grid.values[j as usize * grid.nx + i as usize];
                if !n.is_finite() || n < 0. {
                    return None;
                }
                sum += wx * wz * n as f64;
            }
        }
    }
    Some(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::SliceTransform;

    fn grid() -> Grid {
        Grid {
            nx: 3,
            nz: 3,
            max_km: 2400.,
            top_km: 1000.,
            values: vec![0., 2., 4., 4., 6., 8., f32::NAN, 10., 12.],
        }
    }

    #[test]
    fn readout_interpolates_in_physical_units_and_preserves_gaps() {
        let g = grid();
        assert_eq!(sample(&g, 600., 250.), Some(3.));
        assert_eq!(sample(&g, 2400., 1000.), Some(12.));
        assert_eq!(sample(&g, 0., 500.), Some(4.));
        assert_eq!(sample(&g, 0., 750.), None);
        assert_eq!(sample(&g, 100., 1001.), None);
        assert_eq!(color(f32::NAN), Color32::TRANSPARENT);
        assert_eq!(color(0.), Color32::TRANSPARENT);
        assert_ne!(color(1e11), color(1e12));
        assert!((fraction(1e11) - fraction(1e10) * 2.).abs() < 1e-6);
    }

    #[test]
    fn projected_texture_crops_heights_and_tracks_transformed_slice() {
        let g = grid();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 300.));
        let transform = SliceTransform {
            zoom: 2.5,
            pan: Vec2::new(-23., 49.),
            ..Default::default()
        };
        for curved in [false, true] {
            let view = SliceView::new(rect, g.max_km, 500., curved, transform);
            let mesh = project(&g, &view, egui::TextureId::Managed(7));
            assert!(mesh.is_valid());
            assert_eq!(mesh.texture_id, egui::TextureId::Managed(7));
            let start = &mesh.vertices[0];
            let end = mesh.vertices.last().unwrap();
            assert_eq!(start.uv, Pos2::new(0.5 / 3., 0.5 / 3.));
            assert_eq!(end.uv, Pos2::new(2.5 / 3., 0.5));
            assert!(start.pos.distance(view.to_screen(0., 0.)) < 0.001);
            assert!(end.pos.distance(view.to_screen(g.max_km, 500.)) < 0.001);
            assert!(mesh.vertices.iter().all(|v| v.uv.y <= 0.5));
        }
    }
}
