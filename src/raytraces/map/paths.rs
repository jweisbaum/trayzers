//! Lossless trajectory storage for geographic runs. Each solver/carrier owns
//! one temporary stream. The projection, graph picker and exports share only
//! the index and a handle. Dropping the last handle removes the stream.
use super::{Maps, Method, State};
use crate::geo::LatLon;
use crate::raytraces::{filters::Propagation, solve, RayMetrics, SavedMode};
use hf_raytracers::{
    Connection, Geo, Leg, Mode, PathClass, Service, Station, Stop, Trace, Vec3, EARTH,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    sync::Arc,
};
use tempfile::{NamedTempFile, TempPath};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) enum Source {
    Fan,
    Home,
    Lower,
    Upper,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Stop")]
enum SavedStop {
    Ground,
    Terrain,
    Escape,
    Limit,
    Cancelled,
    Missing,
    Numerical,
    Unsupported,
}

/// A fan launch can branch. Keep its common prefix once, with an explicit
/// predecessor for every continuation. A homed path owns all its legs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LegInfo {
    pub source: Source,
    pub launch: u64,
    pub parent: Option<usize>,
    #[serde(with = "SavedMode")]
    pub mode: Mode,
    #[serde(with = "SavedStop")]
    pub stop: Stop,
    pub metrics: RayMetrics,
    pub count: usize,
    pub peak: usize,
    #[serde(skip)]
    offset: u64,
}

struct Store {
    path: TempPath,
    index: Vec<LegInfo>,
    bearings: Vec<f64>,
    bytes: u64,
    checksum: u32,
}

/// Build this on the trace/import worker. Changing the slice should not
/// require a scan of every hop in every run on the UI thread.
fn bearings(legs: &[LegInfo]) -> Vec<f64> {
    let mut azimuths = Vec::new();
    for leg in legs.iter().filter(|r| r.count >= 2) {
        if let Some(az) = leg.metrics.launch_az_deg {
            let az = az.rem_euclid(360.);
            if azimuths.last() != Some(&az) {
                azimuths.push(az);
            }
        }
    }
    azimuths.sort_unstable_by(f64::total_cmp);
    azimuths.dedup();
    azimuths.shrink_to_fit();
    azimuths
}

pub(crate) fn delta(a: f64, b: f64) -> f64 {
    ((a - b + 180.).rem_euclid(360.) - 180.).abs()
}

#[derive(Clone)]
pub(crate) struct Archive {
    pub method: Method,
    pub mhz: f64,
    store: Arc<Store>,
}
impl Archive {
    pub fn nearest_bearing(&self, azimuth: f64) -> Option<f64> {
        let bearings = &self.store.bearings;
        let azimuth = azimuth.rem_euclid(360.);
        let split = bearings.partition_point(|&a| a < azimuth);
        let before = *bearings[..split].last().or_else(|| bearings.last())?;
        let after = *bearings[split..].first().or_else(|| bearings.first())?;
        Some(if delta(before, azimuth) <= delta(after, azimuth) {
            before
        } else {
            after
        })
    }

    /// Count distinct recorded launch azimuths in a symmetric window without
    /// visiting the trajectory index on the UI thread.
    pub(super) fn bearing_count(&self, center: f64, half_deg: f64) -> usize {
        let bearings = &self.store.bearings;
        let lo = (center - half_deg).rem_euclid(360.);
        let hi = (center + half_deg).rem_euclid(360.);
        let start = bearings.partition_point(|&a| a < lo);
        let stop = bearings.partition_point(|&a| a <= hi);
        if lo > hi {
            bearings.len() - start + stop
        } else {
            stop - start
        }
    }

    pub(super) fn data_bytes(&self) -> u64 {
        self.store.bytes
    }

    pub fn legs(&self) -> &[LegInfo] {
        &self.store.index
    }
    pub fn checksum(&self) -> u32 {
        self.store.checksum
    }
    pub fn reader(&self) -> io::Result<Reader> {
        Ok(Reader(
            BufReader::with_capacity(128 * 1024, File::open(&self.store.path)?),
            0,
        ))
    }
}

