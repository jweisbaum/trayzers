//! Dense spatial fans. Build once in unrotated plot coordinates so the
//! camera, pan and ordinary zoom changes are just shader uniforms.
use super::{clipped, ray_runs, Hover, SliceView, TracePicker, TracePoint};
use crate::raytraces::filters::Filters;
use crate::raytraces::strips::{simplify, Strips, DASHED as STRIDE};
use crate::raytraces::{ColorBy, Layer, LayerId, Ray, RayPoint, RayScale};
use eframe::glow::{self, HasContext};
use egui::{Color32, Painter, Vec2};
use hf_raytracers::{Mode, Vec3};
use rayon::prelude::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

const RAYS_PER_TASK: usize = 64;
const CHUNK: usize = 32;
const ERROR: f64 = 0.2;

#[derive(Clone, PartialEq)]
pub(crate) struct RayFilter {
    pub shared: Filters,
    pub arrivals_only: bool,
    pub radius_km: f64,
    pub azimuth: Option<(f64, f64)>,
}

impl Default for RayFilter {
    fn default() -> Self {
        Self {
            shared: Filters::default(),
            azimuth: None,
            arrivals_only: false,
            radius_km: 50.,
        }
    }
}

impl RayFilter {
    fn includes(&self, layer: &Layer, ray: &Ray, length: f64) -> bool {
        if !self.shared.includes(&ray.metrics, ray.mode) {
            return false;
        }
        if let (Some((axis, span)), Some(az)) = (self.azimuth, ray.metrics.launch_az_deg) {
            if ((az - axis + 180.).rem_euclid(360.) - 180.).abs() > span + 1e-7 {
                return false;
            }
        }
        if !self.arrivals_only || layer.peak_cross_km.is_none() {
            return true;
        }
        // A departure from B is not an arrival there.
        if layer.from_b || ray.metrics.escaped {
            return false;
        }
        if let Some(miss) = ray.metrics.arrival_miss_km {
            return (0.0..=self.radius_km).contains(&miss);
        }
        // Older slice exports can establish an arrival only when the
        // plotted endpoint is a recorded ground return. Never count the
        // intersection of an airborne leg with the B edge as a landing.
        let Some(p) = ray.points.last() else {
            return false;
        };
        if ray.metrics.arrival_hop != Some(ray.metrics.hop)
            || ray.metrics.unreported_mode
            || p.height_km.abs() > 1e-5
        {
            return false;
        }
        let r = hf_raytracers::EARTH;
        let along = (length - p.distance_km) / r;
        let cross = p.cross_km / r;
        let half_chord_sq = (cross * 0.5).sin().powi(2) + cross.cos() * (along * 0.5).sin().powi(2);
        2. * r * half_chord_sq.clamp(0., 1.).sqrt().asin() <= self.radius_km
    }

    pub(super) fn rays<'a>(&'a self, layer: &'a Layer, length: f64) -> impl Iterator<Item = &'a Ray> {
        layer
            .rays
            .iter()
            .filter(move |ray| self.includes(layer, ray, length))
    }

    pub(super) fn small(&self, layers: &[&Layer], length: f64) -> bool {
        layers
            .iter()
            .flat_map(|l| self.rays(l, length))
            .take(9)
            .count()
            <= 8
    }
}

#[derive(PartialEq)]
struct Layout {
    size: Vec2,
    length: f64,
    top: f64,
    depth: (f64, f32),
    curved: bool,
    by: ColorBy,
    filter: RayFilter,
    layers: Vec<(LayerId, Color32, bool, usize)>,
}

// A sphere around a short run of original samples projects to at most a
// circle at every camera angle. Only test these samples near the pointer.
struct Bounds {
    center: Vec3,
    radius: f32,
    ray: usize,
    start: usize,
}

#[derive(Default)]
pub(super) struct Batch {
    bytes: Vec<u8>,
    picks: Vec<Vec<Bounds>>,
}

