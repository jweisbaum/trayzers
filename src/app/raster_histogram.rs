//! Circular histograms of native raster samples grouped by H3 index.
//! Bin boundaries are shared across the map. Each cell scales its own peak
//! to the available radius, with sector area proportional to frequency.
use crate::i18n::tr;
use crate::{
    geo::{LatLon, EARTH_RADIUS_KM},
    layers::{self, Alt, MapView},
    raster::{Gradient, Grid},
};
use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use h3o::{CellIndex, LatLng, Resolution};
use rayon::prelude::*;
use std::{collections::HashMap, f32::consts::TAU, sync::mpsc};

const BINS: usize = 8;
type Counts = [u32; BINS];

#[derive(Default)]
pub(super) struct HistogramLayer {
    pub inputs: Vec<Grid>,
    pub data: Option<Histogram>,
    level: Option<u8>,
    pending: Option<mpsc::Receiver<Option<Histogram>>>,
}

impl HistogramLayer {
    pub fn clear(&mut self) {
        self.inputs.clear();
        self.data = None;
        // Invalidate even an in-flight result for the same level.
        self.level = None;
    }

    /// Run at most one job at a time. After a slider drag or a feed update,
    /// discard stale results and only start the most recent request.
    pub fn update(&mut self, ctx: &egui::Context, level: u8, field: bool) {
        if self.level != Some(level) {
            self.data = None;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                result => {
                    self.pending = None;
                    if self.level == Some(level) {
                        self.data = result.ok().flatten();
                        ctx.request_repaint();
                    }
                }
            }
        }
        if self.inputs.is_empty() || self.level == Some(level) || crate::priority::active() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.level = Some(level);
        let grids = self.inputs.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let data = crate::priority::run(format!("H3 histogram · level {level}"), || {
                Histogram::compute(level, &grids, field).ok_or("No valid raster samples.")
            });
            let _ = tx.send(data.ok());
            ctx.request_repaint();
        });
    }

    pub fn legend(&self, ui: &mut egui::Ui, level: u8, unit: &str) {
        if self.level != Some(level) || self.pending.is_some() {
            ui.small(tr("Grouping raster samples…"));
        } else if let Some(hist) = &self.data {
            ui.strong(crate::i18n::msg("{0} H3 cells", &[&hist.cells.len()]));
            ui.small(crate::i18n::msg("{0} samples", &[&hist.total.iter().sum::<u32>()]));
            let range = hist.range(0, hist.bins());
            ui.small(format!("{range} {unit}"));
            if hist.bins() > 1 {
                ui.small(tr("Low to high clockwise from the top"));
            }
        } else {
            ui.small(tr("No valid raster samples."));
        }
    }
}

pub(super) struct Histogram {
    resolution: Resolution,
    low: f64,
    high: f64,
    total: Counts,
    cells: HashMap<CellIndex, Counts>,
    // Keep the most frequent bin, independent of the current display colours.
    centers: Vec<(LatLon, CellIndex, u8)>,
    pub mean: Option<Grid>,
    gradient: Gradient,
    auto_scale: bool,
    // Independent caches for the main and split maps, discarded with the data.
    drawings: [Option<Drawing>; 2],
}

type Colors = [Color32; BINS];

struct Drawing {
    colors: Colors,
    view: MapView,
    pixels_per_point: f32,
    shapes: Vec<Shape>,
    texture: Option<egui::TextureHandle>,
    dots: Vec<(Pos2, CellIndex)>,
}

impl Histogram {
    #[cfg(test)]
    fn build(level: u8, grids: &[Grid]) -> Option<Self> {
        Self::compute(level, grids, false)
    }

