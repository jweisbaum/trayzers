//! Camera-independent line buffers for 3D and the accompanying plan and side views.
use super::*;
use crate::raytraces::strips::{simplify, Strips, DASHED as STRIDE};
use eframe::glow::{self, HasContext};
use hf_raytracers::Vec3;
use std::sync::{Arc, Mutex, OnceLock, Weak};

const CHUNK: usize = 32;
const DETAIL: f64 = 0.0001;

struct Block {
    series: usize,
    start: usize,
    end: usize,
    center: Vec3,
    radius: f32,
}

pub(in crate::app::graphs) struct Scene {
    lines: Arc<Vec<u8>>,
    fine: OnceLock<Arc<Vec<u8>>>,
    blocks: Vec<Block>,
    pub(super) other: Vec<usize>,
}

fn local(p: &Panel, point: Point) -> Vec3 {
    let axis = |i: usize| {
        let [a, b] = p.bounds[i];
        (point[i] - a) / (b - a) - 0.5
    };
    Vec3(axis(0), axis(1), if p.is3() { axis(2) } else { 0. })
}

fn pack(bytes: &mut Vec<u8>, pts: &[Vec3], series: &Series, error: f64) {
    let (color, width): (_, f32) = match series.mark {
        Mark::Mesh => (series.color.gamma_multiply(0.45), 0.8),
        Mark::Coast => (Color::from_gray(130), 0.8),
        _ => (series.color, 1.65),
    };
    simplify(pts, error * error, &mut |a, b| {
        bytes.reserve(STRIDE);
        for v in [a.0, a.1, a.2, b.0, b.1, b.2] {
            bytes.extend_from_slice(&(v as f32).to_ne_bytes());
        }
        bytes.extend_from_slice(&color.to_array());
        bytes.extend_from_slice(&width.to_ne_bytes());
    });
}

impl Scene {
    pub(in crate::app::graphs) fn build(p: &Panel) -> Option<Self> {
        if p.curved || p.series.iter().map(|s| s.points.len()).sum::<usize>() < 4096 {
            return None;
        }
        let mut blocks = vec![];
        let mut other = vec![];
        let mut bytes = vec![];
        let longitude = p.axes[0] == "Longitude (°)";
        for (series, s) in p.series.iter().enumerate() {
            if !matches!(s.mark, Mark::Line | Mark::Mesh | Mark::Coast) || s.points.len() < 2 {
                other.push(series);
                continue;
            }
            let mut start = 0;
            while start + 1 < s.points.len() {
                let mut end = start + 1;
                while end < s.points.len()
                    && end <= start + CHUNK
                    && !(longitude && (s.points[end][0] - s.points[end - 1][0]).abs() > 180.)
                {
                    end += 1;
                }
                if end == start + 1 {
                    start += 1;
                    continue;
                }
                let mut pts = [Vec3::default(); CHUNK + 1];
                let mut min = Vec3(f64::INFINITY, f64::INFINITY, f64::INFINITY);
                let mut max = -min;
                for (dst, &sample) in pts.iter_mut().zip(&s.points[start..end]) {
                    let v = local(p, sample);
                    if !v.finite() {
                        return None;
                    }
                    *dst = v;
                    min = Vec3(min.0.min(v.0), min.1.min(v.1), min.2.min(v.2));
                    max = Vec3(max.0.max(v.0), max.1.max(v.1), max.2.max(v.2));
                }
                pack(&mut bytes, &pts[..end - start], s, DETAIL);
                blocks.push(Block {
                    series,
                    start,
                    end,
                    center: (min + max) * 0.5,
                    radius: ((max - min).norm() * 0.5) as f32,
                });
                start = end - 1;
            }
        }
        if bytes.is_empty() {
            return None;
        }
        Some(Self {
            lines: Arc::new(bytes),
            fine: OnceLock::new(),
            blocks,
            other,
        })
    }

    // Preserve subpixel accuracy when zoomed in. Ordinary camera changes never
    // rebuild the scene. The second buffer is only needed at high magnification.
    fn geometry(&self, pr: &Projection) -> &Arc<Vec<u8>> {
        if pr.cam.zoom * pr.rect.size().max_elem() <= 3200. {
            return &self.lines;
        }
        self.fine.get_or_init(|| {
            let mut data = Vec::new();
            let mut pts = [Vec3::default(); CHUNK + 1];
            for b in &self.blocks {
                let series = &pr.p.series[b.series];
                for (dst, &sample) in pts.iter_mut().zip(&series.points[b.start..b.end]) {
                    *dst = local(pr.p, sample);
                }
                pack(&mut data, &pts[..b.end - b.start], series, 0.0000005);
            }
            Arc::new(data)
        })
    }

