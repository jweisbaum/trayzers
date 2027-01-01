//! Prepare nearby geometry once, on a worker. The street map and orbit camera
//! share one instanced draw. Motion changes only the clip-space transform.
use super::*;
use crate::{cloud3d::OrbitCam, dem::Patch, pointcloud::Align, slippy::SlippyMap};
use egui::{Pos2, Rect};
use gpu::Camera;

type Point = [f32; 3];
type Matrix = [f32; 16];

#[derive(Clone, Copy)]
enum Region {
    // Offsets from this origin in fractions of the Mercator world. Keep
    // positions relative to the station so f32 has subpixel precision at z18.
    Street {
        origin: LatLon,
        projection: Alt,
        radius: f32,
    },
    Spatial {
        frame: Align,
        terrain: bool,
        radius: f32,
    },
}

#[derive(Clone, Copy)]
enum View {
    Street {
        map: Alt,
        center: LatLon,
    },
    Spatial {
        frame: Align,
        matrix: Matrix,
        radius: f32,
        terrain: bool,
    },
}

impl View {
    fn street(map: &SlippyMap) -> Self {
        Self::Street {
            center: map.center,
            map: Alt::Mercator {
                lon0: map.center.lon,
                y0: map
                    .center
                    .lat
                    .clamp(-85.0511, 85.0511)
                    .to_radians()
                    .tan()
                    .asinh(),
                world_px: crate::osm::TILE_SIZE as f64 * map.zoom.exp2(),
            },
        }
    }

    fn region(self, rect: Rect) -> Region {
        match self {
            Self::Street {
                map: Alt::Mercator { lon0, y0, world_px },
                center,
            } => Region::Street {
                origin: center,
                projection: Alt::Mercator {
                    lon0,
                    y0,
                    world_px: 1.,
                },
                radius: (rect.size().max_elem() * 2. / world_px as f32).clamp(0.0005, 0.5),
            },
            Self::Spatial {
                frame,
                terrain,
                radius,
                ..
            } => Region::Spatial {
                frame,
                terrain,
                radius: radius * 1.75,
            },
            _ => unreachable!(),
        }
    }

