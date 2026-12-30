//! Draw a fan as one instanced strip per segment, into a transparent texture.
//! The texture belongs to egui, so an unchanged view costs one ordinary quad.
use super::*;
use eframe::glow::{self, HasContext};
use egui::{Pos2, Rect, TextureHandle};
use std::sync::{Mutex, Weak};

type Point = [f32; 3];
// Two three-component endpoints, followed by premultiplied RGBA8.
// A zero second endpoint denotes a ground marker (real points have unit
// length on the globe or z = 1 in a plane).
const STRIDE: usize = 28;

#[derive(Default)]
pub(super) struct Batch(Vec<u8>);

fn unit(p: LatLon) -> Point {
    let (s, c) = p.lat.to_radians().sin_cos();
    let (sl, cl) = p.lon.to_radians().sin_cos();
    [(c * cl) as f32, (c * sl) as f32, s as f32]
}

impl Batch {
    fn push(&mut self, a: Point, b: Point, color: Color32) {
        self.0.reserve(STRIDE);
        for v in a.into_iter().chain(b) {
            self.0.extend_from_slice(&v.to_ne_bytes());
        }
        self.0.extend_from_slice(&color.to_array());
    }

    pub(super) fn globe(sets: &[Set], style: Style, scale: RayScale) -> Self {
        let mut batch = Self::default();
        let mut dots = vec![];
        for (layer, tracks) in sets {
            for track in tracks.iter() {
                let tint = color(track, *layer, style, scale);
                // Use the same great-circle interpolation as the CPU renderer.
                let mut points = layers::densify(&track.points, 2.).into_iter().map(unit);
                let Some(mut a) = points.next() else { continue };
                for b in points {
                    if a != b {
                        batch.push(a, b, tint);
                        a = b;
                    }
                }
                if style.landings && track.metrics.arrival_hop.is_some() {
                    dots.push((a, tint));
                }
            }
        }
        for (p, tint) in dots {
            batch.push(p, [0.; 3], tint);
        }
        batch
    }

    pub(super) fn plane(view: MapView, sets: &[Set], style: Style, scale: RayScale) -> Self {
        let mut batch = Self::default();
        let local = |p: Pos2| [p.x - view.center_px.x, view.center_px.y - p.y, 1.];
        let dots = paths(view, sets, style, scale, |path, tint| {
            for pair in path.points.windows(2) {
                if pair[0] != pair[1] {
                    batch.push(local(pair[0]), local(pair[1]), tint);
                }
            }
        });
        for (p, tint) in dots {
            batch.push(local(p), [0.; 3], tint);
        }
        batch
    }
}

/// Column-major matrix. Rows are the east and north offsets in pixels
/// and signed depth (positive on the hemisphere facing the viewer).
fn camera(view: &MapView, dpi: f32) -> [f32; 9] {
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

#[derive(Default)]
struct State {
    gl: Option<Gl>,
    rendered: Option<(MapView, f32, Style)>,
    failed: bool,
}

#[derive(Default)]
pub(super) struct Renderer {
    state: Arc<Mutex<State>>,
    texture: Option<TextureHandle>,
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
        view: &MapView,
        batch: &Arc<Batch>,
        style: Style,
    ) {
        if batch.0.is_empty() {
            return;
        }
        let ctx = painter.ctx();
        let dpi = ctx.pixels_per_point();
        let view = *view;
        let rect = view.square();
        let side =
            ((rect.width() * dpi).round() as usize).clamp(1, ctx.input(|i| i.max_texture_side));
        if self
            .texture
            .as_ref()
            .is_none_or(|t| t.resolution() != [side; 2])
        {
            self.texture = Some(ctx.load_texture(
                "ray overlay",
                egui::ColorImage::filled([side; 2], Color32::TRANSPARENT),
                egui::TextureOptions::LINEAR,
            ));
            self.invalidate();
        }
        let id = self.texture.as_ref().unwrap().id();
        if self.state.lock().unwrap().rendered != Some((view, dpi, style)) {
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
                            side as i32,
                            &batch,
                            &view,
                            style,
                        )
                    });
                match result {
                    Ok(()) => state.rendered = Some((view, dpi, style)),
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
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    fbo: glow::Framebuffer,
    uploaded: Weak<Batch>,
}

// Expand segments in screen pixels, after clipping their centre lines at
// the horizon. The screen-space width is independent of zoom and latitude.
const VERTEX: &str = include_str!("rays.vert");

const FRAGMENT: &str = include_str!("rays.frag");

