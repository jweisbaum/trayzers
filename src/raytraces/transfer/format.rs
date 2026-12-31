//! One versioned, compressed document per completed run. Only numerical
//! results and editor settings cross the boundary, never executable solvers.
use crate::priority::{self, Interruptible};
use super::super::{map, Method, OffGreatCircle, PathPolicy, Run};
use chrono::{DateTime, Utc};
use flate2::{bufread::GzDecoder, write::GzEncoder, Compression};
use hf_raytracers::Geometry;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
#[serde(remote = "Method")]
pub(crate) enum SavedMethod {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    External(u64, bool),
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Geometry")]
pub(crate) enum SavedGeometry {
    Section,
    Sweep,
    Volume,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "PathPolicy")]
enum SavedPolicy {
    Automatic,
    OffGreatCircleOnly,
    GreatCircleOnly,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "OffGreatCircle")]
pub(crate) struct SavedRoute {
    #[serde(with = "SavedPolicy")]
    policy: PathPolicy,
    threshold_km: f64,
    initial_span_deg: f64,
    max_span_deg: f64,
    az_step_deg: f64,
    adaptive: bool,
    max_extra: usize,
}

pub(crate) mod methods {
    use super::*;
    #[derive(Clone, Copy, Serialize, Deserialize)]
    pub(crate) struct Id(#[serde(with = "SavedMethod")] pub(crate) Method);

    pub fn serialize<T: Serialize, S: serde::Serializer>(
        rows: &[(Method, T)],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(rows.iter().map(|(m, row)| (Id(*m), row)))
    }
    pub fn deserialize<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Vec<(Method, T)>, D::Error> {
        Ok(Vec::<(Id, T)>::deserialize(d)?
            .into_iter()
            .map(|(m, t)| (m.0, t))
            .collect())
    }
}

// Station identity uses exact coordinates. Parse the decimal strings with
// f64::from_str to avoid rounding a station to a neighbouring float in JSON.
pub(crate) mod center {
    use super::*;
    use crate::geo::LatLon;
    pub fn serialize<S: serde::Serializer>(p: &LatLon, s: S) -> Result<S::Ok, S::Error> {
        [p.lat.to_string(), p.lon.to_string()].serialize(s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<LatLon, D::Error> {
        let [lat, lon] = <[String; 2]>::deserialize(d)?;
        Ok(LatLon::new(
            lat.parse().map_err(serde::de::Error::custom)?,
            lon.parse().map_err(serde::de::Error::custom)?,
        ))
    }
}

pub(crate) mod color {
    use super::*;
    use egui::Color32;
    pub fn serialize<S: serde::Serializer>(color: &Color32, s: S) -> Result<S::Ok, S::Error> {
        color.to_array().serialize(s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Color32, D::Error> {
        let [r, g, b, a] = <[u8; 4]>::deserialize(d)?;
        Ok(Color32::from_rgba_premultiplied(r, g, b, a))
    }
}

mod utc {
    use super::*;
    pub fn serialize<S: serde::Serializer>(time: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&time.to_rfc3339())
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Serialize, Deserialize)]
pub(super) enum ResultData {
    Slice(Run),
    Map(map::Maps, #[serde(with = "utc")] DateTime<Utc>),
}

// A short signature makes version errors distinguishable from broken gzip data.
const MAGIC: &[u8; 8] = b"TRAYRAY\x01";
const WITH_PATHS: &[u8; 8] = b"TRAYRAY\x02";
pub(super) const EXT: &str = "trz";
const MAX_BYTES: u64 = 512 * 1024 * 1024;

struct LimitedWriter<W>(W, u64);
impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() as u64 > self.1 {
            return Err(std::io::Error::other(
                "Raytrace exceeds the 512 MiB uncompressed file limit.",
            ));
        }
        let len = self.0.write(bytes)?;
        self.1 -= len as u64;
        Ok(len)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl ResultData {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Slice(run) => run.validate_result(),
            Self::Map(maps, _) => maps.validate_result(),
        }
    }

    fn stage(&self, folder: &Path) -> Result<NamedTempFile, String> {
        self.validate()?;
        if let Self::Map(maps, _) = self {
            maps.validate_path_data()?;
        }
        let mut temp = NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
        {
            let mut file = Interruptible(temp.as_file_mut());
            let paths = match self {
                Self::Map(maps, _) if maps.has_paths() => Some(maps),
                _ => None,
            };
            file.write_all(if paths.is_some() { WITH_PATHS } else { MAGIC })
                .map_err(|e| e.to_string())?;
            let mut writer = BufWriter::new(LimitedWriter(
                GzEncoder::new(file, Compression::fast()),
                MAX_BYTES,
            ));
            serde_json::to_writer(&mut writer, self).map_err(|e| e.to_string())?;
            let zip = writer.into_inner().map_err(|e| e.to_string())?;
            let mut file = zip.0.finish().map_err(|e| e.to_string())?;
            if let Some(maps) = paths {
                maps.write_paths(&mut file).map_err(|e| e.to_string())?;
            }
            file.0.sync_all().map_err(|e| e.to_string())?;
        }
        Ok(temp)
    }

    pub(super) fn write(&self, folder: &Path, stem: &str) -> Result<PathBuf, String> {
        let mut temp = priority::retry(|| self.stage(folder))?;
        // Never replace an existing export, even if two instances are writing.
        for n in 1.. {
            let name = if n == 1 {
                format!("{stem}.{EXT}")
            } else {
                format!("{stem}-{n}.{EXT}")
            };
            let path = folder.join(name);
            match temp.persist_noclobber(&path) {
                Ok(_) => return Ok(path),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => temp = e.file,
                Err(e) => return Err(e.error.to_string()),
            }
        }
        unreachable!()
    }

    pub(super) fn read(path: &Path) -> Result<Self, String> {
        priority::retry(|| Self::read_once(path))
    }

    fn read_once(path: &Path) -> Result<Self, String> {
        let mut file = BufReader::new(Interruptible(File::open(path).map_err(|e| e.to_string())?));
        let mut magic = [0; 8];
        if file.read_exact(&mut magic).is_err() || (&magic != MAGIC && &magic != WITH_PATHS) {
            return Err("Unknown raytrace format or version.".into());
        }
        let mut input = GzDecoder::new(file).take(MAX_BYTES + 1);
        let data = serde_json::from_reader::<_, Self>(BufReader::new(&mut input));
        if input.limit() == 0 {
            return Err("Raytrace exceeds the 512 MiB uncompressed file limit.".into());
        }
        let mut data = data.map_err(|e| e.to_string())?;
        data.validate()?;
        let mut file = input.into_inner().into_inner();
        if &magic == WITH_PATHS {
            let Self::Map(maps, _) = &mut data else {
                return Err("Unexpected trajectory section.".into());
            };
            maps.read_paths(&mut file)
                .map_err(|e| format!("Invalid trajectory section. {e}"))?;
        }
        match &mut data {
            Self::Map(maps, _) => maps.validate_path_data()?,
            Self::Slice(run) => run.restore_metrics(),
        }
        if file.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
            return Err("Unexpected data after raytrace.".into());
        }
        Ok(data)
    }
}