    fn matrix(self, rect: Rect, region: Region) -> Option<Matrix> {
        match (self, region) {
            (
                Self::Street {
                    map: map @ Alt::Mercator { world_px, .. },
                    ..
                },
                Region::Street { origin, radius, .. },
            ) => {
                let ((x, y), _) = map.forward(origin);
                let world = world_px as f32;
                let needed = (x.abs().max(y.abs()) as f32 + rect.size().max_elem() * 0.5) / world;
                if needed > radius && (radius < 0.5 || x.abs() > world_px * 0.125) {
                    return None;
                }
                let sx = 2. / rect.width();
                let sy = 2. / rect.height();
                Some([
                    sx * world,
                    0.,
                    0.,
                    0.,
                    0.,
                    sy * world,
                    0.,
                    0.,
                    0.,
                    0.,
                    1.,
                    0.,
                    sx * x as f32,
                    -sy * y as f32,
                    0.,
                    1.,
                ])
            }
            (
                Self::Spatial {
                    frame,
                    matrix,
                    radius,
                    terrain,
                },
                Region::Spatial {
                    frame: old,
                    terrain: has_dem,
                    radius: limit,
                },
            ) if frame == old && terrain == has_dem && radius <= limit => Some(matrix),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Geometry {
    segments: Vec<(Point, Point, Color32, hover::RayId)>,
    returns: Vec<(Point, Color32, hover::RayId)>,
    batch: Arc<gpu::Batch>,
}

impl Geometry {
    fn prepare(region: Region, dem: Option<&Patch>, sets: &[Set], heat: bool) -> Self {
        let mut data = Self::default();
        let (limit, base) = match region {
            Region::Street { radius, .. } => (radius, 0.),
            Region::Spatial { frame, radius, .. } => (
                radius,
                dem.and_then(|d| d.height_at(frame.center)).unwrap_or(0.),
            ),
        };
        let local = |p: LatLon, h: f32| match region {
            Region::Street { projection, .. } => {
                let ((x, y), _) = projection.forward(p);
                [x as f32, -y as f32, 0.]
            }
            Region::Spatial { frame, .. } => {
                let (x, y) = frame.grid_xy(p);
                let z = if h < 1. {
                    dem.and_then(|d| d.height_at(p)).unwrap_or(base) - base
                } else {
                    0.
                };
                [x as f32, y as f32, h + z]
            }
        };
        for set in sets {
            for (i, track) in set.tracks.iter().enumerate() {
                let id = hover::RayId::new(set.index, i);
                if set.style.ray(track) {
                    let tint = set.color(track, false);
                    let mut prev = None;
                    for (&p, &h) in track.points.iter().zip(&track.heights_m) {
                        let q = local(p, h);
                        let Some((a, from)): Option<(Point, LatLon)> = prev.replace((q, p)) else {
                            continue;
                        };
                        if (0..3).any(|i| a[i].min(q[i]) > limit || a[i].max(q[i]) < -limit) {
                            continue;
                        }
                        match region {
                            Region::Street { .. } => {
                                if from.lat.abs().min(p.lat.abs()) > layers::MERCATOR_MAX_LAT {
                                    continue;
                                }
                                let dx = q[0] - a[0];
                                if dx.abs() > 0.5 {
                                    // Continue across the wrap, never through the map centre.
                                    if limit > 0.25 {
                                        let mut other = q;
                                        other[0] -= dx.signum();
                                        data.segments.push((a, other, tint, id));
                                        let mut other = a;
                                        other[0] += dx.signum();
                                        data.segments.push((other, q, tint, id));
                                    }
                                    continue;
                                }
                            }
                            Region::Spatial { frame, .. } => {
                                let lon = |l| crate::geo::normalize_lon(l - frame.center.lon);
                                if (lon(from.lon) - lon(p.lon)).abs() > 180. {
                                    continue;
                                }
                            }
                        }
                        if a != q {
                            data.segments.push((a, q, tint, id));
                        }
                    }
                }
                if set.style.landing(track) {
                    if let Some(&p) = track.points.last() {
                        let q = local(p, 0.);
                        if q[0].abs().max(q[1].abs()) <= limit {
                            data.returns.push((q, set.color(track, true), id));
                        }
                    }
                }
            }
        }
        let mut batch = gpu::Batch::default();
        for &(a, b, tint, i) in &data.segments {
            batch.push(a, b, tint, i);
        }
        if !heat {
            for &(p, tint, i) in &data.returns {
                batch.push(p, [0., 0., -1e30], tint, i);
            }
        }
        data.batch = Arc::new(batch);
        data
    }
}

#[derive(Default)]
pub(in crate::app::map_rays) struct Cache {
    ready: Option<(Region, Geometry)>,
    worker: Option<JoinHandle<(Region, Geometry)>>,
    stale: bool,
    renderer: gpu::Renderer,
    hover: hover::Cache,
    heat: heat::Heat,
    fallback: Option<(Camera, f32, Vec<Pen>, Shape)>,
}

impl Cache {
    pub(in crate::app::map_rays) fn invalidate(&mut self) {
        self.hover.invalidate();
        self.ready = None;
        self.stale = self.worker.is_some();
        self.renderer.invalidate();
        self.heat = Default::default();
        self.fallback = None;
    }

    pub(in crate::app::map_rays) fn release(&mut self, gl: &eframe::glow::Context) {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.worker = None;
        }
        self.invalidate();
        self.renderer.release(gl);
    }

    fn poll(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            let result = self.worker.take().unwrap().join().ok();
            if !std::mem::take(&mut self.stale) {
                self.invalidate();
                self.ready = result;
            }
        }
    }
}

impl Overlay {
    pub(crate) fn selected(&self) -> bool {
        !self.active.is_empty()
    }

