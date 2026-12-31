//! CPU raster pipeline: reproject the basemap (and optional OSM tiles) into the
//! azimuthal-equidistant disc, then shade the night side.

use crate::geo::{AzEq, LatLon};
use crate::osm::{tile_pixel, TileStore, TILE_SIZE};
use crate::realtime::Colormap;
use rayon::prelude::*;

mod field;
mod gradient;
mod grid;
pub use field::{FieldMode, Vectors};
pub use gradient::Gradient;
pub use grid::{Grid, Polar};

const NE1_JPEG: &[u8] = include_bytes!("../assets/ne1_4096.jpg");
const LANDMASK_PNG: &[u8] = include_bytes!("../assets/landmask_2048.png");

/// Equirectangular land/sea mask rasterised from Natural Earth 1:50m land polygons.
pub struct LandMask {
    width: usize,
    height: usize,
    land: Vec<bool>,
}

impl LandMask {
    pub fn embedded() -> Self {
        let img = image::load_from_memory_with_format(LANDMASK_PNG, image::ImageFormat::Png)
            .expect("embedded land mask decodes")
            .into_luma8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        let land = img.into_raw().into_iter().map(|v| v > 127).collect();
        Self {
            width: w,
            height: h,
            land,
        }
    }

    #[inline]
    pub fn is_land(&self, lat: f32, lon: f32) -> bool {
        let u = ((lon as f64 + 180.0) / 360.0 * self.width as f64) as i64;
        let v = ((90.0 - lat as f64) / 180.0 * self.height as f64) as i64;
        let x = u.rem_euclid(self.width as i64) as usize;
        let y = v.clamp(0, self.height as i64 - 1) as usize;
        self.land[y * self.width + x]
    }
}

/// Equirectangular RGB basemap covering the whole globe.
pub struct Basemap {
    pub width: usize,
    pub height: usize,
    rgb: Vec<u8>,
}

impl Basemap {
    pub fn embedded() -> Self {
        let img = image::load_from_memory_with_format(NE1_JPEG, image::ImageFormat::Jpeg)
            .expect("embedded Natural Earth basemap decodes")
            .into_rgb8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        Self {
            width: w,
            height: h,
            rgb: img.into_raw(),
        }
    }

    #[inline]
    fn texel(&self, x: usize, y: usize) -> [f32; 3] {
        let i = (y * self.width + x) * 3;
        [
            self.rgb[i] as f32,
            self.rgb[i + 1] as f32,
            self.rgb[i + 2] as f32,
        ]
    }

    /// Bilinear sample at a geographic location.
    #[inline]
    pub fn sample(&self, lat: f32, lon: f32) -> [f32; 3] {
        let u = (lon as f64 + 180.0) / 360.0 * self.width as f64 - 0.5;
        let v = (90.0 - lat as f64) / 180.0 * self.height as f64 - 0.5;
        let x0f = u.floor();
        let y0f = v.floor();
        let fx = (u - x0f) as f32;
        let fy = (v - y0f) as f32;
        let x0 = (x0f as i64).rem_euclid(self.width as i64) as usize;
        let x1 = (x0 + 1) % self.width;
        let y0 = (y0f as i64).clamp(0, self.height as i64 - 1) as usize;
        let y1 = (y0 + 1).min(self.height - 1);
        let a = self.texel(x0, y0);
        let b = self.texel(x1, y0);
        let c = self.texel(x0, y1);
        let d = self.texel(x1, y1);
        let mut out = [0.0f32; 3];
        for k in 0..3 {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bot = c[k] + (d[k] - c[k]) * fx;
            out[k] = top + (bot - top) * fy;
        }
        out
    }
}

/// Geographic coordinates of every pixel of a square map image.
///
/// Recomputed only when the centre, zoom or pixel size changes. Pixels outside
/// the disc hold NaN.
pub struct PixelGrid {
    pub size: [usize; 2],
    /// Interleaved (lat, lon) in degrees, row major.
    pub coords: Vec<[f32; 2]>,
    pub max_c: f64,
}

impl PixelGrid {
    /// `top_az_deg` is the true azimuth drawn at the top of the image.
    pub fn compute(center: LatLon, max_c: f64, size: usize, top_az_deg: f64) -> Self {
        let proj = AzEq::new(center);
        let (st, ct) = top_az_deg.to_radians().sin_cos();
        let half = size as f64 / 2.0;
        let scale = max_c / half; // radians per pixel
        let coords: Vec<[f32; 2]> = (0..size * size)
            .into_par_iter()
            .map(|idx| {
                let i = idx % size;
                let j = idx / size;
                let x = (i as f64 + 0.5 - half) * scale;
                let y = -(j as f64 + 0.5 - half) * scale;
                if x * x + y * y > max_c * max_c {
                    return [f32::NAN, f32::NAN];
                }
                let (x, y) = (x * ct + y * st, -x * st + y * ct);
                match proj.inverse(x, y) {
                    Some(p) => [p.lat as f32, p.lon as f32],
                    None => [f32::NAN, f32::NAN],
                }
            })
            .collect();
        Self {
            size: [size; 2],
            coords,
            max_c,
        }
    }

