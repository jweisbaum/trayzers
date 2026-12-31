//! The download cache holds map and elevation tiles and per-place data.
//! Soil and noise estimates can be shared across an H3 cell. Terrain profiles
//! are specific to the station coordinates. When the cache is over its size
//! limit, the files changed longest ago are deleted.

use crate::geo::LatLon;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Default and largest size of the cache.
pub const MAX_BYTES: u64 = 1 << 30;
/// Smallest limit that can be set.
pub const MIN_BYTES: u64 = 50 << 20;
/// H3 resolution the per-place data is kept at: cells of about 0.1 km².
const H3_RES: u8 = 9;

static LIMIT: AtomicU64 = AtomicU64::new(MAX_BYTES);
/// Size at the last count; `u64::MAX` before the first.
static USED: AtomicU64 = AtomicU64::new(u64::MAX);
static BUSY: AtomicBool = AtomicBool::new(false);

/// `$TRAYZERS_CACHE_DIR`, else the platform's cache directory.
pub fn root() -> Option<PathBuf> {
    crate::identity::data_dir("CACHE_DIR", dirs::cache_dir)
}

/// A directory of the cache, made if it is not there.
pub fn dir(name: &str) -> Option<PathBuf> {
    let d = root()?.join(name);
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

pub fn limit() -> u64 {
    LIMIT.load(Ordering::Relaxed)
}

pub fn set_limit(bytes: u64) {
    LIMIT.store(bytes.clamp(MIN_BYTES, MAX_BYTES), Ordering::Relaxed);
}

/// Bytes in the cache at the last count, if it has been counted.
pub fn used() -> Option<u64> {
    match USED.load(Ordering::Relaxed) {
        u64::MAX => None,
        n => Some(n),
    }
}

/// Every file under `dir` with its size and when it was last changed.
fn files(dir: &Path, out: &mut Vec<(PathBuf, u64, std::time::SystemTime)>, background: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        if background { crate::priority::wait(); }
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            files(&e.path(), out, background);
        } else if meta.is_file() {
            let at = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            out.push((e.path(), meta.len(), at));
        }
    }
}

/// Bring the cache under `limit` by deleting the files changed longest
/// ago. Returns the bytes left.
pub fn trim(root: &Path, limit: u64) -> u64 {
    let mut all = Vec::new();
    // A user-requested clear runs synchronously on the UI thread.
    let background = limit > 0;
    files(root, &mut all, background);
    let mut total: u64 = all.iter().map(|f| f.1).sum();
    if total > limit {
        all.sort_by_key(|f| f.2);
        for (path, size, _) in all {
            if background { crate::priority::wait(); }
            if total <= limit {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= size;
            }
        }
    }
    total
}

/// Count the cache and trim it to the limit, in the background. `done` is
/// called when the count is in.
pub fn check(done: impl Fn() + Send + 'static) {
    let Some(root) = root() else { return };
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        crate::priority::wait();
        let activity = crate::job_log::Job::start("Cache maintenance");
        let limit = limit();
        let used = trim(&root, limit);
        USED.store(used, Ordering::Relaxed);
        if used > limit {
            activity.fail("Could not trim the cache to its limit.");
        } else {
            activity.succeed();
        }
        BUSY.store(false, Ordering::SeqCst);
        done();
    });
}

/// Delete everything in the cache.
pub fn clear() {
    if let Some(root) = root() {
        USED.store(trim(&root, 0), Ordering::Relaxed);
    }
}

/// The file `name` of the H3 cell `p` is in.
pub fn place_file(p: LatLon, name: &str) -> Option<PathBuf> {
    let cell = crate::geo::h3::encode(p, H3_RES)?;
    Some(dir("h3")?.join(cell).join(name))
}

/// The JSON kept as `name` for the cell `p` is in.
pub fn place_json(p: LatLon, name: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(place_file(p, name)?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn put_place_json(p: LatLon, name: &str, v: &serde_json::Value) {
    if let Some(path) = place_file(p, name) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, v.to_string());
    }
}

/// Look up the profile by H3 cell, but only reuse it at the actual station.
/// The first terrain sample is just 10 m away, much smaller than a cell.
pub fn terrain(center: LatLon) -> Option<crate::terrain::TerrainResult> {
    read_terrain(&place_file(center, "terrain.aztr")?, center)
}

fn read_terrain(path: &Path, center: LatLon) -> Option<crate::terrain::TerrainResult> {
    let t = crate::terrain::TerrainResult::read_from(path).ok()?;
    (t.fractional_tiles && t.center == center && t.tiles_missing == 0).then_some(t)
}

pub fn put_terrain(t: &crate::terrain::TerrainResult) {
    if let Some(path) = place_file(t.center, "terrain.aztr") {
        let _ = crate::job_log::run("Save terrain profile", || {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            t.write_to(&path)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_terrain_needs_the_correct_origin_and_full_precision() {
        let path = std::env::temp_dir().join(format!("trayzers_cache_{}.aztr", std::process::id()));
        let center = LatLon::new(45.0, -63.0);
        let mut t = crate::terrain::TerrainResult::synthetic(center, 0.0);
        t.write_to(&path).unwrap();
        assert!(read_terrain(&path, center).is_none()); // incomplete tile coverage
        t.tiles_missing = 0;
        t.fractional_tiles = false;
        t.write_to(&path).unwrap();
        assert!(read_terrain(&path, center).is_none());
        t.fractional_tiles = true;
        t.write_to(&path).unwrap();
        assert!(read_terrain(&path, center).is_some());
        assert!(read_terrain(&path, LatLon::new(45.0001, -63.0)).is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_oldest_files_go_first_when_the_cache_is_over_its_limit() {
        let root = std::env::temp_dir().join(format!("azcache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        let now = std::time::SystemTime::now();
        for (k, name) in ["a/old", "a/b/mid", "new"].iter().enumerate() {
            let path = root.join(name);
            std::fs::write(&path, vec![0u8; 1000]).unwrap();
            let f = std::fs::File::options().write(true).open(&path).unwrap();
            f.set_modified(now - std::time::Duration::from_secs(3000 - 1000 * k as u64))
                .unwrap();
        }
        // Under the limit nothing goes.
        assert_eq!(trim(&root, 5000), 3000);
        assert!(root.join("a/old").exists());
        // Over it, the oldest goes until it fits.
        assert_eq!(trim(&root, 2500), 2000);
        assert!(!root.join("a/old").exists() && root.join("a/b/mid").exists());
        assert_eq!(trim(&root, 0), 0);
        assert!(!root.join("new").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