pub(crate) struct Reader(BufReader<File>, u64);
impl Reader {
    /// Stream one selected trajectory, without materializing the whole run.
    pub fn points(&mut self, leg: &LegInfo, mut visit: impl FnMut(usize, Vec3)) -> io::Result<()> {
        // Most consecutive legs share a read buffer. Do not discard it for
        // every small header when drawing a large fan.
        self.0.seek_relative(leg.offset as i64 - self.1 as i64)?;
        self.1 = leg.offset + leg.count as u64 * 24;
        let mut xyz = [0; 24];
        for i in 0..leg.count {
            self.0.read_exact(&mut xyz)?;
            visit(i, point(&xyz));
        }
        Ok(())
    }
}
fn point(b: &[u8]) -> Vec3 {
    Vec3(
        f64::from_le_bytes(b[0..8].try_into().unwrap()),
        f64::from_le_bytes(b[8..16].try_into().unwrap()),
        f64::from_le_bytes(b[16..24].try_into().unwrap()),
    )
}

pub(super) struct Recorder {
    method: Method,
    mhz: f64,
    service: Service,
    stream: BufWriter<NamedTempFile>,
    index: Vec<LegInfo>,
    bytes: u64,
    crc: flate2::Crc,
    next: u64,
    scratch: Vec<u8>,
}

