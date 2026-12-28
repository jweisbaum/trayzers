//! Named, searchable saved locations with antenna placements and optional
//! terrain profiles.
//!
//! The index lives in `locations.json` under the per-user config directory
//! (`dirs::config_dir()/Trayzers`, or `$TRAYZERS_CONFIG_DIR`). Terrain
//! profiles are big (about 13 MB each) and are stored next to it as
//! `terrain_profiles/*.terrain`, one per location, referenced by file name.
//!
//! A location holds any number of [`Placement`]s: an antenna from the antenna
//! library, the true bearing its model +x axis points at, and its height
//! above ground. The terrain profile belongs to the location; each
//! placement's horizon is derived from it at the placement height.

use crate::geo::{self, LatLon};
use crate::terrain::TerrainResult;
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const INDEX_FILE: &str = "locations.json";
const PROFILE_DIR: &str = "terrain_profiles";
const CLOUD_DIR: &str = "point_clouds";

/// Where this user's library lives: `$TRAYZERS_CONFIG_DIR`, else the platform
/// config directory. None when neither is available (in-memory only).
pub fn config_dir() -> Option<PathBuf> {
    crate::identity::data_dir("CONFIG_DIR", dirs::config_dir)
}

/// An antenna installed at a location.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub id: String,
    /// Id of the antenna in the antenna library.
    pub antenna_id: String,
    /// True bearing of the antenna model's +x axis, degrees clockwise from north.
    pub azimuth_deg: f64,
    pub height_agl_m: f64,
}

impl Placement {
    /// Bearing of model azimuth `phi_deg` (measured from +x towards +y) once
    /// the model is turned so +x points at `azimuth_deg`.
    pub fn bearing_of(&self, phi_deg: f64) -> f64 {
        (self.azimuth_deg - phi_deg).rem_euclid(360.0)
    }

    /// Model azimuth that points at true bearing `bearing_deg`.
    pub fn model_azimuth_of(&self, bearing_deg: f64) -> f64 {
        (self.azimuth_deg - bearing_deg).rem_euclid(360.0)
    }

    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "antenna_id": self.antenna_id,
            "azimuth_deg": self.azimuth_deg,
            "height_agl_m": self.height_agl_m,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            id: v.get("id")?.as_str()?.to_string(),
            antenna_id: v.get("antenna_id")?.as_str()?.to_string(),
            azimuth_deg: v
                .get("azimuth_deg")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .rem_euclid(360.0),
            height_agl_m: v.get("height_agl_m").and_then(Value::as_f64).unwrap_or(0.0),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedLocation {
    pub id: String,
    pub name: String,
    pub center: LatLon,
    /// Height used for the terrain horizon when no placement is selected,
    /// and the default for new placements.
    pub antenna_height_m: f64,
    /// File name (within the profile directory) of the saved terrain profile.
    pub terrain_file: Option<String>,
    /// RFC 3339 time the entry was last written.
    pub saved_at: String,
    pub placements: Vec<Placement>,
    /// How the ground under this location is chosen for its antennas.
    pub soil: crate::soil::Soil,
    /// How the man-made noise at this location is chosen.
    pub noise: crate::noise::Noise,
    /// The point cloud of this location, if one was imported.
    pub point_cloud: Option<crate::pointcloud::CloudRef>,
}

impl SavedLocation {
    /// A point that is not in the library, as a location with nothing
    /// set, for the views that show one.
    pub fn unsaved(center: LatLon) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            center,
            antenna_height_m: 10.0,
            terrain_file: None,
            saved_at: String::new(),
            placements: Vec::new(),
            soil: crate::soil::Soil::default(),
            noise: crate::noise::Noise::default(),
            point_cloud: None,
        }
    }

    /// Ground under this location as (εr, σ S/m), or None when its soil mode
    /// leaves the antennas' own ground in place.
    pub fn ground(&self) -> Option<(f64, f64)> {
        self.soil.ground(self.center)
    }

    /// Noise profile of this location, or None when its noise mode leaves
    /// the HF model's own noise setting in place.
    pub fn noise_profile(&self) -> Option<crate::noise::Profile> {
        self.noise.profile(self.center)
    }

    pub fn locator(&self) -> String {
        geo::maidenhead::encode(self.center, 6)
    }

    /// H3 cell index of the centre at resolution 9 (about 0.1 km² cells).
    pub fn h3_index(&self) -> String {
        geo::h3::encode(self.center, 9).unwrap_or_default()
    }

    pub fn placement(&self, id: &str) -> Option<usize> {
        self.placements.iter().position(|p| p.id == id)
    }

    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "lat": self.center.lat,
            "lon": self.center.lon,
            "antenna_height_m": self.antenna_height_m,
            "terrain_file": self.terrain_file,
            "saved_at": self.saved_at,
            "placements": self.placements.iter().map(Placement::to_json).collect::<Vec<_>>(),
            "soil": self.soil.to_json(),
            "noise": self.noise.to_json(),
            "point_cloud": self.point_cloud.as_ref().map(|c| c.to_json()),
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let name = v.get("name")?.as_str()?.to_string();
        Some(Self {
            // Version-1 files have no ids; derive a stable one from the name.
            id: v
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| slug(&name)),
            name,
            center: LatLon::new(v.get("lat")?.as_f64()?, v.get("lon")?.as_f64()?),
            antenna_height_m: v
                .get("antenna_height_m")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            terrain_file: v
                .get("terrain_file")
                .and_then(Value::as_str)
                .map(str::to_string),
            saved_at: v
                .get("saved_at")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            placements: v
                .get("placements")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Placement::from_json).collect())
                .unwrap_or_default(),
            soil: crate::soil::Soil::from_json(v.get("soil")),
            noise: crate::noise::Noise::from_json(v.get("noise")),
            point_cloud: v
                .get("point_cloud")
                .and_then(crate::pointcloud::CloudRef::from_json),
        })
    }
}

