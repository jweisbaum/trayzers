//! Orthographic globe trajectories. Positions are in Earth radii, so a
//! ground sample stays on the map and a high sample can clear the limb.
use super::{Geo, LatLon, Track};
use egui::{vec2, Color32, Mesh, Pos2, Stroke};
use hf_raytracers::{Vec3, EARTH};

pub(super) fn trajectory(track: &Track) -> impl Iterator<Item = Vec3> + '_ {
    track
        .points
        .iter()
        .zip(&track.heights_m)
        .map(|(p, &h)| Geo::new(p.lat, p.lon).ecef(f64::from(h.max(0.)) / 1000.) / EARTH)
}

// Camera axes are right, up and toward the viewer, as in rays.vert.
fn illumination(n: Vec3) -> f64 {
    let diffuse = n.dot(Vec3(-0.36, 0.44, 0.82)).max(0.);
    0.50 + 0.26 * n.2.max(0.) + 0.32 * diffuse
}

fn ray_light(p: Vec3) -> f32 {
    let r = p.norm();
    let height = ((r - 1.) * 20.).clamp(0., 1.);
    (illumination(p / r) * (0.85 + 0.15 * height)).min(1.) as f32
}

// A lighter version of the same shading on the map, below labels and
// markers. Uniform angular steps put more samples near the limb.
pub(in super::super) fn surface(origin: Pos2, radius: f32) -> Mesh {
    static UNIT: std::sync::LazyLock<Mesh> = std::sync::LazyLock::new(|| {
        const STEPS: u32 = 128;
        let mut mesh = Mesh::default();
        mesh.colored_vertex(Pos2::ZERO, Color32::TRANSPARENT);
        for ring in 1..=12 {
            let (r, z) = (std::f64::consts::FRAC_PI_2 * ring as f64 / 12.).sin_cos();
            let base = mesh.vertices.len() as u32;
            for i in 0..STEPS {
                let (s, c) = (std::f64::consts::TAU * i as f64 / STEPS as f64).sin_cos();
                let n = Vec3(r * c, r * s, z);
                let alpha = (165. * (1. - illumination(n))).max(0.) as u8;
                mesh.colored_vertex(
                    egui::pos2(n.0 as f32, -n.1 as f32),
                    Color32::from_black_alpha(alpha),
                );
                let a = base + i;
                let b = base + (i + 1) % STEPS;
                if ring == 1 {
                    mesh.add_triangle(0, a, b);
                } else {
                    mesh.add_triangle(a - STEPS, a, b);
                    mesh.add_triangle(a - STEPS, b, b - STEPS);
                }
            }
        }
        mesh
    });
    let mut mesh = UNIT.clone();
    mesh.transform(egui::emath::TSTransform::new(origin.to_vec2(), radius));
    mesh
}

// Behind the equatorial plane of the camera, Earth hides the part of a
// segment inside the projected unit disk. Both ends can clear the rim even
// when the middle does not. The GPU does the same test per fragment.
pub(super) fn hidden(a: Vec3, b: Vec3) -> Option<(f64, f64)> {
    if a.2 >= 0. && b.2 >= 0. {
        return None;
    }
    let d = b - a;
    let mut lo = if a.2 >= 0. { -a.2 / d.2 } else { 0. };
    let mut hi = if b.2 >= 0. { -a.2 / d.2 } else { 1. };
    let r2 = |p: Vec3| p.0 * p.0 + p.1 * p.1;
    if r2(a) > 1. || r2(b) > 1. {
        let length2 = r2(d);
        let dot = a.0 * d.0 + a.1 * d.1;
        let discriminant = dot * dot - length2 * (r2(a) - 1.);
        if discriminant <= 0. {
            return None;
        }
        let root = discriminant.sqrt();
        lo = lo.max((-dot - root) / length2);
        hi = hi.min((-dot + root) / length2);
    }
    (lo < hi).then_some((lo, hi))
}

pub(super) fn paths(
    track: &Track,
    center: LatLon,
    origin: Pos2,
    radius: f64,
    mut emit: impl FnMut(&[(Pos2, f32)]),
) {
    let (north, east, down) = Geo::new(center.lat, center.lon).ned();
    let mut points = trajectory(track).map(|p| Vec3(p.dot(east), p.dot(north), -p.dot(down)));
    let screen = |p: Vec3| {
        (
            origin + vec2((p.0 * radius) as f32, (-p.1 * radius) as f32),
            ray_light(p),
        )
    };
    let Some(mut a) = points.next() else { return };
    let mut line = vec![screen(a)];
    let mut flush = |line: &mut Vec<(Pos2, f32)>| {
        if line.len() >= 2 {
            super::thin(line, |p| p.0);
            emit(line);
        }
        line.clear();
    };
    for b in points {
        if let Some((lo, hi)) = hidden(a, b) {
            if lo > 0. {
                line.push(screen(a + (b - a) * lo));
            }
            flush(&mut line);
            if hi < 1. {
                line.push(screen(a + (b - a) * hi));
            }
        }
        line.push(screen(b));
        a = b;
    }
    flush(&mut line);
}