impl Recorder {
    pub fn new(method: Method, mhz: f64, service: Service) -> io::Result<Self> {
        Ok(Self {
            method,
            mhz,
            service,
            stream: BufWriter::with_capacity(256 * 1024, NamedTempFile::new()?),
            index: vec![],
            bytes: 0,
            crc: flate2::Crc::new(),
            next: 0,
            scratch: vec![],
        })
    }
    fn record(
        &mut self,
        source: Source,
        leg: &Leg,
        mode: Mode,
        parent: Option<usize>,
        metrics: RayMetrics,
    ) -> io::Result<()> {
        let count = leg.path.len();
        let mut info = LegInfo {
            source,
            launch: self.next,
            parent,
            mode,
            stop: leg.stop,
            metrics,
            count,
            peak: 0,
            offset: 0,
        };
        let mut max = 0.;
        for (i, p) in leg.path.iter().enumerate() {
            let r = p.dot(*p);
            if !r.is_finite() {
                return Err(invalid("Non-finite trajectory coordinate"));
            }
            if r > max {
                max = r;
                info.peak = i
            }
        }
        let buffer = &mut self.scratch;
        buffer.clear();
        buffer.extend_from_slice(&[0; 4]);
        serde_json::to_writer(&mut *buffer, &info)?;
        let n = (buffer.len() - 4) as u32;
        buffer[..4].copy_from_slice(&n.to_le_bytes());
        info.offset = self.bytes + buffer.len() as u64;
        for p in &leg.path {
            for v in [p.0, p.1, p.2] {
                buffer.extend_from_slice(&v.to_le_bytes());
            }
        }
        self.stream.write_all(buffer)?;
        self.crc.update(buffer);
        self.bytes += buffer.len() as u64;
        self.index.push(info);
        Ok(())
    }
    pub fn fan(
        &mut self,
        t: &Trace,
        tx: &Station,
        route: &[(bool, f64)],
        threshold: f64,
    ) -> io::Result<()> {
        self.next += 1;
        let base = self.index.len();
        for (i, h) in t.hits.iter().enumerate() {
            let (leg, prior) = h
                .legs
                .split_last()
                .ok_or_else(|| invalid("The solver omitted a returning ray's trajectory"))?;
            let parent = prior
                .last()
                .and_then(|prev| {
                    t.hits[..i]
                        .iter()
                        .position(|p| p.legs.last().is_some_and(|q| Arc::ptr_eq(q, prev)))
                })
                .map(|j| base + j);
            let mut m = solve::landing(h, tx, h.dbm1(tx, None, self.mhz), &self.service, self.mhz);
            m.off_circle = match route.get(i) {
                None => Some(false), // The radial solver never leaves its plane.
                Some((_, peak)) => peak.is_finite().then_some(*peak >= threshold),
            };
            self.record(
                Source::Fan,
                leg,
                *h.history.last().unwrap_or(&Mode::Scalar),
                parent,
                m,
            )?;
        }
        for leg in &t.exits {
            // The tracer supplies the exit location, but no polarization history
            // for non-returning branches. Keep the original stop reason.
            let parent = leg
                .path
                .first()
                .and_then(|p| {
                    t.hits
                        .iter()
                        .position(|h| h.legs.last().is_some_and(|l| (l.end - *p).norm() < 1e-6))
                })
                .map(|j| base + j);
            let hop = parent.map_or(1, |j| self.index[j].metrics.hop + 1);
            self.record(
                Source::Fan,
                leg,
                Mode::Scalar,
                parent,
                RayMetrics {
                    takeoff_gain_dbi: solve::pattern_gain(tx, t.launch, None),
                    launch_az_deg: Some(t.launch.az_deg),
                    elevation_deg: t.launch.el_deg,
                    hop,
                    escaped: leg.stop == Stop::Escape,
                    unreported_mode: true,
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }
    pub fn endpoint(
        &mut self,
        connection: &Connection,
        tx: &Station,
        source: Source,
    ) -> io::Result<()> {
        let hit = &connection.hit;
        self.next += 1;
        if hit.legs.is_empty() {
            return Err(invalid("The solver omitted a homed path"));
        }
        let mut final_metrics = solve::landing(
            hit,
            tx,
            hit.dbm1(tx, None, self.mhz),
            &self.service,
            self.mhz,
        );
        final_metrics.off_circle = Some(connection.deviation.class == PathClass::OffGreatCircle);
        let mut parent = None;
        for (i, leg) in hit.legs.iter().enumerate() {
            // Homed rays share the receiver budget and mode on every leg.
            let m = RayMetrics {
                hop: i + 1,
                ..final_metrics
            };
            self.record(
                source,
                leg,
                hit.history.get(i).copied().unwrap_or(Mode::Scalar),
                parent,
                m,
            )?;
            parent = Some(self.index.len() - 1);
        }
        Ok(())
    }
    pub fn finish(self) -> io::Result<Archive> {
        let path = self
            .stream
            .into_inner()
            .map_err(|e| e.into_error())?
            .into_temp_path();
        Ok(Archive {
            method: self.method,
            mhz: self.mhz,
            store: Arc::new(Store {
                path,
                bearings: bearings(&self.index),
                index: self.index,
                bytes: self.bytes,
                checksum: self.crc.sum(),
            }),
        })
    }
}

/// Individual carrier in an ensemble or frequency sweep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PathId(u64, Method, i64);

impl PathId {
    pub(crate) fn slice_id(self) -> crate::raytraces::LayerId {
        crate::raytraces::LayerId {
            projected: true,
            run: self.0,
            method: self.1,
            carrier_hz: Some(self.2 as u32),
        }
    }
}

#[derive(Clone)]
pub(crate) struct MapPaths {
    solver: String,
    pub name: String,
    pub run: u64,
    pub center: LatLon,
    pub radius_deg: f64,
    pub utc: i64,
    pub archive: Archive,
    pub volume: bool,
    pub long_path: bool,
    pub threshold_km: f64,
    pub bearing_step: f64,
}
impl MapPaths {
    /// Classify older records and exits before either display clips or thins the path.
    pub(crate) fn read_leg(
        &self,
        reader: &mut Reader,
        leg: &LegInfo,
        mut visit: impl FnMut(usize, Vec3),
    ) -> io::Result<RayMetrics> {
        let mut metrics = leg.metrics;
        if self.volume && metrics.off_circle.is_none() {
            let tx = Geo::new(self.center.lat, self.center.lon);
            let az = metrics.launch_az_deg.unwrap_or_default();
            let normal = tx.ecef(0.).unit().cross(tx.direction(az, 0.)).unit();
            let limit = (self.threshold_km / EARTH).sin();
            let mut outside = false;
            reader.points(leg, |i, p| {
                outside = outside || normal.dot(p.unit()).abs() >= limit;
                visit(i, p);
            })?;
            metrics.off_circle = Some(outside);
        } else {
            reader.points(leg, visit)?;
        }
        Ok(metrics)
    }

    pub fn id(&self) -> PathId {
        PathId(
            self.run,
            self.archive.method,
            (self.archive.mhz * 1e6).round() as i64,
        )
    }

    pub fn dimension(&self) -> &'static str {
        if self.volume {
            "3D"
        } else {
            "2.5D"
        }
    }
    pub fn solver(&self) -> String {
        self.solver.clone()
    }
    pub fn identity(&self) -> String {
        format!(
            "{}/{:?}/{}/{:.9}/{:.9}/{}/{:08x}{}",
            if self.volume { "geographic" } else { "sweep" },
            self.archive.method,
            self.utc,
            self.center.lat,
            self.center.lon,
            self.archive.mhz,
            self.archive.checksum(),
            if self.long_path { "/long" } else { "" },
        )
    }
}
impl State {
    pub(crate) fn graph_paths(&self) -> impl Iterator<Item = MapPaths> + '_ {
        self.runs.iter().flat_map(move |run| {
            let valid = run.valid.map(|t| t.timestamp());
            run.paths.iter().filter_map(move |a| {
                let count = if super::uses_fan(a.method) || run.settings.columns == 0 {
                    run.settings.launch_bearings
                } else {
                    run.settings.columns
                };
                Some(MapPaths {
                    solver: run.settings.options.result_method(a.method),
                    name: run.settings.options.name.clone(),
                    run: run.id,
                    center: run.center,
                    radius_deg: run.radius_deg,
                    utc: valid?,
                    archive: a.clone(),
                    long_path: run.settings.long_path,
                    threshold_km: run.settings.off_gc.threshold_km,
                    volume: run.settings.geometry == hf_raytracers::Geometry::Volume,
                    bearing_step: 360. / count.max(1) as f64,
                })
            })
        })
    }
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
fn bytes<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buf = [0; N];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}

// Version two retains the bounded gzip settings/raster member. Its suffix
// contains length-delimited, checksummed trajectory streams (little-endian).
// No point data passes through JSON, and no archive paths come from the file.
impl Maps {
    pub(in crate::raytraces) fn has_paths(&self) -> bool {
        !self.paths.is_empty()
    }