pub struct LocationStore {
    items: Vec<SavedLocation>,
    /// None when no config directory is available; the store then works in memory only.
    dir: Option<PathBuf>,
}

impl LocationStore {
    /// Open the store in the per-user config directory, or in
    /// `$TRAYZERS_CONFIG_DIR` when that is set.
    pub fn load() -> Self {
        Self::open(config_dir())
    }

    /// Open a store rooted at `dir` (None for an in-memory store).
    pub fn open(dir: Option<PathBuf>) -> Self {
        let mut store = Self {
            items: Vec::new(),
            dir,
        };
        if let Some(path) = store.index_path() {
            match fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(v) => {
                        store.items = v
                            .get("locations")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(SavedLocation::from_json).collect())
                            .unwrap_or_default();
                    }
                    Err(e) => log::warn!("locations: {} is not valid JSON: {e}", path.display()),
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => log::warn!("locations: cannot read {}: {e}", path.display()),
            }
        }
        store.sort();
        store
    }

    #[allow(dead_code)]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn items(&self) -> &[SavedLocation] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn index_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(INDEX_FILE))
    }

    fn profile_dir(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(PROFILE_DIR))
    }

    fn sort(&mut self) {
        self.items.sort_by_cached_key(|l| l.name.to_lowercase());
    }

    /// Write the index. Profiles are written as they change, not here.
    fn write_index(&self) -> io::Result<()> {
        let Some(path) = self.index_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let doc = json!({ "version": 2, "locations": self.items.iter().map(SavedLocation::to_json).collect::<Vec<_>>() });
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&doc)?)?;
        fs::rename(&tmp, &path)
    }

    /// Index of the entry whose name matches `name`, ignoring case and surrounding space.
    pub fn find(&self, name: &str) -> Option<usize> {
        let want = name.trim().to_lowercase();
        self.items
            .iter()
            .position(|l| l.name.to_lowercase() == want)
    }

    pub fn find_id(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|l| l.id == id)
    }

    /// Indices of entries matching `query`: every whitespace-separated token
    /// must occur (case-insensitively) in the name, the Maidenhead locator or
    /// the H3 index. An empty query matches everything.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let tokens: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                if tokens.is_empty() {
                    return true;
                }
                let hay = format!(
                    "{} {} {}",
                    l.name.to_lowercase(),
                    l.locator().to_lowercase(),
                    l.h3_index()
                );
                tokens.iter().all(|t| hay.contains(t.as_str()))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Index of the entry at exactly this centre, if any.
    pub fn find_at(&self, center: LatLon) -> Option<usize> {
        self.items.iter().position(|l| same_point(l.center, center))
    }

    fn check_name(&self, name: &str, except: Option<usize>) -> io::Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "name is empty"));
        }
        if self.find(name).is_some_and(|i| Some(i) != except) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("a location named {name} already exists"),
            ));
        }
        Ok(name.to_string())
    }

    /// Create a new location. Returns its index.
    pub fn create(
        &mut self,
        name: &str,
        center: LatLon,
        antenna_height_m: f64,
    ) -> io::Result<usize> {
        let name = self.check_name(name, None)?;
        let id = crate::antenna::store::new_id(&name);
        self.items.push(SavedLocation {
            id: id.clone(),
            name,
            center: LatLon::new(
                center.lat.clamp(-90.0, 90.0),
                geo::normalize_lon(center.lon),
            ),
            antenna_height_m,
            terrain_file: None,
            saved_at: crate::antenna::store::now_rfc3339(),
            placements: Vec::new(),
            soil: crate::soil::Soil::default(),
            noise: crate::noise::Noise::default(),
            point_cloud: None,
        });
        self.sort();
        self.write_index()?;
        Ok(self.find_id(&id).expect("entry just created"))
    }

    pub fn rename(&mut self, idx: usize, name: &str) -> io::Result<()> {
        let name = self.check_name(name, Some(idx))?;
        self.items[idx].name = name;
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        self.sort();
        self.write_index()
    }

    /// Move a location. A terrain profile computed for the old centre is dropped.
    pub fn set_center(&mut self, idx: usize, center: LatLon) -> io::Result<()> {
        let center = LatLon::new(
            center.lat.clamp(-90.0, 90.0),
            geo::normalize_lon(center.lon),
        );
        if same_point(self.items[idx].center, center) {
            return Ok(());
        }
        self.items[idx].center = center;
        if let Some(f) = self.items[idx].terrain_file.take() {
            self.remove_profile(&f);
        }
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        self.write_index()
    }

    /// Change a location's noise setting.
    pub fn set_noise(&mut self, idx: usize, noise: crate::noise::Noise) -> io::Result<()> {
        self.items[idx].noise = noise;
        self.write_index()
    }

    /// Change a location's soil setting.
    pub fn set_soil(&mut self, idx: usize, soil: crate::soil::Soil) -> io::Result<()> {
        self.items[idx].soil = soil;
        self.write_index()
    }

    pub fn set_height(&mut self, idx: usize, height_m: f64) -> io::Result<()> {
        self.items[idx].antenna_height_m = height_m;
        self.write_index()
    }

    /// Add a placement; returns its index within the location.
    #[cfg(test)]
    pub fn add_placement(
        &mut self,
        idx: usize,
        antenna_id: &str,
        azimuth_deg: f64,
        height_agl_m: f64,
    ) -> io::Result<usize> {
        let id = crate::antenna::store::new_id("placement");
        self.items[idx].placements.push(Placement {
            id,
            antenna_id: antenna_id.to_string(),
            azimuth_deg: azimuth_deg.rem_euclid(360.0),
            height_agl_m,
        });
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        self.write_index()?;
        Ok(self.items[idx].placements.len() - 1)
    }

    #[cfg(test)]
    pub fn update_placement(&mut self, idx: usize, pidx: usize, p: Placement) -> io::Result<()> {
        let slot = &mut self.items[idx].placements[pidx];
        if *slot == p {
            return Ok(());
        }
        *slot = Placement {
            azimuth_deg: p.azimuth_deg.rem_euclid(360.0),
            ..p
        };
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        self.write_index()
    }

    #[cfg(test)]
    pub fn remove_placement(&mut self, idx: usize, pidx: usize) -> io::Result<()> {
        self.items[idx].placements.remove(pidx);
        self.write_index()
    }

    /// Replace the placements of entry `idx` (the location page's Save).
    pub fn set_placements(&mut self, idx: usize, placements: Vec<Placement>) -> io::Result<()> {
        let placements: Vec<Placement> = placements
            .into_iter()
            .map(|p| Placement {
                azimuth_deg: p.azimuth_deg.rem_euclid(360.0),
                ..p
            })
            .collect();
        if self.items[idx].placements == placements {
            return Ok(());
        }
        self.items[idx].placements = placements;
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        self.write_index()
    }

    /// Copy entry `idx` under a new name ("… copy"): its position, settings,
    /// placements and terrain profile. The point cloud's files are shared,
    /// not copied. Returns the copy's index.
    pub fn duplicate(&mut self, idx: usize) -> io::Result<usize> {
        let from = self.items[idx].clone();
        let mut name = format!("{} copy", from.name);
        let mut k = 2;
        while self.find(&name).is_some() {
            name = format!("{} copy {k}", from.name);
            k += 1;
        }
        let terrain = self.load_terrain(idx);
        let id = crate::antenna::store::new_id(&name);
        self.items.push(SavedLocation {
            id: id.clone(),
            name,
            terrain_file: None,
            saved_at: crate::antenna::store::now_rfc3339(),
            placements: from
                .placements
                .iter()
                .map(|p| Placement {
                    id: crate::antenna::store::new_id("placement"),
                    ..p.clone()
                })
                .collect(),
            ..from
        });
        self.sort();
        self.write_index()?;
        let new = self.find_id(&id).expect("entry just created");
        if let Some(t) = terrain {
            self.attach_terrain(new, &t)?;
        }
        Ok(self.find_id(&id).expect("entry just created"))
    }

    /// Drop every placement of a deleted antenna. Returns how many were removed.
    pub fn remove_antenna(&mut self, antenna_id: &str) -> io::Result<usize> {
        let mut n = 0;
        for l in &mut self.items {
            let before = l.placements.len();
            l.placements.retain(|p| p.antenna_id != antenna_id);
            n += before - l.placements.len();
        }
        if n > 0 {
            self.write_index()?;
        }
        Ok(n)
    }

    /// Save (or replace) `name` with the given centre and antenna height. When
    /// `terrain` is given it is written as the entry's profile. Returns the index.
    #[cfg(test)]
    pub fn upsert(
        &mut self,
        name: &str,
        center: LatLon,
        antenna_height_m: f64,
        terrain: Option<&TerrainResult>,
    ) -> io::Result<usize> {
        let name = name.trim();
        if name.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "name is empty"));
        }
        let saved_at = crate::antenna::store::now_rfc3339();
        let existing = self.find(name);
        let old_file = existing.and_then(|i| self.items[i].terrain_file.clone());
        let terrain_file = match terrain {
            Some(t) => Some(self.write_profile(name, t)?),
            // Keep an existing profile only if it was computed for the same point.
            None => existing.and_then(|i| {
                if same_point(self.items[i].center, center) {
                    old_file.clone()
                } else {
                    None
                }
            }),
        };
        if let Some(old) = old_file.filter(|f| Some(f) != terrain_file.as_ref()) {
            self.remove_profile(&old);
        }
        let (id, placements, soil, noise) = match existing {
            Some(i) => (
                self.items[i].id.clone(),
                self.items[i].placements.clone(),
                self.items[i].soil.clone(),
                self.items[i].noise.clone(),
            ),
            None => (
                crate::antenna::store::new_id(name),
                Vec::new(),
                crate::soil::Soil::default(),
                crate::noise::Noise::default(),
            ),
        };
        let point_cloud = existing.and_then(|i| self.items[i].point_cloud.clone());
        let entry = SavedLocation {
            id,
            name: name.to_string(),
            center,
            antenna_height_m,
            terrain_file,
            saved_at,
            placements,
            soil,
            noise,
            point_cloud,
        };
        match existing {
            Some(i) => self.items[i] = entry,
            None => self.items.push(entry),
        }
        self.sort();
        self.write_index()?;
        Ok(self.find(name).expect("entry just written"))
    }

    /// Attach a freshly computed profile to entry `idx` (e.g. after an analysis
    /// finished while that location was selected).
    pub fn attach_terrain(&mut self, idx: usize, terrain: &TerrainResult) -> io::Result<()> {
        let name = self.items[idx].name.clone();
        let file = self.write_profile(&name, terrain)?;
        if let Some(old) = self.items[idx].terrain_file.take().filter(|f| *f != file) {
            self.remove_profile(&old);
        }
        self.items[idx].terrain_file = Some(file);
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        self.write_index()
    }

    pub fn remove(&mut self, idx: usize) -> io::Result<()> {
        let entry = self.items.remove(idx);
        if let Some(f) = entry.terrain_file {
            self.remove_profile(&f);
        }
        if let Some(c) = entry.point_cloud {
            self.remove_cloud_file(&c.file);
            if let Some(raw) = &c.raw {
                self.remove_cloud_file(raw);
            }
        }
        self.write_index()
    }

    fn cloud_dir(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(CLOUD_DIR))
    }

    /// Delete a point-cloud file, unless a location still uses it: scans
    /// are shared between the locations that hold the same one.
    fn remove_cloud_file(&self, file: &str) {
        let used = self.items.iter().filter_map(|l| l.point_cloud.as_ref()).any(|c| {
            c.file == file || c.raw.as_deref() == Some(file)
        });
        if used {
            return;
        }
        if let Some(dir) = self.cloud_dir() {
            let _ = fs::remove_file(dir.join(file));
        }
    }

    /// Give entry `idx` a point cloud, in place of any it has. With `grid`
    /// the grid is written (a new import); without, only where the saved
    /// one lies is changed.
    pub fn set_point_cloud(
        &mut self,
        idx: usize,
        mut cloud: crate::pointcloud::CloudRef,
        new: Option<(&crate::pointcloud::Grid, &Path)>,
    ) -> io::Result<()> {
        let old = self.items[idx].point_cloud.clone();
        // Files to delete afterwards if no location uses them any more.
        let mut dropped: Vec<String> = Vec::new();
        match new {
            Some((grid, scan)) => {
                // Files are named after the scan's contents, so the same
                // scan imported at several locations is stored once.
                let stem = format!("scan_{:016x}", file_hash(scan)?);
                cloud.file = format!("{stem}.azpc");
                let ext = scan
                    .extension()
                    .and_then(|e| e.to_str())
                    .filter(|e| e.eq_ignore_ascii_case("las"))
                    .map_or("laz", |_| "las");
                let raw = format!("{stem}.{ext}");
                cloud.raw = None;
                if let Some(dir) = self.cloud_dir() {
                    fs::create_dir_all(&dir)?;
                    // The scan itself is kept beside the grid, unless a
                    // copy is there already.
                    let to = dir.join(&raw);
                    if !to.exists() {
                        let tmp = dir.join(format!("{raw}.tmp"));
                        fs::copy(scan, &tmp)?;
                        fs::rename(&tmp, &to)?;
                    }
                    cloud.raw = Some(raw.clone());
                    let grid_path = dir.join(&cloud.file);
                    if !grid_path.exists() {
                        grid.write_to(&grid_path)?;
                    }
                }
                if let Some(old) = old {
                    for f in [Some(old.file), old.raw].into_iter().flatten() {
                        if f != cloud.file && f != raw {
                            dropped.push(f);
                        }
                    }
                }
            }
            None => match old {
                Some(old) => {
                    cloud.file = old.file;
                    cloud.raw = old.raw;
                }
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        "the location has no point cloud",
                    ))
                }
            },
        }
        self.items[idx].point_cloud = Some(cloud);
        self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
        for f in dropped {
            self.remove_cloud_file(&f);
        }
        self.write_index()
    }

    /// Delete the point cloud of entry `idx`.
    pub fn remove_point_cloud(&mut self, idx: usize) -> io::Result<()> {
        if let Some(c) = self.items[idx].point_cloud.take() {
            self.remove_cloud_file(&c.file);
            if let Some(raw) = &c.raw {
                self.remove_cloud_file(raw);
            }
            self.items[idx].saved_at = crate::antenna::store::now_rfc3339();
            self.write_index()?;
        }
        Ok(())
    }

    /// Where the saved copy of entry `idx`'s scan is, when it has one.
    pub fn point_cloud_scan(&self, idx: usize) -> Option<PathBuf> {
        let raw = self.items.get(idx)?.point_cloud.as_ref()?.raw.as_ref()?;
        Some(self.cloud_dir()?.join(raw)).filter(|p| p.exists())
    }

    /// Read the saved point-cloud grid of entry `idx`.
    pub fn load_point_cloud(&self, idx: usize) -> Option<crate::pointcloud::Grid> {
        let file = &self.items.get(idx)?.point_cloud.as_ref()?.file;
        let path = self.cloud_dir()?.join(file);
        match crate::pointcloud::Grid::read_from(&path) {
            Ok(g) => Some(g),
            Err(e) => {
                log::warn!("locations: cannot read point cloud {}: {e}", path.display());
                None
            }
        }
    }

    fn terrain_path(&self, idx: usize) -> Option<PathBuf> {
        let file = self.items.get(idx)?.terrain_file.as_ref()?;
        Some(self.profile_dir()?.join(file))
    }

    /// Legacy profiles stay usable offline until their replacement is ready.
    pub fn has_current_terrain(&self, idx: usize) -> bool {
        self.terrain_path(idx)
            .is_some_and(|path| TerrainResult::has_fractional_tiles(&path))
    }

    /// Read the saved profile for entry `idx`, if it has one and the file is intact.
    pub fn load_terrain(&self, idx: usize) -> Option<TerrainResult> {
        let path = self.terrain_path(idx)?;
        match TerrainResult::read_from(&path) {
            Ok(t) => Some(t),
            Err(e) => {
                log::warn!(
                    "locations: cannot read terrain profile {}: {e}",
                    path.display()
                );
                None
            }
        }
    }

    fn write_profile(&self, name: &str, t: &TerrainResult) -> io::Result<String> {
        let Some(dir) = self.profile_dir() else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "no config directory for terrain profiles",
            ));
        };
        fs::create_dir_all(&dir)?;
        let file = format!("{}.terrain", slug(name));
        let path = dir.join(&file);
        let tmp = path.with_extension("terrain.tmp");
        t.write_to(&tmp)?;
        fs::rename(&tmp, &path)?;
        Ok(file)
    }

    fn remove_profile(&self, file: &str) {
        if let Some(dir) = self.profile_dir() {
            let _ = fs::remove_file(dir.join(file));
        }
    }
}

