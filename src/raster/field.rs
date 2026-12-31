//! Physical derivatives live on the source grid, independent of projection and zoom.
use super::{Grid, Overlay, PixelGrid, ValueRange};
use crate::{
    geo::{self, LatLon, EARTH_RADIUS_KM},
    layers::MapView,
    realtime::Colormap,
};
use egui::{Color32, Painter, Stroke};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FieldMode {
    #[default]
    Value,
    Contours,
    Vector,
    Magnitude,
    Vertical,
}

impl FieldMode {
    pub fn horizontal(self) -> bool {
        matches!(self, Self::Vector | Self::Magnitude)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Value => "Value",
            Self::Contours => "Contours",
            Self::Vector => "Gradient vector",
            Self::Magnitude => "Gradient magnitude",
            Self::Vertical => "Vertical derivative",
        }
    }

    pub fn unit(self, base: &str) -> String {
        match self {
            Self::Value | Self::Contours => base.to_owned(),
            Self::Vertical => "el/m³/km".into(),
            _ if base.is_empty() || base == "Mixed units" => base.to_owned(),
            _ if base == "unitless" => "1/km".into(),
            _ => format!("{base}/km"),
        }
    }
}

/// East and north components, in source units per km of great-circle distance.
pub struct Vectors {
    east: Grid,
    north: Grid,
}

fn slope(center: f32, before: Option<f32>, after: Option<f32>, spacing: f64) -> f64 {
    if !center.is_finite() || spacing.abs() < 1e-10 {
        return f64::NAN;
    }
    let valid = |x: &f32| x.is_finite();
    match (before.filter(valid), after.filter(valid)) {
        (Some(a), Some(b)) => (b as f64 - a as f64) / (2. * spacing),
        (Some(a), None) => (center as f64 - a as f64) / spacing,
        (None, Some(b)) => (b as f64 - center as f64) / spacing,
        _ => f64::NAN,
    }
}

impl Grid {
    pub fn with_values(&self, values: Vec<f32>) -> Self {
        match self {
            Grid::Regular(g) => Grid::Regular(g.with(values).into()),
            Grid::Polar(p, _) => Grid::Polar(*p, values.into()),
        }
    }

    fn components(&self, i: usize) -> (f32, f32) {
        let v = self.values();
        if !v[i].is_finite() {
            return (f32::NAN, f32::NAN);
        }
        let (east, north) = match self {
            Grid::Regular(g) => {
                let (y, x) = (i / g.nlon, i % g.nlon);
                let lat = (g.lat0 + y as f64 * g.dlat).to_radians();
                let dx = EARTH_RADIUS_KM * lat.cos() * g.dlon.to_radians();
                let dy = EARTH_RADIUS_KM * g.dlat.to_radians();
                // A few providers repeat the first meridian at the east edge.
                let full = |n: usize| (g.dlon.abs() * n as f64 - 360.).abs() < 1e-4;
                let duplicate = full(g.nlon - 1);
                let width = g.nlon - usize::from(duplicate);
                let wrap = width > 2 && (duplicate || full(width));
                let left = if x > 0 { Some(v[i - 1]) } else { wrap.then(|| v[i + width - 1]) };
                let right = if x + 1 < g.nlon {
                    Some(v[i + 1])
                } else {
                    wrap.then(|| v[y * g.nlon + usize::from(duplicate)])
                };
                let east = if g.nlon == 1 { 0. } else { slope(v[i], left, right, dx) };
                let north = if g.nlat == 1 {
                    0.
                } else {
                    slope(
                        v[i],
                        (y > 0).then(|| v[i - g.nlon]),
                        (y + 1 < g.nlat).then(|| v[i + g.nlon]),
                        dy,
                    )
                };
                (east, north)
            }
            Grid::Polar(p, _) => {
                let (col, j) = (i / p.ranges, i % p.ranges);
                let dr = p.radius_deg.to_radians() / p.ranges as f64;
                let radius = (j as f64 + 0.5) * dr;
                let radial = slope(
                    v[i],
                    (j > 0).then(|| v[i - 1]),
                    (j + 1 < p.ranges).then(|| v[i + 1]),
                    dr * EARTH_RADIUS_KM,
                );
                let arc = EARTH_RADIUS_KM * radius.sin() * std::f64::consts::TAU / p.columns as f64;
                let tangential = slope(
                    v[i],
                    Some(v[(col + p.columns - 1) % p.columns * p.ranges + j]),
                    Some(v[(col + 1) % p.columns * p.ranges + j]),
                    arc,
                );
                // The outward direction at the receiver differs from the launch azimuth.
                let (sin, cos) = (geo::bearing(p.point(i), p.center) + 180.).to_radians().sin_cos();
                (radial * sin + tangential * cos, radial * cos - tangential * sin)
            }
        };
        if east.is_finite() && north.is_finite() {
            (east as f32, north as f32)
        } else {
            (f32::NAN, f32::NAN)
        }
    }