    fn stream_methods(&self) -> impl Iterator<Item = Method> + '_ {
        self.methods
            .iter()
            .map(|(m, _)| *m)
            .chain(self.method_ids.iter().map(|m| m.0))
    }

    pub(in crate::raytraces) fn validate_path_data(&self) -> Result<(), String> {
        if !self.method_ids.is_empty() && !self.paths.iter().any(|a| !a.legs().is_empty()) {
            return Err("Ray-only result contains no trajectories.".into());
        }
        if let Some(rows) = &self.path_samples {
            if self.paths.is_empty()
                || rows.len() != self.paths.len()
                || rows.iter().zip(&self.paths).any(|(row, archive)| {
                    let legs = archive.legs();
                    row.len() != legs.len()
                        || row.iter().zip(legs).any(|(samples, leg)| {
                            samples.as_ref().is_some_and(|s| !s.aligned(leg.count))
                        })
                })
            {
                return Err("Invalid trajectory ionosphere samples.".into());
            }
        }
        Ok(())
    }

    pub(in crate::raytraces) fn write_paths(&self, w: &mut impl Write) -> io::Result<()> {
        w.write_all(&(self.paths.len() as u64).to_le_bytes())?;
        for a in &self.paths {
            let slot = self
                .stream_methods()
                .position(|m| m == a.method)
                .ok_or_else(|| invalid("Missing trajectory method"))?;
            w.write_all(&(slot as u32).to_le_bytes())?;
            w.write_all(&a.mhz.to_le_bytes())?;
            w.write_all(&a.store.bytes.to_le_bytes())?;
            w.write_all(&a.store.checksum.to_le_bytes())?;
            let mut file = File::open(&a.store.path)?;
            if io::copy(&mut file, w)? != a.store.bytes {
                return Err(invalid("Incomplete trajectory stream"));
            }
        }
        Ok(())
    }