    pub(super) fn pick<'a>(
        &self,
        pr: &Projection<'a>,
        mouse: Pos2,
        nearest: &mut f32,
    ) -> Option<(Pos2, Point, &'a Series)> {
        let (m, pan) = transform(pr);
        let origin = pr.rect.center() + pan;
        let project = |v: Vec3| {
            origin
                + vec2(
                    m[0] * v.0 as f32 + m[3] * v.1 as f32 + m[6] * v.2 as f32,
                    m[1] * v.0 as f32 + m[4] * v.1 as f32 + m[7] * v.2 as f32,
                )
        };
        let size = pr.rect.size() * pr.cam.zoom * if pr.p.is3() { 0.61 } else { 1. };
        let mut hit = None;
        for b in &self.blocks {
            let s = &pr.p.series[b.series];
            if s.mark == Mark::Coast {
                continue;
            }
            let d = (project(b.center) - mouse).abs() - size * b.radius;
            if d.max_elem() > *nearest {
                continue;
            }
            // Inspect the original samples, including vertices omitted for drawing.
            let mut last = project(local(pr.p, s.points[b.start]));
            for pair in s.points[b.start..b.end].windows(2) {
                let pt = project(local(pr.p, pair[1]));
                let delta = pt - last;
                let t = ((mouse - last).dot(delta) / delta.length_sq().max(1e-10)).clamp(0., 1.);
                let here = last + delta * t;
                let distance = mouse.distance(here);
                if distance < *nearest {
                    *nearest = distance;
                    let value =
                        std::array::from_fn(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t as f64);
                    hit = Some((here, value, s));
                }
                last = pt;
            }
        }
        hit
    }
}

// Column-major, in logical pixels relative to the plot center.
fn transform(pr: &Projection) -> ([f32; 9], Vec2) {
    let size = pr.rect.size() * pr.cam.zoom;
    let pan = pr.cam.pan * pr.rect.size();
    if !pr.p.is3() {
        return ([size.x, 0., 0., 0., -size.y, 0., 0., 0., 0.], pan);
    }
    let (s, c) = pr.cam.yaw.sin_cos();
    let (sp, cp) = pr.cam.pitch.sin_cos();
    let x = size.x * 0.61;
    let y = -size.y * 0.61;
    (
        [
            x * c,
            y * sp * s,
            0.,
            -x * s,
            y * sp * c,
            0.,
            0.,
            y * cp,
            0.,
        ],
        pan - vec2(0., 0.02 * size.y),
    )
}

#[derive(Default)]
struct Renderer {
    strips: Option<Strips<Vec<u8>>>,
    failed: bool,
}
impl Renderer {
    unsafe fn render(
        &mut self,
        gl: &glow::Context,
        data: &Arc<Vec<u8>>,
        m: &[f32; 9],
        pan: Vec2,
        size: Vec2,
        dpi: f32,
    ) -> Result<(), String> {
        if self.strips.is_none() {
            self.strips = Some(Strips::new(
                gl,
                include_str!("lines.vert"),
                include_str!("lines.frag"),
                STRIDE,
            )?);
        }
        let strips = self.strips.as_mut().unwrap();
        strips.bind(gl, data, data);
        let u = |name| gl.get_uniform_location(strips.program, name);
        gl.uniform_matrix_3_f32_slice(u("camera").as_ref(), false, m);
        gl.uniform_2_f32(u("to_clip").as_ref(), 2. / size.x, -2. / size.y);
        gl.uniform_2_f32(u("pan").as_ref(), pan.x, pan.y);
        gl.uniform_1_f32(u("dpi").as_ref(), dpi);
        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, (data.len() / STRIDE) as i32);
        gl.bind_vertex_array(None);
        let err = gl.get_error();
        if err != glow::NO_ERROR {
            return Err(format!("OpenGL error {err:#x}"));
        }
        Ok(())
    }
}

struct Buffer {
    source: Weak<Vec<u8>>,
    renderer: Arc<Mutex<Renderer>>,
    used: bool,
}

