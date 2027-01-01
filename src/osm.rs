//! OpenStreetMap raster tile fetching with an in-memory and on-disk cache.
//!
//! Tiles are fetched lazily on background threads. The tile imagery itself is
//! network data and cannot be bundled; the client code is pure Rust (ureq + rustls).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::Duration;

pub const TILE_SIZE: usize = 256;
pub const MAX_TILE_ZOOM: u8 = 10;
/// Upper bound on tiles requested for one view; the zoom is lowered to respect it.
pub const MAX_TILES_PER_VIEW: usize = 400;

const USER_AGENT: &str = concat!(
    env!("CARGO_PKG_NAME"),
    "/",
    env!("CARGO_PKG_VERSION"),
    " (ham radio azimuthal map; https://github.com/)"
);

/// (zoom, x, y)
pub type TileKey = (u8, u32, u32);

/// Decoded RGB8 tile, `TILE_SIZE * TILE_SIZE * 3` bytes.
pub type TileRgb = Arc<Vec<u8>>;

#[derive(Clone)]
enum State {
    Pending,
    Loaded(TileRgb),
    Failed,
}

pub struct TileStore {
    tiles: RwLock<HashMap<TileKey, State>>,
    queue: Mutex<mpsc::Sender<TileKey>>,
    generation: AtomicU64,
    pending: AtomicU64,
    offline: AtomicU64,
}