/// A 64-bit FNV-1a hash of a file's length and contents, to tell one scan
/// from another.
fn file_hash(path: &Path) -> io::Result<u64> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    eat(&file.metadata()?.len().to_le_bytes());
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        eat(&buf[..n]);
    }
    Ok(h)
}

fn same_point(a: LatLon, b: LatLon) -> bool {
    (a.lat - b.lat).abs() < 1e-9 && (a.lon - b.lon).abs() < 1e-9
}

/// File-system-safe stem for a location name.
fn slug(name: &str) -> String {
    let s = crate::antenna::store::slug(name);
    if s == "item" {
        "location".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("trayzers_locations_{}_{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn slug_is_safe() {
        assert_eq!(slug("Home QTH / Tower #2"), "home_qth_tower_2");
        assert_eq!(slug("***"), "location");
    }

    #[test]
    fn a_point_cloud_is_saved_moved_and_deleted_with_its_location() {
        use crate::pointcloud::{Align, CloudRef, Grid};
        let dir = temp_dir("cloud");
        let mut s = LocationStore::open(Some(dir.clone()));
        let i = s.create("Hill", LatLon::new(39.4, -76.68), 0.0).unwrap();
        let grid = Grid {
            nx: 2,
            ny: 2,
            cell: 5.0,
            x0: 100.0,
            y0: 200.0,
            top: vec![10.0, 12.0, f32::NAN, 30.0],
            ground: vec![9.0, f32::NAN, f32::NAN, 11.0],
        };
        let mut cloud = CloudRef {
            file: String::new(),
            source: "scan.laz".into(),
            n_points: 4,
            crs: None,
            align: Align {
                center: LatLon::new(39.4, -76.68),
                rotation_deg: 0.0,
                m_per_unit: 1.0,
            },
            georef: None,
            width: 10.0,
            height: 10.0,
            raw: None,
        };
        let scan = dir.join("downloaded scan.laz");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&scan, b"the scan's bytes").unwrap();
        // Realigning needs a saved cloud.
        assert!(s.set_point_cloud(i, cloud.clone(), None).is_err());
        s.set_point_cloud(i, cloud.clone(), Some((&grid, &scan)))
            .unwrap();
        let file = s.items()[i].point_cloud.clone().unwrap().file;
        assert!(dir.join(CLOUD_DIR).join(&file).exists());
        // The scan itself is copied in beside the grid.
        let kept = s.point_cloud_scan(i).unwrap();
        assert_eq!(fs::read(&kept).unwrap(), b"the scan's bytes");
        assert!(kept.starts_with(dir.join(CLOUD_DIR)) && scan.exists());
        // A second import replaces the first: still one cloud, two files;
        // importing the kept copy itself leaves it whole.
        s.set_point_cloud(i, cloud.clone(), Some((&grid, &kept)))
            .unwrap();
        assert_eq!(fs::read(&kept).unwrap(), b"the scan's bytes");
        assert_eq!(fs::read_dir(dir.join(CLOUD_DIR)).unwrap().count(), 2);
        // A new place on the map is kept, with the grid untouched.
        cloud.align.rotation_deg = 12.5;
        s.set_point_cloud(i, cloud, None).unwrap();
        let s2 = LocationStore::open(Some(dir.clone()));
        let saved = s2.items()[0].point_cloud.clone().unwrap();
        assert_eq!(
            (saved.align.rotation_deg, saved.file.as_str()),
            (12.5, file.as_str())
        );
        assert_eq!(s2.point_cloud_scan(0), Some(kept.clone()));
        let back = s2.load_point_cloud(0).unwrap();
        assert_eq!((back.nx, back.ny, back.cell), (2, 2, 5.0));
        assert!((back.top[3] - 30.0).abs() < 1e-3 && back.top[2].is_nan());
        // Deleting the cloud, or the location, removes the file.
        s.remove_point_cloud(i).unwrap();
        assert!(s.items()[i].point_cloud.is_none());
        assert!(!dir.join(CLOUD_DIR).join(&file).exists() && !kept.exists());
        s.set_point_cloud(i, saved, Some((&grid, &scan))).unwrap();
        s.remove(i).unwrap();
        assert_eq!(fs::read_dir(dir.join(CLOUD_DIR)).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_scan_used_by_several_locations_is_stored_once() {
        use crate::pointcloud::{Align, CloudRef, Grid};
        let dir = temp_dir("shared");
        let mut s = LocationStore::open(Some(dir.clone()));
        let grid = Grid {
            nx: 1,
            ny: 1,
            cell: 5.0,
            x0: 0.0,
            y0: 0.0,
            top: vec![10.0],
            ground: vec![9.0],
        };
        let cloud = CloudRef {
            file: String::new(),
            source: "scan.laz".into(),
            n_points: 1,
            crs: None,
            align: Align {
                center: LatLon::new(39.4, -76.68),
                rotation_deg: 0.0,
                m_per_unit: 1.0,
            },
            georef: None,
            width: 5.0,
            height: 5.0,
            raw: None,
        };
        fs::create_dir_all(&dir).unwrap();
        let scan = dir.join("scan.laz");
        fs::write(&scan, b"one scan").unwrap();
        let files = |s: &LocationStore| fs::read_dir(s.cloud_dir().unwrap()).unwrap().count();
        // The same file imported into two locations: one grid, one scan.
        s.create("A", LatLon::new(39.4, -76.68), 0.0).unwrap();
        s.create("B", LatLon::new(39.5, -76.68), 0.0).unwrap();
        let (a, b) = (s.find("A").unwrap(), s.find("B").unwrap());
        s.set_point_cloud(a, cloud.clone(), Some((&grid, &scan))).unwrap();
        s.set_point_cloud(b, cloud.clone(), Some((&grid, &scan))).unwrap();
        assert_eq!(files(&s), 2);
        assert_eq!(s.point_cloud_scan(a), s.point_cloud_scan(b));
        // A copy of a location shares them too, under a new name and with
        // placements of its own.
        s.add_placement(a, "ant_1", 45.0, 12.0).unwrap();
        let c = s.duplicate(s.find("A").unwrap()).unwrap();
        assert_eq!(s.items()[c].name, "A copy");
        let a = s.find("A").unwrap();
        assert_eq!(s.items()[c].placements.len(), 1);
        assert_ne!(s.items()[c].placements[0].id, s.items()[a].placements[0].id);
        assert_ne!(s.items()[c].id, s.items()[a].id);
        assert_eq!(files(&s), 2);
        // Each keeps its own alignment.
        let mut moved = s.items()[c].point_cloud.clone().unwrap();
        moved.align.rotation_deg = 30.0;
        s.set_point_cloud(c, moved, None).unwrap();
        assert_eq!(s.items()[a].point_cloud.as_ref().unwrap().align.rotation_deg, 0.0);
        // The files go only when the last location using them does.
        s.remove(s.find("A").unwrap()).unwrap();
        s.remove_point_cloud(s.find("B").unwrap()).unwrap();
        assert_eq!(files(&s), 2);
        assert!(s.point_cloud_scan(s.find("A copy").unwrap()).unwrap().exists());
        s.remove(s.find("A copy").unwrap()).unwrap();
        assert_eq!(files(&s), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn round_trip_and_search() {
        let dir = temp_dir("rt");
        let mut s = LocationStore::open(Some(dir.clone()));
        assert!(s.is_empty());
        s.upsert("Home", LatLon::new(39.3984, -76.6803), 10.0, None)
            .unwrap();
        s.upsert("Field day site", LatLon::new(40.0, -75.0), 0.0, None)
            .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s.items()[0].name, "Field day site"); // sorted
        assert_eq!(s.search("home"), vec![1]);
        assert_eq!(s.search("fm19"), vec![1]); // locator match
        assert_eq!(s.search("day field"), vec![0]); // token order free
        assert!(s.search("nowhere").is_empty());
        assert_eq!(s.search("").len(), 2);
        assert_eq!(s.find(" HOME "), Some(1));
        assert_eq!(s.find_at(LatLon::new(40.0, -75.0)), Some(0));

        // Replace keeps a single entry and its id.
        let id = s.items()[1].id.clone();
        s.upsert("home", LatLon::new(39.5, -76.7), 12.0, None)
            .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s.items()[1].antenna_height_m, 12.0);
        assert_eq!(s.items()[1].id, id);

        let again = LocationStore::open(Some(dir.clone()));
        assert_eq!(again.items(), s.items());

        let mut again = again;
        again.remove(0).unwrap();
        assert_eq!(again.len(), 1);
        let third = LocationStore::open(Some(dir.clone()));
        assert_eq!(third.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_rename_move_and_placements() {
        let dir = temp_dir("pl");
        let mut s = LocationStore::open(Some(dir.clone()));
        let i = s
            .create("Home", LatLon::new(39.3984, -76.6803), 10.0)
            .unwrap();
        assert!(s.create("home", LatLon::new(0.0, 0.0), 0.0).is_err());
        assert!(s.create("  ", LatLon::new(0.0, 0.0), 0.0).is_err());
        let p = s.add_placement(i, "ant_1", 45.0, 12.0).unwrap();
        s.add_placement(i, "ant_2", 400.0, 3.0).unwrap();
        assert_eq!(s.items()[i].placements.len(), 2);
        assert_eq!(s.items()[i].placements[1].azimuth_deg, 40.0);
        let pl = s.items()[i].placements[p].clone();
        assert_eq!(pl.bearing_of(0.0), 45.0);
        assert_eq!(pl.bearing_of(90.0), 315.0);
        assert_eq!(pl.model_azimuth_of(45.0), 0.0);
        let mut moved = pl.clone();
        moved.azimuth_deg = 90.0;
        s.update_placement(i, p, moved).unwrap();
        assert_eq!(s.items()[i].placements[p].azimuth_deg, 90.0);
        assert_eq!(s.remove_antenna("ant_2").unwrap(), 1);
        assert_eq!(s.items()[i].placements.len(), 1);

        s.rename(i, "Home QTH").unwrap();
        let i = s.find("home qth").unwrap();
        assert!(s.search(&s.items()[i].h3_index()).contains(&i));
        s.set_center(i, LatLon::new(40.0, -75.0)).unwrap();
        assert_eq!(s.items()[i].center, LatLon::new(40.0, -75.0));

        let again = LocationStore::open(Some(dir.clone()));
        assert_eq!(again.items(), s.items());
        let mut again = again;
        again.remove_placement(i, 0).unwrap();
        assert!(again.items()[i].placements.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_1_index_still_loads() {
        let dir = temp_dir("v1");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(INDEX_FILE),
            r#"{"version":1,"locations":[{"name":"Old","lat":39.0,"lon":-76.0,"antenna_height_m":5.0,"terrain_file":null,"saved_at":""}]}"#,
        )
        .unwrap();
        let s = LocationStore::open(Some(dir.clone()));
        assert_eq!(s.len(), 1);
        assert_eq!(s.items()[0].id, "old");
        assert!(s.items()[0].placements.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn terrain_profile_is_saved_and_loaded() {
        let dir = temp_dir("terrain");
        let mut s = LocationStore::open(Some(dir.clone()));
        let t = TerrainResult::synthetic(LatLon::new(39.3984, -76.6803), 5.0);
        let mut legacy = t.clone();
        legacy.fractional_tiles = false;
        let i = s.upsert("Home", t.center, 5.0, Some(&legacy)).unwrap();
        assert!(!s.has_current_terrain(i));
        let old = s.load_terrain(i).expect("legacy profile still loads");
        assert!(!old.at_height(12.0).fractional_tiles);

        s.attach_terrain(i, &t).unwrap();
        assert!(s.has_current_terrain(i));
        let back = s.load_terrain(i).expect("profile loads");
        assert_eq!(back.elev, t.elev);
        assert_eq!(back.horizon_angle_deg, t.horizon_angle_deg);
        assert_eq!(back.ranges.len(), t.ranges.len());

        // Saving the same name at a different point without terrain drops the stale profile.
        s.upsert("Home", LatLon::new(40.0, -75.0), 5.0, None)
            .unwrap();
        assert!(s.items()[0].terrain_file.is_none());
        assert!(!s.has_current_terrain(0));
        assert!(fs::read_dir(dir.join(PROFILE_DIR))
            .map(|d| d.count() == 0)
            .unwrap_or(true));
        let _ = fs::remove_dir_all(&dir);
    }
}
