//! 3-D view of a point cloud: an orbiting camera and the points drawn on
//! the GPU (one vertex buffer, drawn as points with a depth buffer) inside
//! an egui paint callback.

use eframe::glow::{self, HasContext};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Bytes per vertex: x, y, z as f32, then r, g, b, a.
pub const VERTEX_BYTES: usize = 16;
/// Vertical field of view, degrees.
const FOV_DEG: f32 = 40.0;

/// Points ready for the GPU. Coordinates are east, north and up of the
/// scan's centre, in file units.
pub struct Points {
    /// Distinguishes one set from another, so a new one is uploaded.
    pub id: u64,
    pub data: Vec<u8>,
    pub count: usize,
    /// Typical distance between neighbouring points.
    pub spacing: f32,
    /// The height, in the points' own units, that is drawn at zero.
    pub base: f32,
}

impl Points {
    pub fn new(data: Vec<u8>, spacing: f32) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            count: data.len() / VERTEX_BYTES,
            data,
            spacing,
            base: 0.0,
        }
    }
}

/// A camera looking at `target` from `dist` away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCam {
    /// Bearing the camera looks along, degrees clockwise from the scan's north.
    pub yaw_deg: f32,
    /// Height of the camera above the horizon, degrees.
    pub pitch_deg: f32,
    pub dist: f32,
    pub target: [f32; 3],
}

impl OrbitCam {
    /// The whole of a scan of `radius`, seen from the south at 40°.
    pub fn framing(radius: f32) -> Self {
        Self {
            yaw_deg: 0.0,
            pitch_deg: 40.0,
            dist: radius.max(1.0) * 2.4,
            target: [0.0; 3],
        }
    }

    /// Unit vectors: where the camera looks, its right and its up.
    fn axes(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let (sy, cy) = self.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = self.pitch_deg.to_radians().sin_cos();
        (
            [sy * cp, cy * cp, -sp],
            [cy, -sy, 0.0],
            [sy * sp, cy * sp, cp],
        )
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw_deg = (self.yaw_deg - dx * 0.35).rem_euclid(360.0);
        self.pitch_deg = (self.pitch_deg + dy * 0.3).clamp(2.0, 89.5);
    }

    /// Slide the view by a drag of (`dx`, `dy`) pixels in a view
    /// `height_px` tall: the ground follows the pointer.
    pub fn pan(&mut self, dx: f32, dy: f32, height_px: f32) {
        let per_px = 2.0 * self.dist * (FOV_DEG.to_radians() / 2.0).tan() / height_px.max(1.0);
        let (sy, cy) = self.yaw_deg.to_radians().sin_cos();
        let steep = self.pitch_deg.to_radians().sin().max(0.25);
        self.target[0] += (-cy * dx + sy * dy / steep) * per_px;
        self.target[1] += (sy * dx + cy * dy / steep) * per_px;
    }

    /// Move nearer (`steps` > 0) or farther.
    pub fn zoom(&mut self, steps: f32, radius: f32) {
        self.dist = (self.dist * (-steps).exp()).clamp(2.0, radius.max(1.0) * 12.0);
    }

    /// Column-major model-view-projection matrix for a view of `aspect`
    /// (width over height).
    pub fn matrix(&self, aspect: f32, radius: f32) -> [f32; 16] {
        let (look, right, up) = self.axes();
        let eye = [
            self.target[0] - look[0] * self.dist,
            self.target[1] - look[1] * self.dist,
            self.target[2] - look[2] * self.dist,
        ];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // View rows: right, up, back.
        let rows = [right, up, [-look[0], -look[1], -look[2]]];
        let t = [-dot(right, eye), -dot(up, eye), dot(look, eye)];
        let f = 1.0 / (FOV_DEG.to_radians() / 2.0).tan();
        let near = (self.dist * 0.02).max(0.2);
        let far = self.dist + radius.max(1.0) * 6.0;
        let (a, b) = ((far + near) / (near - far), 2.0 * far * near / (near - far));
        // proj × view, written out: proj scales x, y, maps z and sets w = −z.
        let mut m = [0.0f32; 16];
        for c in 0..4 {
            let col = |r: usize| if c < 3 { rows[r][c] } else { t[r] };
            m[c * 4] = f / aspect.max(1e-3) * col(0);
            m[c * 4 + 1] = f * col(1);
            m[c * 4 + 2] = a * col(2) + if c == 3 { b } else { 0.0 };
            m[c * 4 + 3] = -col(2);
        }
        m
    }