    /// The pixels of the split view's second map: `alt` is laid out for an
    /// image of the given width and height. Pixels off the globe, or past the top and
    /// bottom of the Mercator world, hold NaN.
    pub fn compute_alt(alt: crate::layers::Alt, size: [usize; 2]) -> Self {
        use crate::layers::Alt;
        let [width, height] = size;
        let [cx, cy] = size.map(|n| n as f64 / 2.0);
        let coords: Vec<[f32; 2]> = (0..width * height)
            .into_par_iter()
            .map(|idx| {
                let (i, j) = (idx % width, idx / width);
                match alt.inverse(i as f64 + 0.5 - cx, j as f64 + 0.5 - cy) {
                    Some(p) => [p.lat as f32, p.lon as f32],
                    None => [f32::NAN, f32::NAN],
                }
            })
            .collect();
        // Sized so that `degrees_per_pixel` holds at the middle of the picture.
        let deg_per_px = match alt {
            Alt::Mercator { world_px, .. } => 360.0 / world_px,
            Alt::Globe { radius_px, .. } => (1.0 / radius_px).to_degrees(),
        };
        Self {
            size,
            coords,
            max_c: (deg_per_px * cx).to_radians(),
        }
    }

    /// Degrees of longitude per pixel at the map centre (used to pick an OSM zoom).
    pub fn degrees_per_pixel(&self) -> f64 {
        (2.0 * self.max_c).to_degrees() / self.size[0] as f64
    }
}

/// Limits in the original grid units, before any colour scaling.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ValueRange {
    pub low: f32,
    pub high: f32,
}

impl ValueRange {
    pub fn of_values(values: &[f32]) -> Option<Self> {
        let (low, high) = values
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        low.is_finite().then_some(Self { low, high })
    }

    pub fn symmetric(self) -> Self {
        if self.low == self.high {
            return self;
        }
        let high = self.low.abs().max(self.high.abs());
        Self { low: -high, high }
    }

    #[inline]
    fn normalized(self, value: f32) -> f32 {
        if self.low == self.high {
            0.5
        } else {
            ((value as f64 - self.low as f64) / (self.high as f64 - self.low as f64)) as f32
        }
    }
}

pub struct Overlay<'a> {
    pub grid: &'a Grid,
    pub mode: FieldMode,
    pub contour_levels: u8,
    pub vectors: Option<&'a Vectors>,
    pub map: Colormap,
    pub gradient: Gradient,
    pub opacity: f32,
    pub threshold: Option<ValueRange>,
    pub scale: Option<ValueRange>,
}

impl Overlay<'_> {
    #[inline]
    fn in_range(&self, v: f32) -> bool {
        v.is_finite() && self.threshold.is_none_or(|r| (r.low..=r.high).contains(&v))
    }

    #[inline]
    pub fn value(&self, p: LatLon) -> Option<f32> {
        // Filter the interpolated sample. Masking grid nodes before sampling
        // would change nearby values and leave gaps along threshold edges.
        let v = match self.vectors {
            Some(field) => field.magnitude(p)?,
            None => self.grid.sample(self.map, p),
        };
        self.in_range(v).then_some(v)
    }

    #[inline]
    fn rgba(&self, lat: f32, lon: f32) -> Option<([f32; 3], f32)> {
        let v = self.value(LatLon::new(lat as f64, lon as f64))?;
        let (t, alpha) = self.map.transfer(v)?;
        let t = self.scale.map_or(t, |scale| scale.normalized(v).clamp(0., 1.));
        let color = self.map.color(t, self.gradient);
        Some((color, alpha * self.opacity))
    }
}

/// Options for one composite pass.
pub struct ComposeOptions<'a> {
    pub basemap: &'a Basemap,
    pub tiles: Option<(&'a TileStore, u8)>,
    pub subsolar: Option<LatLon>,
    /// Tint land dark and sea blue to emphasise salt-water reflection points.
    pub land_mask: Option<&'a LandMask>,
    /// Real-time grids painted over everything else, in order.
    pub overlays: Vec<Overlay<'a>>,
}

