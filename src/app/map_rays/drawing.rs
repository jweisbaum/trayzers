//! Prepare paths on a worker. The globe keeps its paths in Earth coordinates,
//! so a turn or zoom updates the camera without rebuilding the render batch.
use super::*;
use crate::layers::Alt;
use egui::{epaint::Tessellator, Mesh, Shape, Stroke};
use std::collections::HashSet;

pub(super) mod globe;
mod gpu;
mod heat;
mod hover;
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

// Preserve the first and last samples at each seam or limb crossing.
fn thin<T>(points: &mut Vec<T>, pos: impl Fn(&T) -> egui::Pos2) {
    if points.len() < 3 {
        return;
    }
    let n = points.len();
    let mut i = 0;
    let mut prev = pos(&points[0]);
    points.retain(|item| {
        i += 1;
        let p = pos(item);
        let keep = i == 1 || i == n || p.distance_sq(prev) > 0.7;
        if keep {
            prev = p;
        }
        keep
    });
}

fn surface_paths(
    view: &MapView,
    track: &Track,
    stroke: Stroke,
) -> impl Iterator<Item = egui::epaint::PathShape> {
    layers::path_shapes(view, &track.points, stroke, 2.0).filter_map(|shape| {
        let Shape::Path(mut path) = shape else {
            return None;
        };
        thin(&mut path.points, |p| *p);
        Some(path)
    })
}

// Draw all filtered lines first, then place ground returns above them.
fn paths(
    view: MapView,
    sets: &[Set],
    heat: bool,
    mut line: impl FnMut(&Track, Color32, hover::RayId),
) -> Vec<(egui::Pos2, Color32, hover::RayId)> {
    let rect = view.bounds();
    let mut dots = vec![];
    let mut seen = HashSet::new();
    for set in sets {
        seen.clear();
        for (i, track) in set.tracks.iter().enumerate() {
            let id = hover::RayId::new(set.index, i);
            if set.style.ray(track) {
                line(track, set.color(track, false), id);
            }
            if !heat && set.style.landing(track) {
                if let Some(at) = track.points.last().and_then(|p| view.to_screen(*p)) {
                    if rect.contains(at) && seen.insert((at.x.round() as i32, at.y.round() as i32))
                    {
                        dots.push((at, set.color(track, true), id));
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
    heat: bool,
    pens: &[Pen],
    elevated: bool,
) -> (Shape, hover::Index) {
    let mut hits = hover::Index::new(view.bounds());
    let mut mesh = Mesh::default();
    let mut tess = Tessellator::new(dpi, Default::default(), [1, 1], vec![]);
    tess.set_clip_rect(view.bounds());
    let dots = paths(view, sets, heat, |track, tint, id| {
        let pen = pens[id.layer()];
        let stroke = Stroke::new(pen.width, tint.gamma_multiply(pen.opacity()));
        if let (true, Some(Alt::Globe { center, radius_px })) = (elevated, view.alt) {
            globe::paths(track, center, view.center_px, radius_px, |line| {
                for pair in line.windows(2) {
                    hits.line(id, tint, [pair[0].0, pair[1].0]);
                }
                globe::stroke(&mut mesh, line, stroke, dpi);
            });
        } else {
            for path in surface_paths(&view, track, stroke) {
                for pair in path.points.windows(2) {
                    hits.line(id, tint, [pair[0], pair[1]]);
                }
                tess.tessellate_path(&path, &mut mesh);
            }
        }
    });
    for (at, tint, id) in dots {
        hits.dot(id, tint, at);
        let pen = pens[id.layer()];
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
    (Shape::mesh(mesh), hits)
}

#[derive(PartialEq)]
enum Projection {
    Globe { elevated: bool },
    Plane(MapView),
    Cpu(MapView, f32, Vec<Pen>, bool),
}

enum Prepared {
    Segments(Arc<gpu::Batch>),
    Mesh(Shape, hover::Index),
}

impl Projection {
    fn for_view(view: MapView, dpi: f32, pens: &[Pen], fallback: bool, elevated: bool) -> Self {
        if fallback {
            Self::Cpu(view, dpi, pens.to_vec(), elevated)
        } else if matches!(view.alt, Some(Alt::Globe { .. })) {
            Self::Globe { elevated }
        } else {
            Self::Plane(view)
        }
    }

    fn prepare(&self, sets: &[Set], heat: bool) -> Prepared {
        match self {
            Self::Globe { elevated } => {
                Prepared::Segments(Arc::new(gpu::Batch::globe(sets, heat, *elevated)))
            }
            Self::Plane(view) => Prepared::Segments(Arc::new(gpu::Batch::plane(*view, sets, heat))),
            Self::Cpu(view, dpi, pens, elevated) => {
                let (shape, index) = project(*view, *dpi, sets, heat, pens, *elevated);
                Prepared::Mesh(shape, index)
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Cache {
    ready: Option<(Projection, Prepared)>,
    worker: Option<JoinHandle<(Projection, Prepared)>>,
    stale: bool,
    renderer: gpu::Renderer,
    hover: hover::Cache,
    landings: Option<Vec<(LatLon, usize)>>,
    heat: heat::Heat,
}

impl Cache {
    pub(super) fn invalidate(&mut self) {
        self.hover.invalidate();
        self.ready = None;
        self.heat = Default::default();
        self.landings = None;
        self.renderer.invalidate();
        // Keep one job per view even while dragging a style slider.
        self.stale = self.worker.is_some();
    }

    pub(super) fn release(&mut self, gl: &eframe::glow::Context) {
        self.hover.invalidate();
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
        elevated: bool,
        response: &egui::Response,
        rows: &[Item<Key>],
    ) -> bool {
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
            if !active.iter().any(Active::rays_visible) {
                return false;
            }
        }
        let projection = Projection::for_view(
            *view,
            painter.ctx().pixels_per_point(),
            &pens,
            self.renderer.failed(),
            elevated,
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
                let camera = gpu::Camera::Map(*view);
                let index = match data {
                    Prepared::Segments(batch) => {
                        self.renderer.draw(painter, camera, batch, &pens);
                        self.hover.index(response, camera, batch)
                    }
                    Prepared::Mesh(shape, index) => {
                        painter.add(shape.clone());
                        Some(index)
                    }
                };
                return index.is_some_and(|index| index.inspect(painter, response, active, rows));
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
        false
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
                        parent: None,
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
