//! High-resolution elevation around a location: a 3 × 3 block of Mapzen
//! terrarium tiles at zoom 14 (about 6 m a pixel at mid latitudes; the
//! source data is 10 m in the United States and about 30 m elsewhere).
//! The tiles are kept in one directory for every location, so places near
//! each other share them.

use crate::geo::LatLon;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const ZOOM: u8 = 14;
const TILE: usize = 256;
/// Tiles each side of the one the location is in.
const REACH: i64 = 1;

type Key = (u8, u32, u32);

/// The tiles around `center`: its own and its eight neighbours.
pub fn tiles_for(center: LatLon) -> Option<Vec<Key>> {
    let (z, tx, ty) = crate::terrain::tile_key(center, ZOOM)?;
    let n = 1i64 << z;
    let mut out = Vec::new();
    for dy in -REACH..=REACH {
        for dx in -REACH..=REACH {
            let y = ty as i64 + dy;
            if y < 0 || y >= n {
                return None;
            }
            out.push((z, (tx as i64 + dx).rem_euclid(n) as u32, y as u32));
        }
    }
    Some(out)
}

fn tile_path(dir: &Path, (z, x, y): Key) -> PathBuf {
    dir.join(format!("{z}")).join(format!("{x}")).join(format!("{y}.png"))
}

/// Whether every tile around `center` is in `dir`.
pub fn saved(dir: &Path, center: LatLon) -> bool {
    tiles_for(center).is_some_and(|t| t.iter().all(|k| tile_path(dir, *k).exists()))
}

/// Elevation around a point: a square grid in the Web-Mercator pixel grid,
/// north row first.
pub struct Patch {
    /// Pixels a side.
    pub n: usize,
    /// Metres above sea level.
    pub heights: Vec<f32>,
    /// Global pixel coordinates of the grid's first pixel.
    origin: (f64, f64),
}

impl Patch {
    /// Read the tiles around `center` from `dir`. None when one is missing.
    pub fn load(dir: &Path, center: LatLon) -> Option<Self> {
        let keys = tiles_for(center)?;
        let side = (2 * REACH + 1) as usize;
        let n = side * TILE;
        let mut heights = vec![0.0; n * n];
        for (k, key) in keys.iter().enumerate() {
            let bytes = std::fs::read(tile_path(dir, *key)).ok()?;
            let tile = crate::terrain::decode_terrarium(&bytes).ok()?;
            let (ty, tx) = (k / side, k % side);
            for row in 0..TILE {
                let at = (ty * TILE + row) * n + tx * TILE;
                heights[at..at + TILE].copy_from_slice(&tile[row * TILE..(row + 1) * TILE]);
            }
        }
        // The block's first tile may be across the date line from the
        // centre's: measure from the centre's own tile.
        let (_, tx, ty) = crate::terrain::tile_key(center, ZOOM)?;
        Some(Self {
            n,
            heights,
            origin: (
                (tx as f64 - REACH as f64) * TILE as f64,
                (ty as f64 - REACH as f64) * TILE as f64,
            ),
        })
    }

    /// Height at `p`, metres above sea level, from the nearest pixel.
    pub fn height_at(&self, p: LatLon) -> Option<f32> {
        let (x, y) = crate::terrain::mercator_px(p, ZOOM)?;
        let (i, j) = ((x - self.origin.0).floor(), (y - self.origin.1).floor());
        let inside = |v: f64| v >= 0.0 && (v as usize) < self.n;
        (inside(i) && inside(j)).then(|| self.heights[j as usize * self.n + i as usize])
    }

    /// The grid as points for the 3-D view: metres east, north and up of
    /// `center` and its ground, coloured by height and shaded by slope.
    pub fn points(&self, center: LatLon) -> crate::cloud3d::Points {
        let n = self.n;
        let (cx, cy) = crate::terrain::mercator_px(center, ZOOM).unwrap_or((0.0, 0.0));
        // Ground metres per pixel at the centre's latitude.
        let m_px = 40_075_016.686 * center.lat.to_radians().cos() / ((1u64 << ZOOM) as f64 * TILE as f64);
        let base = self.height_at(center).unwrap_or(0.0);
        let (lo, hi) = self.range();
        let span = (hi - lo).max(20.0);
        let at = |i: usize, j: usize| self.heights[j.min(n - 1) * n + i.min(n - 1)];
        let mut data = Vec::with_capacity(n * n * crate::cloud3d::VERTEX_BYTES);
        for j in 0..n {
            for i in 0..n {
                let h = at(i, j);
                let east = ((i as f64 + 0.5 + self.origin.0 - cx) * m_px) as f32;
                let north = (-(j as f64 + 0.5 + self.origin.1 - cy) * m_px) as f32;
                for v in [east, north, h - base] {
                    data.extend_from_slice(&v.to_le_bytes());
                }
                // Lit from the north-west.
                let dx = (at(i + 1, j) - at(i.saturating_sub(1), j)) / (2.0 * m_px as f32);
                let dy = (at(i, j.saturating_sub(1)) - at(i, j + 1)) / (2.0 * m_px as f32);
                let shade = (0.75 + 0.9 * (-dx + dy) / (1.0 + dx * dx + dy * dy).sqrt()).clamp(0.35, 1.25);
                let c = crate::terrain::elevation_color((h - lo) / span);
                data.extend_from_slice(&[
                    (c[0] * shade).clamp(0.0, 255.0) as u8,
                    (c[1] * shade).clamp(0.0, 255.0) as u8,
                    (c[2] * shade).clamp(0.0, 255.0) as u8,
                    255,
                ]);
            }
        }
        crate::cloud3d::Points::new(data, m_px as f32)
    }