#[derive(Default)]
struct Renderer {
    strips: Option<Strips<Batch>>,
    failed: bool,
}

#[derive(Default)]
pub struct RayCache {
    pub(crate) filter: RayFilter,
    pub(crate) color_by: ColorBy,
    used: bool,
    revisions: (u64, u64),
    prepared: RefCell<Option<(Layout, f32, Arc<Batch>)>>,
    renderer: Arc<Mutex<Renderer>>,
}

impl RayCache {
    pub(crate) fn any_visible(&self, layer: &Layer, length: f64) -> bool {
        self.filter.rays(layer, length).next().is_some()
    }

    pub fn sync(&mut self, runs: u64, projections: u64) {
        self.used = true;
        if self.revisions != (runs, projections) {
            self.revisions = (runs, projections);
            *self.prepared.get_mut() = None;
        }
    }

    pub fn release_unused(&mut self, gl: &glow::Context, open: bool) {
        let used = std::mem::take(&mut self.used);
        if !open || !used || self.prepared.get_mut().is_none() {
            self.release(gl);
        }
    }

    pub fn release(&mut self, gl: &glow::Context) {
        *self.prepared.get_mut() = None;
        if let Some(strips) = self.renderer.lock().unwrap().strips.take() {
            unsafe { strips.destroy(gl) }
        }
    }

    fn prepare(&self, view: &SliceView, layers: &[&Layer], scale: &RayScale) -> Arc<Batch> {
        let filter = &self.filter;
        let layout = Layout {
            size: view.rect.size(),
            length: view.max_km,
            top: view.h_max_km,
            depth: view.camera.as_ref().unwrap().depth(),
            curved: view.curved,
            by: scale.by,
            filter: filter.clone(),
            layers: layers
                .iter()
                .map(|l| (l.id, l.color, l.from_b, l.rays.len()))
                .collect(),
        };
        let mut prepared = self.prepared.borrow_mut();
        if let Some((old, detail, batch)) = &*prepared {
            if layout == *old && view.view.zoom <= *detail {
                return batch.clone();
            }
        }
        // Retain the finer mesh on zoom-out. Refinement at powers of two
        // keeps the error below ERROR points without rebuilding every tick.
        let detail = view.view.zoom.max(1.).log2().ceil().exp2();
        let mut batch = Batch::default();
        for layer in layers {
            // Preserve ray order for overlapping colors and equal-distance hits.
            let chunks: Vec<_> = layer
                .rays
                .par_chunks(RAYS_PER_TASK)
                .enumerate()
                .map(|(chunk, rays)| {
                    let mut part = Part::default();
                    for (i, ray) in rays.iter().enumerate() {
                        if !filter.includes(layer, ray, view.max_km) {
                            continue;
                        }
                        let color = scale.color(layer.color, &ray.metrics);
                        part.add_ray(
                            view,
                            ray,
                            chunk * RAYS_PER_TASK + i,
                            layer.from_b,
                            color,
                            detail,
                        );
                    }
                    part
                })
                .collect();
            batch
                .bytes
                .reserve(chunks.iter().map(|c| c.bytes.len()).sum());
            let mut picks = Vec::with_capacity(chunks.iter().map(|c| c.picks.len()).sum());
            for chunk in chunks {
                batch.bytes.extend(chunk.bytes);
                picks.extend(chunk.picks);
            }
            batch.picks.push(picks);
        }
        let batch = Arc::new(batch);
        *prepared = Some((layout, detail, batch.clone()));
        batch
    }