/// Produce premultiplied RGBA8 for the grid.
pub fn compose(grid: &PixelGrid, opts: &ComposeOptions) -> Vec<u8> {
    let n = grid.coords.len();
    let mut out = vec![0u8; n * 4];
    let sun = opts.subsolar.map(|s| {
        let d = s.lat.to_radians();
        (d.sin() as f32, d.cos() as f32, s.lon as f32)
    });
    let tile_cache = opts.tiles.map(|(store, z)| (store.snapshot(z), z));

    out.par_chunks_mut(4 * grid.size[0])
        .enumerate()
        .for_each(|(j, row)| {
            for i in 0..grid.size[0] {
                let [lat, lon] = grid.coords[j * grid.size[0] + i];
                if lat.is_nan() {
                    continue;
                }
                let mut rgb = opts.basemap.sample(lat, lon);
                if let Some((snap, z)) = &tile_cache {
                    if let Some((key, px, py)) = tile_pixel(lat as f64, lon as f64, *z) {
                        if let Some(t) = snap.get(&key) {
                            let k = (py * TILE_SIZE + px) * 3;
                            rgb = [t[k] as f32, t[k + 1] as f32, t[k + 2] as f32];
                        }
                    }
                }
                if let Some(mask) = opts.land_mask {
                    if mask.is_land(lat, lon) {
                        rgb = [
                            rgb[0] * 0.55 + 60.0 * 0.45,
                            rgb[1] * 0.55 + 50.0 * 0.45,
                            rgb[2] * 0.55 + 42.0 * 0.45,
                        ];
                    } else {
                        rgb = [
                            rgb[0] * 0.65 + 30.0 * 0.35,
                            rgb[1] * 0.65 + 110.0 * 0.35,
                            rgb[2] * 0.65 + 210.0 * 0.35,
                        ];
                    }
                }
                if let Some((sin_d, cos_d, sun_lon)) = sun {
                    let lat_r = lat.to_radians();
                    let dlon = (lon - sun_lon).to_radians();
                    let sin_elev = lat_r.sin() * sin_d + lat_r.cos() * cos_d * dlon.cos();
                    let elev = sin_elev.clamp(-1.0, 1.0).asin().to_degrees();
                    let f = night_factor(elev);
                    if f < 1.0 {
                        // Darken and cool the colour slightly.
                        rgb[0] *= f * 0.92;
                        rgb[1] *= f * 0.95;
                        rgb[2] *= f;
                    }
                }
                for overlay in &opts.overlays {
                    if matches!(overlay.mode, FieldMode::Contours | FieldMode::Vector) {
                        continue;
                    }
                    if let Some((col, alpha)) = overlay.rgba(lat, lon) {
                        for k in 0..3 {
                            rgb[k] = rgb[k] * (1.0 - alpha) + col[k] * alpha;
                        }
                    }
                }
                let o = i * 4;
                row[o] = rgb[0].round().clamp(0.0, 255.0) as u8;
                row[o + 1] = rgb[1].round().clamp(0.0, 255.0) as u8;
                row[o + 2] = rgb[2].round().clamp(0.0, 255.0) as u8;
                row[o + 3] = 255;
            }
        });
    for overlay in &opts.overlays {
        if overlay.mode == FieldMode::Contours {
            field::contours(grid, overlay, &mut out);
        }
    }
    out
}

/// Brightness multiplier as a function of solar elevation (degrees).
/// Full daylight above the horizon, fading through twilight to 0.45 at -12°.
#[inline]
fn night_factor(elev_deg: f32) -> f32 {
    const DARK: f32 = 0.45;
    if elev_deg >= 0.0 {
        1.0
    } else if elev_deg <= -12.0 {
        DARK
    } else {
        let t = (-elev_deg / 12.0).clamp(0.0, 1.0);
        let s = t * t * (3.0 - 2.0 * t);
        1.0 - (1.0 - DARK) * s
    }
}