    pub(in crate::raytraces) fn read_paths(&mut self, r: &mut impl Read) -> io::Result<()> {
        let n = u64::from_le_bytes(bytes(r)?);
        let frequencies = self.settings.frequencies().map_err(|e| invalid(&e))?;
        let methods: Vec<_> = self.stream_methods().collect();
        if n == 0 || n != (frequencies.len() * methods.len()) as u64 {
            return Err(invalid("Unexpected trajectory stream count"));
        }
        let mut seen = std::collections::HashSet::new();
        for _ in 0..n {
            let slot = u32::from_le_bytes(bytes(r)?) as usize;
            let method = *methods
                .get(slot)
                .ok_or_else(|| invalid("Invalid trajectory method"))?;
            let mhz = f64::from_le_bytes(bytes(r)?);
            if !frequencies.iter().any(|&f| super::same_hz(f, mhz))
                || !seen.insert((slot, (mhz * 1e6).round() as i64))
            {
                return Err(invalid("Invalid or duplicate trajectory frequency"));
            }
            let len = u64::from_le_bytes(bytes(r)?);
            let checksum = u32::from_le_bytes(bytes(r)?);
            let mut stream = r.take(len);
            let mut tmp = BufWriter::with_capacity(256 * 1024, NamedTempFile::new()?);
            let mut crc = flate2::Crc::new();
            let mut buffer = [0u8; 24 * 1024];
            let mut index: Vec<LegInfo> = vec![];
            while stream.limit() != 0 {
                let prefix = bytes::<4>(&mut stream)?;
                let size = u32::from_le_bytes(prefix) as usize;
                if size > 4096 {
                    return Err(invalid("Invalid trajectory header"));
                }
                stream.read_exact(&mut buffer[..size])?;
                let mut item: LegInfo = serde_json::from_slice(&buffer[..size])?;
                let m = item.metrics;
                if item.launch == 0
                    || m.hop == 0
                    || m.launch_az_deg.is_none()
                    || !(0.0..=90.00001).contains(&m.elevation_deg)
                    || item.peak >= item.count.max(1)
                    || item.count as u64 > stream.limit() / 24
                    || item.parent.is_some_and(|i| {
                        index.get(i).is_none_or(|a| {
                            a.launch != item.launch || a.metrics.hop.checked_add(1) != Some(m.hop)
                        })
                    })
                    || m.escaped != (item.stop == Stop::Escape)
                {
                    return Err(invalid("Invalid trajectory record"));
                }
                for b in [&prefix[..], &buffer[..size]] {
                    crc.update(b);
                    tmp.write_all(b)?
                }
                item.offset = len - stream.limit();
                let legacy = m.propagation == Propagation::Unknown && m.arrival_hop.is_some();
                let mut left = item.count;
                while left > 0 {
                    let points = left.min(buffer.len() / 24);
                    let block = &mut buffer[..points * 24];
                    stream.read_exact(block)?;
                    if block
                        .chunks_exact(24)
                        .any(|b| !point(b).dot(point(b)).is_finite())
                    {
                        return Err(invalid("Invalid trajectory coordinate"));
                    }
                    // Older streams contain full paths and the sampled peak index.
                    // Recover their E/F classification without another disk pass.
                    let first = item.count - left;
                    if legacy && (first..first + points).contains(&item.peak) {
                        let apex = point(&block[(item.peak - first) * 24..]).norm() - EARTH;
                        let prior = item.parent.map(|i| index[i].metrics.propagation);
                        item.metrics.propagation = match prior {
                            None if m.hop == 1 => Propagation::from_span(1, (apex, apex)),
                            Some(Propagation::E(_)) if apex < 150. => Propagation::E(m.hop),
                            Some(Propagation::F2(_)) if apex >= 150. => Propagation::F2(m.hop),
                            Some(Propagation::Unknown) | None => Propagation::Unknown,
                            _ => Propagation::Mixed,
                        };
                    }
                    crc.update(block);
                    tmp.write_all(block)?;
                    left -= points;
                }
                if legacy && item.source != Source::Fan && m.arrival_hop == Some(m.hop) {
                    let mut parent = item.parent;
                    while let Some(i) = parent {
                        let leg = &mut index[i];
                        leg.metrics = RayMetrics {
                            hop: leg.metrics.hop,
                            ..item.metrics
                        };
                        parent = leg.parent;
                    }
                }
                index.push(item);
            }
            if crc.sum() != checksum {
                return Err(invalid("Corrupt trajectory stream"));
            }
            let path = tmp
                .into_inner()
                .map_err(|e| e.into_error())?
                .into_temp_path();
            self.paths.push(Archive {
                method,
                mhz,
                store: Arc::new(Store {
                    path,
                    bearings: bearings(&index),
                    index,
                    bytes: len,
                    checksum,
                }),
            });
        }
        Ok(())
    }
}