    pub fn horizontal_gradient(&self) -> (Self, Vectors) {
        let (east, north): (Vec<_>, Vec<_>) =
            (0..self.values().len()).into_par_iter().map(|i| self.components(i)).unzip();
        let magnitude = east.par_iter().zip(&north).map(|(e, n)| e.hypot(*n)).collect();
        (
            self.with_values(magnitude),
            Vectors { east: self.with_values(east), north: self.with_values(north) },
        )
    }
}

impl Vectors {
    fn components(&self, p: LatLon) -> Option<(f32, f32)> {
        let map = Colormap::Profile { lo_milli: 0, hi_milli: 1000 };
        let east = self.east.sample(map, p);
        let north = self.north.sample(map, p);
        if !east.is_finite() || !north.is_finite() {
            return None;
        }
        Some((east, north))
    }

    pub(super) fn magnitude(&self, p: LatLon) -> Option<f32> {
        self.components(p).map(|(east, north)| east.hypot(north))
    }

    pub fn sample(&self, p: LatLon) -> Option<(f32, f32)> {
        let (east, north) = self.components(p)?;
        Some((east.hypot(north), east.atan2(north).to_degrees().rem_euclid(360.)))
    }

    pub fn draw(&self, painter: &Painter, view: &MapView, overlay: &Overlay, scale: ValueRange) {
        let clip = view.bounds().intersect(painter.clip_rect());
        let step = 31.;
        let count = (view.radius_px / step).ceil() as i32;
        let delta = (0.25 / view.px_per_degree()).to_radians();
        for y in -count..=count {
            for x in -count..=count {
                let center = view.center_px + egui::vec2(x as f32, y as f32) * step;
                if !clip.contains(center) {
                    continue;
                }
                let Some(p) = view.unproject(center) else { continue };
                let Some((m, bearing)) = self.sample(p) else { continue };
                if m == 0. || !overlay.in_range(m) {
                    continue;
                }
                let q = geo::destination(p, bearing as f64, delta);
                let mut dir = view.project(q).0 - center;
                // At a map seam the forward step may wrap across the entire view.
                if dir.length() > 10. {
                    dir =
                        center - view.project(geo::destination(p, bearing as f64 + 180., delta)).0;
                }
                if !(1e-6..=10.).contains(&dir.length()) {
                    continue;
                }
                let t = scale.normalized(m).clamp(0., 1.);
                let arrow = dir.normalized() * (11. + 14. * t.sqrt());
                let tail = center - arrow * 0.5;
                if view.unproject(tail).is_none() || view.unproject(tail + arrow).is_none() {
                    continue;
                }
                let color = overlay.gradient.color(t).gamma_multiply(overlay.opacity);
                painter.arrow(
                    tail,
                    arrow,
                    Stroke::new(3.6, Color32::BLACK.gamma_multiply(0.7 * overlay.opacity)),
                );
                painter.arrow(tail, arrow, Stroke::new(1.9, color));
            }
        }
    }
}