    /// Where a point lands in a view: x and y from −1 to 1 (y up), or None
    /// behind the camera.
    pub fn project(&self, p: [f32; 3], aspect: f32, radius: f32) -> Option<(f32, f32)> {
        let m = self.matrix(aspect, radius);
        let row = |r: usize| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
        let w = row(3);
        (w > 1e-6).then(|| (row(0) / w, row(1) / w))
    }
}

/// The GPU side: one shader and one vertex buffer, reused for whichever
/// point set is shown.
#[derive(Default)]
pub struct Renderer {
    gl: Option<Gl>,
    failed: Option<String>,
}

struct Gl {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    /// Id of the point set in the buffer.
    uploaded: u64,
    u_mvp: Option<glow::UniformLocation>,
    u_size: Option<glow::UniformLocation>,
}

const VERTEX_SHADER: &str = "
uniform mat4 u_mvp;
uniform float u_size;
in vec3 a_pos;
in vec4 a_col;
out vec4 v_col;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    gl_PointSize = clamp(u_size / gl_Position.w, 1.0, 32.0);
    v_col = a_col;
}";
const FRAGMENT_SHADER: &str = "
in vec4 v_col;
out vec4 o_col;
void main() {
    o_col = vec4(v_col.rgb, 1.0);
}";

impl Renderer {
    /// Why the points cannot be drawn, if they cannot.
    pub fn problem(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    unsafe fn build(gl: &glow::Context) -> Result<Gl, String> {
        let header = if gl.version().is_embedded {
            "#version 300 es\nprecision highp float;\n"
        } else {
            "#version 330 core\n"
        };
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, body) in [
            (glow::VERTEX_SHADER, VERTEX_SHADER),
            (glow::FRAGMENT_SHADER, FRAGMENT_SHADER),
        ] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{header}{body}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(format!("shader: {}", gl.get_shader_info_log(s)));
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.bind_attrib_location(program, 0, "a_pos");
        gl.bind_attrib_location(program, 1, "a_col");
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(format!("shader link: {}", gl.get_program_info_log(program)));
        }
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        let vao = gl.create_vertex_array()?;
        let vbo = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, VERTEX_BYTES as i32, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, true, VERTEX_BYTES as i32, 12);
        gl.bind_vertex_array(None);
        Ok(Gl {
            u_mvp: gl.get_uniform_location(program, "u_mvp"),
            u_size: gl.get_uniform_location(program, "u_size"),
            program,
            vao,
            vbo,
            uploaded: 0,
        })
    }

    /// Draw `points` into the current viewport. `size` is the width of a
    /// point one unit from the camera, pixels.
    fn paint(&mut self, gl: &glow::Context, points: &Points, mvp: &[f32; 16], size: f32, clear: bool) {
        if self.failed.is_some() {
            return;
        }
        unsafe {
            if self.gl.is_none() {
                match Self::build(gl) {
                    Ok(g) => self.gl = Some(g),
                    Err(e) => {
                        log::warn!("point cloud 3-D view: {e}");
                        self.failed = Some(e);
                        return;
                    }
                }
            }
            let g = self.gl.as_mut().expect("built above");
            gl.bind_vertex_array(Some(g.vao));
            if g.uploaded != points.id {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &points.data, glow::STATIC_DRAW);
                g.uploaded = points.id;
            }
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            if clear {
                gl.clear(glow::DEPTH_BUFFER_BIT);
            }
            gl.disable(glow::BLEND);
            if !gl.version().is_embedded {
                gl.enable(glow::PROGRAM_POINT_SIZE);
            }
            gl.use_program(Some(g.program));
            gl.uniform_matrix_4_f32_slice(g.u_mvp.as_ref(), false, mvp);
            gl.uniform_1_f32(g.u_size.as_ref(), size);
            gl.draw_arrays(glow::POINTS, 0, points.count as i32);
            gl.bind_vertex_array(None);
            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
        }
    }
}