    /// Side views, small fans and older GL drivers use the egui renderer.
    pub(super) fn draw(
        &self,
        painter: &Painter,
        view: &SliceView,
        layers: &[&Layer],
        scale: &RayScale,
    ) -> Option<Arc<Batch>> {
        if self.filter.small(layers, view.max_km) || self.renderer.lock().unwrap().failed {
            self.prepared.borrow_mut().take();
            return None;
        }
        let matrix = view.camera.as_ref()?.matrix(view.view.zoom);
        let batch = self.prepare(view, layers, scale);
        if !batch.bytes.is_empty() {
            let renderer = self.renderer.clone();
            let data = batch.clone();
            let ctx = painter.ctx().clone();
            let pan = view.view.pan;
            let zoom = view.view.zoom;
            let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let mut r = renderer.lock().unwrap();
                let result = unsafe {
                    r.render(
                        painter.gl(),
                        &data,
                        &matrix,
                        info.viewport.size(),
                        pan,
                        zoom,
                        info.pixels_per_point,
                    )
                };
                if let Err(e) = result {
                    log::warn!("Slice rays using CPU projection: {e}");
                    r.failed = true;
                    ctx.request_repaint();
                }
            });
            painter.add(egui::PaintCallback {
                rect: view.rect,
                callback: Arc::new(callback),
            });
        }
        Some(batch)
    }
}

impl Batch {
    pub(super) fn pick(
        &self,
        painter: &Painter,
        view: &SliceView,
        layers: &[&Layer],
        scale: &RayScale,
        hover: &mut Hover,
    ) -> Option<(f32, TracePoint)> {
        let pos = hover.pos?;
        let matrix = view.camera.as_ref()?.matrix(view.view.zoom);
        let mut best = None;
        for (layer, bounds) in layers.iter().zip(&self.picks) {
            let mut pick = TracePicker::new();
            for b in bounds {
                let c = b.center;
                let row = |i| {
                    matrix[i] * c.0 as f32 + matrix[i + 3] * c.1 as f32 + matrix[i + 6] * c.2 as f32
                };
                let center = view.rect.center() + view.view.pan + Vec2::new(row(0), row(1));
                let radius = pick.nearest + b.radius * view.view.zoom + 0.01;
                if center.distance_sq(pos) > radius * radius {
                    continue;
                }
                let ray = &layer.rays[b.ray];
                let end = (b.start + CHUNK + 1).min(ray.points.len());
                ray_runs(view, &ray.points[b.start..end], layer.from_b, |run| {
                    pick.check(hover, ray, &run);
                });
            }
            let pick = pick.paint(
                painter,
                view,
                (&layer.name, layer.color, layer.from_b),
                scale,
                hover,
                false,
            );
            if let Some((d, p)) = pick {
                if best.is_none_or(|(old, _)| d < old) {
                    best = Some((d, p));
                }
            }
        }
        best
    }
}

#[derive(Default)]
struct Part {
    bytes: Vec<u8>,
    picks: Vec<Bounds>,
}

impl Part {
    fn add_ray(
        &mut self,
        view: &SliceView,
        ray: &Ray,
        index: usize,
        from_b: bool,
        color: Color32,
        detail: f32,
    ) {
        let (half, depth) = view.camera.as_ref().unwrap().depth();
        let local = |p: RayPoint| {
            let base = view.base(p.distance_km, p.height_km) - view.rect.center();
            let z = (p.cross_km / half) as f32 * depth;
            Vec3(
                base.x.into(),
                base.y.into(),
                if from_b { -z } else { z }.into(),
            )
        };
        let limit_sq = (ERROR / f64::from(detail)).powi(2);
        let top = view.h_max_km;
        let mut phase = 0.;
        for start in (0..ray.points.len().saturating_sub(1)).step_by(CHUNK) {
            let end = (start + CHUNK + 1).min(ray.points.len());
            let mut run = [Vec3::default(); CHUNK + 1];
            let mut n = 0;
            let mut min = Vec3(f64::INFINITY, f64::INFINITY, f64::INFINITY);
            let mut max = -min;
            for (i, w) in ray.points[start..end].windows(2).enumerate() {
                let (a, b) = (w[0], w[1]);
                if a.height_km > top && b.height_km > top {
                    continue;
                }
                if n == 0 {
                    run[0] = local(clipped(a, b, top));
                    n = 1;
                }
                run[n] = local(clipped(b, a, top));
                n += 1;
                if b.height_km > top || start + i + 2 == end {
                    for &p in &run[..n] {
                        min = Vec3(min.0.min(p.0), min.1.min(p.1), min.2.min(p.2));
                        max = Vec3(max.0.max(p.0), max.1.max(p.1), max.2.max(p.2));
                    }
                    simplify(&run[..n], limit_sq, &mut |a, b| {
                        self.bytes.reserve(STRIDE);
                        for v in [a.0, a.1, a.2, b.0, b.1, b.2] {
                            self.bytes.extend_from_slice(&(v as f32).to_ne_bytes());
                        }
                        self.bytes.extend_from_slice(&color.to_array());
                        let dash: f32 = if ray.mode == Mode::X { phase } else { -1. };
                        self.bytes.extend_from_slice(&dash.to_ne_bytes());
                        phase += (b - a).norm() as f32;
                    });
                    n = 0;
                    if b.height_km > top {
                        phase = 0.;
                    }
                }
            }
            if min.finite() {
                self.picks.push(Bounds {
                    center: (min + max) * 0.5,
                    radius: (max - min).norm() as f32 * 0.5,
                    ray: index,
                    start,
                });
            }
        }
    }
}

