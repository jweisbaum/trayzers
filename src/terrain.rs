//! Terrain analysis: radial ray tracing over Mapzen / AWS Open Data terrain tiles.
//!
//! From an antenna at a chosen height above ground, every 0.25° of azimuth a
//! terrain profile is sampled out to 400 km. The range step grows with
//! distance (10 m near the station, 0.4 % of the distance beyond 2.5 km, capped
//! at 500 m) so that it tracks the 0.25° azimuth spacing, and the tile zoom is
//! chosen per distance band so each sample sees a DEM pixel about half the
//! sample spacing: zoom 15 (the highest Mapzen offers) within a few km of the
//! station, down to zoom 9 at the far edge. Earth curvature uses the 4/3
//! effective-radius convention. For each ray we record the terrain elevation,
//! whether each sample is visible from the antenna, the dominant horizon
//! (highest obstruction angle) and where a horizontal ray first hits land.
//!
//! Elevation tiles: `https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png`
//! (Mapzen terrarium encoding: `(R * 256 + G + B / 256) - 32768` metres).

use crate::geo::{destination, LatLon, EARTH_RADIUS_KM};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const AZ_STEP_DEG: f64 = 0.25;
pub const N_AZ: usize = 1440;
pub const MAX_RANGE_KM: f64 = 400.0;
/// Effective earth radius factor for radio refraction.
pub const K_FACTOR: f64 = 4.0 / 3.0;
const TILE: usize = 256;
const MIN_ZOOM: u8 = 7;
const MAPZEN_MAX_ZOOM: u8 = 15;

const USER_AGENT: &str = concat!(
    env!("CARGO_PKG_NAME"),
    "/",
    env!("CARGO_PKG_VERSION"),
    " (terrain analysis)"
);

/// How the horizon ring's terrain is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RingColor {
    /// Elevation above sea level of the terrain forming the horizon.
    AbsoluteElevation,
    /// The horizon's angular elevation above 0°.
    AngularElevation,
    /// Distance to the terrain forming the horizon.
    Distance,
    /// Directional gain of station A's selected antenna placement.
    Gain(GainMode),
    /// Green where the threshold angle clears the terrain, red where it
    /// does not.
    Accessible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GainMode {
    AtAngle,
    AtHorizon,
    PeakAboveHorizon,
}

impl RingColor {
    pub const ALL: [RingColor; 7] = [
        RingColor::AbsoluteElevation,
        RingColor::AngularElevation,
        RingColor::Distance,
        RingColor::Gain(GainMode::AtAngle),
        RingColor::Gain(GainMode::AtHorizon),
        RingColor::Gain(GainMode::PeakAboveHorizon),
        RingColor::Accessible,
    ];

    pub fn available(self, has_directional_antenna: bool) -> bool {
        !matches!(self, Self::Gain(_)) || has_directional_antenna
    }

    pub fn label(self) -> &'static str {
        match self {
            RingColor::AbsoluteElevation => "Absolute elevation (m ASL)",
            RingColor::AngularElevation => "Angular elevation (°)",
            RingColor::Distance => "Distance (km)",
            RingColor::Gain(GainMode::AtAngle) => "Antenna gain (dBi)",
            RingColor::Gain(GainMode::AtHorizon) => "Gain at the terrain threshold",
            RingColor::Gain(GainMode::PeakAboveHorizon) => "Highest gain above the terrain threshold",
            RingColor::Accessible => "Above the angle threshold",
        }
    }
}

/// Range step as a function of distance, km.
#[inline]
fn range_step_km(d_km: f64) -> f64 {
    (d_km * 0.004).clamp(0.01, 0.5)
}

/// Sample distances along every ray, km. About 1800 samples.
pub fn build_ranges() -> Vec<f32> {
    let mut v = Vec::with_capacity(2000);
    let mut d = 0.01;
    while d < MAX_RANGE_KM {
        v.push(d as f32);
        d += range_step_km(d);
    }
    v
}

/// Pick the tile zoom whose ground resolution at `lat` is at or below `target_m`.
pub fn zoom_for(lat: f64, target_m: f64) -> u8 {
    let circumference_m =
        2.0 * std::f64::consts::PI * EARTH_RADIUS_KM * 1000.0 * lat.to_radians().cos().max(0.05);
    let z = (circumference_m / (TILE as f64 * target_m)).log2().ceil();
    z.clamp(1.0, MAPZEN_MAX_ZOOM as f64) as u8
}

/// Zoom used for a sample at `d_km` from the station: DEM pixel about half the
/// sample spacing, up to the highest zoom Mapzen publishes.
pub fn zoom_for_distance(lat: f64, d_km: f64) -> u8 {
    let target_m = range_step_km(d_km) * 1000.0 / 2.0;
    zoom_for(lat, target_m).clamp(MIN_ZOOM, MAPZEN_MAX_ZOOM)
}

/// Finished analysis for one station location.
#[derive(Clone)]
pub struct TerrainResult {
    pub center: LatLon,
    pub height_agl_m: f64,
    /// Ground elevation at the station, metres above sea level.
    pub ground_m: f32,
    /// Zoom levels used, innermost first.
    pub zooms: Vec<u8>,
    /// Sample distances, km, shared by every ray.
    pub ranges: Arc<Vec<f32>>,
    /// Terrain elevation (m ASL), `N_AZ * ranges.len()`, azimuth-major.
    pub elev: Vec<f32>,
    /// 1 where the sample is in line of sight from the antenna.
    pub visible: Vec<u8>,
    /// Highest obstruction angle per azimuth, degrees (negative when the horizon dips).
    pub horizon_angle_deg: Vec<f32>,
    /// Distance of that obstruction, km.
    pub horizon_dist_km: Vec<f32>,
    /// Elevation of that obstruction, m ASL.
    pub horizon_elev_m: Vec<f32>,
    /// Distance where a horizontal (0°) ray first meets land, km; NaN if never.
    pub hit_km: Vec<f32>,
    /// Terrain elevation at that hit, m ASL.
    pub hit_elev_m: Vec<f32>,
    pub tiles_missing: usize,
    pub tiles_total: usize,
    /// False for profiles computed from the old, whole-metre tile decoder.
    pub fractional_tiles: bool,
}

