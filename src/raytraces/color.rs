//! Display-only mapping for a raytrace and its legend.
use super::{filters::Propagation, RayMetrics};
use crate::i18n::tr;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ColorBy {
    #[default]
    Layer,
    Signal,
    Loss,
    Absorption,
    Delay,
    Elevation,
    Hop,
    Propagation,
}

impl ColorBy {
    pub(crate) const ALL: [Self; 8] = [
        Self::Layer,
        Self::Signal,
        Self::Loss,
        Self::Absorption,
        Self::Delay,
        Self::Elevation,
        Self::Hop,
        Self::Propagation,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Layer => "Raytrace",
            Self::Signal => "Signal strength",
            Self::Loss => "Path loss",
            Self::Absorption => "Absorption",
            Self::Delay => "Group delay",
            Self::Elevation => "Launch angle",
            Self::Hop => "Hop number",
            Self::Propagation => "Propagation mode",
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Self::Layer => "Use a different color for each raytrace.",
            Self::Signal => "Estimated received power in dBm at the selected transmit power. Yellow is stronger.",
            Self::Loss => "Net loss in dB including antenna gains, independent of transmit power. Yellow means less loss.",
            Self::Absorption => "Ionospheric absorption in dB, excluding spreading and ground reflections. Yellow means less absorption.",
            Self::Delay => "Group travel time in milliseconds. Yellow means a longer delay.",
            Self::Elevation => "Launch elevation at A, in degrees. Yellow marks higher angles.",
            Self::Hop => "Number each hop starting at 1. Yellow marks later hops.",
            Self::Propagation => Propagation::HINT,
        }
    }

    pub(crate) fn value(self, m: &RayMetrics) -> Option<f64> {
        match self {
            Self::Layer | Self::Propagation => None,
            Self::Signal => m.signal_dbm,
            Self::Loss => m.loss_db,
            Self::Absorption => m.absorption_db,
            Self::Delay => m.delay_ms,
            Self::Elevation => Some(m.elevation_deg),
            Self::Hop => Some(m.hop as f64),
        }
        .filter(|v| v.is_finite())
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Signal => "dBm",
            Self::Loss | Self::Absorption => "dB",
            Self::Delay => "ms",
            Self::Elevation => "°",
            Self::Hop | Self::Layer | Self::Propagation => "",
        }
    }

    fn precision(self) -> usize {
        match self {
            Self::Delay | Self::Elevation => 2,
            Self::Hop => 0,
            _ => 1,
        }
    }

    // The ordinary ray label already contains the power, delay, angle and hop.
    pub fn hover_suffix(self, metrics: &RayMetrics) -> String {
        match (self, self.value(metrics)) {
            (Self::Loss, Some(v)) => format!(" · path loss {v:.1} dB"),
            (Self::Absorption, Some(v)) => format!(" · absorption {v:.1} dB"),
            (Self::Propagation, _) => {
                format!(
                    " · {} {}",
                    tr(self.label()),
                    tr(&metrics.propagation.label())
                )
            }
            (Self::Layer, _) => String::new(),
            (_, None) => format!(" · {} N/A", self.label()),
            _ => String::new(),
        }
    }

    pub fn scale<'a>(self, rays: impl Iterator<Item = &'a RayMetrics>) -> RayScale {
        let mut scale = RayScale {
            by: self,
            range: None,
            missing: false,
            modes: BTreeSet::new(),
        };
        if self == Self::Propagation {
            scale.modes.extend(rays.map(|m| m.propagation));
        } else if self != Self::Layer {
            for m in rays {
                if let Some(v) = self.value(m) {
                    let (min, max) = scale.range.unwrap_or((v, v));
                    scale.range = Some((min.min(v), max.max(v)));
                } else {
                    scale.missing = true;
                }
            }
            // Do not amplify numerical noise into a full color range when
            // the two ends of the key would display the same number.
            if let Some((min, max)) = scale.range {
                let digits = self.precision();
                if format!("{min:.digits$}") == format!("{max:.digits$}") {
                    scale.range = Some((min, min));
                }
            }
        }
        scale
    }
}