    pub(crate) fn street(&mut self, painter: &Painter, response: &egui::Response, map: &SlippyMap) {
        self.station(painter, response, View::street(map), None);
    }

    pub(crate) fn local_3d(
        &mut self,
        painter: &Painter,
        response: &egui::Response,
        frame: Align,
        cam: OrbitCam,
        reach: f32,
        dem: Option<&Arc<Patch>>,
    ) {
        let aspect = response.rect.aspect_ratio();
        let pan = cam.target[0].hypot(cam.target[1]);
        let radius = pan + cam.dist + (cam.dist + 6. * reach) * (1. + aspect);
        self.station(
            painter,
            response,
            View::Spatial {
                frame,
                matrix: cam.matrix(aspect, reach),
                radius,
                terrain: dem.is_some(),
            },
            dem,
        );
    }

    fn station(
        &mut self,
        painter: &Painter,
        response: &egui::Response,
        view: View,
        dem: Option<&Arc<Patch>>,
    ) {
        let rect = response.rect;
        let heat = self.preferences.heat;
        if !self.active.iter().any(Active::visible) {
            return;
        }
        let cache = &mut self.local;
        cache.poll();
        let Some((matrix, data)) = cache
            .ready
            .as_ref()
            .and_then(|(r, data)| Some((view.matrix(rect, *r)?, data)))
        else {
            if cache.worker.is_none() && !crate::priority::active() {
                let sets = sets(&self.active);
                let region = view.region(rect);
                let terrain = dem.cloned();
                let build = move || {
                    (
                        region,
                        Geometry::prepare(region, terrain.as_deref(), &sets, heat),
                    )
                };
                match std::thread::Builder::new()
                    .name("station-ray-projection".into())
                    .spawn(move || crate::priority::background(build))
                {
                    Ok(job) => cache.worker = Some(job),
                    Err(e) => log::error!("Station ray projection failed: {e}"),
                }
            }
            painter
                .ctx()
                .request_repaint_after(Duration::from_millis(16));
            return;
        };
        let camera = Camera::Station(rect, matrix);
        let pens = pens(&self.active);
        if heat {
            cache.heat.draw(
                painter,
                camera,
                &pens,
                data.returns
                    .iter()
                    .filter_map(|&(p, _, id)| Some((segment(&matrix, rect, p, p)?[0], id.layer()))),
            );
            if data.segments.is_empty() {
                return;
            }
        }
        if !cache.renderer.failed() {
            cache.renderer.draw(painter, camera, &data.batch, &pens);
        } else {
            let dpi = painter.pixels_per_point();
            if cache
                .fallback
                .as_ref()
                .is_none_or(|(c, d, s, _)| *c != camera || *d != dpi || *s != pens)
            {
                let shape = data.project(matrix, rect, dpi, &pens, heat);
                cache.fallback = Some((camera, dpi, pens, shape));
            }
            painter.add(cache.fallback.as_ref().unwrap().3.clone());
        }
        if let Some(index) = cache.hover.index(response, camera, &data.batch) {
            index.inspect(painter, response, &self.active, &self.rows);
        }
    }
}
// Clip in homogeneous coordinates before dividing by w. Even the first sample
// after launch can lie kilometres beyond the camera, or behind the viewer.
pub(super) fn segment(m: &[f32; 16], rect: Rect, a: Point, b: Point) -> Option<[Pos2; 2]> {
    let project = |p: Point| -> [f32; 4] {
        std::array::from_fn(|i| m[i] * p[0] + m[i + 4] * p[1] + m[i + 8] * p[2] + m[i + 12])
    };
    let (a, b) = (project(a), project(b));
    let (mut lo, mut hi) = (0f32, 1f32);
    for i in 0..3 {
        for sign in [-1., 1.] {
            let (u, v) = (a[3] + sign * a[i], b[3] + sign * b[i]);
            if u < 0. && v < 0. {
                return None;
            }
            if u < 0. {
                lo = lo.max(u / (u - v));
            }
            if v < 0. {
                hi = hi.min(u / (u - v));
            }
        }
    }
    if lo > hi {
        return None;
    }
    Some([lo, hi].map(|t| {
        let at = |i: usize| a[i] + t * (b[i] - a[i]);
        rect.center() + egui::vec2(at(0), -at(1)) * rect.size() / (2. * at(3).max(1e-6))
    }))
}

impl Geometry {
    fn project(&self, matrix: [f32; 16], rect: Rect, dpi: f32, pens: &[Pen], heat: bool) -> Shape {
        let mut mesh = Mesh::default();
        let mut tess = Tessellator::new(dpi, Default::default(), [1, 1], vec![]);
        tess.set_clip_rect(rect);
        for &(a, b, tint, i) in &self.segments {
            let pen = pens[i.layer()];
            if let Some(points) = segment(&matrix, rect, a, b) {
                let stroke = Stroke::new(pen.width, tint.gamma_multiply(pen.opacity()));
                tess.tessellate_shape(Shape::line_segment(points, stroke), &mut mesh);
            }
        }
        if heat {
            return Shape::mesh(mesh);
        }
        for &(p, tint, i) in &self.returns {
            let pen = pens[i.layer()];
            if let Some([at, _]) = segment(&matrix, rect, p, p) {
                for (extra, color) in [(1.5, Color32::BLACK), (0.65, tint)] {
                    let dot = Shape::circle_filled(
                        at,
                        pen.width + extra,
                        color.gamma_multiply(pen.opacity()),
                    );
                    tess.tessellate_shape(dot, &mut mesh);
                }
            }
        }
        Shape::mesh(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn street_map_matches_the_tiles_at_fractional_zoom_and_across_the_date_line() {
        let map = SlippyMap::new(LatLon::new(40., 179.999), 16.25);
        let rect = Rect::from_min_size(egui::pos2(25., 35.), egui::vec2(220., 760.));
        let region = View::street(&map).region(rect);
        assert_eq!(layers::texture_size(rect, 2., 380), [110, 380]);
        let Region::Street { projection, .. } = region else {
            unreachable!()
        };
        for center in [map.center, LatLon::new(40.0001, -179.999)] {
            let map = SlippyMap::new(center, 16.5);
            let m = View::street(&map).matrix(rect, region).unwrap();
            for at in [rect.left_top(), rect.center(), rect.right_bottom()] {
                let at = at.lerp(rect.center(), 0.01);
                let p = map.screen_to_latlon(at, rect);
                let ((x, y), _) = projection.forward(p);
                let v = [x as f32, -y as f32, 0.];
                let drawn = segment(&m, rect, v, v).unwrap()[0];
                assert!(drawn.distance(map.latlon_to_screen(p, rect)) < 0.01);
            }
        }
    }

    #[test]
    fn street_fan_reuses_the_same_batch_for_pan_and_zoom() {
        let origin = LatLon::new(43., -64.);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400., 600.));
        let map = SlippyMap::new(origin, 16.);
        let view = View::street(&map);
        let region = view.region(rect);
        let sets = [Set::sample(
            Color32::YELLOW,
            Arc::new(
                (0..10_000)
                    .map(|i| {
                        let p = crate::geo::destination(origin, i as f64 * 0.036, 0.00002);
                        Track {
                            parent: None,
                            points: vec![origin, p],
                            heights_m: vec![0., 20.],
                            metrics: RayMetrics {
                                hop: 1,
                                arrival_hop: Some(1),
                                ..Default::default()
                            },
                            mode: Mode::O,
                        }
                    })
                    .collect(),
            ),
            Style {
                landings: true,
                ..Default::default()
            },
        )];
        let fan = Geometry::prepare(region, None, &sets, true);
        assert_eq!(fan.segments.len(), 10_000);
        assert_eq!(fan.returns.len(), 10_000);
        for step in 0..60 {
            let center = LatLon::new(43., -64. + step as f64 * 0.000005);
            let map = SlippyMap::new(center, 16. + step as f64 * 0.01);
            let matrix = View::street(&map).matrix(rect, region).unwrap();
            let (a, b, _, _) = fan.segments[step];
            let [start, end] = segment(&matrix, rect, a, b).unwrap();
            assert!(start.distance(map.latlon_to_screen(origin, rect)) < 0.01);
            assert!(
                end.distance(map.latlon_to_screen(sets[0].tracks[step].points[1], rect)) < 0.01
            );
        }
        let far = SlippyMap::new(LatLon::new(0., 0.), 16.);
        assert!(View::street(&far).matrix(rect, region).is_none());
    }