impl TerrainResult {
    pub fn n_rng(&self) -> usize {
        self.ranges.len()
    }

    /// A missing sector must not impose a terrain limit.
    pub fn horizon_at(&self, az_deg: f64) -> Option<f64> {
        if !az_deg.is_finite() {
            return None;
        }
        self.horizon_angle_deg
            .get(Self::az_index(az_deg))
            .copied()
            .filter(|v| v.is_finite())
            .map(f64::from)
    }

    pub fn az_index(az_deg: f64) -> usize {
        ((az_deg.rem_euclid(360.0) / AZ_STEP_DEG).round() as usize) % N_AZ
    }

    /// Index of the sample at or just inside `range_km`.
    #[inline]
    pub fn range_index(&self, range_km: f64) -> Option<usize> {
        if !(0.0..MAX_RANGE_KM).contains(&range_km) {
            return None;
        }
        let r = range_km as f32;
        let i = self.ranges.partition_point(|&x| x <= r);
        Some(i.saturating_sub(1).min(self.ranges.len() - 1))
    }

    #[inline]
    pub fn sample(&self, az_deg: f64, range_km: f64) -> Option<(f32, bool)> {
        let r = self.range_index(range_km)?;
        let i = Self::az_index(az_deg) * self.n_rng() + r;
        Some((self.elev[i], self.visible[i] != 0))
    }
}

/// Magic and version of the on-disk profile format written by [`TerrainResult::write_to`].
const PROFILE_MAGIC: &[u8; 4] = b"AZTR";
const PROFILE_VERSION: u32 = 1;
// The arrays were already f32. An optional source-precision tag lets old
// builds keep reading new profiles and distinguishes them from rounded ones.
const FRACTIONAL_TILES: &[u8; 8] = b"AZTR/256";

impl TerrainResult {
    /// Check a saved profile without loading all its rays into memory.
    pub fn has_fractional_tiles(path: &std::path::Path) -> bool {
        use std::io::{Seek, SeekFrom};
        let Ok(mut file) = std::fs::File::open(path) else {
            return false;
        };
        file.seek(SeekFrom::End(-(FRACTIONAL_TILES.len() as i64)))
            .is_ok()
            && read_arr(&mut file).as_ref().ok() == Some(FRACTIONAL_TILES)
    }

    /// Write the whole result as a compact little-endian binary file.
    pub fn write_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let n_rng = self.ranges.len();
        let file = std::fs::File::create(path)?;
        let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
        w.write_all(PROFILE_MAGIC)?;
        w.write_all(&PROFILE_VERSION.to_le_bytes())?;
        w.write_all(&(N_AZ as u32).to_le_bytes())?;
        w.write_all(&(n_rng as u32).to_le_bytes())?;
        w.write_all(&self.center.lat.to_le_bytes())?;
        w.write_all(&self.center.lon.to_le_bytes())?;
        w.write_all(&self.height_agl_m.to_le_bytes())?;
        w.write_all(&self.ground_m.to_le_bytes())?;
        w.write_all(&(self.tiles_missing as u64).to_le_bytes())?;
        w.write_all(&(self.tiles_total as u64).to_le_bytes())?;
        w.write_all(&(self.zooms.len() as u32).to_le_bytes())?;
        w.write_all(&self.zooms)?;
        write_f32s(&mut w, &self.ranges)?;
        write_f32s(&mut w, &self.elev)?;
        w.write_all(&self.visible)?;
        for v in [
            &self.horizon_angle_deg,
            &self.horizon_dist_km,
            &self.horizon_elev_m,
            &self.hit_km,
            &self.hit_elev_m,
        ] {
            write_f32s(&mut w, v)?;
        }
        if self.fractional_tiles {
            w.write_all(FRACTIONAL_TILES)?;
        }
        w.flush()
    }

    /// Read a file written by [`TerrainResult::write_to`].
    pub fn read_from(path: &std::path::Path) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind, Read};
        let bad = |m: &str| Error::new(ErrorKind::InvalidData, m.to_string());
        let mut r = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(path)?);
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if &magic != PROFILE_MAGIC {
            return Err(bad("not a terrain profile"));
        }
        let version = read_u32(&mut r)?;
        if version != PROFILE_VERSION {
            return Err(bad(&format!(
                "unsupported terrain profile version {version}"
            )));
        }
        let n_az = read_u32(&mut r)? as usize;
        let n_rng = read_u32(&mut r)? as usize;
        if n_az != N_AZ || n_rng == 0 || n_rng > 1_000_000 {
            return Err(bad("terrain profile geometry does not match this build"));
        }
        let center = LatLon::new(read_f64(&mut r)?, read_f64(&mut r)?);
        let height_agl_m = read_f64(&mut r)?;
        let ground_m = f32::from_le_bytes(read_arr(&mut r)?);
        let tiles_missing = read_u64(&mut r)? as usize;
        let tiles_total = read_u64(&mut r)? as usize;
        let n_zoom = read_u32(&mut r)? as usize;
        if n_zoom > 64 {
            return Err(bad("terrain profile zoom list is corrupt"));
        }
        let mut zooms = vec![0u8; n_zoom];
        r.read_exact(&mut zooms)?;
        let ranges = read_f32s(&mut r, n_rng)?;
        let elev = read_f32s(&mut r, n_az * n_rng)?;
        let mut visible = vec![0u8; n_az * n_rng];
        r.read_exact(&mut visible)?;
        let horizon_angle_deg = read_f32s(&mut r, n_az)?;
        let horizon_dist_km = read_f32s(&mut r, n_az)?;
        let horizon_elev_m = read_f32s(&mut r, n_az)?;
        let hit_km = read_f32s(&mut r, n_az)?;
        let hit_elev_m = read_f32s(&mut r, n_az)?;
        let fractional_tiles = read_arr(&mut r).as_ref().ok() == Some(FRACTIONAL_TILES);
        Ok(Self {
            center,
            height_agl_m,
            ground_m,
            zooms,
            ranges: Arc::new(ranges),
            elev,
            visible,
            horizon_angle_deg,
            horizon_dist_km,
            horizon_elev_m,
            hit_km,
            hit_elev_m,
            tiles_missing,
            tiles_total,
            fractional_tiles,
        })
    }

    /// A small deterministic result for tests of the file format and store.
    #[cfg(test)]
    pub fn synthetic(center: LatLon, height_agl_m: f64) -> Self {
        let ranges: Vec<f32> = (1..=40).map(|i| i as f32 * 0.5).collect();
        let n = ranges.len();
        let elev: Vec<f32> = (0..N_AZ * n)
            .map(|i| ((i % 97) as f32) * 1.25 - 10.0)
            .collect();
        let visible: Vec<u8> = (0..N_AZ * n).map(|i| (i % 3 == 0) as u8).collect();
        let per_az = |k: f32| (0..N_AZ).map(|a| a as f32 * k).collect::<Vec<f32>>();
        Self {
            center,
            height_agl_m,
            ground_m: 123.5,
            zooms: vec![15, 13, 11],
            ranges: Arc::new(ranges),
            elev,
            visible,
            horizon_angle_deg: per_az(0.01),
            horizon_dist_km: per_az(0.1),
            horizon_elev_m: per_az(1.0),
            hit_km: per_az(0.05),
            hit_elev_m: per_az(0.5),
            tiles_missing: 2,
            tiles_total: 650,
            fractional_tiles: true,
        }
    }
}

