//! A polar texture for the azimuthal map and a cached reprojection for
//! Mercator or globe. Hover readouts always sample the original grid.
use super::{Metric, Raster};
use crate::geo::LatLon;
use crate::layers::{Alt, MapView, Style};
use crate::raster::Gradient;
use egui::{Align2, Color32, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use rayon::prelude::*;
use std::sync::Arc;

pub(super) struct Display {
    texture: TextureHandle,
    pixels: Arc<egui::ColorImage>,
    projected: Option<(Projection, TextureHandle)>,
    scale: Scale,
    gradient: Gradient,
}

/// Geographic lookup for both the hover readout and the split map.
pub(super) fn index(
    center: LatLon,
    radius_deg: f64,
    columns: usize,
    ranges: usize,
    p: LatLon,
) -> Option<usize> {
    crate::raster::Polar { center, radius_deg, columns, ranges }.index(p)
}

#[derive(Clone, Copy, PartialEq)]
struct Projection {
    center: LatLon,
    radius_deg: f64,
    alt: Alt,
    size: [usize; 2],
}

impl Projection {
    // Project from pixel centers to the source. Forward-projected polar
    // quads can straddle the date line, a pole, or the globe's visible limb.
    fn image(self, source: &egui::ColorImage) -> egui::ColorImage {
        let [ranges, columns] = source.resolution();
        let mut image = egui::ColorImage::filled(self.size, Color32::TRANSPARENT);
        let [cx, cy] = self.size.map(|n| (n as f64 - 1.) * 0.5);
        image
            .pixels_mut()
            .par_chunks_mut(self.size[0])
            .enumerate()
            .for_each(|(y, row)| {
                for (x, pixel) in row.iter_mut().enumerate() {
                    let Some(p) = self.alt.inverse(x as f64 - cx, y as f64 - cy) else {
                        continue;
                    };
                    if let Some(i) = index(self.center, self.radius_deg, columns, ranges, p) {
                        *pixel = source.pixels()[i];
                    }
                }
            });
        image
    }
}

enum Scale {
    Empty,
    Categories(Vec<usize>),
    Numeric { low: f32, high: f32, log: bool },
}

fn category(value: f32, count: usize) -> Option<usize> {
    let i = value as usize;
    (i < count && i as f32 == value).then_some(i)
}

fn swatch(i: usize) -> Color32 {
    // Keep a category's color stable when only a subset appears in the map.
    const COLORS: [[u8; 3]; 10] = [
        [44, 202, 179],
        [248, 110, 73],
        [83, 156, 255],
        [250, 212, 66],
        [194, 127, 250],
        [159, 221, 78],
        [246, 119, 174],
        [71, 220, 253],
        [250, 165, 67],
        [153, 140, 245],
    ];
    match COLORS.get(i) {
        Some(&[r, g, b]) => Color32::from_rgb(r, g, b),
        None => egui::ecolor::Hsva::new((i as f32 * 0.618_034).fract(), 0.84, 1., 1.).into(),
    }
}

// The order of first occurrence in the raster changes between runs.
// Keep the same semantics in the texture and its legend.
pub(super) fn category_color(raster: &Raster, i: usize) -> Color32 {
    let name = raster.categories[i].as_str();
    match raster.metric {
        Metric::Blocked => swatch(1),
        // Failure categories have a fixed order, even when some are unused.
        Metric::Failure => swatch(i),
        Metric::Route => match i {
            0 => swatch(0),
            1 => swatch(4),
            _ => Color32::from_gray(200),
        },
        Metric::Mode => {
            let key = if let Some(h) = name.strip_suffix("F2") {
                h.parse::<usize>().ok().map(|n| 2 * n)
            } else if let Some(h) = name.strip_suffix('E') {
                h.parse::<usize>().ok().map(|n| 2 * n + 1)
            } else {
                (name == "Mixed").then_some(0)
            };
            swatch(key.unwrap_or(i))
        }
        Metric::BestBand => crate::spots::BANDS
            .iter()
            .find(|b| b.2 == name)
            .map_or_else(
                || swatch(i),
                |(_, _, _, [r, g, b])| Color32::from_rgb(*r, *g, *b),
            ),
        _ => swatch(i),
    }
}

fn signed(metric: Metric) -> bool {
    matches!(
        metric,
        Metric::LongAdvantage | Metric::ArcPreference | Metric::Asymmetry | Metric::Rpwrg
    )
}

fn category_swatch(raster: &Raster, i: usize, gradient: Gradient) -> Color32 {
    if gradient == Gradient::Native {
        return category_color(raster, i);
    }
    let count = raster.categories.len();
    // The endpoints of a cyclic palette are identical.
    let steps = if gradient == Gradient::Twilight { count } else { count.saturating_sub(1) };
    gradient.color(if count <= 1 { 0.5 } else { i as f32 / steps as f32 })
}

fn ramp(metric: Metric, t: f32, gradient: Gradient) -> Color32 {
    if gradient != Gradient::Native {
        return gradient.color(t);
    }
    if signed(metric) {
        let end = if t < 0.5 {
            Color32::from_rgb(47, 122, 249)
        } else {
            Color32::from_rgb(241, 92, 42)
        };
        let strength = (t * 2. - 1.).abs();
        let strength = if metric == Metric::ArcPreference && strength > 0. {
            // A small lead should still identify the favored arc.
            0.25 + 0.75 * strength
        } else {
            strength
        };
        Color32::from_gray(231).lerp_to_gamma(end, strength)
    } else {
        let [r, g, b] = crate::realtime::spectral(t);
        Color32::from_rgb(r as u8, g as u8, b as u8)
    }
}

impl Scale {
    fn new(raster: &Raster) -> Self {
        if !raster.categories.is_empty() {
            let mut used = vec![false; raster.categories.len()];
            for &value in &raster.values {
                if let Some(i) = category(value, used.len()) {
                    used[i] = true;
                }
            }
            let indices: Vec<_> = used
                .into_iter()
                .enumerate()
                .filter_map(|(i, v)| v.then_some(i))
                .collect();
            return if indices.is_empty() {
                Self::Empty
            } else {
                Self::Categories(indices)
            };
        }
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for &value in &raster.values {
            if value.is_finite() {
                low = low.min(value);
                high = high.max(value);
            }
        }
        if !low.is_finite() {
            return Self::Empty;
        }
        use Metric::*;
        // Preserve the same meaning across runs. In particular, tiny changes
        // near 100% should not occupy the entire color ramp.
        (low, high) = match raster.metric {
            Reliability | Sprob | Mprob | TerrainPct | IonoPct | SignalPct => (0., 100.),
            SUnits => (0., 9.),
            Asymmetry | ArcPreference => (-100., 100.),
            LongAdvantage | Rpwrg => {
                let extent = low.abs().max(high.abs()).max(1.);
                (-extent, extent)
            }
            _ => (low, high),
        };
        if numeric(raster.metric, low) == numeric(raster.metric, high) {
            // Don't amplify differences below the displayed precision.
            high = low;
        }
        // Transmit power can span many decades. Preserve the actual watts
        // in the source raster and use logarithms only for the color ramp.
        let log = raster.metric == Metric::MinPower && low > 0. && high / low >= 100.;
        Self::Numeric { low, high, log }
    }

    fn color(&self, raster: &Raster, value: f32, gradient: Gradient) -> Color32 {
        if !value.is_finite() {
            return Color32::TRANSPARENT;
        }
        match *self {
            Self::Empty => Color32::TRANSPARENT,
            Self::Categories(_) => category(value, raster.categories.len())
                .map_or(Color32::TRANSPARENT, |i| category_swatch(raster, i, gradient)),
            Self::Numeric { low, high, log } => {
                let t = if low == high {
                    0.5
                } else if log {
                    (value.ln() - low.ln()) / (high.ln() - low.ln())
                } else {
                    (value - low) / (high - low)
                };
                ramp(raster.metric, t.clamp(0., 1.), gradient)
            }
        }
    }
}

fn numeric(metric: Metric, value: f32) -> String {
    let n = value.abs();
    let digits = if n == 0. {
        "0".to_owned()
    } else if !(0.001..100_000.).contains(&n) {
        format!("{value:.2e}")
    } else {
        let precision = if n < 1. {
            4
        } else if n < 100. {
            3
        } else {
            2
        };
        format!("{value:.precision$}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    match metric.unit() {
        "" => digits,
        u @ ("%" | "°") => format!("{digits}{u}"),
        u => format!("{digits} {u}"),
    }
}

pub(super) fn value_text(raster: &Raster, index: usize) -> String {
    let Some(&v) = raster.values.get(index).filter(|v| v.is_finite()) else {
        return crate::i18n::tr("No data").to_owned();
    };
    if raster.metric == Metric::ArcPreference {
        let arc = if v > 0. { "Long" } else { "Short" };
        if v == 0. {
            "Even · 0 pp".into()
        } else if v.abs() < 0.01 {
            format!("{arc} by <0.01 pp")
        } else {
            format!("{arc} by {:.2} pp", v.abs())
        }
    } else if raster.categories.is_empty() {
        numeric(raster.metric, v)
    } else {
        category(v, raster.categories.len())
            .map_or_else(|| crate::i18n::tr("No data").to_owned(), |i| raster.categories[i].clone())
    }
}

impl Display {
    pub(super) fn new(
        ctx: &egui::Context,
        raster: &Raster,
        columns: usize,
        ranges: usize,
        opacity: f32,
        threshold: Option<crate::raster::ValueRange>,
        gradient: Gradient,
    ) -> Self {
        let scale = Scale::new(raster);
        let opacity = opacity.clamp(0., 1.);
        let pixels = raster
            .values
            .iter()
            .map(|&v| {
                if threshold.is_some_and(|t| !(t.low..=t.high).contains(&v)) {
                    Color32::TRANSPARENT
                } else {
                    scale.color(raster, v, gradient).gamma_multiply(opacity)
                }
            })
            .collect();
        // The innermost index is range. Nearest sampling avoids mixing
        // adjacent category IDs or filling holes at an unsupported cell.
        let pixels = Arc::new(egui::ColorImage::new([ranges, columns], pixels));
        let texture =
            ctx.load_texture("raytrace_coverage", pixels.clone(), TextureOptions::NEAREST);
        Self {
            texture,
            pixels,
            projected: None,
            scale,
            gradient,
        }
    }

    pub(super) fn draw(&self, painter: &Painter, view: &MapView, radius_deg: f64) {
        let full = view.radius_px * (radius_deg / view.max_c.to_degrees()) as f32;
        if full <= 0. {
            return;
        }
        let shown = full.min(view.radius_px);
        let columns = self.pixels.resolution()[1];
        // A triangle never crosses a source bearing boundary. Fix its
        // bearing UV at the texel center, even at the shared apex, where
        // interpolating azimuth across a quad would distort nearby cells.
        let per_column = 720_usize.div_ceil(columns);
        let steps = per_column * columns;
        let mut mesh = egui::Mesh::with_texture(self.texture.id());
        mesh.vertices.reserve(3 * steps);
        mesh.indices.reserve(3 * steps);
        let mut edge = view.center_px + view.dir(0.) * shown;
        for i in 0..steps {
            let v = ((i / per_column) as f32 + 0.5) / columns as f32;
            let next = view.center_px + view.dir((i + 1) as f64 * 360. / steps as f64) * shown;
            let k = mesh.vertices.len() as u32;
            for (pos, u) in [
                (view.center_px, 0.),
                (edge, shown / full),
                (next, shown / full),
            ] {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: Pos2::new(u, v),
                    color: Color32::WHITE,
                });
            }
            mesh.add_triangle(k, k + 1, k + 2);
            edge = next;
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    pub(super) fn draw_alt(
        &mut self,
        painter: &Painter,
        view: &MapView,
        center: LatLon,
        radius_deg: f64,
    ) {
        let Some(alt) = view.alt else {
            return;
        };
        let extent = view.bounds().size().max_elem();
        if extent <= 0. {
            return;
        }
        let ctx = painter.ctx();
        let limit = ctx.input(|i| {
            let moving = i.pointer.is_decidedly_dragging()
                || i.smooth_scroll_delta.y.abs() > 0.5
                || i.zoom_delta() != 1.;
            i.max_texture_side.min(if moving { 384 } else { 1536 })
        });
        let size = view.texture_size(painter.pixels_per_point(), limit);
        let key = Projection {
            center,
            radius_deg,
            size,
            alt: alt.scaled(size[0].max(size[1]) as f64 / extent as f64),
        };
        if self.projected.as_ref().is_none_or(|(old, _)| *old != key) {
            let image = key.image(&self.pixels);
            let texture = ctx.load_texture("raytrace_split", image, TextureOptions::NEAREST);
            self.projected = Some((key, texture));
        }
        let texture = &self.projected.as_ref().unwrap().1;
        painter.image(
            texture.id(),
            view.bounds(),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            Color32::WHITE,
        );
    }

    pub(super) fn legend(&self, painter: &Painter, area: Rect, style: &Style, raster: &Raster, name: &str) {
        let width = (area.width() - 36.).min(212.);
        if width < 95. || area.height() < 105. {
            return;
        }
        let ink = Color32::WHITE;
        let metric = raster.metric;
        let mut caption = crate::raytraces::named(name, metric.label().to_string());
        if matches!(self.scale, Scale::Numeric { log: true, .. }) {
            caption.push_str(" · log scale");
        }
        let title = painter.layout(caption, style.label_font.clone(), ink, width);
        let row = style.small_font.size + 5.;
        let fit = ((area.height() * 0.5 - title.size().y) / row)
            .floor()
            .max(2.) as usize;
        let height = match &self.scale {
            Scale::Empty => row,
            Scale::Numeric { .. } => row + 12.,
            Scale::Categories(used) => used.len().min(fit) as f32 * row,
        };
        // Leave space for the location readout at the bottom of the map.
        let br = area.right_bottom() - Vec2::new(18., 54.);
        let origin = br - Vec2::new(width, height + title.size().y + 4.);
        let panel = Rect::from_min_max(origin, br);
        let painter = painter.with_clip_rect(area);
        painter.rect_filled(panel.expand(7.), 4., Color32::from_black_alpha(195));
        let painter = painter.with_clip_rect(panel.expand(1.));
        let top = origin.y + title.size().y + 4.;
        painter.galley(origin, title, ink);
        let text = |x, y, align, value: &str| {
            painter.text(Pos2::new(x, y), align, value, style.small_font.clone(), ink);
        };
        match &self.scale {
            Scale::Empty => text(origin.x, top, Align2::LEFT_TOP, "No data"),
            Scale::Categories(used) => {
                for (j, &i) in used.iter().take(fit).enumerate() {
                    let y = top + (j as f32 + 0.5) * row;
                    if j + 1 == fit && used.len() > fit {
                        text(
                            origin.x,
                            y,
                            Align2::LEFT_CENTER,
                            &format!("+{} more · hover for names", used.len() - j),
                        );
                        break;
                    }
                    let chip =
                        Rect::from_center_size(Pos2::new(origin.x + 5., y), Vec2::splat(10.));
                    painter.rect_filled(chip, 2., category_swatch(raster, i, self.gradient));
                    text(
                        origin.x + 16.,
                        y,
                        Align2::LEFT_CENTER,
                        &raster.categories[i],
                    );
                }
            }
            &Scale::Numeric { low, high, .. } => {
                let bar = Rect::from_min_size(Pos2::new(origin.x, top), Vec2::new(width, 9.));
                let (left, center, right) = if metric == Metric::ArcPreference {
                    if width >= 175. {
                        ("Short 100 pp".into(), "Even", "Long 100 pp".into())
                    } else {
                        ("Short".into(), "Even", "Long".into())
                    }
                } else {
                    (numeric(metric, low), "0", numeric(metric, high))
                };
                if low == high {
                    painter.rect_filled(bar, 1., ramp(metric, 0.5, self.gradient));
                    text(bar.center().x, top + 12., Align2::CENTER_TOP, &left);
                    return;
                }
                for j in 0..64 {
                    let at = |n| origin.x + width * n as f32 / 64.;
                    let strip = Rect::from_x_y_ranges(at(j)..=at(j + 1) + 0.5, bar.y_range());
                    painter.rect_filled(strip, 0., ramp(metric, j as f32 / 63., self.gradient));
                }
                text(origin.x, top + 12., Align2::LEFT_TOP, &left);
                if signed(metric) && width >= 175. {
                    text(bar.center().x, top + 12., Align2::CENTER_TOP, center);
                }
                text(br.x, top + 12., Align2::RIGHT_TOP, &right);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster(metric: Metric, values: Vec<f32>) -> Raster {
        Raster {
            carrier_hz: None,
            metric,
            values,
            categories: vec![],
            note: String::new(),
        }
    }

    #[test]
    fn power_uses_log_colors_and_keeps_original_units() {
        let r = raster(Metric::MinPower, vec![0.01, 1., 100., f32::NAN]);
        let s = Scale::new(&r);
        assert!(matches!(s, Scale::Numeric { log: true, .. }));
        assert_eq!(s.color(&r, 1., Gradient::Native), ramp(r.metric, 0.5, Gradient::Native));
        assert_eq!(s.color(&r, 1., Gradient::Viridis), Gradient::Viridis.color(0.5));
        assert_eq!(s.color(&r, f32::NAN, Gradient::Native), Color32::TRANSPARENT);
        assert_eq!(value_text(&r, 1), "1 W");
        assert_eq!(value_text(&r, 3), "No data");
    }

    #[test]
    fn signed_maps_center_zero_and_handle_missing_or_uniform_cells() {
        let mut r = raster(Metric::LongAdvantage, vec![f32::NAN, f32::INFINITY]);
        assert!(matches!(Scale::new(&r), Scale::Empty));
        r.values.extend([-3., 9.]);
        let s = Scale::new(&r);
        assert_eq!(s.color(&r, 0., Gradient::Native), ramp(r.metric, 0.5, Gradient::Native));
        assert_ne!(s.color(&r, -3., Gradient::Native), s.color(&r, 3., Gradient::Native));
        let r = raster(Metric::Snr, vec![-10., -10.00001]);
        let s = Scale::new(&r);
        assert_eq!(
            s.color(&r, r.values[0], Gradient::Native),
            s.color(&r, r.values[1], Gradient::Native)
        );
    }

    #[test]
    fn polar_threshold_hides_outside_values_without_recoloring_the_layer() {
        let r = raster(Metric::Snr, vec![-1., 0., 3., 4.]);
        let filter = crate::raster::ValueRange { low: 0., high: 3. };
        let d =
            Display::new(&egui::Context::default(), &r, 2, 2, 0.5, Some(filter), Gradient::Native);
        let pixels = d.pixels.pixels();
        assert_eq!(pixels[0], Color32::TRANSPARENT);
        assert_eq!(pixels[1], d.scale.color(&r, 0., Gradient::Native).gamma_multiply(0.5));
        assert_eq!(pixels[2], d.scale.color(&r, 3., Gradient::Native).gamma_multiply(0.5));
        assert_eq!(pixels[3], Color32::TRANSPARENT);
    }

    #[test]
    fn categorical_map_uses_exact_indices_and_range_along_texture_width() {
        let mut r = raster(Metric::Mode, vec![0., 1., f32::NAN, -1., 0.3, 8.]);
        r.categories = vec!["1E".into(), "2F2".into()];
        let d = Display::new(&egui::Context::default(), &r, 2, 3, 0.5, None, Gradient::Native);
        assert_eq!(d.texture.resolution(), [3, 2]);
        assert_eq!(value_text(&r, 1), "2F2");
        assert_ne!(
            d.scale.color(&r, 0., Gradient::Native),
            d.scale.color(&r, 1., Gradient::Native)
        );
        for g in [Gradient::Grayscale, Gradient::Twilight] {
            assert_eq!(d.scale.color(&r, 0., g), g.color(0.));
            assert_ne!(d.scale.color(&r, 0., g), d.scale.color(&r, 1., g));
        }
        for i in 2..r.values.len() {
            assert_eq!(value_text(&r, i), "No data");
            assert_eq!(d.scale.color(&r, r.values[i], Gradient::Native), Color32::TRANSPARENT);
        }
    }

    #[test]
    fn tiny_differences_do_not_fill_the_probability_or_gain_scale() {
        use Metric::*;
        for metric in [Reliability, Sprob, Mprob, TerrainPct, SignalPct, IonoPct] {
            let r = raster(metric, vec![99.99, 100.]);
            let s = Scale::new(&r);
            assert!(matches!(
                s,
                Scale::Numeric {
                    low: 0.,
                    high: 100.,
                    ..
                }
            ));
            assert_eq!(s.color(&r, 99.99, Gradient::Native), s.color(&r, 100., Gradient::Native));
        }
        for (metric, floor) in [(Asymmetry, 100.), (Rpwrg, 1.)] {
            let r = raster(metric, vec![-0.03, 0.01]);
            let Scale::Numeric { low, high, .. } = Scale::new(&r) else {
                panic!()
            };
            assert_eq!((low, high), (-floor, floor));
        }
        assert_eq!(numeric(Asymmetry, -0.00003), "-3.00e-5 pp");
        assert_eq!(numeric(Asymmetry, -0.), "0 pp");
    }

    #[test]
    fn all_map_metrics_upload_visible_texels_and_draw_their_legend() {
        use Metric::*;
        let ctx = egui::Context::default();
        for metric in [
            Blocked,
            Reliability,
            Muf,
            Takeoff,
            Arrival,
            SUnits,
            DBw,
            BestBand,
            GroundBounces,
            SkyBounces,
            Snr,
            Rpwrg,
            Sprob,
            Mprob,
            Mode,
            Loss,
            Tgain,
            Window,
            Fot,
            Bounces,
            BestAntenna,
            MinPower,
            Asymmetry,
            Route,
            ArcPreference,
            LongAdvantage,
            Failure,
            TerrainPct,
            IonoPct,
            SignalPct,
            Frequency,
        ] {
            let mut r = raster(metric, vec![0., 1., f32::NAN, f32::INFINITY]);
            if matches!(
                metric,
                Blocked | BestBand | Mode | BestAntenna | Failure | Route
            ) {
                r.categories = vec!["First".into(), "Second".into()];
            }
            let d = Display::new(&ctx, &r, 2, 2, 0.5, None, Gradient::Native);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                d.legend(
                    ui.painter(),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(350., 350.)),
                    &Style::default(),
                    &r,
                    "",
                );
            });
            let delta = &out.textures_delta.set[&d.texture.id()][0];
            let egui::ImageData::Color(img) = &delta.image;
            assert_eq!(delta.options, TextureOptions::NEAREST);
            assert_eq!(img.pixels()[0].a(), 128, "{metric:?}");
            assert_eq!(img.pixels()[1].a(), 128, "{metric:?}");
            assert_eq!(&img.pixels()[2..], &[Color32::TRANSPARENT; 2]);
            assert_eq!(value_text(&r, 2), "No data");
            let text = |label: &str| {
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()==label))
            };
            assert!(text(metric.label()), "{metric:?}");
            if metric == ArcPreference {
                assert!(text("Short 100 pp") && text("Even") && text("Long 100 pp"));
            }
            if !r.categories.is_empty() {
                assert!(text(&value_text(&r, 1)));
            } else {
                assert!(value_text(&r, 1).ends_with(metric.unit()));
            }
            out.textures_delta.clear();
        }
    }

    #[test]
    fn rotated_azimuthal_mesh_matches_hover_in_the_innermost_range_bin() {
        let ctx = egui::Context::default();
        let center = LatLon::new(43., 179.);
        let view = MapView {
            proj: crate::geo::AzEq::new(center),
            center_px: Pos2::new(256., 256.),
            radius_px: 240.,
            max_c: 30f64.to_radians(),
            viewport: None,
            rim_label_offset: 0.,
            top_az_deg: 31.,
            alt: None,
        };
        let r = raster(Metric::Muf, vec![1.; 360 * 240]);
        let d = Display::new(&ctx, &r, 360, 240, 1., None, Gradient::Native);
        let mut out = ctx.run_ui(Default::default(), |ui| d.draw(ui.painter(), &view, 60.));
        let mesh = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Mesh(m) if m.texture_id == d.texture.id() => Some(m),
                _ => None,
            })
            .unwrap();
        let mut covered = [false; 360];
        for tri in mesh.vertices.chunks_exact(3) {
            let mid = tri[1].pos.lerp(tri[2].pos, 0.5);
            let p = view.unproject(tri[0].pos.lerp(mid, 1. / 240.)).unwrap();
            let col = (tri[0].uv.y * 360.) as usize;
            assert_eq!(index(center, 60., 360, 240, p), Some(col * 240));
            assert!((tri[1].uv.x - 0.5).abs() < 1e-5);
            covered[col] = true;
        }
        assert!(covered.into_iter().all(|x| x));
        out.textures_delta.clear();
    }

    #[test]
    fn split_map_wraps_at_the_seam_and_keeps_the_visible_globe_limb() {
        let center = LatLon::new(0., 179.);
        let source = egui::ColorImage::new([1, 4], (0..4).map(swatch).collect());
        let merc = Projection {
            center,
            radius_deg: 10.,
            size: [361, 101],
            alt: Alt::Mercator {
                lon0: 0.,
                y0: 0.,
                world_px: 360.,
            },
        }
        .image(&source);
        assert_eq!(merc[(1, 49)], swatch(0));
        assert_eq!(merc[(358, 49)], swatch(3));
        assert_eq!(merc[(180, 50)], Color32::TRANSPARENT);
        let globe = Projection {
            center,
            radius_deg: 180.,
            size: [201; 2],
            alt: Alt::Globe {
                center: LatLon::new(60., 100.),
                radius_px: 99.,
            },
        }
        .image(&source);
        for y in 0..201 {
            for x in 0..201 {
                let inside = (x as i32 - 100).pow(2) + (y as i32 - 100).pow(2) <= 99 * 99;
                assert_eq!(globe[(x, y)] != Color32::TRANSPARENT, inside, "{x},{y}");
            }
        }
    }

    #[test]
    fn split_texture_is_reused_only_while_its_projection_is_current() {
        let ctx = egui::Context::default();
        let center = LatLon::new(0., 0.);
        let mut display =
            Display::new(&ctx, &raster(Metric::Snr, vec![1.; 4]), 4, 1, 1., None, Gradient::Native);
        let mut render = |lon0| {
            let view = MapView {
                proj: crate::geo::AzEq::new(center),
                center_px: Pos2::new(100., 100.),
                radius_px: 60.,
                max_c: f64::INFINITY,
                viewport: None,
                rim_label_offset: 0.,
                top_az_deg: 0.,
                alt: Some(Alt::Mercator {
                    lon0,
                    y0: 0.,
                    world_px: 120.,
                }),
            };
            let mut out = ctx.run_ui(Default::default(), |ui| {
                display.draw_alt(ui.painter(), &view, center, 90.);
            });
            let id = display.projected.as_ref().unwrap().1.id();
            out.textures_delta.clear();
            id
        };
        let id = render(0.);
        assert_eq!(render(0.), id);
        assert_ne!(render(30.), id);
    }
}
