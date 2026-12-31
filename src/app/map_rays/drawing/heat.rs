//! Relative density of visible ground returns. Deposit every return, including
//! coincident ones, before smoothing. Empty parts of the map stay transparent.
use super::{gpu::Camera, Pen};
use crate::{layers::Alt, raster::Gradient};
use egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

#[derive(Default)]
pub(super) struct Heat {
    image: Option<(Camera, Option<TextureHandle>)>,
    transparency: Vec<u8>,
}

impl Heat {
    pub(super) fn draw(
        &mut self,
        painter: &Painter,
        camera: Camera,
        pens: &[Pen],
        points: impl Iterator<Item = (Pos2, usize)>,
    ) {
        if self.image.as_ref().is_none_or(|(old, _)| *old != camera)
            || self
                .transparency
                .iter()
                .copied()
                .ne(pens.iter().map(|p| p.transparency))
        {
            self.transparency = pens.iter().map(|p| p.transparency).collect();
            let visible = points.filter_map(|(p, index)| {
                let alpha = pens[index].opacity();
                (alpha > 0.).then_some((p, alpha))
            });
            let image = density(camera, visible).map(|image| {
                if let Some((_, Some(mut texture))) = self.image.take() {
                    texture.set(image, TextureOptions::LINEAR);
                    texture
                } else {
                    painter.ctx().load_texture(
                        "ground return density",
                        image,
                        TextureOptions::LINEAR,
                    )
                }
            });
            self.image = Some((camera, image));
        }
        if let Some((_, Some(image))) = &self.image {
            painter.image(
                image.id(),
                camera.rect(),
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
}

fn density(camera: Camera, points: impl Iterator<Item = (Pos2, f32)>) -> Option<ColorImage> {
    let rect = camera.rect();
    // One bin per four logical points keeps both the upload and the convolution small.
    let [w, h] = crate::layers::texture_size(rect, 0.25, 640);
    let step = rect.size() / egui::vec2(w as f32, h as f32);
    // X counts every visible return equally. Y accumulates opacity so the
    // layer sliders affect the blend without distorting relative density.
    let mut bins = vec![Vec2::ZERO; w * h];
    let mut any = false;
    for (p, alpha) in points.filter(|&(p, _)| rect.contains(p)) {
        any = true;
        let xy = (p - rect.min) / step - egui::Vec2::splat(0.5);
        let x = xy.x.floor() as isize;
        let y = xy.y.floor() as isize;
        let (a, b) = (xy.x - x as f32, xy.y - y as f32);
        for (j, dy) in [(y, 1. - b), (y + 1, b)] {
            for (i, dx) in [(x, 1. - a), (x + 1, a)] {
                if (j as usize) < h && (i as usize) < w {
                    bins[j as usize * w + i as usize] += egui::vec2(1., alpha) * (dx * dy);
                }
            }
        }
    }
    if !any {
        return None;
    }
    // Separable Gaussian approximation. Cost is independent of the number of rays.
    let mut tmp = vec![Vec2::ZERO; w * h];
    blur(&bins, &mut tmp, 1, w);
    blur(&tmp, &mut bins, w, h);
    let peak = bins.iter().map(|v| v.x).fold(0., f32::max);
    let disc = match camera {
        Camera::Map(m) => match m.alt {
            None => Some(m.radius_px),
            Some(Alt::Globe { radius_px, .. }) => Some(radius_px as f32),
            _ => None,
        },
        Camera::Station(..) => None,
    };
    let mut image = ColorImage::filled([w, h], Color32::TRANSPARENT);
    for (i, (v, pixel)) in bins.into_iter().zip(image.pixels_mut()).enumerate() {
        if v.x <= 0. {
            continue;
        }
        if let Some(r) = disc {
            let pos = rect.min + egui::vec2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) * step;
            if pos.distance_sq(rect.center()) > r * r {
                continue;
            }
        }
        // Compress the dynamic range so weaker clusters stay visible.
        let t = (v.x / peak).sqrt();
        *pixel = Gradient::Turbo
            .color(0.08 + 0.82 * t)
            .gamma_multiply((t * 2.2).min(1.) * (v.y / v.x));
    }
    Some(image)
}

fn blur(src: &[Vec2], dst: &mut [Vec2], stride: usize, n: usize) {
    const WEIGHTS: [f32; 5] = [1., 0.88, 0.61, 0.32, 0.14];
    for (i, &v) in src.iter().enumerate() {
        if v.x == 0. {
            continue;
        }
        let k = i / stride % n;
        dst[i] += v;
        for (d, &weight) in WEIGHTS.iter().enumerate().skip(1) {
            if k >= d {
                dst[i - d * stride] += weight * v;
            }
            if k + d < n {
                dst[i + d * stride] += weight * v;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_returns_are_hotter_and_no_returns_are_transparent() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(160., 96.));
        let camera = Camera::Station(rect, [0.; 16]);
        let a = egui::pos2(22., 22.);
        let b = egui::pos2(122., 22.);
        let img = density(camera, [a, a, a, a, b].into_iter().map(|p| (p, 1.))).unwrap();
        assert!(img[(5, 5)].r() > img[(30, 5)].r());
        assert!(img[(6, 5)].a() > 0);
        assert_eq!(img[(20, 20)], Color32::TRANSPARENT);
        assert!(density(camera, [(egui::pos2(200., 30.), 1.)].into_iter()).is_none());
    }
}