impl Gl {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let version = gl.version();
        let header = match (version.is_embedded, version.major, version.minor) {
            (true, 3.., _) => "#version 300 es\nprecision highp float;\n",
            (false, 4.., _) | (false, 3, 3..) => "#version 330 core\n",
            _ => return Err("instanced drawing unavailable".into()),
        };
        let program = gl.create_program()?;
        let mut vao = None;
        let mut vbo = None;
        let mut fbo = None;
        let result = (|| -> Result<Self, String> {
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &format!("{header}{source}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let error = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    return Err(error);
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            vao = Some(gl.create_vertex_array()?);
            vbo = Some(gl.create_buffer()?);
            fbo = Some(gl.create_framebuffer()?);
            gl.bind_vertex_array(vao);
            gl.bind_buffer(glow::ARRAY_BUFFER, vbo);
            for (i, size, kind, offset) in [
                (0, 3, glow::FLOAT, 0),
                (1, 3, glow::FLOAT, 12),
                (2, 4, glow::UNSIGNED_BYTE, 24),
            ] {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, size, kind, i == 2, STRIDE as i32, offset);
                gl.vertex_attrib_divisor(i, 1);
            }
            gl.bind_vertex_array(None);
            Ok(Self {
                program,
                vao: vao.unwrap(),
                vbo: vbo.unwrap(),
                fbo: fbo.unwrap(),
                uploaded: Weak::new(),
            })
        })();
        if result.is_err() {
            if let Some(vao) = vao {
                gl.delete_vertex_array(vao);
            }
            if let Some(vbo) = vbo {
                gl.delete_buffer(vbo);
            }
            if let Some(fbo) = fbo {
                gl.delete_framebuffer(fbo);
            }
            gl.delete_program(program);
        }
        result
    }

    unsafe fn destroy(self, gl: &glow::Context) {
        gl.delete_program(self.program);
        gl.delete_framebuffer(self.fbo);
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vbo);
    }

    unsafe fn render(
        &mut self,
        gl: &glow::Context,
        texture: glow::Texture,
        side: i32,
        batch: &Arc<Batch>,
        view: &MapView,
        style: Style,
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
            gl.viewport(0, 0, side, side);
            gl.disable(glow::SCISSOR_TEST);
            gl.clear_buffer_f32_slice(glow::COLOR, 0, &[0.; 4]);
            gl.bind_vertex_array(Some(self.vao));
            if self.uploaded.as_ptr() != Arc::as_ptr(batch) {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &batch.0, glow::STATIC_DRAW);
                self.uploaded = Arc::downgrade(batch);
            }
            gl.use_program(Some(self.program));
            let uniform = |name| gl.get_uniform_location(self.program, name);
            let dpi = side as f32 / (2. * view.radius_px);
            gl.uniform_matrix_3_f32_slice(uniform("camera").as_ref(), false, &camera(view, dpi));
            gl.uniform_1_f32(uniform("pixel_to_clip").as_ref(), 2. / side as f32);
            gl.uniform_1_f32(uniform("width").as_ref(), style.width);
            gl.uniform_1_f32(uniform("dpi").as_ref(), dpi);
            gl.uniform_1_f32(
                uniform("opacity").as_ref(),
                1. - style.transparency as f32 / 100.,
            );
            gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, (batch.0.len() / STRIDE) as i32);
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
            rim_label_offset: 0.,
            top_az_deg: 0.,
            alt: Some(Alt::Globe { center, radius_px }),
        }
    }

    #[test]
    fn rotation_zoom_and_dpi_reuse_geometry_and_match_map_projection() {
        let key = |view, dpi, fallback| Projection::for_view(view, dpi, Style::default(), fallback);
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
    fn unchanged_frames_reuse_the_texture_and_style_changes_redraw_it() {
        let ctx = Context::default();
        let view = globe(LatLon::new(30., 90.), 200.);
        let style = Style::default();
        let mut renderer = Renderer::default();
        let mut data = Batch::default();
        data.push(
            unit(view.focus()),
            unit(LatLon::new(31., 90.)),
            Color32::BLUE,
        );
        let batch = Arc::new(data);
        let frame = |renderer: &mut Renderer, view: MapView, style| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                renderer.draw(ui.painter(), &view, &batch, style);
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
        renderer.state.lock().unwrap().rendered = Some((view, ctx.pixels_per_point(), style));
        assert_eq!(frame(&mut renderer, view, style), 0);
        assert_eq!(frame(&mut renderer, view, Style { width: 3., ..style }), 1);
        assert_eq!(frame(&mut renderer, globe(view.focus(), 350.), style), 1);
        assert_eq!(renderer.texture.as_ref().unwrap().id(), id);
        renderer.invalidate();
        assert_eq!(frame(&mut renderer, view, style), 1);
    }

    #[test]
    fn packed_segments_keep_separate_legs_and_append_only_ground_returns() {
        let leg = |lon, arrival_hop, mode| Track {
            points: vec![LatLon::new(0., lon), LatLon::new(0., lon + 3.)],
            metrics: RayMetrics {
                arrival_hop,
                ..Default::default()
            },
            mode,
        };
        let sets = [(
            Color32::BLUE,
            Arc::new(vec![leg(179., Some(1), Mode::X), leg(20., None, Mode::O)]),
        )];
        let style = Style {
            mode: true,
            ..Default::default()
        };
        let scale = style.by.scale(std::iter::empty());
        let lines = Batch::globe(&sets, style, scale);
        let marked = Batch::globe(
            &sets,
            Style {
                landings: true,
                ..style
            },
            scale,
        );
        // Each three degree leg becomes two segments. No line connects the legs.
        assert_eq!(lines.0.len(), 4 * STRIDE);
        assert!(marked.0.starts_with(&lines.0));
        let segments: Vec<_> = marked.0.chunks_exact(STRIDE).collect();
        assert_eq!(segments.len(), 5);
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
