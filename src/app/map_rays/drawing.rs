//! Prepare paths on a worker. The globe keeps its paths in Earth coordinates,
//! so a turn or zoom needs only a new camera matrix, never a new worker.
use super::*;
use crate::layers::Alt;
use egui::{epaint::Tessellator, Mesh, Shape, Stroke};
use std::collections::HashSet;

mod gpu;
mod heat;
pub(super) mod location;

pub(super) fn mode_color(mode: Option<Mode>) -> Color32 {
    match mode {
        Some(Mode::Scalar) => Color32::from_rgb(71, 203, 121),
        Some(Mode::O) => Color32::from_rgb(58, 154, 255),
        Some(Mode::X) => Color32::from_rgb(250, 86, 84),
        None => Color32::from_gray(158),
    }
}

// Snapshot settings together with the immutable paths for projection workers.
// The layer index selects the current width and opacity at draw time.
pub(super) struct Set {
    index: usize,
    tint: Color32,
    tracks: Arc<Vec<Track>>,
    style: Style,
    scale: RayScale,
    ground_scale: RayScale,
}

fn sets(active: &[Active]) -> Vec<Set> {
    active
        .iter()
        .enumerate()
        .filter(|(_, a)| a.has_visible_tracks)
        .filter_map(|(index, a)| {
            Some(Set {
                index,
                tint: a.tint,
                tracks: a.tracks.clone()?,
                style: a.style.clone(),
                scale: a.scale.clone(),
                ground_scale: a.ground_scale.clone(),
            })
        })
        .collect()
}

impl Set {
    #[cfg(test)]
    pub(super) fn sample(tint: Color32, tracks: Arc<Vec<Track>>, style: Style) -> Self {
        let scale = style
            .by
            .scale(tracks.iter().filter(|t| style.ray(t)).map(|t| &t.metrics));
        let ground_scale = style.ground_by.scale(
            tracks
                .iter()
                .filter(|t| style.landing(t))
                .map(|t| &t.metrics),
        );
        Set {
            index: 0,
            tracks,
            tint,
            style,
            scale,
            ground_scale,
        }
    }

    fn color(&self, track: &Track, ground: bool) -> Color32 {
        let (mode, scale) = if ground {
            (self.style.ground_mode, &self.ground_scale)
        } else {
            (self.style.mode, &self.scale)
        };
        if mode {
            mode_color((!track.metrics.unreported_mode).then_some(track.mode))
        } else {
            scale.color(self.tint, &track.metrics)
        }
    }
}

fn pens(active: &[Active]) -> Vec<Pen> {
    active.iter().map(|a| a.style.pen).collect()
}

fn landings(active: &[Active]) -> Vec<(LatLon, usize)> {
    active
        .iter()
        .enumerate()
        .filter(|(_, a)| a.has_visible_tracks && a.style.landings)
        .flat_map(|(i, a)| {
            a.tracks
                .iter()
                .flat_map(|ts| ts.iter())
                .filter(|t| a.style.landing(t))
                .filter_map(move |t| Some((*t.points.last()?, i)))
        })
        .collect()
}

// Both backends use the map's projection, seam breaks and subpixel thinning
// for flat views. The CPU fallback also uses this for globe limb clipping.
fn paths(
    view: MapView,
    sets: &[Set],
    heat: bool,
    mut line: impl FnMut(egui::epaint::PathShape, Color32, usize),
) -> Vec<(egui::Pos2, Color32, usize)> {
    let rect = view.bounds();
    let mut dots = vec![];
    let mut seen = HashSet::new();
    for set in sets {
        seen.clear();
        for track in set.tracks.iter() {
            if set.style.ray(track) {
                let tint = set.color(track, false);
                let stroke = Stroke::new(set.style.pen.width, tint);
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
                        line(path, tint, set.index);
                    }
                }
            }
            if !heat && set.style.landing(track) {
                if let Some(at) = track.points.last().and_then(|p| view.to_screen(*p)) {
                    if rect.contains(at) && seen.insert((at.x.round() as i32, at.y.round() as i32))
                    {
                        dots.push((at, set.color(track, true), set.index));
                    }
                }
            }
        }
    }
    dots
}

pub(super) fn project(view: MapView, dpi: f32, sets: &[Set], heat: bool, pens: &[Pen]) -> Shape {
    let mut mesh = Mesh::default();
    let mut tess = Tessellator::new(dpi, Default::default(), [1, 1], vec![]);
    tess.set_clip_rect(view.bounds());
    let dots = paths(view, sets, heat, |mut path, tint, index| {
        let pen = pens[index];
        path.stroke = Stroke::new(pen.width, tint.gamma_multiply(pen.opacity())).into();
        tess.tessellate_path(&path, &mut mesh);
    });
    for (at, tint, index) in dots {
        let pen = pens[index];
        let alpha = pen.opacity();
        tess.tessellate_shape(
            Shape::circle_filled(at, pen.width + 1.5, Color32::BLACK.gamma_multiply(alpha)),
            &mut mesh,
        );
        tess.tessellate_shape(
            Shape::circle_filled(at, pen.width + 0.65, tint.gamma_multiply(alpha)),
            &mut mesh,
        );
    }
    Shape::mesh(mesh)
}

