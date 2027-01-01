//! Draw a fan as one instanced strip per segment, into a transparent texture.
//! The texture belongs to egui, so an unchanged view costs one ordinary quad.
use super::hover::RayId;
use super::*;
use crate::raytraces::strips::{Strips, PLAIN as STRIDE};
use eframe::glow::{self, HasContext};
use egui::{Pos2, Rect, TextureHandle};
use std::sync::Mutex;

type Point = [f32; 3];

// A zero second endpoint denotes a ground marker (real points have length
// at least one on the globe or z = 1 in a plane).
#[derive(Default)]
pub(super) struct Batch {
    elevated: bool,
    bytes: Vec<u8>,
    // CPU-only identity for picking. The same track may contribute a
    // disconnected series of segments and a separately colored return.
    tracks: Vec<u32>,
    // Consecutive instances of the same layer share one pair of uniforms.
    runs: Vec<(usize, usize)>,
}

fn unit(p: LatLon) -> Point {
    let (s, c) = p.lat.to_radians().sin_cos();
    let (sl, cl) = p.lon.to_radians().sin_cos();
    [(c * cl) as f32, (c * sl) as f32, s as f32]
}

impl Batch {
    pub(super) fn push(&mut self, a: Point, b: Point, color: Color32, id: RayId) {
        self.tracks.push(id.track);
        let layer = id.layer();
        if let Some((_, count)) = self.runs.last_mut().filter(|(i, _)| *i == layer) {
            *count += 1;
        } else {
            self.runs.push((layer, 1));
        }
        self.bytes.reserve(STRIDE);
        for v in a.into_iter().chain(b) {
            self.bytes.extend_from_slice(&v.to_ne_bytes());
        }
        self.bytes.extend_from_slice(&color.to_array());
    }

    pub(super) fn globe(sets: &[Set], heat: bool, elevated: bool) -> Self {
        let mut batch = Self {
            elevated,
            ..Default::default()
        };
        let mut dots = vec![];
        for set in sets {
            for (i, track) in set.tracks.iter().enumerate() {
                let id = RayId::new(set.index, i);
                if set.style.ray(track) {
                    let tint = set.color(track, false);
                    let mut previous = None;
                    let mut vertex = |b: Point| {
                        if let Some(a) = previous.replace(b) {
                            if a != b {
                                batch.push(a, b, tint, id);
                            }
                        }
                    };
                    if elevated {
                        for p in globe::trajectory(track) {
                            vertex([p.0 as f32, p.1 as f32, p.2 as f32]);
                        }
                    } else {
                        // Surface tracks follow the curvature between retained points.
                        layers::densify(&track.points, 2.)
                            .into_iter()
                            .map(unit)
                            .for_each(vertex);
                    }
                }
                if !heat && set.style.landing(track) {
                    if let Some(&p) = track.points.last() {
                        dots.push((unit(p), set.color(track, true), id));
                    }
                }
            }
        }
        for (p, tint, id) in dots {
            batch.push(p, [0.; 3], tint, id);
        }
        batch
    }

    pub(super) fn plane(view: MapView, sets: &[Set], heat: bool) -> Self {
        let mut batch = Self::default();
        let local = |p: Pos2| [p.x - view.center_px.x, view.center_px.y - p.y, 1.];
        let dots = paths(view, sets, heat, |track, tint, id| {
            for path in surface_paths(&view, track, Stroke::NONE) {
                for pair in path.points.windows(2) {
                    if pair[0] != pair[1] {
                        batch.push(local(pair[0]), local(pair[1]), tint, id);
                    }
                }
            }
        });
        for (p, tint, id) in dots {
            batch.push(local(p), [0.; 3], tint, id);
        }
        batch
    }

