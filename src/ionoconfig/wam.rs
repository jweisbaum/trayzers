//! One immutable, checksummed file per WAM-IPE capture. Save only the
//! current maps and matched profile, never the hourly cache.
use super::{IonoConfigStore, ModelType, Values};
use crate::ionomodel::wam::Capture;
use crate::realtime::LatLonGrid;
use crate::wamipe::{Density, Profiles, WamIpe};
use chrono::{DateTime, Duration, Timelike, Utc};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
    sync::Arc,
};

impl IonoConfigStore {
    pub fn create_capture(&mut self, name: &str, now: &WamIpe) -> io::Result<usize> {
        let data = Capture::from_nowcast(now).map_err(io::Error::other)?;
        self.create_with_capture(
            name,
            ModelType::WamCapture,
            &Values::new(),
            Some(Arc::new(data)),
        )
    }

    fn capture_path(&self, id: &str) -> io::Result<PathBuf> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(invalid());
        }
        let dir = self
            .dir
            .as_ref()
            .ok_or_else(|| io::Error::other("The Library folder is unavailable."))?;
        Ok(dir.join("wam_ipe").join(format!("{id}.bin.gz")))
    }

    pub(super) fn save_capture(&self, id: &str, data: &Capture) -> io::Result<()> {
        let path = self.capture_path(id)?;
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let result = (|| {
            let file = fs::File::create(&tmp)?;
            let mut encoder = GzEncoder::new(file, Compression::fast());
            encoder.write_all(&encode(id, data)?)?;
            encoder.finish()?.sync_all()?;
            fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    fn read_capture(&self, id: &str) -> io::Result<Capture> {
        let file = fs::File::open(self.capture_path(id)?)?;
        // The feed caps the seven combined ion slabs at 64 MiB.
        const LIMIT: u64 = 64 << 20;
        let mut data = Vec::new();
        GzDecoder::new(file)
            .take(LIMIT + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            return Err(invalid());
        }
        decode(id, &data)
    }

    pub(super) fn restore_captures(&mut self) {
        for i in 0..self.items.len() {
            let c = &self.items[i];
            if c.model != ModelType::WamCapture {
                continue;
            }
            match self.read_capture(&c.id) {
                Ok(w) => self.items[i].capture = Some(Arc::new(w)),
                Err(e) => log::warn!("Could not load WAM-IPE capture {}: {e}", c.name),
            }
        }
    }

    pub(super) fn remove_capture(&self, id: &str) {
        if let Ok(path) = self.capture_path(id) {
            if let Err(e) = fs::remove_file(path) {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("Removing WAM-IPE capture: {e}");
                }
            }
        }
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid WAM-IPE capture.")
}

// One JSON header line, then binary f64 heights and independent native
// grids. Keep float bits, including the absence mask on E/F1 peaks.
fn encode(id: &str, w: &Capture) -> io::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(&serde_json::json!({
        "version": 1, "id": id, "nowcast": w.metadata(), "levels": w.density.heights.len(),
    }))?;
    bytes.push(b'\n');
    for h in &w.density.heights {
        bytes.extend_from_slice(&h.to_le_bytes());
    }
    let p = &w.profiles;
    for g in w
        .maps()
        .into_iter()
        .chain([&p.e_lo, &p.e_hi, &p.f1_lo, &p.f1_hi])
        .chain(&w.density.levels)
    {
        for n in [g.nlat, g.nlon] {
            bytes.extend_from_slice(&(n as u32).to_le_bytes());
        }
        for x in [g.lat0, g.dlat, g.lon0, g.dlon] {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        for v in &g.values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    Ok(bytes)
}

// Earlier captures stored the file's init_date, but also kept the cycle
// label (e.g. "wrs 12z"). Use the occurrence of that hour nearest the saved
// init, since the valid time can be on a different day from the cycle.
fn saved_cycle(init: DateTime<Utc>, label: &str) -> io::Result<DateTime<Utc>> {
    let hour = label
        .split_whitespace()
        .last()
        .and_then(|s| s.strip_suffix('z'))
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|h| matches!(h, 0 | 6 | 12 | 18))
        .ok_or_else(invalid)?;
    let offset = (i64::from(hour) - i64::from(init.hour()) + 12).rem_euclid(24) - 12;
    init.checked_add_signed(Duration::hours(offset))
        .ok_or_else(invalid)
}

fn decode(id: &str, bytes: &[u8]) -> io::Result<Capture> {
    let end = bytes
        .iter()
        .take(65536)
        .position(|b| *b == b'\n')
        .ok_or_else(invalid)?;
    let header: serde_json::Value = serde_json::from_slice(&bytes[..end])?;
    if header["version"] != 1 || header["id"] != id {
        return Err(invalid());
    }
    let meta = &header["nowcast"];
    let text = |k: &str| meta[k].as_str().ok_or_else(invalid);
    let stamp = |k: &str| {
        text(k)?
            .parse::<chrono::DateTime<chrono::Utc>>()
            .map_err(|_| invalid())
    };
    let valid = stamp("valid")?;
    let epoch = stamp("density_valid")?;
    let label = text("run")?.to_owned();
    let init = saved_cycle(stamp("init")?, &label)?;
    let n = header["levels"]
        .as_u64()
        .filter(|n| (2..=4096).contains(n))
        .ok_or_else(invalid)?;
    if crate::wamipe::profile_time(valid) != epoch {
        return Err(invalid());
    }
    let mut data = &bytes[end + 1..];
    let mut take = |len| {
        let (head, rest) = data.split_at_checked(len).ok_or_else(invalid)?;
        data = rest;
        Ok::<_, io::Error>(head)
    };
    let heights: Vec<f64> = take(n as usize * 8)?
        .chunks_exact(8)
        .map(|v| f64::from_le_bytes(v.try_into().unwrap()))
        .collect();
    if heights[0] <= 0.
        || !heights.iter().all(|h| h.is_finite())
        || !heights.windows(2).all(|w| w[0] < w[1])
    {
        return Err(invalid());
    }
    let mut grid = || -> io::Result<LatLonGrid> {
        let nlat = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let nlon = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let mut axis = [0.; 4];
        for x in &mut axis {
            *x = f64::from_le_bytes(take(8)?.try_into().unwrap());
        }
        let [lat0, dlat, lon0, dlon] = axis;
        if nlat < 2 || nlon < 2 || !axis.iter().all(|x| x.is_finite()) || dlat <= 0. || dlon <= 0. {
            return Err(invalid());
        }
        let size = nlat
            .checked_mul(nlon)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(invalid)?;
        let values = take(size)?
            .chunks_exact(4)
            .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
            .collect();
        Ok(LatLonGrid {
            nlat,
            nlon,
            lat0,
            dlat,
            lon0,
            dlon,
            values,
        })
    };
    let (tec, fof2, hmf2) = (grid()?, grid()?, grid()?);
    let profiles = Arc::new(Profiles {
        valid: epoch,
        label: label.clone(),
        fo_e: grid()?,
        hm_e: grid()?,
        fo_f1: grid()?,
        hm_f1: grid()?,
        ym_f2: grid()?,
        e_lo: grid()?,
        e_hi: grid()?,
        f1_lo: grid()?,
        f1_hi: grid()?,
    });
    let levels = (0..n).map(|_| grid()).collect::<io::Result<Vec<_>>>()?;
    let first = &levels[0];
    if !data.is_empty()
        || levels.iter().any(|g| {
            (g.nlat, g.nlon, g.lat0, g.lon0, g.dlat, g.dlon)
                != (
                    first.nlat, first.nlon, first.lat0, first.lon0, first.dlat, first.dlon,
                )
                || g.values.iter().any(|v| !v.is_finite() || *v < 0.)
        })
    {
        return Err(invalid());
    }
    let density = Arc::new(Density {
        valid: epoch,
        label,
        heights,
        levels,
    });
    Ok(Capture {
        init,
        valid,
        source: text("source")?.to_owned(),
        tec,
        fof2,
        hmf2,
        profiles,
        density,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use crate::ionomodel::{self, Drivers, Env};
    use crate::wamipe::capture_fixture;

    fn store() -> (IonoConfigStore, PathBuf) {
        let dir = std::env::temp_dir().join(crate::antenna::store::new_id("wam-test"));
        (IonoConfigStore::open(Some(dir.clone())), dir)
    }

    #[test]
    fn capture_restores_native_maps_density_and_both_times() {
        let (mut store, dir) = store();
        let now = capture_fixture();
        let i = store.create_capture("Morning", &now).unwrap();
        let expected = store.items()[i].capture.clone().unwrap();
        let file = store.capture_path(&store.items()[i].id).unwrap();
        let before = fs::read(&file).unwrap();
        store.update(i, "Renamed", &Values::new()).unwrap();
        assert_eq!(before, fs::read(&file).unwrap());
        drop((store, now));
        let mut store = IonoConfigStore::open(Some(dir.clone()));
        let c = &store.items()[0];
        assert_eq!(c.name, "Renamed");
        assert!(c.ready() && c.values.is_empty() && ionomodel::supports_density(c));
        let w = c.capture.as_ref().unwrap();
        assert_eq!(w.init.to_rfc3339(), "2026-12-14T12:00:00+00:00");
        assert_eq!(w.valid.to_rfc3339(), "2026-12-14T15:15:00+00:00");
        assert_eq!(w.density.valid.to_rfc3339(), "2026-12-14T15:10:00+00:00");
        assert_eq!(c.to_json()["nowcast"], expected.metadata());
        assert_eq!(w.density.heights, expected.density.heights);
        assert_eq!(
            encode("same", w).unwrap(),
            encode("same", &expected).unwrap()
        );
        let mut d = Drivers::quiet(Utc::now());
        d.r12 = 110.;
        let d = c.ray_drivers(d);
        assert_eq!(d.time, w.density.valid);
        assert_eq!(d.r12, 110.);
        let env = Env::embedded(d.time);
        let (maps, note) = ionomodel::grids(c, &d, &env).unwrap();
        assert_eq!(maps.len(), ionomodel::outputs(c.model, &c.values).len());
        assert_eq!((maps[0].nlat, maps[0].nlon), (91, 90));
        assert_eq!((maps[3].nlat, maps[3].nlon), (5, 8));
        assert!(note.contains("15:15") && note.contains("15:10"));
        let p = LatLon::new(0., 0.);
        assert!((maps[0].sample(0., 0.) - 45.75668).abs() < 1e-3);
        let model = ionomodel::build(c, &d, &env).unwrap();
        assert!(model.bands(p)[1].is_some() && model.bands(p)[3].is_some());
        let sample = ionomodel::density_column(c, &d, &env, &[85., 96.5, 300., 1003.]).unwrap()(p);
        assert!(sample[0].is_nan() && sample[3].is_nan());
        assert_eq!(sample[1], 2e8);
        assert_eq!(sample[2], model.density(p, 300.));
        let copy = store.duplicate(0).unwrap();
        let copy_file = store.capture_path(&store.items()[copy].id).unwrap();
        store.remove(store.find("Renamed").unwrap()).unwrap();
        assert!(!file.exists() && copy_file.exists());
        let store = IonoConfigStore::open(Some(dir.clone()));
        assert!(store.items()[0].ready());
        fs::write(copy_file, b"damaged").unwrap();
        let broken = IonoConfigStore::open(Some(dir.clone()));
        assert!(!broken.items()[0].ready() && !ionomodel::supports_density(&broken.items()[0]));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legacy_capture_recovers_cycle_without_changing_valid_times_or_grids() {
        let now = capture_fixture();
        let mut w = Capture::from_nowcast(&now).unwrap();
        assert_eq!(w.init, now.now_cycle);
        let expected = encode("same", &w).unwrap();
        w.init = now.now.init.unwrap();
        let restored = decode("same", &encode("same", &w).unwrap()).unwrap();
        assert_eq!(restored.init, now.now_cycle);
        assert!(restored.times().contains("Init 2026-12-14 12:00 UTC"));
        assert_eq!(encode("same", &restored).unwrap(), expected);
    }

    #[test]
    fn capture_cycles_keep_the_correct_utc_date() {
        let t = |stamp| crate::wamipe::parse_stamp(stamp).unwrap();
        for (label, stored, cycle) in [
            ("wrs 00z", "20261214_030000", "20261214_000000"),
            ("wrs 06z", "20261214_090000", "20261214_060000"),
            ("wrs 12z", "20261214_150000", "20261214_120000"),
            ("wrs 18z", "20261214_210000", "20261214_180000"),
            ("wfs 00z", "20261231_210000", "20270101_000000"),
        ] {
            assert_eq!(saved_cycle(t(stored), label).unwrap(), t(cycle));
            assert_eq!(saved_cycle(t(cycle), label).unwrap(), t(cycle));
        }
    }

    #[test]
    fn incomplete_nowcast_and_failed_index_writes_leave_no_capture() {
        let (mut store, dir) = store();
        let mut w = capture_fixture();
        let profiles = w.profiles.take();
        assert!(store.create_capture("No density", &w).is_err());
        w.profiles = profiles;
        w.now_label = "other run".into();
        assert!(store.create_capture("Mismatched run", &w).is_err());
        assert!(store
            .create("Empty", ModelType::WamCapture, &Values::new())
            .is_err());
        assert!(!dir.exists());
        fs::create_dir_all(dir.join(super::super::INDEX_FILE)).unwrap();
        assert!(store.create_capture("Failed", &capture_fixture()).is_err());
        assert!(store.is_empty());
        assert_eq!(fs::read_dir(dir.join("wam_ipe")).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }
}
