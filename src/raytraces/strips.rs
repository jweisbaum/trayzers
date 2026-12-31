//! Instanced line segments shared by the globe, flat maps and slice.
//! Each instance holds two xyz points and premultiplied RGBA8. The slice
//! and graphs use one extra float for dash phase or stroke width.
use eframe::glow::{self, HasContext};
use hf_raytracers::Vec3;
use std::sync::{Arc, Weak};

pub(crate) const PLAIN: usize = 28;
pub(crate) const DASHED: usize = PLAIN + 4;

pub(crate) struct Strips<T> {
    pub(crate) program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    uploaded: Weak<T>,
    stride: usize,
}

impl<T> Strips<T> {
    pub(crate) unsafe fn new(
        gl: &glow::Context,
        vertex: &str,
        fragment: &str,
        stride: usize,
    ) -> Result<Self, String> {
        let version = gl.version();
        let header = match (version.is_embedded, version.major, version.minor) {
            (true, 3.., _) => "#version 300 es\nprecision highp float;\n",
            (false, 4.., _) | (false, 3, 3..) => "#version 330 core\n",
            _ => return Err("instanced drawing unavailable".into()),
        };
        let program = gl.create_program()?;
        let mut vao = None;
        let mut vbo = None;
        let result = (|| -> Result<Self, String> {
            for (kind, source) in [
                (glow::VERTEX_SHADER, vertex),
                (glow::FRAGMENT_SHADER, fragment),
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
            debug_assert!(matches!(stride, PLAIN | DASHED));
            let strips = Self {
                program,
                vao: vao.unwrap(),
                vbo: vbo.unwrap(),
                uploaded: Weak::new(),
                stride,
            };
            gl.bind_vertex_array(vao);
            for i in 0..if stride == DASHED { 4 } else { 3 } {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_divisor(i, 1);
            }
            strips.set_offset(gl, 0);
            gl.bind_vertex_array(None);
            Ok(strips)
        })();
        if result.is_err() {
            if let Some(vao) = vao {
                gl.delete_vertex_array(vao);
            }
            if let Some(vbo) = vbo {
                gl.delete_buffer(vbo);
            }
            gl.delete_program(program);
        }
        result
    }

    pub(crate) unsafe fn destroy(self, gl: &glow::Context) {
        gl.delete_program(self.program);
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vbo);
    }

    /// Select the first instance for the next draw. OpenGL 3.3 and
    /// ES 3.0 lack base-instance draws. Reuse the uploaded VBO across layers.
    pub(crate) unsafe fn set_offset(&self, gl: &glow::Context, start: usize) {
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
        for (i, size, kind, offset) in [
            (0, 3, glow::FLOAT, 0),
            (1, 3, glow::FLOAT, 12),
            (2, 4, glow::UNSIGNED_BYTE, 24),
            (3, 1, glow::FLOAT, 28),
        ] {
            if offset >= self.stride {
                break;
            }
            gl.vertex_attrib_pointer_f32(
                i,
                size,
                kind,
                i == 2,
                self.stride as i32,
                (start + offset) as i32,
            );
        }
    }

    pub(crate) unsafe fn bind(&mut self, gl: &glow::Context, batch: &Arc<T>, data: &[u8]) {
        gl.bind_vertex_array(Some(self.vao));
        if self.uploaded.as_ptr() != Arc::as_ptr(batch) {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, data, glow::STATIC_DRAW);
            self.uploaded = Arc::downgrade(batch);
        }
        gl.use_program(Some(self.program));
    }
}

// Douglas-Peucker in layout space, including the cross-track dimension.
// Orthographic rotation and the camera fit (<= 1) cannot increase the
// error. Short blocks bound recursion even on highly irregular rays.
pub(crate) fn simplify(points: &[Vec3], limit_sq: f64, emit: &mut impl FnMut(Vec3, Vec3)) {
    let a = points[0];
    let b = points[points.len() - 1];
    let ab = b - a;
    let inv = 1. / ab.dot(ab).max(1e-20);
    let mut worst = limit_sq;
    let mut split = 0;
    for (i, &p) in points[1..points.len() - 1].iter().enumerate() {
        let ap = p - a;
        let delta = ap - ab * (ap.dot(ab) * inv).clamp(0., 1.);
        let d = delta.dot(delta);
        if d > worst {
            worst = d;
            split = i + 1;
        }
    }
    if split != 0 {
        simplify(&points[..=split], limit_sq, emit);
        simplify(&points[split..], limit_sq, emit);
    } else if a != b {
        emit(a, b);
    }
}
