//! Resample the embedded Natural Earth map in along-track and cross-track
//! coordinates. Camera motion changes only the small projected mesh.
use super::SliceView;
use crate::geo::EARTH_RADIUS_KM;
use crate::raster::Basemap;
use crate::raytraces::Section;
use egui::{
    epaint::Vertex, Color32, ColorImage, Context, Mesh, Painter, Pos2, Shape, Stroke,
    TextureHandle, TextureOptions,
};
use hf_raytracers::{Geo, Vec3};
use rayon::prelude::*;

pub struct Surface {
    section: Section,
    pub(super) half_km: f64,
    texture: TextureHandle,
}

struct Track {
    start: Vec3,
    forward: Vec3,
    left: Vec3,
}

impl Track {
    fn new(section: Section) -> Self {
        let a = Geo::new(section.center.lat, section.center.lon);
        let start = a.ecef(0.).unit();
        let forward = a.direction(section.az_deg, 0.);
        Self {
            start,
            forward,
            left: start.cross(forward),
        }
    }

    fn along(&self, d: f64) -> Vec3 {
        let (s, c) = (d / EARTH_RADIUS_KM).sin_cos();
        self.start * c + self.forward * s
    }

    // The normal to the great-circle plane is the same along the entire
    // route, even when it crosses a pole or continues beyond the antipode.
    fn image(&self, map: &Basemap, length: f64, half: f64) -> ColorImage {
        // The source is about 10 km per texel at the equator. Include the
        // center line and both endpoints and bound the texture on long arcs.
        let w = (length / 4.).ceil().clamp(128., 2047.) as usize + 1;
        let h = 2 * (half / 4.).ceil().clamp(4., 255.) as usize + 1;
        let track: Vec<_> = (0..w)
            .map(|i| self.along(length * i as f64 / (w - 1) as f64))
            .collect();
        let mut img = ColorImage::filled([w, h], Color32::BLACK);
        img.pixels_mut()
            .par_chunks_mut(w)
            .enumerate()
            .for_each(|(row, pixels)| {
                let cross = half * (1. - 2. * row as f64 / (h - 1) as f64);
                let (s, c) = (cross / EARTH_RADIUS_KM).sin_cos();
                for (px, &v) in pixels.iter_mut().zip(&track) {
                    let p = Geo::from_ecef(v * c + self.left * s);
                    let [r, g, b] = map
                        .sample(p.lat as f32, p.lon as f32)
                        .map(|v| v.round() as u8);
                    *px = Color32::from_rgb(r, g, b);
                }
            });
        img
    }
}

impl Surface {
    pub fn update(
        cache: &mut Option<Self>,
        ctx: &Context,
        map: &Basemap,
        section: Section,
        half: Option<f64>,
    ) {
        let Some(half_km) = half else {
            *cache = None;
            return;
        };
        if cache
            .as_ref()
            .is_some_and(|s| s.section == section && s.half_km == half_km)
        {
            return;
        }
        let img = Track::new(section).image(map, section.max_km, half_km);
        let texture = ctx.load_texture("slice-ground", img, TextureOptions::LINEAR);
        *cache = Some(Self {
            section,
            half_km,
            texture,
        });
    }