// Shared with categorical coverage rasters.
pub(super) fn swatch(i: usize) -> Color32 {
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

// Bright enough for fine lines on the dark slice and the density backdrop.
const RAMP: [Color32; 4] = [
    Color32::from_rgb(113, 143, 255),
    Color32::from_rgb(46, 211, 255),
    Color32::from_rgb(74, 242, 164),
    Color32::from_rgb(255, 232, 82),
];
const MISSING: Color32 = Color32::from_gray(158);

impl Propagation {
    pub(super) fn color(self) -> Color32 {
        // Preserve the native mode raster palette, independent of visibility.
        match self {
            Self::Mixed => swatch(0),
            Self::F2(n) => swatch(n.saturating_mul(2)),
            Self::E(n) => swatch(n.saturating_mul(2).saturating_add(1)),
            Self::Unknown => MISSING,
        }
    }
}

#[derive(Clone)]
pub struct RayScale {
    pub by: ColorBy,
    range: Option<(f64, f64)>,
    missing: bool,
    modes: BTreeSet<Propagation>,
}

impl RayScale {
    fn ramp(&self, t: f32) -> Color32 {
        let t = if matches!(self.by, ColorBy::Loss | ColorBy::Absorption) {
            1. - t
        } else {
            t
        };
        let x = t.clamp(0., 1.) * (RAMP.len() - 1) as f32;
        let i = (x as usize).min(RAMP.len() - 2);
        RAMP[i].lerp_to_gamma(RAMP[i + 1], x - i as f32)
    }

    pub fn color(&self, layer: Color32, metrics: &RayMetrics) -> Color32 {
        if self.by == ColorBy::Layer {
            return layer;
        }
        if self.by == ColorBy::Propagation {
            return metrics.propagation.color();
        }
        let (Some(v), Some((min, max))) = (self.by.value(metrics), self.range) else {
            return MISSING;
        };
        self.ramp(if min < max {
            ((v - min) / (max - min)) as f32
        } else {
            0.5
        })
    }

    fn bar(&self, painter: &Painter, rect: Rect, min: f64, max: f64) {
        let mut mesh = Mesh::default();
        let x = |t: f32| rect.left() + t * rect.width();
        if self.by == ColorBy::Hop {
            let n = (max - min) as usize + 1;
            for i in 0..n {
                let a = x(i as f32 / n as f32);
                let b = x((i + 1) as f32 / n as f32);
                mesh.add_colored_rect(
                    Rect::from_x_y_ranges(a..=b, rect.y_range()),
                    self.ramp(i as f32 / (n - 1) as f32),
                );
            }
        } else {
            for i in 0..RAMP.len() {
                let t = i as f32 / (RAMP.len() - 1) as f32;
                let k = mesh.vertices.len() as u32;
                mesh.colored_vertex(Pos2::new(x(t), rect.top()), self.ramp(t));
                mesh.colored_vertex(Pos2::new(x(t), rect.bottom()), self.ramp(t));
                if i > 0 {
                    mesh.add_triangle(k - 2, k - 1, k);
                    mesh.add_triangle(k - 1, k + 1, k);
                }
            }
        }
        painter.add(Shape::mesh(mesh));
    }

    pub(crate) fn mode_key(&self, font: &FontId) -> LayoutJob {
        let mut job = LayoutJob::default();
        for &mode in &self.modes {
            if !job.text.is_empty() {
                job.append("   ", 0., TextFormat::simple(font.clone(), Color32::WHITE));
            }
            job.append(
                tr(&mode.label()),
                0.,
                TextFormat::simple(font.clone(), mode.color()),
            );
        }
        job
    }

    /// Draw a key before the layer names. Use one swatch for a constant
    /// value, and explicitly distinguish unscored paths from weak signals.
    pub fn legend(&self, painter: &Painter, area: Rect, font: &FontId) -> f32 {
        if self.by == ColorBy::Layer || area.width() < 1. {
            return 0.;
        }
        let ink = Color32::from_gray(239);
        if self.by == ColorBy::Propagation {
            if self.modes.is_empty() {
                return 0.;
            }
            let mut job = self.mode_key(font);
            job.wrap.max_width = area.width();
            job.wrap.max_rows = 1;
            let key = painter.layout_job(job);
            let size = key.size();
            let painter = painter.with_clip_rect(area.expand(3.));
            painter.rect_filled(
                Rect::from_min_size(area.min, size).expand(3.),
                3.,
                Color32::from_black_alpha(174),
            );
            painter.galley(area.min, key, ink);
            return size.x + 16.;
        }
        let text = |s| painter.layout_no_wrap(s, font.clone(), ink);
        let unit = self.by.unit();
        let name = self.by.label();
        let digits = self.by.precision();
        let title = if unit.is_empty() {
            name.to_owned()
        } else {
            format!("{name} ({unit})")
        };
        let caption = |title: &str| {
            text(match self.range {
                Some((min, max)) if min < max => format!("{title}   {min:.digits$}"),
                _ => title.to_owned(),
            })
        };
        let right = self.range.map(|(_, max)| text(format!("{max:.digits$}")));
        let missing = self.missing.then(|| text("N/A".into()));
        let suffix = right.as_ref().map_or(0., |g| 12. + g.size().x)
            + missing.as_ref().map_or(0., |g| 20. + g.size().x);
        // Electron density can occupy the other half of a narrow header.
        let mut left = caption(&title);
        if left.size().x + suffix + 32. > area.width() {
            left = caption(match self.by {
                ColorBy::Loss => "Loss (dB)",
                ColorBy::Absorption => "Abs. (dB)",
                ColorBy::Hop => "Hop",
                _ => unit,
            });
        }
        let fixed = left.size().x + suffix;
        let width = match self.range {
            Some((min, max)) if min < max => (area.width() - fixed).clamp(32., 112.),
            Some(_) => 10.,
            None => 0.,
        };
        let size = Vec2::new(fixed + width, left.size().y);
        let painter = painter.with_clip_rect(area.expand(3.));
        painter.rect_filled(
            Rect::from_min_size(area.min, size).expand(3.),
            3.,
            Color32::from_black_alpha(174),
        );
        let y = area.top() + size.y * 0.5 - 4.;
        let mut x = area.left() + left.size().x;
        painter.galley(area.min, left, ink);
        if let (Some((min, max)), Some(right)) = (self.range, right) {
            let bar = Rect::from_min_size(Pos2::new(x + 6., y), Vec2::new(width, 8.));
            if min < max {
                self.bar(&painter, bar, min, max);
            } else {
                painter.rect_filled(bar, 1., self.ramp(0.5));
            }
            x = bar.right() + 6.;
            let pos = Pos2::new(x, area.top());
            x += right.size().x;
            painter.galley(pos, right, ink);
        }
        if let Some(missing) = missing {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x + 8., y), Vec2::splat(8.)),
                1.,
                MISSING,
            );
            painter.galley(Pos2::new(x + 20., area.top()), missing, ink);
        }
        size.x + 16.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propagation_colors_follow_the_path_across_layers_and_filters() {
        use Propagation::{Mixed, Unknown, E, F2};
        let rays = [E(1), F2(1), F2(2), Mixed, Unknown, F2(2)].map(|propagation| RayMetrics {
            propagation,
            hop: 1,
            ..Default::default()
        });
        let by = ColorBy::Propagation;
        let scale = by.scale(rays.iter());
        let colors = rays.map(|m| scale.color(Color32::GOLD, &m));
        assert_eq!(
            colors,
            [
                swatch(3),
                swatch(2),
                swatch(4),
                swatch(0),
                MISSING,
                swatch(4)
            ]
        );
        let filtered = by.scale(rays[2..3].iter());
        assert_eq!(filtered.color(Color32::RED, &rays[2]), colors[2]);
        assert!(by.hover_suffix(&rays[2]).contains("2F2"));
        let font = FontId::proportional(crate::MIN_FONT_PT);
        let key = scale.mode_key(&font);
        for label in ["1E", "1F2", "2F2", "Mixed", "N/A"] {
            assert_eq!(key.text.matches(label).count(), 1);
        }
        assert_eq!(filtered.modes.len(), 1);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(110., 24.));
            let used = scale.legend(ui.painter(), area, &font);
            assert!(used > 0. && used - 16. <= area.width());
        });
        out.textures_delta.clear();
    }

    #[test]
    fn consistent_scale_across_layers_and_inverse_loss() {
        let weak = RayMetrics {
            signal_dbm: Some(-121.),
            loss_db: Some(171.),
            absorption_db: Some(22.),
            delay_ms: Some(15.),
            elevation_deg: 35.,
            hop: 2,
            ..Default::default()
        };
        let strong = RayMetrics {
            signal_dbm: Some(-81.),
            loss_db: Some(131.),
            absorption_db: Some(8.),
            delay_ms: Some(7.),
            elevation_deg: 12.,
            hop: 1,
            ..Default::default()
        };
        let rays = [weak, strong];
        let by_layer = ColorBy::Layer.scale(rays.iter());
        assert_eq!(by_layer.color(Color32::RED, &weak), Color32::RED);
        for by in [ColorBy::Signal, ColorBy::Loss, ColorBy::Absorption] {
            let scale = by.scale(rays.iter());
            assert_eq!(scale.color(Color32::RED, &weak), RAMP[0]);
            assert_eq!(scale.color(Color32::BLUE, &strong), RAMP[3]);
            assert_eq!(scale.color(Color32::RED, &strong), RAMP[3]);
        }
        for by in [ColorBy::Delay, ColorBy::Elevation, ColorBy::Hop] {
            let scale = by.scale(rays.iter());
            assert_eq!(scale.color(Color32::RED, &weak), RAMP[3]);
            assert_eq!(scale.color(Color32::BLUE, &strong), RAMP[0]);
        }
    }

    #[test]
    fn unscored_rays_are_distinct_and_do_not_change_the_limits() {
        let rays = [None, Some(f64::NEG_INFINITY), Some(-81.), Some(-81.0001)].map(|signal_dbm| {
            RayMetrics {
                signal_dbm,
                ..Default::default()
            }
        });
        let key = ColorBy::Signal.scale(rays.iter());
        assert!(key.missing);
        assert_eq!(key.color(Color32::RED, &rays[0]), MISSING);
        assert_eq!(key.color(Color32::RED, &rays[1]), MISSING);
        assert_eq!(key.color(Color32::RED, &rays[2]), key.ramp(0.5));
        assert_eq!(key.color(Color32::RED, &rays[3]), key.ramp(0.5));
        assert_eq!(ColorBy::Signal.scale(rays[..2].iter()).range, None);
    }

    #[test]
    fn key_fits_beside_density_with_missing_and_constant_values() {
        let rays = [None, Some(-115.3), Some(-74.1)].map(|signal_dbm| RayMetrics {
            signal_dbm,
            ..Default::default()
        });
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(215., 24.));
            for n in 1..=3 {
                let key = ColorBy::Signal.scale(rays[..n].iter());
                let used = key.legend(
                    ui.painter(),
                    area,
                    &FontId::proportional(crate::MIN_FONT_PT),
                );
                assert!(used > 0. && used - 16. <= area.width());
            }
        });
        output.textures_delta.clear();
    }
}