#[derive(Default)]
pub(in crate::app::graphs) struct Buffers(Vec<Buffer>);
impl Buffers {
    pub(in crate::app::graphs) fn collect(&mut self, gl: &glow::Context, clear: bool) {
        self.0.retain_mut(|entry| {
            if !clear && std::mem::take(&mut entry.used) && entry.source.strong_count() > 0 {
                return true;
            }
            if let Some(strips) = entry.renderer.lock().unwrap().strips.take() {
                unsafe {
                    strips.destroy(gl);
                }
            }
            false
        });
    }

    pub(super) fn draw(&mut self, plot: &Painter, pr: &Projection, scene: &Scene) -> bool {
        let data = scene.geometry(pr);
        let entry = if let Some(b) = self
            .0
            .iter_mut()
            .find(|b| b.source.as_ptr() == Arc::as_ptr(data))
        {
            b
        } else {
            self.0.push(Buffer {
                source: Arc::downgrade(data),
                renderer: Default::default(),
                used: true,
            });
            self.0.last_mut().unwrap()
        };
        entry.used = true;
        let renderer = entry.renderer.clone();
        if renderer.lock().unwrap().failed {
            return false;
        }
        let data = data.clone();
        let ctx = plot.ctx().clone();
        let (m, pan) = transform(pr);
        let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
            let mut r = renderer.lock().unwrap();
            if let Err(e) = unsafe {
                r.render(
                    painter.gl(),
                    &data,
                    &m,
                    pan,
                    info.viewport.size(),
                    info.pixels_per_point,
                )
            } {
                log::warn!("Graph lines using CPU projection: {e}");
                r.failed = true;
                ctx.request_repaint();
            }
        });
        plot.add(egui::PaintCallback {
            rect: pr.rect,
            callback: Arc::new(callback),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fan() -> Panel {
        let mut p = Panel::new("", "Longitude (°)", "Latitude (°)");
        p.axes[2] = "Height (km)".into();
        p.bounds = [[-180., 180.], [-90., 90.], [0., 1000.]];
        p.add(
            "trajectory",
            GOLD,
            Mark::Line,
            (0..5001)
                .map(|i| {
                    let t = i as f64 / 5000.;
                    [-100. + 200. * t, 25. * t, 900. * t * (1. - t)]
                })
                .collect(),
        );
        p.add(
            "seam",
            RED,
            Mark::Line,
            vec![
                [178., 0., 0.],
                [179., 0., 0.],
                [-179., 0., 0.],
                [-178., 0., 0.],
            ],
        );
        p.add("turn", RED, Mark::Reflection, vec![[10., 10., 10.]]);
        p
    }

    #[test]
    fn camera_changes_reuse_geometry_and_pick_original_samples() {
        let mut p = fan();
        for is3 in [true, false] {
            if !is3 {
                p.axes[2].clear();
            }
            let scene = Scene::build(&p).unwrap();
            assert_eq!(scene.other, vec![2]);
            assert!(scene.lines.len() / STRIDE < 1000);
            assert_eq!(scene.blocks.iter().filter(|b| b.series == 1).count(), 2);
            let mut pr = Projection {
                p: &p,
                rect: Rect::from_min_size(pos2(10., 32.), vec2(900., 450.)),
                cam: Camera::default(),
            };
            let data = scene.geometry(&pr).clone();
            for yaw in [0., 0.4, 1.7, 4.2] {
                pr.cam = Camera {
                    yaw,
                    pitch: -0.4,
                    zoom: 1.8,
                    pan: vec2(-0.05, 0.14),
                };
                assert!(Arc::ptr_eq(&data, scene.geometry(&pr)));
                let value = p.series[0].points[1711];
                let mut distance = 13.;
                let (_, found, s) = scene.pick(&pr, pr.project(value), &mut distance).unwrap();
                assert_eq!(s.label, "trajectory");
                assert!(distance < 0.001);
                assert!((found[0] - value[0]).abs() < 0.001);
            }
            pr.cam.zoom = 18.;
            let detail = scene.geometry(&pr);
            assert!(detail.len() >= data.len());
            if is3 {
                assert!(detail.len() > data.len());
            }
            assert!(Arc::ptr_eq(detail, scene.geometry(&pr)));
        }
    }
}