impl Renderer {
    unsafe fn render(
        &mut self,
        gl: &glow::Context,
        batch: &Arc<Batch>,
        matrix: &[f32; 9],
        size: Vec2,
        pan: Vec2,
        zoom: f32,
        dpi: f32,
    ) -> Result<(), String> {
        if self.strips.is_none() {
            self.strips = Some(Strips::new(
                gl,
                include_str!("rays.vert"),
                include_str!("rays.frag"),
                STRIDE,
            )?);
        }
        let strips = self.strips.as_mut().unwrap();
        strips.bind(gl, batch, &batch.bytes);
        let uniform = |name| gl.get_uniform_location(strips.program, name);
        gl.uniform_matrix_3_f32_slice(uniform("camera").as_ref(), false, matrix);
        gl.uniform_2_f32(uniform("to_clip").as_ref(), 2. / size.x, -2. / size.y);
        gl.uniform_2_f32(uniform("pan").as_ref(), pan.x, pan.y);
        gl.uniform_1_f32(uniform("zoom").as_ref(), zoom);
        gl.uniform_1_f32(uniform("dpi").as_ref(), dpi);
        for shadow in [1, 0] {
            gl.uniform_1_i32(uniform("shadow").as_ref(), shadow);
            gl.draw_arrays_instanced(
                glow::TRIANGLE_STRIP,
                0,
                4,
                (batch.bytes.len() / STRIDE) as i32,
            );
        }
        gl.bind_vertex_array(None);
        let error = gl.get_error();
        if error != glow::NO_ERROR {
            return Err(format!("OpenGL error {error:#x}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::{draw_trace_layer, orbit::Orbit, SliceTransform};
    use egui::{Pos2, Rect};

    fn view(curved: bool, zoom: f32, dx: f32, top: f64) -> SliceView {
        let mut orbit = Orbit::oblique();
        orbit.rotate(Vec2::new(dx, 10.));
        let transform = SliceTransform {
            zoom,
            pan: Vec2::new(dx * 0.2, -10.),
            orbit: Some(orbit),
            ..Default::default()
        };
        let rect = Rect::from_min_size(Pos2::new(3., 7.), Vec2::new(900., 500.));
        SliceView::new(rect, 2000., top, curved, transform).with_depth(Some(100.))
    }

    fn fan() -> Layer {
        let state = crate::raytraces::State::test_slice_rays();
        let mut layer = state.graph_layers().next().unwrap().1.clone();
        layer.rays = (0..12)
            .map(|i| Ray {
                ionosphere: None,
                label: format!("ray {i}"),
                mode: if i % 2 == 0 { Mode::O } else { Mode::X },
                metrics: Default::default(),
                points: (0..=400)
                    .map(|n| {
                        let t = f64::from(n) / 400.;
                        RayPoint {
                            distance_km: t * 2000.,
                            height_km: (100. + f64::from(i) * 20.)
                                * (t * std::f64::consts::PI).sin(),
                            cross_km: (f64::from(i) - 5.) * 15. * t,
                        }
                    })
                    .collect(),
            })
            .collect();
        layer
    }

    #[test]
    fn independent_bearing_windows_wrap_through_north() {
        let mut layer = fan();
        for (i, ray) in layer.rays.iter_mut().enumerate() {
            ray.metrics.launch_az_deg = Some((357. + i as f64) % 360.);
        }
        let mut cache = RayCache::default();
        let other = RayCache::default();
        cache.filter.azimuth = Some((359., 2.));
        assert_eq!(cache.filter.rays(&layer, 2000.).count(), 5);
        assert_eq!(other.filter.rays(&layer, 2000.).count(), layer.rays.len());
    }

    #[test]
    fn hop_limit_keeps_earlier_legs_and_applies_to_both_slice_renderers() {
        let mut layer = fan();
        for (i, ray) in layer.rays.iter_mut().enumerate() {
            ray.metrics.hop = 1 + i / 5;
            // Homed paths also carry the final hop number on earlier legs.
            ray.metrics.arrival_hop = Some(3);
            ray.metrics.arrival_miss_km = Some(if i == 1 { 60. } else { 5. });
        }
        assert_eq!(layer.domain().max_hop, 3);
        let view = view(true, 1., 0., 400.);
        let scale = ColorBy::Layer.scale(std::iter::empty());
        let mut cache = RayCache::default();
        let all = cache.prepare(&view, &[&layer], &scale);
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 12);
        cache.filter.shared.hop_limit = Some(2);
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 10);
        let two = cache.prepare(&view, &[&layer], &scale);
        assert!(two.bytes.len() < all.bytes.len());
        assert!(two.picks[0].iter().all(|b| b.ray < 10));
        assert_eq!(layer.domain().max_hop, 3);
        layer.peak_cross_km = Some(100.);
        cache.filter.arrivals_only = true;
        let both = cache.prepare(&view, &[&layer], &scale);
        assert!(both.picks[0].iter().all(|b| b.ray < 10 && b.ray != 1));
        cache.filter.shared.hop_limit = Some(1);
        assert!(cache.filter.small(&[&layer], view.max_km));
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 4);
        cache.filter = RayFilter::default();
        assert_eq!(cache.prepare(&view, &[&layer], &scale).bytes, all.bytes);
    }

    #[test]
    fn escaped_rays_are_removed_from_2d_and_3d_geometry_and_picking() {
        let mut layer = fan();
        let mut cache = RayCache::default();
        let scale = ColorBy::Layer.scale(std::iter::empty());
        layer.rays[0].metrics.escaped = true;
        for cross in [None, Some(90.)] {
            layer.peak_cross_km = cross;
            let view = view(cross.is_some(), 1., 0., 400.);
            cache.filter.shared.remove_escapees = false;
            let all = cache.prepare(&view, &[&layer], &scale);
            cache.filter.shared.remove_escapees = true;
            let filtered = cache.prepare(&view, &[&layer], &scale);
            assert!(filtered.bytes.len() < all.bytes.len());
            assert!(filtered.picks[0].iter().all(|b| b.ray != 0));
            assert_eq!(cache.filter.rays(&layer, view.max_km).count(), layer.rays.len()-1);
        }
    }

    #[test]
    fn arrival_filter_uses_the_return_and_rebuilds_only_display_geometry() {
        let mut layer = fan();
        layer.peak_cross_km = Some(100.);
        for (i, ray) in layer.rays.iter_mut().enumerate() {
            ray.metrics.arrival_miss_km = Some(i as f64);
        }
        let view = view(true, 1., 0., 400.);
        let scale = ColorBy::Layer.scale(std::iter::empty());
        let mut cache = RayCache::default();
        let all = cache.prepare(&view, &[&layer], &scale);
        assert!(!cache.filter.arrivals_only);
        cache.filter = RayFilter {
            shared: Filters::default(),
            azimuth: None,
            arrivals_only: true,
            radius_km: 9.,
        };
        let selected = cache.prepare(&view, &[&layer], &scale);
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 10);
        assert!(selected.bytes.len() < all.bytes.len());
        assert!(selected.picks[0].iter().all(|b| b.ray <= 9));
        cache.filter.radius_km = 10.;
        let wider = cache.prepare(&view, &[&layer], &scale);
        assert!(wider.bytes.len() > selected.bytes.len());
        assert!(wider.picks[0].iter().any(|b| b.ray == 10));
        cache.filter.radius_km = 2.;
        assert!(cache.filter.small(&[&layer], view.max_km));
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 3);
        layer.from_b = true;
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 0);
        layer.peak_cross_km = None;
        assert_eq!(cache.filter.rays(&layer, view.max_km).count(), 12);
        assert_eq!(layer.rays.len(), 12);
    }

    #[test]
    fn older_slices_require_a_ground_return_with_both_offsets_inside_the_radius() {
        let mut layer = fan();
        layer.peak_cross_km = Some(100.);
        let mut ray = layer.rays.pop().unwrap();
        ray.metrics.hop = 1;
        ray.metrics.arrival_hop = Some(1);
        let check = RayFilter {
            shared: Filters::default(),
            azimuth: None,
            arrivals_only: true,
            radius_km: 5.,
        };
        *ray.points.last_mut().unwrap() = RayPoint {
            distance_km: 1997.,
            height_km: 0.,
            cross_km: -4.,
        };
        assert!(check.includes(&layer, &ray, 2000.));
        ray.points.last_mut().unwrap().distance_km = 1996.;
        assert!(!check.includes(&layer, &ray, 2000.));
        ray.points.last_mut().unwrap().distance_km = 2000.;
        ray.points.last_mut().unwrap().height_km = 1.;
        assert!(!check.includes(&layer, &ray, 2000.));
        ray.metrics.arrival_miss_km = Some(4.);
        assert!(check.includes(&layer, &ray, 2000.));
        ray.metrics.escaped = true;
        assert!(!check.includes(&layer, &ray, 2000.));
    }

    #[test]
    fn rotation_reuses_geometry_and_changes_of_source_or_detail_rebuild_it() {
        let mut layer = fan();
        let mut cache = RayCache::default();
        let scale = ColorBy::Layer.scale(std::iter::empty());
        let first = cache.prepare(&view(true, 1., 0., 400.), &[&layer], &scale);
        assert!(first.bytes.len() / STRIDE < layer.rays.len() * 100);
        let turned = view(true, 1., 160., 400.);
        let next = cache.prepare(&turned, &[&layer], &scale);
        assert!(Arc::ptr_eq(&first, &next));
        let detail = cache.prepare(&view(true, 5., 12., 400.), &[&layer], &scale);
        assert!(detail.bytes.len() > first.bytes.len());
        assert!(Arc::ptr_eq(
            &detail,
            &cache.prepare(&turned, &[&layer], &scale)
        ));
        layer.color = Color32::RED;
        let recolored = cache.prepare(&turned, &[&layer], &scale);
        assert!(!Arc::ptr_eq(&detail, &recolored));
        assert_eq!(&recolored.bytes[24..28], &Color32::RED.to_array());
        cache.sync(0, 1);
        let projected = cache.prepare(&turned, &[&layer], &scale);
        assert!(!Arc::ptr_eq(&recolored, &projected));
        cache.sync(1, 1);
        assert!(!Arc::ptr_eq(
            &projected,
            &cache.prepare(&turned, &[&layer], &scale)
        ));
    }

    #[test]
    fn clips_at_both_height_crossings_and_keeps_cross_track_bends() {
        let mut layer = fan();
        layer.rays.truncate(1);
        layer.from_b = true;
        let ray = &mut layer.rays[0];
        ray.mode = Mode::X;
        ray.points = [(0., 0., 0.), (1000., 200., 20.), (2000., 0., 0.)]
            .map(|(distance_km, height_km, cross_km)| RayPoint {
                distance_km,
                height_km,
                cross_km,
            })
            .to_vec();
        let cache = RayCache::default();
        let scale = ColorBy::Layer.scale(std::iter::empty());
        for curved in [false, true] {
            let view = view(curved, 1.5, 135., 100.);
            let batch = cache.prepare(&view, &[&layer], &scale);
            assert_eq!(batch.bytes.len(), 2 * STRIDE);
            let m = view.camera.as_ref().unwrap().matrix(view.view.zoom);
            for (offset, d) in [(12, 500.), (STRIDE, 1500.)] {
                let value =
                    |i: usize| f32::from_ne_bytes(batch.bytes[i..i + 4].try_into().unwrap());
                let row = |i| {
                    m[i] * value(offset)
                        + m[i + 3] * value(offset + 4)
                        + m[i + 6] * value(offset + 8)
                };
                let projected = view.rect.center() + view.view.pan + Vec2::new(row(0), row(1));
                assert!(projected.distance(view.project(d, 100., -10.)) < 0.001);
            }
            for segment in batch.bytes.chunks_exact(STRIDE) {
                assert_eq!(&segment[28..], &0_f32.to_ne_bytes());
            }
        }
        let bend = [Vec3(0., 0., 0.), Vec3(1., 0., 3.), Vec3(2., 0., 0.)];
        let mut pieces = vec![];
        simplify(&bend, ERROR * ERROR, &mut |a, b| pieces.push((a, b)));
        assert_eq!(pieces, [(bend[0], bend[1]), (bend[1], bend[2])]);
    }

    #[test]
    fn cached_picks_match_full_resolution_and_drag_submits_one_callback() {
        let mut layer = fan();
        let ctx = egui::Context::default();
        let cache = RayCache::default();
        let scale = ColorBy::Layer.scale(std::iter::empty());
        for (from_b, curved, dx) in [(false, true, 166.), (true, false, 22.)] {
            layer.from_b = from_b;
            let view = view(curved, 1., dx, 400.);
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let painter = ui.painter();
                let batch = cache.draw(painter, &view, &[&layer], &scale).unwrap();
                let point = layer.rays[6].points[137];
                let z = if from_b {
                    -point.cross_km
                } else {
                    point.cross_km
                };
                let pos = view.project(point.distance_km, point.height_km, z);
                let mut hover = Hover::new(Some(pos));
                let pick = batch
                    .pick(painter, &view, &[&layer], &scale, &mut hover)
                    .unwrap();
                let mut original = Hover::new(Some(pos));
                let full = draw_trace_layer(
                    painter,
                    &view,
                    (&layer.name, layer.color, from_b),
                    &layer.rays,
                    &scale,
                    &mut original,
                    false,
                )
                .unwrap();
                assert_eq!(pick, full);
                assert_eq!(hover.details, original.details);
            });
            output.textures_delta.clear();
            let mut drag = ctx.run_ui(Default::default(), |ui| {
                let batch = cache.draw(ui.painter(), &view, &[&layer], &scale).unwrap();
                assert!(batch
                    .pick(
                        ui.painter(),
                        &view,
                        &[&layer],
                        &scale,
                        &mut Hover::new(None)
                    )
                    .is_none());
            });
            drag.textures_delta.clear();
            assert_eq!(drag.shapes.len(), 1);
            assert!(matches!(drag.shapes[0].shape, egui::Shape::Callback(_)));
        }
        cache.renderer.lock().unwrap().failed = true;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert!(cache
                .draw(ui.painter(), &view(true, 1., 0., 400.), &[&layer], &scale)
                .is_none());
        });
        output.textures_delta.clear();
    }
}