impl Overlay<'_> {
    pub fn visible_range(&self, pixels: &PixelGrid) -> Option<ValueRange> {
        let (low, high) = pixels
            .coords
            .par_iter()
            .filter_map(|&[lat, lon]| {
                if !lat.is_finite() {
                    return None;
                }
                let v = self.value(LatLon::new(lat as f64, lon as f64))?;
                if self.mode == FieldMode::Value {
                    self.map.transfer(v)?;
                }
                Some((v, v))
            })
            .reduce(|| (f32::INFINITY, f32::NEG_INFINITY), |(a, b), (c, d)| (a.min(c), b.max(d)));
        low.is_finite().then_some(ValueRange { low, high })
    }
}

// March in projected coordinates. No segments cross clipped or missing samples,
// and the line width stays constant as the user zooms or rotates the map.
pub(super) fn contours(pixels: &PixelGrid, overlay: &Overlay, out: &mut [u8]) {
    let Some(scale) = overlay.scale else {
        return;
    };
    if scale.low == scale.high {
        return;
    }
    // Exclude the scale endpoints, which are extrema rather than crossings.
    let intervals = usize::from(overlay.contour_levels) + 1;
    let [width, height] = pixels.size;
    let z: Vec<_> = pixels
        .coords
        .par_iter()
        .map(|&[lat, lon]| {
            if !lat.is_finite() {
                return f32::NAN;
            }
            overlay
                .value(LatLon::new(lat as f64, lon as f64))
                .map_or(f32::NAN, |v| scale.normalized(v) * intervals as f32)
        })
        .collect();
    let mut lines = vec![[0u8; 2]; z.len()];
    for y in 0..height - 1 {
        for x in 0..width - 1 {
            let k = y * width + x;
            let cell = [z[k], z[k + 1], z[k + width + 1], z[k + width]];
            if cell.iter().any(|v| !v.is_finite()) {
                continue;
            }
            let low = cell.iter().copied().fold(f32::INFINITY, f32::min);
            let high = cell.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let start = low.floor().max(0.) as usize + 1;
            for level in start..=(high as usize).min(intervals - 1) {
                let mut segment = |a: egui::Vec2, b: egui::Vec2| {
                    let ab = b - a;
                    let length = ab.length_sq().max(1e-12);
                    for j in y.saturating_sub(1)..=(y + 2).min(height - 1) {
                        for i in x.saturating_sub(1)..=(x + 2).min(width - 1) {
                            let at = j * width + i;
                            if !z[at].is_finite() {
                                continue;
                            }
                            let v = egui::vec2(i as f32 - x as f32, j as f32 - y as f32) - a;
                            let distance = (v - ab * (v.dot(ab) / length).clamp(0., 1.)).length();
                            let coverage = (255. * (1.55 - distance).clamp(0., 1.)) as u8;
                            if coverage > lines[at][0] {
                                lines[at] = [coverage, level as u8];
                            }
                        }
                    }
                };
                let f = cell.map(|v| v - level as f32);
                let p = [
                    egui::vec2(0., 0.),
                    egui::vec2(1., 0.),
                    egui::vec2(1., 1.),
                    egui::vec2(0., 1.),
                ];
                let mut crossings = [egui::Vec2::ZERO; 4];
                let mut n = 0;
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    if (f[i] < 0.) != (f[j] < 0.) {
                        crossings[n] = p[i] + (p[j] - p[i]) * (f[i] / (f[i] - f[j]));
                        n += 1;
                    }
                }
                let [a, b, c, d] = crossings;
                if n == 2 {
                    segment(a, b);
                }
                if n == 4 {
                    // Resolve a saddle using the bilinear interpolant.
                    if f[0] * f[2] > f[1] * f[3] {
                        segment(a, b);
                        segment(c, d);
                    } else {
                        segment(a, d);
                        segment(b, c);
                    }
                }
            }
        }
    }
    let colors: Vec<_> =
        (0..intervals).map(|i| overlay.gradient.rgb(i as f32 / intervals as f32)).collect();
    for (pixel, [coverage, level]) in out.chunks_exact_mut(4).zip(lines) {
        if coverage == 0 {
            continue;
        }
        let t = coverage as f32 / 255. * overlay.opacity;
        for (channel, color) in pixel.iter_mut().zip(colors[level as usize]) {
            *channel = (*channel as f32 * (1. - t) + color * t).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        raster::{Gradient, Polar},
        realtime::LatLonGrid,
    };

    fn regular(values: Vec<f32>) -> Grid {
        Grid::Regular(
            LatLonGrid {
                nlat: values.len() / 4,
                nlon: 4,
                lat0: 0.,
                lon0: 0.,
                dlat: 1.,
                dlon: 90.,
                values,
            }
            .into(),
        )
    }

    fn overlay(grid: &Grid) -> Overlay<'_> {
        Overlay {
            grid,
            mode: FieldMode::Value,
            contour_levels: 11,
            vectors: None,
            map: Colormap::Fof2,
            gradient: Gradient::Grayscale,
            opacity: 1.,
            threshold: None,
            scale: None,
        }
    }

    #[test]
    fn geographic_slope_wraps_and_uses_physical_spacing() {
        let grid = regular(vec![10., 12., 10., 8., 11., 13., 11., 9., 12., 14., 12., 10.]);
        let (_, field) = grid.horizontal_gradient();
        let km = EARTH_RADIUS_KM.to_radians() as f32;
        let (m, b) = field.sample(LatLon::new(0., 0.)).unwrap();
        assert!((m - (2. / 90f32).hypot(1.) / km).abs() < 1e-7);
        assert!((b - (2. / 90f32).atan().to_degrees()).abs() < 1e-4);
        assert_eq!(field.sample(LatLon::new(0., 360.)), Some((m, b)));
        let grid = regular(vec![0., f32::NAN, 0., -1.]);
        let (_, field) = grid.horizontal_gradient();
        assert!(field.sample(grid.point(1)).is_none());
        assert!((field.sample(grid.point(0)).unwrap().0 - 1. / (90. * km)).abs() < 1e-8);
        let Grid::Regular(mut polar) = grid else { unreachable!() };
        std::sync::Arc::make_mut(&mut polar).lat0 = 60.;
        assert!((Grid::Regular(polar).components(0).0 - 2. / (90. * km)).abs() < 1e-8);
    }

    #[test]
    fn eastward_arrows_follow_the_projection_and_map_rotation() {
        use crate::{geo::AzEq, layers::Alt};
        let grid = regular(vec![1., 2., 1., 0.]);
        let (magnitude, field) = grid.horizontal_gradient();
        let layer = overlay(&magnitude);
        let center = LatLon::new(0., 0.);
        let ctx = egui::Context::default();
        for alt in [
            None,
            Some(Alt::Globe { center, radius_px: 100. }),
            Some(Alt::Mercator { lon0: 0., y0: 0., world_px: 200. }),
        ] {
            let view = MapView {
                proj: AzEq::new(center),
                center_px: egui::pos2(110., 110.),
                radius_px: 100.,
                max_c: std::f64::consts::PI,
                viewport: None,
                rim_label_offset: 0.,
                top_az_deg: 90.,
                alt,
            };
            let mut out = ctx.run_ui(Default::default(), |ui| {
                field.draw(ui.painter(), &view, &layer, ValueRange { low: 0., high: 0.001 });
            });
            out.textures_delta.clear();
            let dir = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::LineSegment { points: [a, b], .. }
                        if a.lerp(*b, 0.5).distance(view.center_px) < 0.01 =>
                    {
                        Some((*b - *a).normalized())
                    }
                    _ => None,
                })
                .unwrap();
            let expected = if alt.is_some() { egui::Vec2::RIGHT } else { egui::Vec2::UP };
            assert!(dir.dot(expected) > 0.99, "{alt:?} {dir:?}");
        }
    }

    #[test]
    fn polar_vectors_point_outward_at_the_receiver() {
        let p = Polar { center: LatLon::new(46., -64.), radius_deg: 90., columns: 8, ranges: 3 };
        let grid = Grid::Polar(p, (0..24).map(|i| (i % 3) as f32).collect::<Vec<_>>().into());
        let (_, field) = grid.horizontal_gradient();
        for i in 0..24 {
            let at = p.point(i);
            let (m, b) = field.sample(at).unwrap();
            assert!((m as f64 - 1. / (EARTH_RADIUS_KM * 30f64.to_radians())).abs() < 1e-9);
            let expected = geo::bearing(at, p.center) + 180.;
            assert!(geo::normalize_lon(b as f64 - expected).abs() < 0.001);
        }
    }

    #[test]
    fn visible_limits_only_include_unmasked_in_threshold_samples() {
        let grid = regular(vec![0., 3., 7., 50.]);
        let mut layer = overlay(&grid);
        let pixels = PixelGrid {
            size: [2; 2],
            max_c: 1.,
            coords: vec![[0., 0.], [0., 90.], [0., 180.], [f32::NAN; 2]],
        };
        assert_eq!(layer.visible_range(&pixels), Some(ValueRange { low: 0., high: 7. }));
        layer.threshold = Some(ValueRange { low: 1., high: 8. });
        layer.scale = layer.visible_range(&pixels);
        assert_eq!(layer.scale, Some(ValueRange { low: 3., high: 7. }));
        assert_eq!(layer.rgba(0., 90.), Some(([0.; 3], 0.5)));
        assert_eq!(layer.rgba(0., 180.), Some(([255.; 3], 0.5)));
        layer.threshold = Some(ValueRange { low: 8., high: 50. });
        assert!(layer.visible_range(&pixels).is_none());
        layer.map = Colormap::Aurora;
        layer.threshold = None;
        assert_eq!(layer.visible_range(&pixels), Some(ValueRange { low: 3., high: 7. }));
    }

    #[test]
    fn contour_counts_follow_the_visible_thresholded_range() {
        let grid = regular(vec![0., 12., 12., 0.]);
        let mut layer = overlay(&grid);
        layer.mode = FieldMode::Contours;
        // Leave enough space between the highest-density lines to count them.
        let size = 781;
        let pixels = PixelGrid {
            size: [size; 2],
            max_c: 1.,
            coords: (0..size * size)
                .map(|i| [0., (i % size) as f32 * 90. / (size - 1) as f32])
                .collect(),
        };
        layer.threshold = Some(ValueRange { low: 3., high: 9. });
        layer.scale = layer.visible_range(&pixels);
        for count in [1, 5, 11, 23, 47, 64] {
            layer.contour_levels = count;
            let mut image = vec![0; size * size * 4];
            contours(&pixels, &layer, &mut image);
            let row = &image[4 * size..8 * size];
            let crossings = row.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>();
            let lines = crossings.windows(2).filter(|pair| pair[0] == 0 && pair[1] != 0).count();
            assert_eq!(lines, count as usize);
            assert!(crossings[..size / 4].iter().all(|&v| v == 0));
            assert!(crossings[size * 3 / 4 + 1..].iter().all(|&v| v == 0));
        }
    }

    #[test]
    fn projected_contours_leave_interiors_and_masked_regions_empty() {
        let grid = regular(vec![0., 12., 12., 0.]);
        let mut layer = overlay(&grid);
        layer.mode = FieldMode::Contours;
        layer.scale = Some(ValueRange { low: 0., high: 12. });
        layer.threshold = Some(ValueRange { low: 0., high: 7. });
        let pixels = PixelGrid {
            size: [121; 2],
            max_c: 1.,
            coords: (0..121 * 121).map(|i| [0., (i % 121) as f32 * 0.75]).collect(),
        };
        let mut img = vec![0; 121 * 121 * 4];
        contours(&pixels, &layer, &mut img);
        let c = |x: usize| img[4 * (10 * 121 + x)];
        assert!(c(20) > 0 && c(40) > c(20));
        assert_eq!(c(25), 0);
        assert_eq!(c(80), 0);
    }
}