#[derive(PartialEq)]
enum Projection {
    Globe,
    Plane(MapView),
    Cpu(MapView, f32, Vec<Pen>),
}

enum Prepared {
    Segments(Arc<gpu::Batch>),
    Mesh(Shape),
}

impl Projection {
    fn for_view(view: MapView, dpi: f32, pens: &[Pen], fallback: bool) -> Self {
        if fallback {
            Self::Cpu(view, dpi, pens.to_vec())
        } else if matches!(view.alt, Some(Alt::Globe { .. })) {
            Self::Globe
        } else {
            Self::Plane(view)
        }
    }

    fn prepare(&self, sets: &[Set], heat: bool) -> Prepared {
        match self {
            Self::Globe => Prepared::Segments(Arc::new(gpu::Batch::globe(sets, heat))),
            Self::Plane(view) => Prepared::Segments(Arc::new(gpu::Batch::plane(*view, sets, heat))),
            Self::Cpu(view, dpi, pens) => Prepared::Mesh(project(*view, *dpi, sets, heat, pens)),
        }
    }
}

#[derive(Default)]
pub(super) struct Cache {
    ready: Option<(Projection, Prepared)>,
    worker: Option<JoinHandle<(Projection, Prepared)>>,
    stale: bool,
    renderer: gpu::Renderer,
    landings: Option<Vec<(LatLon, usize)>>,
    heat: heat::Heat,
}

impl Cache {
    pub(super) fn invalidate(&mut self) {
        self.ready = None;
        self.heat = Default::default();
        self.landings = None;
        self.renderer.invalidate();
        // Keep one job per view even while dragging a style slider.
        self.stale = self.worker.is_some();
    }

    pub(super) fn release(&mut self, gl: &eframe::glow::Context) {
        self.ready = None;
        self.heat = Default::default();
        self.landings = None;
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
        heat: bool,
    ) {
        let pens = pens(active);
        if heat {
            let points = self.landings.get_or_insert_with(|| landings(active));
            self.heat.draw(
                painter,
                gpu::Camera::Map(*view),
                &pens,
                points
                    .iter()
                    .filter_map(|&(p, i)| Some((view.to_screen(p)?, i))),
            );
            if !active.iter().any(|a| a.visible() && a.style.rays) {
                return;
            }
        }
        let projection = Projection::for_view(
            *view,
            painter.ctx().pixels_per_point(),
            &pens,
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
                    Prepared::Segments(batch) => {
                        self.renderer
                            .draw(painter, gpu::Camera::Map(*view), batch, &pens)
                    }
                    Prepared::Mesh(shape) => {
                        painter.add(shape.clone());
                    }
                }
                return;
            }
        }
        if self.worker.is_none() && !crate::priority::active() {
            let sets = sets(active);
            let build = move || {
                let data = projection.prepare(&sets, heat);
                (projection, data)
            };
            match std::thread::Builder::new()
                .name("map-ray-projection".into())
                .spawn(move || crate::priority::background(build))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_collects_all_filtered_returns_across_jobs_independently_of_lines() {
        let maps = map::State::test_geographic_paths();
        let mut overlay = Overlay::default();
        let origin = LatLon::new(0., 0.);
        let hit = LatLon::new(5., 5.);
        for job in maps.graph_paths().take(2) {
            overlay.add(Key::map(&job));
            let layer = overlay.active.last_mut().unwrap();
            layer.style.landings = true;
            layer.load(Loaded::new(
                (1..=3)
                    .map(|hop| Track {
                        points: vec![origin, hit],
                        heights_m: vec![0., 0.],
                        metrics: RayMetrics {
                            hop,
                            arrival_hop: (hop < 3).then_some(hop),
                            ..Default::default()
                        },
                        mode: Mode::X,
                    })
                    .collect(),
            ));
        }
        overlay.active[0].style.rays = false;
        overlay.active[1].style.filter.hop_limit = Some(1);
        overlay.invalidate();
        assert_eq!(
            landings(&overlay.active),
            [(hit, 0), (hit, 0), (hit, 1), (hit, 1)]
        );
        overlay.active[0].style.ground_filter.hop_limit = Some(1);
        overlay.invalidate();
        assert_eq!(landings(&overlay.active), [(hit, 0), (hit, 1), (hit, 1)]);
        overlay.active[1].style.landings = false;
        overlay.invalidate();
        assert_eq!(landings(&overlay.active), [(hit, 0)]);
        assert_eq!(overlay.visible_keys().count(), 2);
        overlay.active[0].style.pen.transparency = 100;
        assert_eq!(overlay.visible_keys().count(), 1);
    }
}