// The software fallback interpolates brightness along the same clipped
// paths. The outer pair of vertices feathers the stroke by one pixel.
pub(super) fn stroke(mesh: &mut Mesh, line: &[(Pos2, f32)], pen: Stroke, dpi: f32) {
    let pixel = dpi.recip();
    let radius = 0.5 * pen.width.max(pixel);
    let outer = radius + 0.5 * pixel;
    let inner = radius - 0.5 * pixel;
    let edge_light = 1. - 0.21 * (inner / radius.max(pixel)).powi(2);
    let tint = pen.color.gamma_multiply((pen.width * dpi).min(1.));
    for (i, &(p, light)) in line.iter().enumerate() {
        let prev = line[i.saturating_sub(1)].0;
        let next = line[(i + 1).min(line.len() - 1)].0;
        let normal = (next - prev).normalized().rot90();
        let shade = |scale| {
            let [r, g, b, _] = tint.gamma_multiply(scale).to_array();
            Color32::from_rgba_premultiplied(r, g, b, tint.a())
        };
        let edge = shade(light * edge_light);
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(p - normal * outer, Color32::TRANSPARENT);
        mesh.colored_vertex(p - normal * inner, edge);
        mesh.colored_vertex(p, shade(light));
        mesh.colored_vertex(p + normal * inner, edge);
        mesh.colored_vertex(p + normal * outer, Color32::TRANSPARENT);
        if i > 0 {
            for j in base..base + 4 {
                mesh.add_triangle(j - 5, j - 4, j);
                mesh.add_triangle(j - 4, j + 1, j);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raytraces::RayMetrics;
    use hf_raytracers::Mode;

    #[test]
    fn camera_light_reveals_the_rim_and_raised_arcs_without_changing_opacity() {
        let front = ray_light(Vec3(0., 0., 1.));
        let high = ray_light(Vec3(0., 0., 1.05));
        let rim = ray_light(Vec3(1., 0., 0.));
        assert!(high > front && front > rim && rim > 0.);
        assert!(ray_light(Vec3(-0.6, 0., 0.8)) > ray_light(Vec3(0.6, 0., 0.8)));
        assert!(ray_light(Vec3(0., 0.6, 0.8)) > ray_light(Vec3(0., -0.6, 0.8)));

        let mut mesh = Mesh::default();
        let line = [(Pos2::ZERO, high), (egui::pos2(50., 0.), rim)];
        let color = Color32::from_rgba_premultiplied(160, 80, 0, 170);
        stroke(&mut mesh, &line, Stroke::new(2., color), 2.);
        assert!(mesh.is_valid());
        let lit = mesh.vertices[2].color;
        let dark = mesh.vertices[7].color;
        assert!(lit.r() > dark.r() && lit.g() > dark.g());
        assert_eq!((lit.a(), dark.a()), (170, 170));
        assert!(mesh.vertices[1].color.r() < lit.r());
        assert_eq!(mesh.vertices[0].color, Color32::TRANSPARENT);
    }

    #[test]
    fn surface_shading_scales_with_the_globe_and_stays_inside_its_rim() {
        let origin = egui::pos2(391., 232.);
        for radius in [60., 900.] {
            let mesh = surface(origin, radius);
            assert!(mesh.is_valid());
            assert_eq!(mesh.vertices[0].pos, origin);
            assert_eq!(mesh.vertices[0].color, Color32::TRANSPARENT);
            assert!(mesh
                .vertices
                .iter()
                .all(|v| v.pos.distance(origin) <= radius + 0.001));
            let edge = |x| {
                mesh.vertices
                    .iter()
                    .find(|v| v.pos.distance(origin + vec2(x, 0.)) < 0.001)
                    .unwrap()
                    .color
                    .a()
            };
            assert!(edge(radius) > edge(-radius) && edge(-radius) > 0);
        }
    }

    #[test]
    fn ground_stays_on_globe_and_high_samples_clear_the_far_limb() {
        let track = Track {
            parent: None,
            points: vec![
                LatLon::new(0., 80.),
                LatLon::new(0., 95.),
                LatLon::new(0., 110.),
            ],
            heights_m: vec![0., 300_000., 0.],
            mode: Mode::O,
            metrics: RayMetrics::default(),
        };
        let project = |lon| {
            let mut lines = Vec::new();
            paths(&track, LatLon::new(0., lon), Pos2::ZERO, 100., |path| {
                lines.push(path.iter().map(|&(p, _)| p).collect::<Vec<_>>())
            });
            lines
        };
        let lines = project(0.);
        let [a, peak, end] = lines[0][..] else {
            panic!()
        };
        assert!((a.x - 100. * 80_f32.to_radians().sin()).abs() < 0.001);
        assert!(peak.x > 104.);
        assert!((end.x - 100.).abs() < 0.001);
        assert!(project(-90.).is_empty());
        let front = project(95.);
        assert!(front[0][1].distance(Pos2::ZERO) < 0.001);
        assert!((front[0][2].x - 100. * 15_f32.to_radians().sin()).abs() < 0.001);
    }

    #[test]
    fn occlusion_can_split_a_segment_and_respects_depth() {
        let a = Vec3(-2., 0., -1.);
        let b = Vec3(2., 0., -1.);
        assert_eq!(hidden(a, b), Some((0.25, 0.75)));
        assert_eq!(hidden(a, -a), Some((0.25, 0.5)));
        assert_eq!(hidden(-a, b), None);
        assert_eq!(hidden(-a, -b), None);
    }
}