    /// Lowest and highest ground in the patch, metres above sea level.
    pub fn range(&self) -> (f32, f32) {
        self.heights
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &h| {
                (lo.min(h), hi.max(h))
            })
    }
}

#[derive(Default)]
struct State {
    running: HashSet<Key>,
    failed: HashSet<Key>,
}

/// Background downloads of the tiles around locations.
#[derive(Clone, Default)]
pub struct DemFetch {
    state: Arc<Mutex<State>>,
}

impl DemFetch {
    /// The key a download around `center` goes by: its middle tile.
    fn key(center: LatLon) -> Option<Key> {
        crate::terrain::tile_key(center, ZOOM)
    }

    pub fn is_running(&self, center: LatLon) -> bool {
        Self::key(center).is_some_and(|k| self.state.lock().unwrap().running.contains(&k))
    }

    pub fn failed(&self, center: LatLon) -> bool {
        Self::key(center).is_some_and(|k| self.state.lock().unwrap().failed.contains(&k))
    }

    pub fn running_count(&self) -> usize {
        self.state.lock().unwrap().running.len()
    }

    /// Download the tiles around `center` into `dir` unless they are there
    /// or on the way. `again` retries after a failure.
    pub fn start(&self, dir: &Path, center: LatLon, again: bool, notify: impl Fn() + Send + 'static) {
        let (Some(key), Some(tiles)) = (Self::key(center), tiles_for(center)) else {
            return;
        };
        if saved(dir, center) {
            return;
        }
        {
            let mut st = self.state.lock().unwrap();
            if st.running.contains(&key) || (st.failed.contains(&key) && !again) {
                return;
            }
            st.failed.remove(&key);
            st.running.insert(key);
        }
        let state = Arc::clone(&self.state);
        let dir = dir.to_path_buf();
        std::thread::spawn(move || {
            let label = format!("Elevation tiles · {:.4}, {:.4}", center.lat, center.lon);
            let ok = crate::priority::run(label, || {
                tiles.iter().try_for_each(|t| crate::terrain::fetch_tile(*t, Some(&dir)).map(|_| ()))
            }).is_ok();
            {
                let mut st = state.lock().unwrap();
                st.running.remove(&key);
                if !ok {
                    st.failed.insert(key);
                }
            }
            notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_is_read_from_saved_tiles_and_centred_on_the_location() {
        let dir = std::env::temp_dir().join(format!("azdem_{}", std::process::id()));
        let center = LatLon::new(50.4789, -4.4831);
        let keys = tiles_for(center).unwrap();
        assert_eq!(keys.len(), 9);
        assert!(!saved(&dir, center));
        // Each tile is a flat plain, starting at 100.25 m and rising in 10 m steps.
        for (k, key) in keys.iter().enumerate() {
            let h = 100 + 10 * k as u32 + 32768;
            let img = image::RgbImage::from_pixel(256, 256, image::Rgb([(h >> 8) as u8, (h & 255) as u8, 64]));
            let path = tile_path(&dir, *key);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            img.save(&path).unwrap();
        }
        assert!(saved(&dir, center));
        let patch = Patch::load(&dir, center).unwrap();
        assert_eq!(patch.n, 768);
        // The location is in the middle tile.
        assert_eq!(patch.height_at(center), Some(140.25));
        assert_eq!(patch.range(), (100.25, 180.25));
        let points = patch.points(center);
        assert_eq!(points.count, 768 * 768);
        // A pixel of the middle tile lies on the location's ground level,
        // within a tile's width of it.
        let (x, y) = crate::terrain::mercator_px(center, ZOOM).unwrap();
        let (i, j) = ((x - patch.origin.0) as usize, (y - patch.origin.1) as usize);
        let at = (j * 768 + i) * crate::cloud3d::VERTEX_BYTES;
        let f = |k: usize| f32::from_le_bytes(points.data[at + 4 * k..at + 4 * k + 4].try_into().unwrap());
        assert!(f(0).abs() < 10.0 && f(1).abs() < 10.0 && f(2) == 0.0, "{} {} {}", f(0), f(1), f(2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
