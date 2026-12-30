//! Prepare paths on a worker. The globe keeps its paths in Earth coordinates,
//! so a turn or zoom needs only a new camera matrix, never a new worker.
use super::*;
use crate::layers::Alt;
use egui::{epaint::Tessellator, Mesh, Shape, Stroke};
use std::collections::HashSet;

mod gpu;

pub(super) fn mode_color(mode: Option<Mode>) -> Color32 {
    match mode {
        Some(Mode::Scalar) => Color32::from_rgb(71, 203, 121),
        Some(Mode::O) => Color32::from_rgb(58, 154, 255),
        Some(Mode::X) => Color32::from_rgb(250, 86, 84),
        None => Color32::from_gray(158),
    }
}

type Set = (Color32, Arc<Vec<Track>>);

fn color(track: &Track, layer: Color32, style: Style, scale: RayScale) -> Color32 {
    if style.mode {
        mode_color((!track.metrics.unreported_mode).then_some(track.mode))
    } else {
        scale.color(layer, &track.metrics)
    }
}

// Both backends use the map's projection, seam breaks and subpixel thinning
// for flat views. The CPU fallback also uses this for globe limb clipping.
fn paths(
    view: MapView,
    sets: &[Set],
    style: Style,
    scale: RayScale,
    mut line: impl FnMut(egui::epaint::PathShape, Color32),
) -> Vec<(egui::Pos2, Color32)> {
    let rect = view.square();
    let mut dots = vec![];
    let mut seen = HashSet::new();
    for (layer, tracks) in sets {
        for track in tracks.iter() {
            let tint = color(track, *layer, style, scale);
            let stroke = Stroke::new(style.width, tint);
            for shape in layers::path_shapes(&view, &track.points, stroke, 2.0) {
                if let Shape::Path(mut path) = shape {
                    let n = path.points.len();
                    let mut i = 0;
                    let mut prev = path.points[0];
                    path.points.retain(|&p| {
                        i += 1;
                        if i == 1 || i == n || p.distance_sq(prev) > 0.7 {
                            prev = p;
                            true
                        } else {
                            false
                        }
                    });
                    line(path, tint);
                }
            }
            if style.landings && track.metrics.arrival_hop.is_some() {
                if let Some(at) = track.points.last().and_then(|p| view.to_screen(*p)) {
                    if rect.contains(at) && seen.insert((at.x.round() as i32, at.y.round() as i32))
                    {
                        dots.push((at, tint));
                    }
                }
            }
        }
    }
    dots
}

pub(super) fn project(
    view: MapView,
    dpi: f32,
    sets: &[Set],
    style: Style,
    scale: RayScale,
) -> Shape {
    let mut mesh = Mesh::default();
    let mut tess = Tessellator::new(dpi, Default::default(), [1, 1], vec![]);
    tess.set_clip_rect(view.square());
    let alpha = 1. - style.transparency as f32 / 100.;
    let dots = paths(view, sets, style, scale, |mut path, tint| {
        path.stroke = Stroke::new(style.width, tint.gamma_multiply(alpha)).into();
        tess.tessellate_path(&path, &mut mesh);
    });
    for (at, tint) in dots {
        tess.tessellate_shape(
            Shape::circle_filled(at, style.width + 1.5, Color32::BLACK.gamma_multiply(alpha)),
            &mut mesh,
        );
        tess.tessellate_shape(
            Shape::circle_filled(at, style.width + 0.65, tint.gamma_multiply(alpha)),
            &mut mesh,
        );
    }
    Shape::mesh(mesh)
}

#[derive(Clone, Copy, PartialEq)]
enum Projection {
    Globe,
    Plane(MapView),
    Cpu(MapView, f32, Style),
}

enum Prepared {
    Segments(Arc<gpu::Batch>),
    Mesh(Shape),
}

impl Projection {
    fn for_view(view: MapView, dpi: f32, style: Style, fallback: bool) -> Self {
        if fallback {
            Self::Cpu(view, dpi, style)
        } else if matches!(view.alt, Some(Alt::Globe { .. })) {
            Self::Globe
        } else {
            Self::Plane(view)
        }
    }

    fn prepare(self, sets: &[Set], style: Style, scale: RayScale) -> Prepared {
        match self {
            Self::Globe => Prepared::Segments(Arc::new(gpu::Batch::globe(sets, style, scale))),
            Self::Plane(view) => {
                Prepared::Segments(Arc::new(gpu::Batch::plane(view, sets, style, scale)))
            }
            Self::Cpu(view, dpi, _) => Prepared::Mesh(project(view, dpi, sets, style, scale)),
        }
    }
}

#[derive(Default)]
pub(super) struct Cache {
    ready: Option<(Projection, Prepared)>,
    worker: Option<JoinHandle<(Projection, Prepared)>>,
    stale: bool,
    renderer: gpu::Renderer,
}

impl Cache {
    pub(super) fn invalidate(&mut self) {
        self.ready = None;
        self.renderer.invalidate();
        // Keep one job per view even while dragging a style slider.
        self.stale = self.worker.is_some();
    }

    pub(super) fn release(&mut self, gl: &eframe::glow::Context) {
        self.ready = None;
        if self.worker.as_ref().is_some_and(|job| job.is_finished()) {
            self.worker = None;
        }
        self.stale = self.worker.is_some();
        self.renderer.release(gl);
    }

    pub(super) fn draw(
        &mut self,
        painter: &Painter,
        view: &MapView,
        active: &[Active],
        style: Style,
        scale: RayScale,
    ) {
        let projection = Projection::for_view(
            *view,
            painter.ctx().pixels_per_point(),
            style,
            self.renderer.failed(),
        );
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            let result = self.worker.take().unwrap().join().ok();
            if !std::mem::take(&mut self.stale) {
                self.ready = result;
                self.renderer.invalidate();
            }
        }
        if let Some((old, data)) = &self.ready {
            if *old == projection {
                match data {
                    Prepared::Segments(batch) => self.renderer.draw(painter, view, batch, style),
                    Prepared::Mesh(shape) => {
                        painter.add(shape.clone());
                    }
                }
                return;
            }
        }
        if self.worker.is_none() {
            let sets: Vec<Set> = active
                .iter()
                .filter_map(|a| Some((a.tint, a.tracks.clone()?)))
                .collect();
            if sets.is_empty() {
                return;
            }
            let build = move || (projection, projection.prepare(&sets, style, scale));
            match std::thread::Builder::new()
                .name("map-ray-projection".into())
                .spawn(build)
            {
                Ok(job) => self.worker = Some(job),
                Err(e) => log::error!("Map ray projection failed: {e}"),
            }
        }
        painter
            .ctx()
            .request_repaint_after(Duration::from_millis(16));
    }
}