    fn mesh(&self, view: &SliceView) -> Mesh {
        let mut mesh = Mesh::with_texture(self.texture.id());
        let [w, h] = self.texture.resolution();
        let steps = if view.curved { 512 } else { 1 };
        let coord = |fraction: f32, size: usize| (0.5 + fraction * (size - 1) as f32) / size as f32;
        let mut faces = Vec::with_capacity(steps);
        for i in 0..=steps {
            let d = self.section.max_km * i as f64 / steps as f64;
            let u = coord(i as f32 / steps as f32, w);
            for (z, v) in [(self.half_km, 0.), (-self.half_km, 1.)] {
                mesh.vertices.push(Vertex {
                    pos: view.project(d, 0., z),
                    uv: Pos2::new(u, coord(v, h)),
                    color: Color32::from_gray(156),
                });
            }
            if i > 0 {
                let middle = d - self.section.max_km / (2. * steps as f64);
                faces.push((view.ground_depth(middle), 2 * i as u32));
            }
        }
        // A curved surface can overlap itself when viewed from one end.
        faces.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        for (_, k) in faces {
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k, k - 1, k + 1);
        }
        mesh
    }

    pub(super) fn paint(&self, painter: &Painter, view: &SliceView) {
        if view.camera.is_none() {
            return;
        }
        painter.add(Shape::mesh(self.mesh(view)));
        let steps = if view.curved { 256 } else { 8 };
        for z in [-self.half_km, 0., self.half_km] {
            let pts = (0..=steps)
                .map(|i| view.project(view.max_km * i as f64 / steps as f64, 0., z))
                .collect();
            let color = if z == 0. {
                Color32::from_rgb(203, 186, 156)
            } else {
                Color32::from_white_alpha(110)
            };
            painter.add(Shape::line(pts, Stroke::new(1., color)));
        }
        for i in 0..=8 {
            let d = view.max_km * i as f64 / 8.;
            let ends = [-self.half_km, self.half_km].map(|z| view.project(d, 0., z));
            painter.line_segment(
                ends,
                Stroke::new(
                    0.8,
                    Color32::from_white_alpha(if i == 0 || i == 8 { 105 } else { 38 }),
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{destination, LatLon};
    use crate::slice::{orbit::Orbit, SliceTransform};
    use egui::{Rect, Vec2};

    #[test]
    fn ground_coordinates_follow_the_route_across_dateline_pole_and_antipode() {
        for (center, az_deg) in [
            (LatLon::new(0., 175.), 90.),
            (LatLon::new(83., 12.), 0.),
            (LatLon::new(-43., 118.), 246.),
        ] {
            let section = Section {
                center,
                az_deg,
                max_km: 35000.,
            };
            let track = Track::new(section);
            for km in [0., 1150., 19300., 35000.] {
                let pos = Geo::from_ecef(track.along(km));
                let expected = destination(center, az_deg, km / EARTH_RADIUS_KM);
                assert!(pos.distance(Geo::new(expected.lat, expected.lon)) < 1e-6);
            }
            let left = destination(center, az_deg - 90., std::f64::consts::FRAC_PI_2);
            assert!(Geo::from_ecef(track.left).distance(Geo::new(left.lat, left.lon)) < 1e-6);
        }
    }

    #[test]
    fn map_samples_and_mesh_align_with_rays_and_reuse_the_texture() {
        let ctx = Context::default();
        let map = Basemap::embedded();
        let section = Section {
            center: LatLon::new(41., -89.),
            az_deg: 90.,
            max_km: 1200.,
        };
        let half = 350.;
        let img = Track::new(section).image(&map, section.max_km, half);
        let [w, h] = img.resolution();
        for (x, y, p) in [
            (
                0,
                0,
                destination(section.center, 0., half / EARTH_RADIUS_KM),
            ),
            (
                0,
                h - 1,
                destination(section.center, 180., half / EARTH_RADIUS_KM),
            ),
            (
                w - 1,
                h / 2,
                destination(section.center, 90., section.max_km / EARTH_RADIUS_KM),
            ),
        ] {
            let [r, g, b] = map
                .sample(p.lat as f32, p.lon as f32)
                .map(|v| v.round() as u8);
            assert_eq!(img.pixels()[y * w + x], Color32::from_rgb(r, g, b));
        }
        let mut cache = None;
        Surface::update(&mut cache, &ctx, &map, section, Some(half));
        let surface = cache.as_ref().unwrap();
        let id = surface.texture.id();
        let t = SliceTransform {
            orbit: Some(Orbit::oblique()),
            ..Default::default()
        };
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 450.));
        for curved in [true, false] {
            let view = SliceView::new(rect, section.max_km, 450., curved, t).with_depth(Some(half));
            let mesh = surface.mesh(&view);
            assert!(mesh.is_valid());
            assert_eq!(mesh.texture_id, id);
            let a = mesh.vertices.first().unwrap();
            let b = mesh.vertices.last().unwrap();
            assert_eq!(a.pos, view.project(0., 0., half));
            assert_eq!(b.pos, view.project(section.max_km, 0., -half));
            assert!(a.uv.x < b.uv.x && a.uv.y < b.uv.y);
        }
        Surface::update(&mut cache, &ctx, &map, section, Some(half));
        assert_eq!(cache.as_ref().unwrap().texture.id(), id);
        Surface::update(&mut cache, &ctx, &map, section, Some(10.));
        assert_ne!(cache.as_ref().unwrap().texture.id(), id);
        Surface::update(&mut cache, &ctx, &map, section, None);
        assert!(cache.is_none());
    }
}