fn write_f32s<W: std::io::Write>(w: &mut W, v: &[f32]) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(v.len() * 4);
    for x in v {
        buf.extend_from_slice(&x.to_le_bytes());
    }
    w.write_all(&buf)
}

fn read_arr<R: std::io::Read, const N: usize>(r: &mut R) -> std::io::Result<[u8; N]> {
    let mut b = [0u8; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn read_u32<R: std::io::Read>(r: &mut R) -> std::io::Result<u32> {
    Ok(u32::from_le_bytes(read_arr(r)?))
}

fn read_u64<R: std::io::Read>(r: &mut R) -> std::io::Result<u64> {
    Ok(u64::from_le_bytes(read_arr(r)?))
}

fn read_f64<R: std::io::Read>(r: &mut R) -> std::io::Result<f64> {
    Ok(f64::from_le_bytes(read_arr(r)?))
}

fn read_f32s<R: std::io::Read>(r: &mut R, n: usize) -> std::io::Result<Vec<f32>> {
    let mut buf = vec![0u8; n * 4];
    r.read_exact(&mut buf)?;
    Ok(buf
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

#[derive(Clone, Debug)]
pub enum Phase {
    Idle,
    Fetching { done: usize, total: usize },
    Tracing { done: usize, total: usize },
    Done,
    Cancelled,
    Failed(String),
}

/// Shared handle between the UI and the worker thread.
pub struct TerrainJob {
    phase: Mutex<Phase>,
    cancel: AtomicBool,
    result: Mutex<Option<Arc<TerrainResult>>>,
    generation: AtomicU64,
}

impl Default for TerrainJob {
    fn default() -> Self {
        Self {
            phase: Mutex::new(Phase::Idle),
            cancel: AtomicBool::new(false),
            result: Mutex::new(None),
            generation: AtomicU64::new(0),
        }
    }
}

impl TerrainJob {
    pub fn phase(&self) -> Phase {
        self.phase.lock().unwrap().clone()
    }
    pub fn is_running(&self) -> bool {
        matches!(self.phase(), Phase::Fetching { .. } | Phase::Tracing { .. })
    }
    pub fn result(&self) -> Option<Arc<TerrainResult>> {
        self.result.lock().unwrap().clone()
    }
    /// Bumped whenever a new result lands, so raster caches can refresh.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    fn set_phase(&self, p: Phase) {
        *self.phase.lock().unwrap() = p;
    }

    /// Start the analysis on a background thread. `on_change` is called on
    /// progress so the UI can repaint.
    pub fn start(
        self: &Arc<Self>,
        center: LatLon,
        height_agl_m: f64,
        on_change: impl Fn() + Send + Sync + 'static,
    ) {
        if self.is_running() {
            return;
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.set_phase(Phase::Fetching { done: 0, total: 0 });
        let job = Arc::clone(self);
        std::thread::Builder::new()
            .name("terrain-analysis".into())
            .spawn(move || {
                let outcome = crate::priority::retry(|| {
                    let activity = crate::job_log::Job::background(format!(
                        "Terrain analysis · {:.4}, {:.4} · {height_agl_m} m AGL", center.lat, center.lon
                    ));
                    let outcome = if job.cancel.load(Ordering::Relaxed) || crate::priority::active() {
                        Err("cancelled".to_string())
                    } else {
                        run(&job, center, height_agl_m, &on_change)
                    };
                    activity.complete(&outcome, matches!(&outcome, Err(e) if e == "cancelled"));
                    outcome
                });
                match outcome {
                    Ok(res) => {
                        *job.result.lock().unwrap() = Some(Arc::new(res));
                        job.generation.fetch_add(1, Ordering::Relaxed);
                        job.set_phase(Phase::Done);
                    }
                    Err(e) if e == "cancelled" => job.set_phase(Phase::Cancelled),
                    Err(e) => job.set_phase(Phase::Failed(e)),
                }
                on_change();
            })
            .expect("spawn terrain thread");
    }
}

/// Global pixel coordinates in the Web Mercator pixel grid at zoom `z`.
#[inline]
pub(crate) fn mercator_px(p: LatLon, z: u8) -> Option<(f64, f64)> {
    if !(-85.0511..=85.0511).contains(&p.lat) {
        return None;
    }
    let n = (1u64 << z) as f64 * TILE as f64;
    let x = (p.lon + 180.0) / 360.0 * n;
    let lat_r = p.lat.to_radians();
    let y = (1.0 - (lat_r.tan() + 1.0 / lat_r.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    Some((x, y))
}

pub(crate) fn tile_key(p: LatLon, z: u8) -> Option<(u8, u32, u32)> {
    let (x, y) = mercator_px(p, z)?;
    let n = 1i64 << z;
    let tx = ((x / TILE as f64).floor() as i64).rem_euclid(n) as u32;
    let ty = (y / TILE as f64).floor() as i64;
    (ty >= 0 && ty < n).then_some((z, tx, ty as u32))
}

/// Multi-zoom digital elevation model.
struct Dem {
    tiles: HashMap<(u8, u32, u32), Vec<f32>>,
    zooms_desc: Vec<u8>,
}

impl Dem {
    #[inline]
    fn pixel(&self, z: u8, gx: i64, gy: i64) -> Option<f32> {
        let n = (1i64 << z) * TILE as i64;
        if gy < 0 || gy >= n {
            return None;
        }
        let gx = gx.rem_euclid(n);
        let key = (z, (gx / TILE as i64) as u32, (gy / TILE as i64) as u32);
        let t = self.tiles.get(&key)?;
        Some(t[(gy % TILE as i64) as usize * TILE + (gx % TILE as i64) as usize])
    }

    fn elevation_at_zoom(&self, p: LatLon, z: u8) -> Option<f32> {
        let (x, y) = mercator_px(p, z)?;
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let a = self.pixel(z, x0, y0)?;
        let b = self.pixel(z, x0 + 1, y0).unwrap_or(a);
        let c = self.pixel(z, x0, y0 + 1).unwrap_or(a);
        let d = self.pixel(z, x0 + 1, y0 + 1).unwrap_or(b);
        let top = a + (b - a) * fx;
        let bot = c + (d - c) * fx;
        Some(top + (bot - top) * fy)
    }

    /// Bilinear elevation in metres at the preferred zoom, falling back to any
    /// coarser zoom that has coverage; `None` outside coverage.
    fn elevation(&self, p: LatLon, preferred: u8) -> Option<f32> {
        if let Some(e) = self.elevation_at_zoom(p, preferred) {
            return Some(e);
        }
        self.zooms_desc
            .iter()
            .filter(|&&z| z != preferred)
            .find_map(|&z| self.elevation_at_zoom(p, z))
    }
}

/// One traced azimuth: the sampled elevations and what they hide.
struct Ray {
    elev: Vec<f32>,
    visible: Vec<u8>,
    horizon_angle: f32,
    horizon_dist: f32,
    horizon_elev: f32,
    hit_km: f32,
    hit_elev: f32,
}

/// Line-of-sight trace along one azimuth from an antenna `antenna_m` above
/// sea level, over terrain `elev` (m ASL) sampled at `ranges` (km), with the
/// k = 4/3 effective earth radius.
fn trace_ray(elev: Vec<f32>, ranges: &[f32], antenna_m: f64) -> Ray {
    let re_m = K_FACTOR * EARTH_RADIUS_KM * 1000.0;
    let mut ray = Ray {
        visible: Vec::with_capacity(elev.len()),
        horizon_angle: -90.0,
        horizon_dist: 0.0,
        horizon_elev: 0.0,
        hit_km: f32::NAN,
        hit_elev: f32::NAN,
        elev,
    };
    let mut max_angle = f64::NEG_INFINITY;
    for (ri, &d) in ranges.iter().enumerate() {
        let e = ray.elev[ri];
        let d_m = d as f64 * 1000.0;
        // Terrain height after removing the curvature drop (k = 4/3).
        let h_eff = e.max(0.0) as f64 - d_m * d_m / (2.0 * re_m);
        let angle = ((h_eff - antenna_m) / d_m).atan().to_degrees();
        let visible = angle >= max_angle - 1e-9;
        if angle > max_angle {
            max_angle = angle;
            ray.horizon_angle = angle as f32;
            ray.horizon_dist = d;
            ray.horizon_elev = e;
        }
        if ray.hit_km.is_nan() && e > 0.0 && h_eff >= antenna_m {
            ray.hit_km = d;
            ray.hit_elev = e;
        }
        ray.visible.push(visible as u8);
    }
    ray
}

impl TerrainResult {
    /// The same terrain seen from an antenna `height_agl_m` above ground:
    /// horizon angles, visibility and 0° hits recomputed from the stored
    /// elevations without touching the tiles.
    pub fn at_height(&self, height_agl_m: f64) -> TerrainResult {
        if (height_agl_m - self.height_agl_m).abs() < 1e-9 {
            return self.clone();
        }
        let n_rng = self.n_rng();
        let antenna_m = self.ground_m as f64 + height_agl_m;
        let rays: Vec<Ray> = (0..N_AZ)
            .into_par_iter()
            .map(|ai| {
                let elev = self.elev[ai * n_rng..(ai + 1) * n_rng].to_vec();
                trace_ray(elev, &self.ranges, antenna_m)
            })
            .collect();
        let mut out = TerrainResult {
            center: self.center,
            height_agl_m,
            ground_m: self.ground_m,
            zooms: self.zooms.clone(),
            ranges: Arc::clone(&self.ranges),
            elev: self.elev.clone(),
            visible: Vec::with_capacity(N_AZ * n_rng),
            horizon_angle_deg: Vec::with_capacity(N_AZ),
            horizon_dist_km: Vec::with_capacity(N_AZ),
            horizon_elev_m: Vec::with_capacity(N_AZ),
            hit_km: Vec::with_capacity(N_AZ),
            hit_elev_m: Vec::with_capacity(N_AZ),
            tiles_missing: self.tiles_missing,
            tiles_total: self.tiles_total,
            fractional_tiles: self.fractional_tiles,
        };
        for r in rays {
            out.visible.extend_from_slice(&r.visible);
            out.horizon_angle_deg.push(r.horizon_angle);
            out.horizon_dist_km.push(r.horizon_dist);
            out.horizon_elev_m.push(r.horizon_elev);
            out.hit_km.push(r.hit_km);
            out.hit_elev_m.push(r.hit_elev);
        }
        out
    }
}

fn run(
    job: &TerrainJob,
    center: LatLon,
    height_agl_m: f64,
    on_change: &(dyn Fn() + Sync),
) -> Result<TerrainResult, String> {
    let ranges = Arc::new(build_ranges());
    let n_rng = ranges.len();
    let zoom_of: Vec<u8> = ranges
        .iter()
        .map(|&d| zoom_for_distance(center.lat, d as f64))
        .collect();

    // Tiles needed per zoom band: a polar grid finer than a third of a tile.
    let mut keys: HashSet<(u8, u32, u32)> = HashSet::new();
    let circ_km =
        2.0 * std::f64::consts::PI * EARTH_RADIUS_KM * center.lat.to_radians().cos().max(0.05);
    let mut bands: Vec<(u8, f64, f64)> = Vec::new();
    for (i, &z) in zoom_of.iter().enumerate() {
        let d = ranges[i] as f64;
        match bands.last_mut() {
            Some((bz, _, hi)) if *bz == z => *hi = d,
            _ => bands.push((z, if i == 0 { 0.0 } else { ranges[i - 1] as f64 }, d)),
        }
    }
    for &(z, lo, hi) in &bands {
        let tile_km = circ_km / (1u64 << z) as f64;
        let step = (tile_km / 3.0).max(0.05);
        let mut d = lo;
        loop {
            let n_az = ((2.0 * std::f64::consts::PI * d / step).ceil() as usize).max(1);
            for ai in 0..n_az {
                let p = destination(center, 360.0 * ai as f64 / n_az as f64, d / EARTH_RADIUS_KM);
                if let Some(k) = tile_key(p, z) {
                    keys.insert(k);
                }
            }
            if d >= hi {
                break;
            }
            d = (d + step).min(hi);
        }
    }
    let keys: Vec<(u8, u32, u32)> = keys.into_iter().collect();
    let total = keys.len();
    job.set_phase(Phase::Fetching { done: 0, total });
    on_change();

    let cache = cache_dir();
    let done = AtomicUsize::new(0);
    let missing = AtomicUsize::new(0);
    type Fetched = ((u8, u32, u32), Option<Vec<f32>>);
    let fetched: Vec<Fetched> = keys
        .par_iter()
        .map(|&key| {
            if job.cancel.load(Ordering::Relaxed) || crate::priority::active() {
                return (key, None);
            }
            let tile = fetch_tile(key, cache.as_deref()).ok();
            if crate::priority::active() {
                return (key, None);
            }
            if tile.is_none() {
                missing.fetch_add(1, Ordering::Relaxed);
            }
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            if d.is_multiple_of(4) || d == total {
                job.set_phase(Phase::Fetching { done: d, total });
                on_change();
            }
            (key, tile)
        })
        .collect();
    if job.cancel.load(Ordering::Relaxed) || crate::priority::active() {
        return Err("cancelled".into());
    }
    let tiles_missing = missing.load(Ordering::Relaxed);
    if total > 0 && tiles_missing * 2 > total {
        return Err(format!(
            "{tiles_missing} of {total} terrain tiles failed to download (offline?)"
        ));
    }
    let mut zooms: Vec<u8> = bands.iter().map(|b| b.0).collect();
    zooms.dedup();
    let mut zooms_desc = zooms.clone();
    zooms_desc.sort_unstable_by(|a, b| b.cmp(a));
    let dem = Dem {
        tiles: fetched
            .into_iter()
            .filter_map(|(k, t)| t.map(|t| (k, t)))
            .collect(),
        zooms_desc,
    };

    let ground_m = dem.elevation(center, zoom_of[0]).unwrap_or(0.0).max(0.0);
    let antenna_m = ground_m as f64 + height_agl_m;

    job.set_phase(Phase::Tracing {
        done: 0,
        total: N_AZ,
    });
    on_change();
    let traced = AtomicUsize::new(0);

    let rays: Vec<Ray> = (0..N_AZ)
        .into_par_iter()
        .map(|ai| {
            let az = ai as f64 * AZ_STEP_DEG;
            let elev: Vec<f32> = ranges
                .iter()
                .enumerate()
                .map(|(ri, &d)| {
                    let p = destination(center, az, d as f64 / EARTH_RADIUS_KM);
                    dem.elevation(p, zoom_of[ri]).unwrap_or(0.0)
                })
                .collect();
            let ray = trace_ray(elev, &ranges, antenna_m);
            let n = traced.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(48) || n == N_AZ {
                job.set_phase(Phase::Tracing {
                    done: n,
                    total: N_AZ,
                });
                on_change();
            }
            ray
        })
        .collect();
    if job.cancel.load(Ordering::Relaxed) || crate::priority::active() {
        return Err("cancelled".into());
    }

    let mut elev = Vec::with_capacity(N_AZ * n_rng);
    let mut visible = Vec::with_capacity(N_AZ * n_rng);
    let mut horizon_angle_deg = Vec::with_capacity(N_AZ);
    let mut horizon_dist_km = Vec::with_capacity(N_AZ);
    let mut horizon_elev_m = Vec::with_capacity(N_AZ);
    let mut hit_km = Vec::with_capacity(N_AZ);
    let mut hit_elev_m = Vec::with_capacity(N_AZ);
    for r in rays {
        elev.extend_from_slice(&r.elev);
        visible.extend_from_slice(&r.visible);
        horizon_angle_deg.push(r.horizon_angle);
        horizon_dist_km.push(r.horizon_dist);
        horizon_elev_m.push(r.horizon_elev);
        hit_km.push(r.hit_km);
        hit_elev_m.push(r.hit_elev);
    }
    {
        let near = horizon_dist_km.iter().filter(|&&d| d <= 0.05).count();
        let under_1km = horizon_dist_km.iter().filter(|&&d| d <= 1.0).count();
        let max_angle = horizon_angle_deg.iter().cloned().fold(f32::MIN, f32::max);
        log::debug!(
            "terrain: ground {ground_m:.1} m, antenna {antenna_m:.1} m; horizon within 50 m on {near}/{N_AZ} azimuths, within 1 km on {under_1km}/{N_AZ}; max angle {max_angle:.2}°"
        );
    }
    Ok(TerrainResult {
        center,
        height_agl_m,
        ground_m,
        zooms,
        ranges,
        elev,
        visible,
        horizon_angle_deg,
        horizon_dist_km,
        horizon_elev_m,
        hit_km,
        hit_elev_m,
        tiles_missing,
        tiles_total: total,
        fractional_tiles: true,
    })
}

fn cache_dir() -> Option<PathBuf> {
    crate::cache::dir("terrain")
}

pub(crate) fn fetch_tile(
    (z, x, y): (u8, u32, u32),
    cache: Option<&std::path::Path>,
) -> Result<Vec<f32>, String> {
    if crate::priority::active() { return Err("cancelled".into()); }
    let path = cache.map(|c| {
        c.join(format!("{z}"))
            .join(format!("{x}"))
            .join(format!("{y}.png"))
    });
    if let Some(p) = &path {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(t) = decode_terrarium(&bytes) {
                return Ok(t);
            }
        }
    }
    let url = format!("https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png");
    crate::job_log::download_task(format!("Download · Terrain tile {z}/{x}/{y}"), || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(USER_AGENT)
            .build()
            .into();
        let client = crate::priority::http(agent)?;
        let mut resp = client.get(&url).call().map_err(|e| e.to_string())?;
        let bytes = crate::realtime::response_bytes(&mut resp, 8 * 1024 * 1024)?;
        let t = decode_terrarium(&bytes)?;
        if let Some(p) = &path {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(p, &bytes);
        }
        Ok(t)
    })
}

/// Preserve Terrarium's 1/256 m steps. Rounding before interpolation can
/// turn nearby slopes into steps that dominate the horizon at low heights.
pub fn decode_terrarium(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .into_rgb8();
    if img.width() as usize != TILE || img.height() as usize != TILE {
        return Err(format!(
            "unexpected tile size {}x{}",
            img.width(),
            img.height()
        ));
    }
    Ok(img
        .pixels()
        .map(|p| (p[0] as f32 - 128.0) * 256.0 + p[1] as f32 + p[2] as f32 / 256.0)
        .collect())
}

fn ramp(stops: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return [
                c0[0] + (c1[0] - c0[0]) * f,
                c0[1] + (c1[1] - c0[1]) * f,
                c0[2] + (c1[2] - c0[2]) * f,
            ];
        }
    }
    stops[stops.len() - 1].1
}

/// Hypsometric ramp for absolute elevation, `t` in 0..=1.
pub fn elevation_color(t: f32) -> [f32; 3] {
    ramp(
        &[
            (0.0, [50.0, 130.0, 80.0]),
            (0.3, [160.0, 200.0, 90.0]),
            (0.55, [220.0, 190.0, 100.0]),
            (0.8, [150.0, 95.0, 60.0]),
            (1.0, [245.0, 245.0, 245.0]),
        ],
        t,
    )
}

/// Cool-to-hot ramp for angles and distances, `t` in 0..=1.
pub fn heat_color(t: f32) -> [f32; 3] {
    ramp(
        &[
            (0.0, [40.0, 60.0, 170.0]),
            (0.33, [60.0, 180.0, 210.0]),
            (0.66, [245.0, 220.0, 80.0]),
            (1.0, [225.0, 55.0, 40.0]),
        ],
        t,
    )
}

/// Per-azimuth value, display range and colour for a ring colour mode.
pub struct RingScale {
    pub mode: RingColor,
    pub lo: f32,
    pub hi: f32,
    /// Take-off / arrival angle threshold, degrees ([`RingColor::Accessible`]).
    pub threshold: f32,
    /// Antenna gain per azimuth step, dBi ([`RingColor::Gain`]).
    gain: Option<Vec<f32>>,
}

const ACCESSIBLE: [f32; 3] = [70.0, 200.0, 90.0];
const BLOCKED: [f32; 3] = [225.0, 55.0, 40.0];

impl RingScale {
    /// The scale for `mode`, with the threshold angle and the station's
    /// antenna gain per azimuth step for the modes that use them. Gain
    /// without a pattern falls back to the angular elevation.
    pub fn with(
        t: &TerrainResult,
        mode: RingColor,
        threshold: f32,
        gain: Option<Vec<f32>>,
    ) -> Self {
        let gain = gain.filter(|g| g.len() == N_AZ);
        let mode = if mode.available(gain.is_some()) {
            mode
        } else {
            RingColor::AngularElevation
        };
        let mut s = Self {
            mode,
            lo: 0.0,
            hi: 1.0,
            threshold,
            gain,
        };
        let (mut lo, mut hi) = s
            .values(t)
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        match mode {
            RingColor::AbsoluteElevation => {
                lo = lo.min(t.ground_m).max(0.0);
                if hi - lo < 50.0 {
                    hi = lo + 50.0;
                }
            }
            RingColor::AngularElevation | RingColor::Accessible => {
                lo = 0.0;
                hi = hi.max(0.5);
            }
            RingColor::Distance => {
                lo = lo.max(0.25);
                hi = hi.max(lo * 2.0);
            }
            RingColor::Gain(_) => {
                // The top 30 dB of the pattern.
                hi = hi.ceil();
                lo = hi - 30.0;
            }
        }
        s.lo = lo;
        s.hi = hi;
        s
    }

    fn values<'a>(&'a self, t: &'a TerrainResult) -> &'a [f32] {
        match (self.mode, &self.gain) {
            (RingColor::AbsoluteElevation, _) => &t.horizon_elev_m,
            (RingColor::Distance, _) => &t.horizon_dist_km,
            (RingColor::Gain(_), Some(g)) => g,
            _ => &t.horizon_angle_deg,
        }
    }

    pub fn value(&self, t: &TerrainResult, az_index: usize) -> f32 {
        self.values(t)[az_index]
    }

    /// Normalised position of `v` on the scale (distance is logarithmic).
    pub fn fraction(&self, v: f32) -> f32 {
        match self.mode {
            RingColor::Distance => {
                let v = v.max(self.lo);
                ((v / self.lo).ln() / (self.hi / self.lo).ln()).clamp(0.0, 1.0)
            }
            _ => ((v - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0),
        }
    }

    /// Whether the threshold angle clears terrain whose horizon is at `v`.
    pub fn accessible(&self, horizon_deg: f32) -> bool {
        self.threshold > horizon_deg
    }

    pub fn color(&self, v: f32) -> [f32; 3] {
        if self.mode == RingColor::Accessible {
            return if self.accessible(v) { ACCESSIBLE } else { BLOCKED };
        }
        self.color_at_fraction(self.fraction(v))
    }

    pub fn color_at_fraction(&self, f: f32) -> [f32; 3] {
        match self.mode {
            RingColor::AbsoluteElevation => elevation_color(f),
            // Left half of the legend accessible, right half blocked.
            RingColor::Accessible if f < 0.5 => ACCESSIBLE,
            RingColor::Accessible => BLOCKED,
            _ => heat_color(f),
        }
    }

    pub fn format(&self, v: f32) -> String {
        match self.mode {
            RingColor::AbsoluteElevation => format!("{v:.0} m"),
            RingColor::AngularElevation | RingColor::Accessible => format!("{v:+.2}°"),
            RingColor::Gain(_) => format!("{v:+.0} dBi"),
            RingColor::Distance => {
                if v < 10.0 {
                    format!("{v:.1} km")
                } else {
                    format!("{v:.0} km")
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raising_the_antenna_lowers_the_horizon() {
        let base = TerrainResult::synthetic(LatLon::new(39.3984, -76.6803), 2.0);
        // Recompute at the same height first, so the stored arrays are consistent.
        let low = base.at_height(2.0 + 1e-3);
        let high = low.at_height(30.0);
        assert_eq!(high.height_agl_m, 30.0);
        assert_eq!(high.elev, low.elev);
        assert!(high
            .horizon_angle_deg
            .iter()
            .zip(&low.horizon_angle_deg)
            .all(|(h, l)| h <= l));
        assert!(
            high.horizon_angle_deg
                .iter()
                .any(|h| *h < low.horizon_angle_deg[0] - 0.1)
                || high.horizon_angle_deg != low.horizon_angle_deg
        );
        let seen_low: usize = low.visible.iter().map(|&v| v as usize).sum();
        let seen_high: usize = high.visible.iter().map(|&v| v as usize).sum();
        assert!(seen_high >= seen_low);
    }

    #[test]
    fn profile_file_round_trips() {
        let t = TerrainResult::synthetic(LatLon::new(39.3984, -76.6803), 7.5);
        let path = std::env::temp_dir().join(format!("trayzers_profile_{}.terrain", std::process::id()));
        t.write_to(&path).unwrap();
        assert!(TerrainResult::has_fractional_tiles(&path));
        let back = TerrainResult::read_from(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(back.fractional_tiles);
        assert_eq!(back.center, t.center);
        assert_eq!(back.height_agl_m, 7.5);
        assert_eq!(back.ground_m, 123.5);
        assert_eq!(back.zooms, t.zooms);
        assert_eq!(*back.ranges, *t.ranges);
        assert_eq!(back.elev, t.elev);
        assert_eq!(back.visible, t.visible);
        assert_eq!(back.hit_elev_m, t.hit_elev_m);
        assert_eq!((back.tiles_missing, back.tiles_total), (2, 650));
    }

    #[test]
    fn zoom_choice_tracks_latitude() {
        assert_eq!(zoom_for(0.0, 320.0), 9);
        assert_eq!(zoom_for(42.0, 320.0), 9);
        assert_eq!(zoom_for(60.0, 320.0), 8);
        assert_eq!(zoom_for(0.0, 160.0), 10);
    }

    #[test]
    fn adaptive_zoom_is_highest_near_station() {
        assert_eq!(zoom_for_distance(39.4, 0.5), 15);
        assert_eq!(zoom_for_distance(39.4, 10.0), 13);
        assert_eq!(zoom_for_distance(39.4, 300.0), 9);
    }

    #[test]
    fn ranges_are_monotonic_and_fine_near_station() {
        let r = build_ranges();
        assert!(r.len() > 1500 && r.len() < 2500, "{}", r.len());
        assert!((r[0] - 0.01).abs() < 1e-6);
        assert!(
            (r[1] - r[0] - 0.01).abs() < 1e-6,
            "10 m steps near the station"
        );
        for w in r.windows(2) {
            assert!(w[1] > w[0]);
            assert!(w[1] - w[0] <= 0.5 + 1e-3);
        }
        assert!(*r.last().unwrap() < MAX_RANGE_KM as f32);
    }

    #[test]
    fn mercator_pixels_match_tile_scheme() {
        // London at zoom 10 lies in tile x=511, y=340.
        let (x, y) = mercator_px(LatLon::new(51.5074, -0.1278), 10).unwrap();
        assert_eq!((x / 256.0).floor() as u32, 511);
        assert_eq!((y / 256.0).floor() as u32, 340);
        assert_eq!(
            tile_key(LatLon::new(51.5074, -0.1278), 10),
            Some((10, 511, 340))
        );
        assert!(mercator_px(LatLon::new(89.0, 0.0), 5).is_none());
    }

    #[test]
    fn terrarium_decoding() {
        // 1234.5 m -> 32768 + 1234.5 = 34002.5 = R 132, G 210, B 128.
        let mut img = image::RgbImage::from_pixel(256, 256, image::Rgb([132, 210, 128]));
        img.put_pixel(1, 0, image::Rgb([127, 255, 255]));
        img.put_pixel(2, 0, image::Rgb([128, 0, 1]));
        let mut bytes = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
        let t = decode_terrarium(&bytes).unwrap();
        assert_eq!(t.len(), 256 * 256);
        assert_eq!(&t[..3], &[1234.5, -1.0 / 256.0, 1.0 / 256.0]);
    }

    #[test]
    fn nearby_submetre_slopes_produce_distinct_horizons() {
        // At zoom 15 near the equator, a 10 m ray travels just over two pixels.
        // The ground and both slopes would all round to 142 m.
        let center = LatLon::new(-0.005, 180.0 / 32768.0);
        let img = image::RgbImage::from_fn(256, 256, |x, _| {
            let fraction = match x {
                0..=126 => 32,
                127..=128 => 0,
                _ => 64,
            };
            image::Rgb([128, 142, fraction])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let tile = decode_terrarium(bytes.get_ref()).unwrap();
        let dem = Dem {
            tiles: HashMap::from([(tile_key(center, 15).unwrap(), tile)]),
            zooms_desc: vec![15],
        };
        let ground = dem.elevation(center, 15).unwrap();
        let horizon = |az| {
            let p = destination(center, az, 0.01 / EARTH_RADIUS_KM);
            let height = dem.elevation(p, 15).unwrap();
            trace_ray(vec![height], &[0.01], ground as f64).horizon_angle
        };
        assert!((horizon(90.0) - 1.432).abs() < 0.001);
        assert!((horizon(270.0) - 0.716).abs() < 0.001);
    }

    #[test]
    fn dem_falls_back_to_coarser_zoom() {
        let mut tiles = HashMap::new();
        let n = 1u32 << 3;
        for x in 0..n {
            for y in 0..n {
                tiles.insert((3u8, x, y), vec![500.25; TILE * TILE]);
            }
        }
        let dem = Dem {
            tiles,
            zooms_desc: vec![5, 3],
        };
        let p = LatLon::new(10.0, 20.0);
        assert!(dem.elevation_at_zoom(p, 5).is_none());
        assert_eq!(dem.elevation(p, 5), Some(500.25));
        let re_m = K_FACTOR * EARTH_RADIUS_KM * 1000.0;
        let d_m = 100_000.0;
        let drop = d_m * d_m / (2.0 * re_m);
        assert!(
            (drop - 588.6).abs() < 2.0,
            "curvature drop at 100 km ~ 589 m, got {drop}"
        );
    }

    #[test]
    fn range_index_lookup() {
        let ranges = Arc::new(build_ranges());
        let n = ranges.len();
        let t = TerrainResult {
            center: LatLon::new(0.0, 0.0),
            height_agl_m: 10.0,
            ground_m: 0.0,
            zooms: vec![],
            ranges: Arc::clone(&ranges),
            elev: vec![0.0; N_AZ * n],
            visible: vec![0; N_AZ * n],
            horizon_angle_deg: vec![],
            horizon_dist_km: vec![],
            horizon_elev_m: vec![],
            hit_km: vec![],
            hit_elev_m: vec![],
            tiles_missing: 0,
            tiles_total: 0,
            fractional_tiles: true,
        };
        assert_eq!(t.range_index(0.0), Some(0));
        let i = t.range_index(100.0).unwrap();
        assert!(ranges[i] <= 100.0 && ranges[i + 1] > 100.0);
        assert_eq!(t.range_index(399.99), Some(n - 1));
        assert_eq!(t.range_index(400.0), None);
        assert_eq!(TerrainResult::az_index(359.9), 0);
        assert_eq!(TerrainResult::az_index(90.0), 360);
    }
}