    // Read precisely the vertices submitted to the GPU, after thinning,
    // map seam breaks, station terrain offsets and per-layer filters.
    pub(super) fn instances(&self) -> impl Iterator<Item = (RayId, Color32, Point, Point)> + '_ {
        let layers = self
            .runs
            .iter()
            .flat_map(|&(layer, n)| std::iter::repeat_n(layer, n));
        self.bytes
            .chunks_exact(STRIDE)
            .zip(&self.tracks)
            .zip(layers)
            .map(|((bytes, &track), layer)| {
                let point = |offset| {
                    std::array::from_fn(|i| {
                        let start = offset + 4 * i;
                        f32::from_ne_bytes(bytes[start..start + 4].try_into().unwrap())
                    })
                };
                let tint =
                    Color32::from_rgba_premultiplied(bytes[24], bytes[25], bytes[26], bytes[27]);
                (
                    RayId::new(layer, track as usize),
                    tint,
                    point(0usize),
                    point(12usize),
                )
            })
    }

    pub(super) fn small(&self) -> bool {
        self.tracks.len() <= 4096
    }

    pub(super) fn elevated(&self) -> bool {
        self.elevated
    }
}

/// Column-major matrix. Rows are the east and north offsets in pixels
/// and signed depth (positive on the hemisphere facing the viewer).
pub(super) fn camera(view: &MapView, dpi: f32) -> [f32; 9] {
    let Some(Alt::Globe { center, radius_px }) = view.alt else {
        return [dpi, 0., 0., 0., dpi, 0., 0., 0., 1.];
    };
    let (s, c) = center.lat.to_radians().sin_cos();
    let (sl, cl) = center.lon.to_radians().sin_cos();
    let r = radius_px * dpi as f64;
    [
        -sl * r,
        -s * cl * r,
        c * cl,
        cl * r,
        -s * sl * r,
        c * sl,
        0.,
        c * r,
        s,
    ]
    .map(|x| x as f32)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Camera {
    Map(MapView),
    // Both station projections map their stored vertices directly into clip space.
    Station(Rect, [f32; 16]),
}

impl Camera {
    pub(super) fn rect(self) -> Rect {
        match self {
            Self::Map(view) => view.bounds(),
            Self::Station(rect, _) => rect,
        }
    }
}

#[derive(Default)]
struct State {
    gl: Option<Gl>,
    rendered: Option<(Camera, f32, Vec<Pen>)>,
    failed: bool,
}

#[derive(Default)]
pub(super) struct Renderer {
    state: Arc<Mutex<State>>,
    texture: Option<TextureHandle>,
    last_motion: Option<std::time::Instant>,
}

impl Renderer {
    pub(super) fn failed(&self) -> bool {
        self.state.lock().unwrap().failed
    }

    pub(super) fn invalidate(&self) {
        self.state.lock().unwrap().rendered = None;
    }

    pub(super) fn release(&mut self, gl: &glow::Context) {
        self.texture = None;
        self.last_motion = None;
        let mut state = self.state.lock().unwrap();
        state.rendered = None;
        if let Some(resources) = state.gl.take() {
            unsafe {
                resources.destroy(gl);
            }
        }
    }

    pub(super) fn draw(
        &mut self,
        painter: &Painter,
        view: Camera,
        batch: &Arc<Batch>,
        pens: &[Pen],
    ) {
        if batch.bytes.is_empty() {
            return;
        }
        let ctx = painter.ctx();
        let mut dpi = ctx.pixels_per_point();
        let rect = view.rect();
        let mut limit = ctx.input(|i| i.max_texture_side);
        // A dense fan can shade the same pixel thousands of times at the
        // station. Keep every segment but bound fill cost while moving.
        if matches!(view, Camera::Station(..)) && batch.bytes.len() >= 4096 * STRIDE {
            if self
                .state
                .lock()
                .unwrap()
                .rendered
                .as_ref()
                .is_some_and(|(old, ..)| *old != view)
            {
                self.last_motion = Some(std::time::Instant::now());
            }
            let settle = Duration::from_millis(120);
            if self.last_motion.is_some_and(|t| t.elapsed() < settle) {
                dpi = dpi.min(1.);
                limit = limit.min(1024);
                ctx.request_repaint_after(settle);
            }
        }
        let size = layers::texture_size(rect, dpi, limit);
        if self.texture.as_ref().is_none_or(|t| t.resolution() != size) {
            self.texture = Some(ctx.load_texture(
                "ray overlay",
                egui::ColorImage::filled(size, Color32::TRANSPARENT),
                egui::TextureOptions::LINEAR,
            ));
            self.invalidate();
        }
        let id = self.texture.as_ref().unwrap().id();
        if self
            .state
            .lock()
            .unwrap()
            .rendered
            .as_ref()
            .is_none_or(|(c, d, p)| *c != view || *d != dpi || p != pens)
        {
            let pens = pens.to_vec();
            let state = self.state.clone();
            let batch = batch.clone();
            let ctx = ctx.clone();
            let callback = eframe::egui_glow::CallbackFn::new(move |_, painter| {
                let mut state = state.lock().unwrap();
                let gl = painter.gl();
                let result = painter
                    .texture(id)
                    .ok_or_else(|| "missing ray texture".to_owned())
                    .and_then(|texture| unsafe {
                        if state.gl.is_none() {
                            state.gl = Some(Gl::new(gl)?);
                        }
                        state.gl.as_mut().unwrap().render(
                            gl,
                            texture,
                            size.map(|n| n as i32),
                            &batch,
                            &view,
                            &pens,
                        )
                    });
                match result {
                    Ok(()) => state.rendered = Some((view, dpi, pens.clone())),
                    Err(err) => {
                        log::warn!("Ray overlay using CPU projection: {err}");
                        state.failed = true;
                        ctx.request_repaint();
                    }
                }
            });
            painter.add(egui::PaintCallback {
                rect,
                callback: Arc::new(callback),
            });
        }
        // GL's framebuffer origin is the lower left.
        painter.image(
            id,
            rect,
            Rect::from_min_max(Pos2::new(0., 1.), Pos2::new(1., 0.)),
            Color32::WHITE,
        );
    }
}

struct Gl {
    strips: Strips<Batch>,
    fbo: glow::Framebuffer,
}

// Expand segments in screen pixels, after clipping their centre lines at
// the horizon. The screen-space width is independent of zoom and latitude.
const VERTEX: &str = include_str!("rays.vert");

const FRAGMENT: &str = include_str!("rays.frag");

impl Gl {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let strips = Strips::new(gl, VERTEX, FRAGMENT, STRIDE)?;
        match gl.create_framebuffer() {
            Ok(fbo) => Ok(Self { strips, fbo }),
            Err(err) => {
                strips.destroy(gl);
                Err(err)
            }
        }
    }

    unsafe fn destroy(self, gl: &glow::Context) {
        self.strips.destroy(gl);
        gl.delete_framebuffer(self.fbo);
    }

    unsafe fn render(
        &mut self,
        gl: &glow::Context,
        texture: glow::Texture,
        [width, height]: [i32; 2],
        batch: &Arc<Batch>,
        view: &Camera,
        pens: &[Pen],
    ) -> Result<(), String> {
        // egui_glow sets premultiplied blending and restores the viewport,
        // scissor and program after a callback. Restore the target ourselves.
        let previous = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.fbo));
        gl.framebuffer_texture_2d(
            glow::DRAW_FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        let complete =
            gl.check_framebuffer_status(glow::DRAW_FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        if complete {
            gl.viewport(0, 0, width, height);
            gl.disable(glow::SCISSOR_TEST);
            gl.clear_buffer_f32_slice(glow::COLOR, 0, &[0.; 4]);
            self.strips.bind(gl, batch, &batch.bytes);
            let uniform = |name| gl.get_uniform_location(self.strips.program, name);
            let dpi = width as f32 / view.rect().width();
            let globe_radius = match view {
                Camera::Map(MapView {
                    alt: Some(Alt::Globe { radius_px, .. }),
                    ..
                }) if batch.elevated => *radius_px as f32 * dpi,
                _ => 0.,
            };
            gl.uniform_1_f32(uniform("globe_radius").as_ref(), globe_radius);
            match view {
                Camera::Map(map) => {
                    gl.uniform_1_i32(uniform("station").as_ref(), 0);
                    gl.uniform_matrix_3_f32_slice(
                        uniform("camera").as_ref(),
                        false,
                        &camera(map, dpi),
                    );
                }
                Camera::Station(_, matrix) => {
                    gl.uniform_1_i32(uniform("station").as_ref(), 1);
                    gl.uniform_matrix_4_f32_slice(uniform("projection").as_ref(), false, matrix);
                }
            }
            gl.uniform_2_f32(
                uniform("pixel_to_clip").as_ref(),
                2. / width as f32,
                2. / height as f32,
            );
            gl.uniform_1_f32(uniform("dpi").as_ref(), dpi);
            let width = uniform("width");
            let opacity = uniform("opacity");
            let mut offset = 0;
            for &(layer, count) in &batch.runs {
                let pen = pens[layer];
                if pen.transparency < 100 {
                    self.strips.set_offset(gl, offset);
                    gl.uniform_1_f32(width.as_ref(), pen.width);
                    gl.uniform_1_f32(opacity.as_ref(), pen.opacity());
                    gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count as i32);
                }
                offset += count * STRIDE;
            }
            gl.bind_vertex_array(None);
        }
        gl.framebuffer_texture_2d(
            glow::DRAW_FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            None,
            0,
        );
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, previous);
        let error = gl.get_error();
        if error != glow::NO_ERROR {
            return Err(format!("OpenGL error {error:#x}"));
        }
        if !complete {
            return Err("incomplete ray framebuffer".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::AzEq;

    fn globe(center: LatLon, radius_px: f64) -> MapView {
        MapView {
            proj: AzEq::new(center),
            center_px: Pos2::new(425., 275.),
            radius_px: 200.,
            max_c: std::f64::consts::FRAC_PI_2,
            viewport: None,
            rim_label_offset: 0.,
            top_az_deg: 0.,
            alt: Some(Alt::Globe { center, radius_px }),
        }
    }

    #[test]
    fn rotation_zoom_and_dpi_reuse_geometry_and_match_map_projection() {
        let key = |view, dpi, fallback| {
            Projection::for_view(view, dpi, &[Pen::default()], fallback, false)
        };
        let first = globe(LatLon::new(0., 0.), 200.);
        let mut plane = first;
        plane.alt = None;
        assert!(key(first, 1., false) != key(plane, 1., false));
        for center in [
            LatLon::new(35., 179.),
            LatLon::new(-90., -15.),
            LatLon::new(84., -170.),
        ] {
            let view = globe(center, 780.);
            assert!(key(first, 1., false) == key(view, 2., false));
            assert!(key(first, 1., true) != key(view, 2., true));
            let m = camera(&view, 2.);
            for p in [
                center,
                LatLon::new(2., -179.),
                LatLon::new(-55., 75.),
                LatLon::new(2., 15.),
            ] {
                let [x, y, z] = unit(p);
                let row = |i: usize| x * m[i] + y * m[i + 3] + z * m[i + 6];
                let projected = view.center_px + egui::vec2(row(0), -row(1)) / 2.;
                assert!(projected.distance(view.project(p).0) < 0.001);
                assert_eq!(row(2) >= 0., view.to_screen(p).is_some());
            }
        }
    }

    #[test]
    fn elevated_batch_keeps_recorded_altitudes_and_surface_markers() {
        let tracks = Arc::new(vec![Track {
            parent: None,
            points: vec![
                LatLon::new(0., 179.),
                LatLon::new(0., 180.),
                LatLon::new(0., -179.),
            ],
            heights_m: vec![0., 320_000., 0.],
            metrics: RayMetrics {
                hop: 1,
                arrival_hop: Some(1),
                ..Default::default()
            },
            mode: Mode::X,
        }]);
        let style = Style {
            landings: true,
            ..Default::default()
        };
        let sets = [Set::sample(Color32::GREEN, tracks, style)];
        let flat = Batch::globe(&sets, false, false);
        let raised = Batch::globe(&sets, false, true);
        let heat = Batch::globe(&sets, true, true);
        assert!(raised.elevated && !flat.elevated);
        assert_eq!(raised.bytes.len(), 3 * STRIDE);
        assert_eq!(&raised.bytes[2 * STRIDE..], &flat.bytes[2 * STRIDE..]);
        assert_eq!(&raised.bytes[..2 * STRIDE], &heat.bytes);
        let peak_x = |b: &Batch| f32::from_ne_bytes(b.bytes[12..16].try_into().unwrap());
        assert_eq!(peak_x(&flat), -1.);
        assert!((peak_x(&raised) + 1. + 320. / hf_raytracers::EARTH as f32).abs() < 1e-6);

        let view = globe(LatLon::new(0., 90.), 200.);
        let rotated = globe(LatLon::new(0., 180.), 400.);
        let key = |v, cpu, elevated| Projection::for_view(v, 1., &[], cpu, elevated);
        assert!(key(view, false, true) == key(rotated, false, true));
        for cpu in [false, true] {
            assert!(key(view, cpu, true) != key(view, cpu, false));
        }
    }

    #[test]
    fn unchanged_frames_reuse_the_texture_and_style_changes_redraw_it() {
        let ctx = Context::default();
        let view = globe(LatLon::new(30., 90.), 200.);
        let style = Pen::default();
        let mut renderer = Renderer::default();
        let mut data = Batch::default();
        data.push(
            unit(view.focus()),
            unit(LatLon::new(31., 90.)),
            Color32::BLUE,
            RayId::new(0, 0),
        );
        let batch = Arc::new(data);
        let frame = |renderer: &mut Renderer, view: MapView, style| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                renderer.draw(ui.painter(), Camera::Map(view), &batch, &[style]);
            });
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter(|s| matches!(s.shape, Shape::Callback(_)))
                .count()
        };
        assert_eq!(frame(&mut renderer, view, style), 1);
        let id = renderer.texture.as_ref().unwrap().id();
        // Simulate successful completion of the renderer callback.
        renderer.state.lock().unwrap().rendered =
            Some((Camera::Map(view), ctx.pixels_per_point(), vec![style]));
        assert_eq!(frame(&mut renderer, view, style), 0);
        assert_eq!(frame(&mut renderer, view, Pen { width: 3., ..style }), 1);
        assert_eq!(frame(&mut renderer, globe(view.focus(), 350.), style), 1);
        assert_eq!(renderer.texture.as_ref().unwrap().id(), id);
        renderer.invalidate();
        assert_eq!(frame(&mut renderer, view, style), 1);
        let tall = Rect::from_center_size(view.center_px, egui::vec2(180., 580.));
        let view = MapView {
            viewport: Some(tall),
            ..view
        };
        assert_eq!(frame(&mut renderer, view, style), 1);
        assert_eq!(renderer.texture.as_ref().unwrap().resolution(), [180, 580]);
    }

    #[test]
    fn dense_station_motion_uses_a_smaller_texture_then_returns_to_native_resolution() {
        let ctx = Context::default();
        ctx.set_pixels_per_point(2.);
        let mut renderer = Renderer::default();
        let style = Pen::default();
        let batch = Arc::new(Batch {
            bytes: vec![0; 10_000 * STRIDE],
            runs: vec![(0, 10_000)],
            ..Default::default()
        });
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400., 600.));
        let frame = |renderer: &mut Renderer, dx: f32| {
            let mut m = [0.; 16];
            m[12] = dx;
            let camera = Camera::Station(rect, m);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                renderer.draw(ui.painter(), camera, &batch, &[style]);
            });
            out.textures_delta.clear();
            let size = renderer.texture.as_ref().unwrap().resolution();
            renderer.state.lock().unwrap().rendered =
                Some((camera, size[0] as f32 / 400., vec![style]));
            size
        };
        assert_eq!(frame(&mut renderer, 0.), [800, 1200]);
        assert_eq!(frame(&mut renderer, 0.1), [400, 600]);
        renderer.last_motion = Some(std::time::Instant::now() - Duration::from_secs(1));
        assert_eq!(frame(&mut renderer, 0.1), [800, 1200]);
    }

    #[test]
    fn layers_keep_separate_draw_ranges_and_point_colors() {
        let tracks = Arc::new(vec![Track {
            parent: None,
            points: vec![LatLon::new(0., 0.), LatLon::new(0., 1.)],
            heights_m: vec![0., 0.],
            metrics: RayMetrics {
                hop: 1,
                arrival_hop: Some(1),
                ..Default::default()
            },
            mode: Mode::X,
        }]);
        let style = Style {
            landings: true,
            ..Default::default()
        };
        let mut a = Set::sample(Color32::GOLD, tracks.clone(), style.clone());
        a.style.ground_mode = true;
        let mut b = Set::sample(Color32::GREEN, tracks, style);
        b.index = 1;
        b.style.mode = true;
        let sets = [a, b];
        let points = Batch::globe(&sets, false, false);
        assert_eq!(points.runs, [(0, 1), (1, 1), (0, 1), (1, 1)]);
        let x = mode_color(Some(Mode::X));
        for (segment, color) in
            points
                .bytes
                .chunks_exact(STRIDE)
                .zip([Color32::GOLD, x, x, Color32::GREEN])
        {
            assert_eq!(&segment[24..], &color.to_array());
        }
        let heat = Batch::globe(&sets, true, false);
        assert_eq!(heat.runs, [(0, 1), (1, 1)]);
    }

    #[test]
    fn packed_segments_keep_separate_legs_and_append_only_ground_returns() {
        let leg = |lon, hop, arrival_hop, mode| Track {
            parent: None,
            heights_m: vec![0., 0.],
            points: vec![LatLon::new(0., lon), LatLon::new(0., lon + 3.)],
            metrics: RayMetrics {
                hop,
                arrival_hop,
                off_circle: Some(mode == Mode::X),
                ..Default::default()
            },
            mode,
        };
        let tracks = Arc::new(vec![
            leg(179., 2, Some(2), Mode::X),
            leg(20., 1, None, Mode::O),
        ]);
        let draw = |style: &Style| {
            Batch::globe(
                &[Set::sample(Color32::BLUE, tracks.clone(), style.clone())],
                false,
                false,
            )
        };
        let mut style = Style {
            mode: true,
            ground_mode: true,
            ..Default::default()
        };
        let lines = draw(&style);
        style.landings = true;
        let marked = draw(&style);
        // Each three degree leg becomes two segments. No line connects the legs.
        assert_eq!(lines.bytes.len(), 4 * STRIDE);
        style.filter.off_circle = false;
        let lines_filtered = draw(&style);
        assert_eq!(lines_filtered.bytes.len(), 3 * STRIDE);
        assert_eq!(
            &lines_filtered.bytes[2 * STRIDE..],
            &marked.bytes[4 * STRIDE..]
        );
        style.ground_filter.off_circle = false;
        let filtered = draw(&style);
        assert_eq!(filtered.bytes, &lines.bytes[2 * STRIDE..]);
        style.filter.off_circle = true;
        style.ground_filter.off_circle = true;
        style.filter.hop_limit = Some(1);
        style.ground_filter.hop_limit = Some(1);
        assert_eq!(draw(&style).bytes, filtered.bytes);
        assert!(marked.bytes.starts_with(&lines.bytes));
        let segments: Vec<_> = marked.bytes.chunks_exact(STRIDE).collect();
        assert_eq!(segments.len(), 5);
        style.rays = false;
        style.ground_filter.hop_limit = None;
        assert_eq!(draw(&style).bytes, segments[4]);
        style.landings = false;
        assert!(draw(&style).bytes.is_empty());
        assert_eq!(&segments[0][12..24], &segments[1][..12]);
        assert_eq!(&segments[4][..12], &segments[1][12..24]);
        assert_eq!(&segments[4][12..24], &[0; 12]);
        for (i, mode) in [Mode::X, Mode::X, Mode::O, Mode::O, Mode::X]
            .into_iter()
            .enumerate()
        {
            assert_eq!(&segments[i][24..], &mode_color(Some(mode)).to_array());
        }
    }
}