    fn compute(level: u8, grids: &[Grid], field: bool) -> Option<Self> {
        let resolution = Resolution::try_from(level).ok()?;
        let (low, high) = grids
            .iter()
            .flat_map(|g| g.values())
            .filter(|v| v.is_finite())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v as f64), hi.max(v as f64))
            });
        if !low.is_finite() {
            return None;
        }
        let capacity =
            grids.iter().map(|g| g.values().len()).max()?.min(resolution.cell_count() as usize);
        let mut cells = HashMap::with_capacity(capacity);
        let mut total = [0; BINS];
        // Layers from the same dataset often share every coordinate. Compute
        // the expensive geographic index once per position in each layout.
        let mut layouts: Vec<Vec<&Grid>> = Vec::new();
        for grid in grids {
            let group = layouts.iter_mut().find(|group| group[0].aligned(grid));
            if let Some(group) = group {
                group.push(grid);
            } else {
                layouts.push(vec![grid]);
            }
        }
        // In field modes reconstruct the exact H3 cell means on the finest
        // available input layout. Reuse the cell indices from grouping.
        let mut sums = HashMap::new();
        let mut reference = None;
        let mut nodes = Vec::new();
        for group in layouts {
            if crate::priority::active() { return None; }
            let grid = group[0];
            let indices: Vec<_> = (0..grid.values().len())
                .into_par_iter()
                .map(|i| {
                    if crate::priority::active() || !group.iter().any(|g| g.values()[i].is_finite()) {
                        return None;
                    }
                    let p = grid.point(i);
                    Some(LatLng::new(p.lat, p.lon).ok()?.to_cell(resolution))
                })
                .collect();
            for (i, cell) in indices.iter().copied().enumerate() {
                if i % 1024 == 0 && crate::priority::active() { return None; }
                let Some(cell) = cell else { continue };
                let counts = cells.entry(cell).or_insert([0; BINS]);
                for g in &group {
                    let value = g.values()[i];
                    if !value.is_finite() {
                        continue;
                    }
                    let bin = if low == high {
                        0
                    } else {
                        (((value as f64 - low) / (high - low) * BINS as f64) as usize).min(BINS - 1)
                    };
                    if field {
                        *sums.entry(cell).or_insert(0f64) += value as f64;
                    }
                    counts[bin] += 1;
                    total[bin] += 1;
                }
            }
            if field && indices.len() > nodes.len() {
                reference = Some(grid);
                nodes = indices;
            }
        }
        if cells.is_empty() {
            return None;
        }
        let mean = reference.map(|grid| {
            let values = nodes
                .into_par_iter()
                .map(|cell| {
                    cell.map_or(f32::NAN, |key| {
                        (sums[&key] / cells[&key].iter().sum::<u32>() as f64) as f32
                    })
                })
                .collect();
            grid.with_values(values)
        });
        let mut centers: Vec<_> = cells
            .par_iter()
            .map(|(&cell, counts)| {
                let p = LatLng::from(cell);
                let most = (0..BINS).max_by_key(|&i| counts[i]).unwrap();
                (LatLon::new(p.lat(), p.lng()), cell, most as u8)
            })
            .collect();
        centers.par_sort_unstable_by(|a, b| a.0.lat.total_cmp(&b.0.lat));
        Some(Self {
            resolution,
            low,
            high,
            total,
            cells,
            centers,
            mean,
            auto_scale: false,
            gradient: Gradient::Native,
            drawings: [None, None],
        })
    }

    fn bins(&self) -> usize {
        if self.low == self.high {
            1
        } else {
            BINS
        }
    }

    fn range(&self, start: usize, end: usize) -> String {
        let edge = |i: usize| {
            let v = self.low + (self.high - self.low) * (i as f64 / self.bins() as f64);
            if v != 0. && !(0.01..10000.).contains(&v.abs()) {
                format!("{v:.3e}")
            } else {
                format!("{v:.3}").trim_end_matches('0').trim_end_matches('.').to_owned()
            }
        };
        if self.bins() == 1 {
            edge(0)
        } else {
            format!("{} – {}", edge(start), edge(end))
        }
    }

    pub fn set_gradient(&mut self, gradient: Gradient) {
        if self.gradient != gradient {
            self.gradient = gradient;
            self.drawings = [None, None];
        }
    }

    pub fn set_auto_scale(&mut self, enabled: bool) {
        if self.auto_scale != enabled {
            self.auto_scale = enabled;
            self.drawings = [None, None];
        }
    }

    fn color(&self, i: usize) -> Color32 {
        let t = if self.low == self.high { 0.5 } else { i as f32 / (BINS - 1) as f32 };
        self.gradient.color(t)
    }

    fn chart(
        &self,
        shapes: &mut Vec<Shape>,
        center: Pos2,
        radius: f32,
        counts: &Counts,
        colors: &Colors,
    ) {
        shapes.push(
            egui::epaint::CircleShape {
                center,
                radius,
                fill: Color32::from_black_alpha(180),
                stroke: Stroke::new(0.8, Color32::from_white_alpha(150)),
            }
            .into(),
        );
        if self.bins() == 1 {
            shapes.push(Shape::circle_filled(center, radius, colors[0]));
            return;
        }
        let peak = *counts.iter().max().unwrap() as f32;
        let mut mesh = Mesh::default();
        let step = TAU / BINS as f32;
        for (i, &count) in counts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let color = colors[i];
            let r = radius * (count as f32 / peak).sqrt();
            let base = mesh.vertices.len() as u32;
            mesh.colored_vertex(center, color);
            let segments = (r * step / 3.).ceil().max(2.) as u32;
            for j in 0..=segments {
                let angle = step * (i as f32 + j as f32 / segments as f32);
                let (s, c) = angle.sin_cos();
                mesh.colored_vertex(center + Vec2::new(s, -c) * r, color);
                if j > 0 {
                    mesh.add_triangle(base, base + j, base + j + 1);
                }
            }
        }
        shapes.push(Shape::mesh(mesh));
    }

    pub fn preview_total(&self, ui: &mut egui::Ui) {
        let colors = self.drawings[0]
            .as_ref()
            .map_or_else(|| std::array::from_fn(|i| self.color(i)), |d| d.colors);
        self.preview(ui, &self.total, &colors);
    }

    fn preview(&self, ui: &mut egui::Ui, counts: &Counts, colors: &Colors) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(80.), egui::Sense::hover());
        let mut shapes = Vec::with_capacity(2);
        self.chart(&mut shapes, rect.center(), 38., counts, colors);
        ui.painter().extend(shapes);
    }

    fn project(&self, ctx: &egui::Context, view: &MapView) -> Drawing {
        let edge = (self.resolution.edge_length_km() / EARTH_RADIUS_KM).to_degrees();
        let nominal = (edge * view.px_per_degree()) as f32;
        let lat = view.focus().lat;
        let span = 2. * view.span_deg();
        let start = self.centers.partition_point(|(p, ..)| p.lat < lat - span);
        let end = self.centers.partition_point(|(p, ..)| p.lat <= lat + span);
        let mut shapes = Vec::new();
        let mut dots = Vec::new();
        let clip = view.bounds();
        let size = view.texture_size(1., ctx.input(|i| i.max_texture_side));
        let mut image = None;
        // At world scale a fine grid can have millions of subpixel cells.
        // Limit overdraw of tiny markers only. The counts and geographic
        // lookup always cover all samples at the requested resolution.
        let stride =
            if nominal < 2. && span > 15. { (end - start).div_ceil(65536).max(1) } else { 1 };
        let visible: Vec<_> = self.centers[start..end]
            .par_iter()
            .step_by(stride)
            .with_min_len(1024)
            .filter_map(|&(p, cell, bin)| {
                if matches!(view.alt, Some(Alt::Mercator { .. }))
                    && p.lat.abs() > layers::MERCATOR_MAX_LAT
                {
                    return None;
                }
                let center = view.to_screen(p).filter(|&p| clip.contains(p))?;
                Some((center, cell, bin))
            })
            .collect();
        // Keep the bin edges and counts stable. Stretch only their colours.
        let colors: Colors = if self.auto_scale && !visible.is_empty() {
            let mut low = BINS;
            let mut high = 0;
            for &(_, cell, _) in &visible {
                let bins = &self.cells[&cell];
                low = low.min(bins.iter().position(|&n| n > 0).unwrap());
                high = high.max(bins.iter().rposition(|&n| n > 0).unwrap());
                if low == 0 && high == BINS - 1 {
                    break;
                }
            }
            std::array::from_fn(|i| {
                self.gradient.color(if low == high {
                    0.5
                } else {
                    (i.clamp(low, high) - low) as f32 / (high - low) as f32
                })
            })
        } else {
            std::array::from_fn(|i| self.color(i))
        };
        for (center, cell, bin) in visible {
            let color = colors[bin as usize];
            let margin = match view.alt {
                None => view.radius_px - center.distance(view.center_px),
                Some(Alt::Globe { radius_px, .. }) => {
                    radius_px as f32 - center.distance(view.center_px)
                }
                Some(Alt::Mercator { .. }) => f32::INFINITY,
            };
            let mut radius = (0.67 * nominal).min(margin).min(64.);
            if radius >= 4. {
                let mut outline: Vec<_> =
                    cell.boundary().iter().map(|v| LatLon::new(v.lat(), v.lng())).collect();
                for &vertex in &outline {
                    radius = radius.min(0.7 * center.distance(view.project(vertex).0));
                }
                if radius >= 9. {
                    outline.push(outline[0]);
                    shapes.extend(layers::path_shapes(
                        view,
                        &outline,
                        Stroke::new(0.8, Color32::from_white_alpha(85)),
                        2.,
                    ));
                }
            }
            if radius >= 4. {
                self.chart(&mut shapes, center, radius, &self.cells[&cell], &colors);
            } else if margin > 1. {
                // Keep all tiny markers in one texture. Only a single quad
                // goes through egui on subsequent frames, including hover.
                let image = image.get_or_insert_with(|| {
                    egui::ColorImage::filled(size, Color32::TRANSPARENT)
                });
                let xy = (center - clip.min) * egui::vec2(size[0] as f32, size[1] as f32) / clip.size();
                let x = (xy.x.round() as usize).saturating_sub(1);
                let y = (xy.y.round() as usize).saturating_sub(1);
                for row in y..(y + 2).min(size[1]) {
                    for col in x..(x + 2).min(size[0]) {
                        image[(col, row)] = color;
                    }
                }
                dots.push((center, cell));
            }
        }
        let texture =
            image.map(|image| ctx.load_texture("h3_dots", image, egui::TextureOptions::NEAREST));
        // Cache the triangles too, so egui does not have to tessellate
        // thousands of circles and hexagon outlines on each pointer move.
        let pixels_per_point = ctx.pixels_per_point();
        if !shapes.is_empty() {
            let clipped =
                shapes.into_iter().map(|s| egui::epaint::ClippedShape::new(clip, s)).collect();
            shapes = ctx
                .tessellate(clipped, pixels_per_point)
                .into_iter()
                .map(|p| match p.primitive {
                    egui::epaint::Primitive::Mesh(mesh) => Shape::mesh(mesh),
                    _ => {
                        unreachable!("histograms only draw geometry")
                    }
                })
                .collect();
        }
        Drawing { colors, view: *view, pixels_per_point, shapes, texture, dots }
    }

    pub fn draw(
        &mut self,
        painter: &Painter,
        view: &MapView,
        response: &egui::Response,
        opacity: f32,
        unit: &str,
    ) {
        if opacity <= 0. {
            return;
        }
        // Fade both cached dot textures and chart meshes without rebuilding either.
        let mut painter = painter.clone();
        painter.multiply_opacity(opacity);
        let slot = usize::from(view.alt.is_some());
        if self.drawings[slot].as_ref().is_none_or(|d| {
            d.view != *view || d.pixels_per_point != painter.ctx().pixels_per_point()
        }) {
            self.drawings[slot] = Some(self.project(painter.ctx(), view));
        }
        let drawing = self.drawings[slot].as_ref().unwrap();
        if let Some(texture) = &drawing.texture {
            painter.image(
                texture.id(),
                view.bounds(),
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        painter.extend(drawing.shapes.iter().cloned());
        let Some(pos) = super::map_hover(response).filter(|&p| painter.clip_rect().contains(p)) else {
            return;
        };
        let Some(p) = view.unproject(pos) else { return };
        let hovered = LatLng::new(p.lat, p.lon)
            .ok()
            .map(|ll| ll.to_cell(self.resolution))
            .filter(|cell| self.cells.contains_key(cell));
        let closest_dot = || {
            drawing
                .dots
                .iter()
                .filter_map(|&(center, cell)| {
                    let d = pos.distance_sq(center);
                    (d < 9.).then_some((d, cell))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, cell)| cell)
        };
        if let Some(cell) = hovered.or_else(closest_dot) {
            self.tooltip(response, cell, unit, &drawing.colors);
        }
    }

    fn tooltip(&self, response: &egui::Response, cell: CellIndex, unit: &str, colors: &Colors) {
        let counts = &self.cells[&cell];
        egui::Tooltip::for_widget(response).at_pointer().show(|ui| {
            ui.strong(format!("H3  {cell}"));
            ui.horizontal(|ui| {
                self.preview(ui, counts, colors);
                egui::Grid::new("h3_raster_counts").spacing([8., 2.]).show(ui, |ui| {
                    for (i, count) in counts.iter().enumerate().take(self.bins()) {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(10.), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 2., colors[i]);
                        ui.small(format!("{} {}", self.range(i, i + 1), tr(unit)));
                        ui.strong(count.to_string());
                        ui.end_row();
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::AzEq;

    fn row(lon0: f64, values: &[f32]) -> Grid {
        Grid::Regular(std::sync::Arc::new(crate::realtime::LatLonGrid {
            lat0: 45.,
            lon0,
            nlat: 1,
            nlon: values.len(),
            dlat: 1.,
            dlon: 0.12,
            values: values.to_vec(),
        }))
    }

    #[test]
    fn counts_native_samples_across_layers_using_one_shared_scale() {
        let grids = [row(-64., &[0., 1., f32::NAN, 7., 8.]), row(296., &[1., f32::INFINITY, 2.])];
        let coarse = Histogram::build(0, &grids).unwrap();
        assert_eq!(coarse.total, [1, 2, 1, 0, 0, 0, 0, 2]);
        assert_eq!(coarse.cells.len(), 1);
        assert_eq!(coarse.cells.values().next().unwrap(), &coarse.total);
        let fine = Histogram::build(6, &grids).unwrap();
        assert_eq!(fine.total, coarse.total);
        assert_eq!(fine.cells.len(), 5);
        let id = LatLng::new(45., -64.).unwrap().to_cell(fine.resolution);
        assert_eq!(fine.cells[&id], [1, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn polar_cells_are_counted_once_at_their_receiver_positions() {
        let layout = crate::raster::Polar {
            center: LatLon::new(44., 179.),
            radius_deg: 8.,
            columns: 4,
            ranges: 1,
        };
        let values = Grid::Polar(layout, vec![0., 1., 2., f32::NAN].into());
        let hist = Histogram::build(6, &[values]).unwrap();
        assert_eq!(hist.total.iter().sum::<u32>(), 3);
        for i in 0..3 {
            let p = layout.point(i);
            let id = LatLng::new(p.lat, p.lon).unwrap().to_cell(hist.resolution);
            assert_eq!(hist.cells[&id].iter().sum::<u32>(), 1);
        }
    }

    #[test]
    fn aligned_grids_keep_independent_masks_at_all_slider_levels() {
        let grids = [row(-64., &[0., f32::NAN, 2.]), row(-64., &[1., 8., f32::NAN])];
        for level in 0..=6 {
            let hist = Histogram::build(level, &grids).unwrap();
            assert_eq!(hist.total, [1, 1, 1, 0, 0, 0, 0, 1]);
            assert_eq!(hist.cells.values().flatten().sum::<u32>(), 4);
        }
    }

    #[test]
    fn dense_markers_reuse_their_texture_until_the_view_changes() {
        let ctx = egui::Context::default();
        let mut hist = Histogram::build(6, &[row(-64., &[0., 1., 2.])]).unwrap();
        let focus = hist.centers[0].0;
        let main = MapView {
            proj: AzEq::new(focus),
            center_px: Pos2::new(200., 200.),
            radius_px: 200.,
            max_c: std::f64::consts::PI,
            viewport: None,
            rim_label_offset: 0.,
            top_az_deg: 0.,
            alt: None,
        };
        let mut frame = |view: MapView, opacity| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let response = ui.allocate_rect(view.bounds(), egui::Sense::hover());
                hist.draw(ui.painter(), &view, &response, opacity, "MHz");
            });
            out.textures_delta.clear();
            let drawing = hist.drawings[usize::from(view.alt.is_some())].as_ref().unwrap();
            assert_eq!(drawing.dots.len(), 3);
            let id = drawing.texture.as_ref().unwrap().id();
            let tint = out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.vertices[0].color),
                _ => None,
            });
            assert_eq!(tint, (opacity > 0.).then(|| Color32::WHITE.gamma_multiply(opacity)));
            id
        };
        let first = frame(main, 1.);
        let split = MapView { alt: Some(Alt::Globe { center: focus, radius_px: 200. }), ..main };
        let other = frame(split, 1.);
        assert_ne!(first, other);
        assert_eq!(first, frame(main, 0.5));
        assert_eq!(first, frame(main, 0.));
        assert_ne!(first, frame(MapView { top_az_deg: 90., ..main }, 1.));
        assert_eq!(other, frame(split, 0.25));
        let counts = hist.total;
        hist.set_gradient(Gradient::Native);
        assert!(hist.drawings.iter().all(Option::is_some));
        hist.set_gradient(Gradient::Plasma);
        assert!(hist.drawings.iter().all(Option::is_none));
        assert_eq!(hist.color(0), Gradient::Plasma.color(0.));
        assert_eq!(hist.total, counts);
    }

    #[test]
    fn h3_field_uses_cell_means_not_bin_midpoints() {
        let grids = [row(0., &[2., 8.]), row(0., &[5., f32::NAN])];
        let h = Histogram::compute(6, &grids, true).unwrap();
        assert_eq!(h.mean.unwrap().values(), &[3.5, 8.]);
        let mut h = Histogram::build(6, &grids).unwrap();
        let counts = h.total;
        h.set_auto_scale(true);
        assert_eq!(h.total, counts);
    }

    #[test]
    fn constant_and_empty_inputs() {
        let flat = Histogram::build(1, &[row(0., &[-4., -4.])]).unwrap();
        assert_eq!(flat.bins(), 1);
        assert_eq!(flat.range(0, 1), "-4");
        assert_eq!(flat.total, [2, 0, 0, 0, 0, 0, 0, 0]);
        assert!(Histogram::build(0, &[]).is_none());
        assert!(Histogram::build(0, &[row(0., &[f32::NAN, f32::NEG_INFINITY])]).is_none());
    }

    #[test]
    fn feed_change_discards_a_pending_result_even_at_the_same_level() {
        let (tx, rx) = mpsc::channel();
        let mut layer = HistogramLayer { level: Some(2), pending: Some(rx), ..Default::default() };
        layer.clear();
        tx.send(Histogram::build(2, &[row(0., &[3.])])).unwrap();
        layer.update(&egui::Context::default(), 2, false);
        assert!(layer.data.is_none());
        assert!(layer.pending.is_none());
    }

    #[test]
    fn radial_sectors_start_at_north_and_run_clockwise_on_each_projection() {
        let mut hist = Histogram::build(0, &[row(-64., &[0., 0., 0., 0., 8.])]).unwrap();
        let focus = hist.centers[0].0;
        let center = Pos2::new(200., 200.);
        for alt in [
            None,
            Some(Alt::Globe { center: focus, radius_px: 200. }),
            Some(Alt::Mercator {
                lon0: focus.lon,
                y0: focus.lat.to_radians().tan().asinh(),
                world_px: 800.,
            }),
        ] {
            let view = MapView {
                proj: AzEq::new(focus),
                center_px: center,
                radius_px: 200.,
                max_c: std::f64::consts::FRAC_PI_2,
                viewport: None,
                rim_label_offset: 0.,
                top_az_deg: 0.,
                alt,
            };
            let mut out = egui::Context::default().run_ui(Default::default(), |ui| {
                let response = ui.allocate_rect(view.bounds(), egui::Sense::hover());
                hist.draw(ui.painter(), &view, &response, 1., "MHz");
            });
            out.textures_delta.clear();
            let vertices = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) => Some(&m.vertices),
                    _ => None,
                })
                .unwrap();
            let radius = |i| {
                vertices
                    .iter()
                    .filter(|v| v.color == hist.color(i))
                    .map(|v| v.pos.distance(center))
                    .fold(0., f32::max)
            };
            assert!(radius(0) > 4.);
            assert!((radius(0) - 2. * radius(7)).abs() < 0.01);
            assert!(vertices
                .iter()
                .filter(|v| v.color == hist.color(0) || v.color == hist.color(7))
                .all(|v| v.pos.y <= center.y + 0.01));
            assert!(vertices.iter().any(|v| v.color == hist.color(0) && v.pos.x > center.x));
            assert!(vertices.iter().any(|v| v.color == hist.color(7) && v.pos.x < center.x));
        }
    }
}
