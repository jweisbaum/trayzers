use super::*;
use crate::realtime::LatLonGrid;
use std::io::{Read, Write};

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid archive snapshot")
}

impl IonoConfigStore {
    fn root(&self) -> io::Result<PathBuf> {
        Ok(self
            .dir
            .as_ref()
            .ok_or_else(|| io::Error::other("Library directory unavailable."))?
            .join("ionosphere_archives"))
    }

    pub(super) fn archive_path(&self, id: &str) -> io::Result<PathBuf> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(invalid());
        }
        Ok(self.root()?.join(id))
    }

    pub(super) fn stage_archive(&self) -> io::Result<tempfile::TempDir> {
        let root = self.root()?;
        fs::create_dir_all(&root)?;
        tempfile::Builder::new()
            .prefix(".download-")
            .tempdir_in(root)
    }

    pub(super) fn commit_archive(&mut self, name: &str, ready: Prepared) -> io::Result<usize> {
        let name = self.check_name(name, None)?;
        let id = crate::antenna::store::new_id(&name);
        let dst = self.archive_path(&id)?;
        fs::rename(ready.dir.path(), &dst)?;
        self.items.push(IonoConfig {
            id: id.clone(),
            name,
            model: ModelType::Archive(ready.snapshot.source),
            saved_at: crate::antenna::store::now_rfc3339(),
            values: Default::default(),
            archive: Some(ready.snapshot),
            capture: None,
            sami3: None,
        });
        self.sort();
        if let Err(e) = self.write() {
            self.items.retain(|c| c.id != id);
            self.remove_archive(&id);
            return Err(e);
        }
        Ok(self.find_id(&id).unwrap())
    }

    pub(in crate::ionoconfig) fn restore_archives(&mut self) {
        for i in 0..self.items.len() {
            let c = &self.items[i];
            let ModelType::Archive(source) = c.model else {
                continue;
            };
            match self.archive_path(&c.id).and_then(|dir| read(&dir, source)) {
                Ok(a) => self.items[i].archive = Some(Arc::new(a)),
                Err(e) => log::warn!("Cannot load archive {} ({e})", c.name),
            }
        }
    }

    pub(in crate::ionoconfig) fn duplicate_archive(
        &mut self,
        i: usize,
        name: &str,
    ) -> io::Result<usize> {
        let c = &self.items[i];
        let snapshot = c.archive.clone().ok_or_else(invalid)?;
        let src = self.archive_path(&c.id)?;
        let dir = self.stage_archive()?;
        for file in [snapshot.source.raw_name(), "grid.bin", "manifest.json"] {
            fs::hard_link(src.join(file), dir.path().join(file))?;
        }
        self.commit_archive(name, Prepared { dir, snapshot })
    }

    pub(in crate::ionoconfig) fn remove_archive(&self, id: &str) {
        if let Ok(path) = self.archive_path(id) {
            if let Err(e) = fs::remove_dir_all(path) {
                log::warn!("Cannot remove snapshot {id} ({e})");
            }
        }
    }
}

pub(super) fn write(dir: &Path, a: &Snapshot) -> io::Result<()> {
    let d = &a.density;
    let g = &d.levels[0];
    let mut out = io::BufWriter::new(fs::File::create(dir.join("grid.bin"))?);
    let mut crc = crc32fast::Hasher::new();
    for l in &d.levels {
        let bytes: Vec<_> = l.values.iter().flat_map(|n| n.to_le_bytes()).collect();
        crc.update(&bytes);
        out.write_all(&bytes)?;
    }
    out.flush()?;
    let manifest = json!({
        "version":1, "archive":a.metadata(), "raw":a.source.raw_name(),
        "density_units":"electrons/m3", "layout":"height, latitude, longitude (little-endian f32)",
        "heights_km":d.heights, "lat":[g.lat0,g.dlat,g.nlat], "lon":[g.lon0,g.dlon,g.nlon],
        "grid_crc32":crc.finalize()
    });
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )
}

fn read(dir: &Path, source: Source) -> io::Result<Snapshot> {
    let doc = dir.join("manifest.json");
    if fs::metadata(&doc)?.len() > 1 << 20 {
        return Err(invalid());
    }
    let m: Value = serde_json::from_slice(&fs::read(doc)?)?;
    let a = &m["archive"];
    let bytes = a["raw_bytes"].as_u64().ok_or_else(invalid)?;
    if m["version"] != 1
        || a["source"] != source.key()
        || bytes == 0
        || fs::metadata(dir.join(source.raw_name()))?.len() != bytes
    {
        return Err(invalid());
    }
    let valid = a["valid"]
        .as_str()
        .and_then(|s| s.parse::<DateTime<Utc>>().ok())
        .ok_or_else(invalid)?;
    let label = a["product"].as_str().ok_or_else(invalid)?.to_owned();
    let origin = a["origin"].as_str().ok_or_else(invalid)?.to_owned();
    let heights: Vec<f64> = serde_json::from_value(m["heights_km"].clone())?;
    let (lat0, dlat, nlat): (f64, f64, usize) = serde_json::from_value(m["lat"].clone())?;
    let (lon0, dlon, nlon): (f64, f64, usize) = serde_json::from_value(m["lon"].clone())?;
    let size = nlat
        .checked_mul(nlon)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(invalid)?;
    let total = size.checked_mul(heights.len()).ok_or_else(invalid)?;
    let mut input = fs::File::open(dir.join("grid.bin"))?;
    if total == 0
        || total > 512 << 20
        || total as u64 != input.metadata()?.len()
        || heights.len() > 4096
    {
        return Err(invalid());
    }
    let mut levels = Vec::new();
    let mut row = vec![0; size];
    let mut crc = crc32fast::Hasher::new();
    for _ in &heights {
        input.read_exact(&mut row)?;
        crc.update(&row);
        let values = row
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        levels.push(LatLonGrid {
            nlat,
            nlon,
            lat0,
            lon0,
            dlat,
            dlon,
            values,
        });
    }
    if m["grid_crc32"] != crc.finalize() {
        return Err(invalid());
    }
    let density = Density {
        valid,
        label,
        heights,
        levels,
    };
    decode::validate(&density).map_err(io::Error::other)?;
    Ok(Snapshot {
        source,
        density,
        origin,
        bytes,
    })
}