/// Choose an OSM zoom level whose pixel density roughly matches the map's.
pub fn osm_zoom_for(grid: &PixelGrid, max_zoom: u8) -> u8 {
    let dpp = grid.degrees_per_pixel().max(1e-9);
    let z = (360.0 / (TILE_SIZE as f64 * dpp)).log2().floor();
    z.clamp(0.0, max_zoom as f64) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn threshold_filters_interpolated_physical_values_before_colour_scaling() {
        let grid = Grid::Regular(std::sync::Arc::new(crate::realtime::LatLonGrid {
            nlat: 1,
            nlon: 4,
            lat0: 0.,
            lon0: 0.,
            dlat: 1.,
            dlon: 90.,
            values: vec![0., 8., 16., f32::NAN],
        }));
        let mut layer = Overlay {
            mode: FieldMode::Value,
            contour_levels: 11,
            vectors: None,
            gradient: Gradient::Native,
            grid: &grid,
            map: Colormap::Profile { lo_milli: 0, hi_milli: 1000 },
            scale: ValueRange::of_values(grid.values()),
            threshold: Some(ValueRange { low: 4., high: 12. }),
            opacity: 0.5,
        };
        for lon in [0., 44., 136., 180., 270.] {
            assert!(layer.rgba(0., lon).is_none(), "lon {lon}");
            assert!(layer.value(LatLon::new(0., lon as f64)).is_none());
        }
        for (lon, fraction) in [(45., 0.25), (90., 0.5), (135., 0.75)] {
            let (color, alpha) = layer.rgba(0., lon).unwrap();
            assert_eq!(color, crate::realtime::spectral(fraction));
            assert_eq!(alpha, 0.65 * 0.5);
        }
        layer.gradient = Gradient::Grayscale;
        assert_eq!(layer.value(LatLon::new(0., 45.)), Some(4.));
        assert_eq!(layer.rgba(0., 45.), Some(([63.75; 3], 0.325)));
        layer.gradient = Gradient::Native;
        layer.threshold = None;
        assert!(layer.rgba(0., 0.).is_some());
        assert!(layer.rgba(0., 270.).is_none());
        layer.scale = Some(ValueRange { low: 8., high: 8. });
        assert_eq!(layer.rgba(0., 90.).unwrap().0, crate::realtime::spectral(0.5));
        assert!(layer.rgba(0., 270.).is_none());
    }

    #[test]
    fn basemap_decodes_and_samples() {
        let b = Basemap::embedded();
        assert_eq!(b.width, 4096);
        assert_eq!(b.height, 2048);
        // Mid-Pacific should be bluish; central Sahara should be brownish/yellow.
        let sea = b.sample(0.0, -150.0);
        assert!(sea[2] > sea[0], "ocean sample {sea:?}");
        let sahara = b.sample(23.0, 10.0);
        assert!(sahara[0] > sahara[2], "sahara sample {sahara:?}");
    }

    #[test]
    fn land_mask_knows_land_from_sea() {
        let m = LandMask::embedded();
        assert!(m.is_land(48.0, 10.0), "Bavaria is land");
        assert!(m.is_land(-25.0, 135.0), "central Australia is land");
        assert!(!m.is_land(0.0, -150.0), "mid-Pacific is sea");
        assert!(!m.is_land(55.0, -30.0), "North Atlantic is sea");
    }

    #[test]
    fn rectangular_maps_sample_pixel_centres_on_both_axes() {
        use crate::layers::Alt;
        for [width, height] in [[301, 91], [91, 301]] {
            for alt in [
                Alt::Mercator { lon0: 179., y0: 0., world_px: 301. },
                Alt::Globe { center: LatLon::new(22., 75.), radius_px: 170. },
            ] {
                let grid = PixelGrid::compute_alt(alt, [width, height]);
                assert_eq!(grid.coords.len(), width * height);
                for i in [0, width - 1, width * height / 2, width * height - 1] {
                    let [lat, lon] = grid.coords[i];
                    let ((x, y), _) = alt.forward(LatLon::new(lat as f64, lon as f64));
                    assert!((x + (width / 2) as f64 - (i % width) as f64).abs() < 0.001);
                    assert!((y + (height / 2) as f64 - (i / width) as f64).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn grid_has_disc_shape() {
        let g = PixelGrid::compute(LatLon::new(0.0, 0.0), PI, 64, 0.0);
        assert!(g.coords[0][0].is_nan(), "corner outside the disc");
        let c = g.coords[32 * 64 + 32];
        assert!(
            c[0].abs() < 3.0 && c[1].abs() < 3.0,
            "centre pixel near 0,0: {c:?}"
        );
        // Half-way from the centre to the rim (90 deg north of the centre) is the pole.
        let mid = g.coords[16 * 64 + 32];
        assert!(mid[0] > 85.0, "north pole half-way up: {mid:?}");
        // The top of the disc is the antipode side: back down near the equator at lon 180.
        let top = g.coords[64 + 32];
        assert!(
            top[0].abs() < 15.0 && top[1].abs() > 170.0,
            "top is past the pole: {top:?}"
        );
    }

    #[test]
    fn night_factor_is_monotonic() {
        assert_eq!(night_factor(5.0), 1.0);
        assert!(night_factor(-3.0) < 1.0 && night_factor(-3.0) > night_factor(-9.0));
        assert_eq!(night_factor(-20.0), 0.45);
    }

    #[test]
    fn osm_zoom_scales_with_zoom() {
        let world = PixelGrid::compute(LatLon::new(0.0, 0.0), PI, 2048, 0.0);
        let close = PixelGrid::compute(LatLon::new(0.0, 0.0), 5f64.to_radians(), 2048, 0.0);
        assert_eq!(osm_zoom_for(&world, 12), 3);
        assert!(osm_zoom_for(&close, 12) >= 8);
    }
}