    #[test]
    fn a_climb_towards_the_camera_stops_at_the_edge_instead_of_disappearing() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 680.));
        let cam = OrbitCam::framing(300.);
        let m = cam.matrix(rect.aspect_ratio(), 300.);
        let [a, b] = segment(&m, rect, [0.; 3], [0., 0., 100_000.]).unwrap();
        assert!(a.distance(rect.center()) < 0.01);
        assert!(b.distance(rect.center_top()) < 0.01);
        assert!(segment(&m, rect, [0., 0., 5000.], [50., 0., 6000.]).is_none());
    }

    #[test]
    fn local_scene_separates_markers_and_paths_and_reuses_geometry_while_orbiting() {
        let mut overlay = Overlay::default();
        let origin = LatLon::new(0., 179.9999);
        let frame = Align {
            center: origin,
            rotation_deg: 0.,
            m_per_unit: 1.,
        };
        let slices = raytraces::State::test_slice_rays();
        let id = slices.graph_layers().next().unwrap().1.id;
        overlay.add(Key::Slice(id));
        overlay.active[0].tracks = Some(Arc::new(vec![Track {
            parent: None,
            points: vec![origin, frame.locate(20., 0.), frame.locate(80., 0.)],
            heights_m: vec![0., 100., 0.],
            metrics: RayMetrics {
                hop: 1,
                arrival_hop: Some(1),
                ..Default::default()
            },
            mode: Mode::O,
        }]));
        let ctx = Context::default();
        let draw = |overlay: &mut Overlay, cam| {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(420., 640.));
                    let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                    overlay.local_3d(ui.painter(), &response, frame, cam, 300., None);
                });
                output.textures_delta.clear();
                if overlay.local.ready.is_some() {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let mut cam = OrbitCam::framing(300.);
        overlay.invalidate();
        draw(&mut overlay, cam);
        assert_eq!(overlay.local.ready.as_ref().unwrap().1.segments.len(), 2);
        assert!(overlay.local.ready.as_ref().unwrap().1.returns.is_empty());
        assert_eq!(
            overlay.local.ready.as_ref().unwrap().1.segments[0].1[2],
            100.
        );
        let stored = overlay.local.ready.as_ref().unwrap().1.segments.as_ptr();
        cam.orbit(90., 0.);
        draw(&mut overlay, cam);
        assert_eq!(
            overlay.local.ready.as_ref().unwrap().1.segments.as_ptr(),
            stored
        );
        overlay.active[0].style.landings = true;
        overlay.active[0].style.rays = false;
        overlay.invalidate();
        draw(&mut overlay, cam);
        assert!(overlay.local.ready.as_ref().unwrap().1.segments.is_empty());
        assert_eq!(overlay.local.ready.as_ref().unwrap().1.returns.len(), 1);
        assert!((overlay.local.ready.as_ref().unwrap().1.returns[0].0[0] - 80.).abs() < 0.1);
        overlay.active[0].style.landings = false;
        overlay.invalidate();
        assert!(overlay.visible_keys().next().is_none());
    }
}