/// Web-Mercator tile containing a location, plus the pixel offset inside it.
#[inline]
pub fn tile_pixel(lat: f64, lon: f64, z: u8) -> Option<(TileKey, usize, usize)> {
    if !(-85.0511..=85.0511).contains(&lat) {
        return None;
    }
    let n = (1u32 << z) as f64;
    let xt = (lon + 180.0) / 360.0 * n;
    let lat_r = lat.to_radians();
    let yt = (1.0 - (lat_r.tan() + 1.0 / lat_r.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    let xi = xt.floor();
    let yi = yt.floor();
    if xi < 0.0 || yi < 0.0 || xi >= n || yi >= n {
        return None;
    }
    let px = ((xt - xi) * TILE_SIZE as f64) as usize;
    let py = ((yt - yi) * TILE_SIZE as f64) as usize;
    Some((
        (z, xi as u32, yi as u32),
        px.min(TILE_SIZE - 1),
        py.min(TILE_SIZE - 1),
    ))
}

impl TileStore {
    /// Start the store with `workers` background fetch threads. `on_change` is
    /// called whenever a tile finishes loading.
    pub fn new(workers: usize, on_change: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        let (tx, rx) = mpsc::channel::<TileKey>();
        let rx = Arc::new(Mutex::new(rx));
        let store = Arc::new(Self {
            tiles: RwLock::new(HashMap::new()),
            queue: Mutex::new(tx),
            generation: AtomicU64::new(0),
            pending: AtomicU64::new(0),
            offline: AtomicU64::new(0),
        });
        let on_change = Arc::new(on_change);
        let cache_dir = cache_dir();
        for _ in 0..workers.max(1) {
            let rx = Arc::clone(&rx);
            let store = Arc::clone(&store);
            let on_change = Arc::clone(&on_change);
            let cache_dir = cache_dir.clone();
            std::thread::Builder::new()
                .name("osm-tile-fetch".into())
                .spawn(move || loop {
                    let key = {
                        let guard = rx.lock().unwrap();
                        match guard.recv() {
                            Ok(k) => k,
                            Err(_) => return,
                        }
                    };
                    // Cache hits also decode tiles and advance the download count.
                    let result = crate::priority::retry(|| fetch_tile(key, cache_dir.as_deref()));
                    let state = match result {
                        Ok(rgb) => {
                            store.offline.store(0, Ordering::Relaxed);
                            State::Loaded(Arc::new(rgb))
                        }
                        Err(e) => {
                            log::warn!("tile {:?} failed: {e}", key);
                            store.offline.fetch_add(1, Ordering::Relaxed);
                            State::Failed
                        }
                    };
                    store.tiles.write().unwrap().insert(key, state);
                    store.pending.fetch_sub(1, Ordering::Relaxed);
                    store.generation.fetch_add(1, Ordering::Relaxed);
                    on_change();
                })
                .expect("spawn tile worker");
        }
        store
    }

    /// Monotonic counter bumped whenever tile contents change.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    pub fn pending_count(&self) -> u64 {
        self.pending.load(Ordering::Relaxed)
    }

    /// Consecutive failures, a rough "we appear to be offline" signal.
    pub fn consecutive_failures(&self) -> u64 {
        self.offline.load(Ordering::Relaxed)
    }

    pub fn loaded_count(&self) -> usize {
        self.tiles
            .read()
            .unwrap()
            .values()
            .filter(|s| matches!(s, State::Loaded(_)))
            .count()
    }

    /// Queue any of `keys` that are not yet known.
    pub fn request(&self, keys: impl IntoIterator<Item = TileKey>) {
        let mut map = self.tiles.write().unwrap();
        let tx = self.queue.lock().unwrap();
        for k in keys {
            if let std::collections::hash_map::Entry::Vacant(e) = map.entry(k) {
                e.insert(State::Pending);
                self.pending.fetch_add(1, Ordering::Relaxed);
                let _ = tx.send(k);
            }
        }
    }

    /// Forget failed tiles so they are retried (e.g. after reconnecting).
    pub fn retry_failed(&self) {
        let mut map = self.tiles.write().unwrap();
        map.retain(|_, s| !matches!(s, State::Failed));
        self.offline.store(0, Ordering::Relaxed);
    }

    /// Copy of all loaded tiles at one zoom, for a lock-free compose pass.
    pub fn snapshot(&self, z: u8) -> HashMap<TileKey, TileRgb> {
        self.tiles
            .read()
            .unwrap()
            .iter()
            .filter_map(|(k, s)| match s {
                State::Loaded(t) if k.0 == z => Some((*k, Arc::clone(t))),
                _ => None,
            })
            .collect()
    }
}

/// Which tiles a pixel grid touches at zoom `z` (sampled on a coarse stride).
pub fn tiles_needed(grid: &crate::raster::PixelGrid, z: u8) -> HashSet<TileKey> {
    let [width, height] = grid.size;
    let stride = (width.max(height) / 192).max(1);
    let mut set = HashSet::new();
    let mut j = 0;
    while j < height {
        let mut i = 0;
        while i < width {
            let [lat, lon] = grid.coords[j * width + i];
            if !lat.is_nan() {
                if let Some((key, _, _)) = tile_pixel(lat as f64, lon as f64, z) {
                    set.insert(key);
                }
            }
            i += stride;
        }
        j += stride;
    }
    // Stride sampling can miss tiles at edges; add the 8-neighbourhood of each hit
    // only when the view is zoomed in enough that it stays cheap.
    if set.len() < 64 {
        let n = 1u32 << z;
        let extra: Vec<TileKey> = set
            .iter()
            .flat_map(|&(z, x, y)| {
                let mut v = Vec::new();
                for dx in -1i64..=1 {
                    for dy in -1i64..=1 {
                        let nx = (x as i64 + dx).rem_euclid(n as i64) as u32;
                        let ny = y as i64 + dy;
                        if ny >= 0 && ny < n as i64 {
                            v.push((z, nx, ny as u32));
                        }
                    }
                }
                v
            })
            .collect();
        set.extend(extra);
    }
    set
}

fn cache_dir() -> Option<PathBuf> {
    crate::cache::dir("tiles")
}

fn fetch_tile(key: TileKey, cache: Option<&std::path::Path>) -> Result<Vec<u8>, String> {
    let (z, x, y) = key;
    let path = cache.map(|c| {
        c.join(format!("{z}"))
            .join(format!("{x}"))
            .join(format!("{y}.png"))
    });
    if let Some(p) = &path {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(rgb) = decode_png(&bytes) {
                return Ok(rgb);
            }
        }
    }
    let url = format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png");
    crate::job_log::download_task(format!("Download · OpenStreetMap tile {z}/{x}/{y}"), || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(USER_AGENT)
            .build()
            .into();
        let client = crate::priority::http(agent)?;
        let mut resp = client.get(&url).call().map_err(|e| e.to_string())?;
        let bytes = crate::realtime::response_bytes(&mut resp, 4 * 1024 * 1024)?;
        let rgb = decode_png(&bytes)?;
        if let Some(p) = &path {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(p, &bytes);
        }
        Ok(rgb)
    })
}

fn decode_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    if img.width() as usize != TILE_SIZE || img.height() as usize != TILE_SIZE {
        return Err(format!(
            "unexpected tile size {}x{}",
            img.width(),
            img.height()
        ));
    }
    Ok(img.into_rgb8().into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_math_matches_slippy_map_convention() {
        // Zoom 0: everything is tile (0,0,0).
        let (k, _, _) = tile_pixel(51.5, -0.1, 0).unwrap();
        assert_eq!(k, (0, 0, 0));
        // London at zoom 10 is tile x=511, y=340.
        let (k, _, _) = tile_pixel(51.5074, -0.1278, 10).unwrap();
        assert_eq!(k, (10, 511, 340));
        // Polar regions are outside Web Mercator.
        assert!(tile_pixel(89.0, 0.0, 3).is_none());
        assert!(tile_pixel(-86.0, 0.0, 3).is_none());
    }
}