/// Draw `points` in `rect` as seen by `cam`.
/// Product of two 4 × 4 matrices stored by columns.
fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut m = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            m[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    m
}

/// Draw `points` in `rect`. `model` places the points (their own east,
/// north, up units) in the scene the camera looks at, whose units are
/// `unit` of the points' own; `radius` is the scene's size, for the far
/// plane. `first` is false for a second set of points in the same scene,
/// which is then hidden by the first where that is nearer.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    painter: &egui::Painter,
    rect: egui::Rect,
    renderer: &Arc<Mutex<Renderer>>,
    points: &Arc<Points>,
    cam: &OrbitCam,
    point_scale: f32,
    model: &[f32; 16],
    unit: f32,
    radius: f32,
    first: bool,
) {
    let aspect = rect.width() / rect.height().max(1.0);
    let mvp = mul(&cam.matrix(aspect, radius), model);
    let (renderer, points) = (Arc::clone(renderer), Arc::clone(points));
    let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
        // A point as wide as the gap to its neighbours, and a little more.
        let focal =
            info.viewport_in_pixels().height_px as f32 / (2.0 * (FOV_DEG.to_radians() / 2.0).tan());
        let size = points.spacing * unit * 1.5 * point_scale * focal;
        renderer
            .lock()
            .unwrap()
            .paint(painter.gl(), &points, &mvp, size, first);
    });
    painter.add(egui::PaintCallback {
        rect,
        callback: Arc::new(callback),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_frames_and_moves_as_expected() {
        let cam = OrbitCam::framing(700.0);
        let p = |c: &OrbitCam, v: [f32; 3]| c.project(v, 1.5, 700.0).unwrap();
        // The target is in the middle; north is up the screen, east to the
        // right and a taller point higher.
        let (x, y) = p(&cam, [0.0; 3]);
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5);
        assert!(p(&cam, [0.0, 100.0, 0.0]).1 > 0.01);
        assert!(p(&cam, [100.0, 0.0, 0.0]).0 > 0.01);
        assert!(p(&cam, [0.0, 0.0, 50.0]).1 > 0.01);
        // The whole footprint is in view.
        for v in [
            [495.0, 495.0, 0.0],
            [-495.0, -495.0, 0.0],
            [495.0, -495.0, 0.0],
        ] {
            let (x, y) = p(&cam, v);
            assert!(x.abs() < 1.0 && y.abs() < 1.0, "{v:?} -> {x} {y}");
        }
        // Behind the camera there is nothing to draw.
        assert!(cam.project([0.0, -5000.0, 0.0], 1.5, 700.0).is_none());
        // Zooming in enlarges; dragging right brings the east into view
        // from the left and slides the ground with the pointer.
        let mut near = cam;
        near.zoom(1.0, 700.0);
        assert!(p(&near, [100.0, 0.0, 0.0]).0 > 2.0 * p(&cam, [100.0, 0.0, 0.0]).0);
        let mut turned = cam;
        turned.orbit(90.0 / 0.35, 0.0);
        // …now looking west, so the east is on the near side, lower down.
        assert!(p(&turned, [100.0, 0.0, 0.0]).1 < -0.01);
        assert!(p(&turned, [0.0, 100.0, 0.0]).0 > 0.01);
        let mut slid = cam;
        slid.pan(50.0, 0.0, 800.0);
        assert!(p(&slid, [0.0; 3]).0 > 0.0 && p(&slid, [0.0; 3]).1.abs() < 1e-4);
        let mut slid = cam;
        slid.pan(0.0, 50.0, 800.0);
        assert!(p(&slid, [0.0; 3]).1 < 0.0);
        // Looking straight down stays the right way up.
        let mut top = cam;
        top.orbit(0.0, 1000.0);
        assert!(top.pitch_deg <= 89.5 && p(&top, [0.0, 100.0, 0.0]).1 > 0.01);
    }
}
