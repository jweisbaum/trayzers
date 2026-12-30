//! Slice layers backed by a completed geographic raytrace. The selection
//! follows the run and carrier as B moves. Never retrace or alter the map.
use super::{
    paths::{delta, MapPaths, PathId},
    State,
};
use crate::raytraces::{solve::Plot, Layer, LayerId, Section};
use egui::Color32;
use hf_raytracers::Geo;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};

const EPS: f64 = 1e-7;

#[derive(Clone, Copy)]
struct Window {
    center: f64,
    half_deg: f64,
}

impl Window {
    fn contains(self, az: f64) -> bool {
        delta(self.center, az) <= self.half_deg + EPS
    }
}

pub(crate) struct Entry {
    pub id: PathId,
    pub name: String,
    pub solver: String,
    pub color: Color32,
    pub detail: String,
    pub enabled: bool,
    window: Window,
    result: Option<Result<Layer, String>>,
}

impl Entry {
    pub fn error(&self) -> Option<&str> {
        self.result.as_ref()?.as_ref().err().map(String::as_str)
    }
    pub fn loading(&self) -> bool {
        self.enabled && self.result.is_none()
    }

    fn new(map: &MapPaths, section: Section, index: usize, span_deg: f64) -> Option<Self> {
        if !map.volume || !crate::slice::coincident(map.center, section.center) {
            return None;
        }
        // Zero preserves the original nearest-sample mode. For a range,
        // measure every launch from the slice, never from a snapped bearing.
        let nearest = map.archive.nearest_bearing(section.az_deg)?;
        let difference = delta(nearest, section.az_deg);
        let (window, count) = if span_deg == 0. {
            if difference > 0.5 * map.bearing_step + EPS {
                return None;
            }
            (
                Window {
                    center: nearest,
                    half_deg: 0.,
                },
                1,
            )
        } else {
            let window = Window {
                center: section.az_deg,
                half_deg: span_deg,
            };
            if !window.contains(nearest) {
                return None;
            }
            (
                window,
                map.archive.bearing_count(section.az_deg, span_deg + EPS),
            )
        };
        let angles = if count == 1 {
            format!("{nearest:.2}°")
        } else {
            format!(
                "{:.2}° ±{}° ({count})",
                window.center,
                crate::layers::fmt_deg(span_deg)
            )
        };
        let name = format!(
            "3D #{} · {} · {} MHz · {angles}",
            map.run,
            crate::raytraces::ui::short_name(map.archive.method),
            crate::layers::fmt_deg(map.archive.mhz),
        );
        let when = chrono::DateTime::from_timestamp(map.utc, 0)
            .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_default();
        let solver = map.solver();
        let detail = format!(
            "{solver} · {when}\nNearest launch {nearest:.3}° · slice {:.3}° · offset {difference:.3}°",
            section.az_deg
        );
        let color =
            egui::ecolor::Hsva::new((0.105 + index as f32 * 0.618_034).fract(), 0.69, 1., 1.)
                .into();
        Some(Self {
            id: map.id(),
            name,
            solver,
            color,
            detail,
            enabled: false,
            window,
            result: None,
        })
    }
}

struct Worker {
    id: PathId,
    cancelled: Arc<AtomicBool>,
    job: JoinHandle<Result<Layer, String>>,
}

#[derive(Default)]
pub(crate) struct Slices {
    span_deg: Option<f64>,
    pub has_sources: bool,
    section: Option<Section>,
    revision: u64,
    selected: HashSet<PathId>,
    entries: Vec<Entry>,
    // One disk reader at a time. Retire obsolete work before starting a new
    // projection when the user moves B or changes the short/long path.
    worker: Option<Worker>,
}

impl Slices {
    pub fn span_deg(&self) -> f64 {
        self.span_deg.unwrap_or(5.)
    }

    pub fn set_span_deg(&mut self, span: f64) {
        if self.span_deg() != span {
            self.span_deg = Some(span);
            self.section = None;
        }
    }

    pub fn loading(&self) -> bool {
        self.entries.iter().any(Entry::loading)
    }

    pub fn sync(&mut self, maps: &State, section: Section) {
        if self.revision == maps.revision() && self.section.is_some_and(|s| s.same_path(section)) {
            return;
        }
        self.section = Some(section);
        self.revision = maps.revision();
        if let Some(worker) = &self.worker {
            worker.cancelled.store(true, Relaxed);
        }
        let span = self.span_deg();
        self.has_sources = false;
        let mut existing = HashSet::new();
        self.entries = maps
            .graph_paths()
            .filter(|m| m.volume)
            .enumerate()
            .filter_map(|(index, m)| {
                existing.insert(m.id());
                // Keep the range control available even between sparse bearings.
                self.has_sources |= crate::slice::coincident(m.center, section.center);
                let mut row = Entry::new(&m, section, index, span)?;
                row.enabled = self.selected.contains(&row.id);
                Some(row)
            })
            .collect();
        self.selected.retain(|id| existing.contains(id));
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn enabled(&self) -> bool {
        self.entries.iter().any(|e| e.enabled)
    }

    pub fn set(&mut self, id: PathId, on: bool) {
        if let Some(row) = self.entries.iter_mut().find(|row| row.id == id) {
            row.enabled = on;
            if on {
                self.selected.insert(id);
            } else {
                self.selected.remove(&id);
                row.result = None;
                if let Some(worker) = self.worker.as_ref().filter(|w| w.id == id) {
                    worker.cancelled.store(true, Relaxed);
                }
            }
        }
    }

    pub fn visible(&self, section: Section) -> impl Iterator<Item = &Layer> {
        let current = self.section.is_some_and(|s| s.same_path(section));
        self.entries
            .iter()
            .filter(move |r| current && r.enabled)
            .filter_map(|r| r.result.as_ref()?.as_ref().ok())
    }

    pub fn poll(&mut self, ctx: &egui::Context, maps: &State, section: Section) {
        self.sync(maps, section);
        if self.worker.as_ref().is_some_and(|w| w.job.is_finished()) {
            let Worker { id, job, cancelled } = self.worker.take().unwrap();
            let result = job
                .join()
                .unwrap_or_else(|_| Err("Ray projection stopped unexpectedly.".into()));
            if let Some(row) = self
                .entries
                .iter_mut()
                .find(|r| r.id == id && r.enabled && !cancelled.load(Relaxed))
            {
                row.result = Some(result);
            }
        }
        if self.worker.is_none() {
            if let Some(row) = self.entries.iter_mut().find(|r| r.loading()) {
                let Some(map) = maps.graph_paths().find(|m| m.id() == row.id) else {
                    return;
                };
                let (window, name, color) = (row.window, row.name.clone(), row.color);
                let cancelled = Arc::new(AtomicBool::new(false));
                let cancel = cancelled.clone();
                let label = format!("Slice · {name}");
                match std::thread::Builder::new()
                    .name("raster-slice".into())
                    .spawn(move || {
                        let log = crate::job_log::Job::start(label);
                        let result = project(map, section, window, name, color, &cancel);
                        log.complete(&result, cancel.load(Relaxed));
                        result
                    }) {
                    Ok(job) => {
                        self.worker = Some(Worker {
                            id: row.id,
                            job,
                            cancelled,
                        })
                    }
                    Err(e) => row.result = Some(Err(e.to_string())),
                }
            }
        }
        if self.worker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }
}

fn project(
    map: MapPaths,
    section: Section,
    window: Window,
    name: String,
    color: Color32,
    cancelled: &AtomicBool,
) -> Result<Layer, String> {
    let origin = Geo::new(map.center.lat, map.center.lon);
    let mut plot = Plot::new(section, origin, true);
    let mut reader = map.archive.reader().map_err(|e| e.to_string())?;
    let mut path = vec![];
    let mut ends = HashMap::new();
    for (index, leg) in map.archive.legs().iter().enumerate() {
        if cancelled.load(Relaxed) {
            return Err("Ray projection cancelled.".into());
        }
        let m = leg.metrics;
        let Some(bearing) = m.launch_az_deg else {
            continue;
        };
        if leg.count < 2 || !window.contains(bearing) {
            continue;
        }
        path.clear();
        reader
            .points(leg, |_, p| path.push(p))
            .map_err(|e| e.to_string())?;
        // Continue from the actual predecessor even if it was clipped out.
        let start = leg
            .parent
            .and_then(|parent| ends.get(&parent))
            .copied()
            .unwrap_or(0.);
        let mut label = format!(
            "Launch {} · {:.3}° az · {:.2}° el · hop {} · {:?}",
            leg.launch, bearing, m.elevation_deg, m.hop, leg.stop
        );
        if !m.unreported_mode {
            label.push_str(&format!(" · {:?}", leg.mode));
        }
        if let Some(v) = m.delay_ms {
            label.push_str(&format!(" · {v:.2} ms"));
        }
        if let Some(v) = m.signal_dbm {
            label.push_str(&format!(" · {v:.1} dBm"));
        }
        let end = plot.project(&path, start, leg.mode, &label, m)?;
        ends.insert(index, end);
    }
    if plot.rays.is_empty() {
        return Err("No recorded paths intersect this slice.".into());
    }
    let (peak_km, cross) = plot
        .rays
        .iter()
        .flat_map(|r| &r.points)
        .fold((0_f64, 0_f64), |(z, c), p| {
            (z.max(p.height_km), c.max(p.cross_km.abs()))
        });
    Ok(Layer {
        id: LayerId {
            run: map.run,
            method: map.archive.method,
        },
        utc: Some(map.utc),
        name,
        color,
        rays: plot.rays,
        peak_km,
        peak_cross_km: Some(cross),
        from_b: false,
        enabled: true,
        details: map.solver(),
        report: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;

    fn load(state: &mut crate::raytraces::State, maps: &State, section: Section) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let ctx = egui::Context::default();
        loop {
            state.raster_slices.poll(&ctx, maps, section);
            if state.raster_slices.worker.is_none() {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        for entry in state.raster_slices.entries() {
            assert_eq!(entry.error(), None);
        }
    }

    #[test]
    fn bearings_follow_the_slice_and_never_reuse_a_stale_projection() {
        let mut maps = State::test_geographic_paths();
        let mut state = crate::raytraces::State::default();
        let near_north = Section {
            center: LatLon::new(40., -75.),
            az_deg: 359.9,
            max_km: 850.,
        };
        let slices = &mut state.raster_slices;
        slices.set_span_deg(0.);
        slices.sync(&maps, near_north);
        assert_eq!(slices.entries.len(), 2);
        assert!(slices
            .entries
            .iter()
            .all(|row| !row.enabled && row.window.contains(0.)));
        for map in maps.graph_paths() {
            slices.set(map.id(), true);
        }
        load(&mut state, &maps, near_north);
        let shown = state.visible(near_north);
        assert_eq!(shown.len(), 2);
        assert!(crate::slice::cross_track_extent(&shown).is_some());
        let rays: Vec<_> = shown.iter().flat_map(|l| &l.rays).collect();
        assert!(rays
            .iter()
            .all(|r| delta(r.metrics.launch_az_deg.unwrap(), 0.) < 1e-6));
        assert!(rays
            .iter()
            .flat_map(|r| &r.points)
            .all(|p| (0.0..=near_north.max_km).contains(&p.distance_km)));
        assert!(rays
            .iter()
            .flat_map(|r| &r.points)
            .any(|p| (p.distance_km - near_north.max_km).abs() < 1e-6 && p.height_km > 0.));
        // Project into the requested plane, keeping real lateral offsets.
        assert!(shown.iter().any(|l| l.peak_cross_km.unwrap() > 0.5));

        let south = Section {
            az_deg: 179.9,
            max_km: 39_000.,
            ..near_north
        };
        assert!(state.visible(south).is_empty());
        load(&mut state, &maps, south);
        let shown = state.visible(south);
        assert_eq!(shown.len(), 2);
        assert!(shown
            .iter()
            .flat_map(|l| &l.rays)
            .all(|r| delta(r.metrics.launch_az_deg.unwrap(), 180.) < 1e-6));
        assert!(shown
            .iter()
            .flat_map(|l| &l.rays)
            .any(|r| r.metrics.hop > 1 && r.points[0].distance_km > 0.));
        let first = state.raster_slices.entries[0].id;
        state.raster_slices.set(first, false);
        assert_eq!(state.visible(south).len(), 1);
        // Invalidate pending results when the user changes direction mid-read.
        state
            .raster_slices
            .poll(&egui::Context::default(), &maps, near_north);
        load(&mut state, &maps, south);
        assert!(state.visible(south)[0]
            .rays
            .iter()
            .all(|r| delta(r.metrics.launch_az_deg.unwrap(), 180.) < 1e-6));
        let other = Section {
            center: LatLon::new(10., 20.),
            ..south
        };
        load(&mut state, &maps, other);
        assert!(state.raster_slices.entries.is_empty());
        assert!(state.visible(other).is_empty());
        maps.remove(1);
        load(&mut state, &maps, south);
        assert!(state.raster_slices.entries.is_empty() && state.raster_slices.selected.is_empty());
    }

    #[test]
    fn range_is_centered_on_the_requested_bearing_and_follows_changes_mid_read() {
        let maps = State::test_geographic_paths();
        let map = maps.graph_paths().next().unwrap();
        let mut state = crate::raytraces::State::default();
        let section = Section {
            center: map.center,
            az_deg: 0.,
            max_km: 3000.,
        };
        let slices = &mut state.raster_slices;
        assert_eq!(slices.span_deg(), 5.);
        slices.set_span_deg(30.);
        slices.sync(&maps, section);
        slices.set(map.id(), true);
        load(&mut state, &maps, section);
        let shown = state.visible(section);
        assert_eq!(shown.len(), 1);
        let rays = &shown[0].rays;
        for bearing in [330., 0., 30.] {
            assert!(rays
                .iter()
                .any(|r| delta(r.metrics.launch_az_deg.unwrap(), bearing) < EPS));
        }
        assert!(rays.iter().all(|r| {
            let az = r.metrics.launch_az_deg.unwrap();
            delta(az, 0.) <= 30. + EPS && r.label.contains(&format!("{az:.3}° az"))
        }));
        for sign in [-1., 1.] {
            assert!(rays
                .iter()
                .flat_map(|r| &r.points)
                .any(|p| p.cross_km * sign > 10.));
        }
        // The offset excludes 330°, even though the nearest bearing is 0°.
        let moved = Section {
            az_deg: 2.,
            ..section
        };
        load(&mut state, &maps, moved);
        let rays = &state.visible(moved)[0].rays;
        assert!(rays
            .iter()
            .all(|r| delta(r.metrics.launch_az_deg.unwrap(), 2.) <= 30. + EPS));
        assert!(rays
            .iter()
            .any(|r| delta(r.metrics.launch_az_deg.unwrap(), 30.) < EPS));

        let slices = &mut state.raster_slices;
        slices.set_span_deg(60.);
        slices.poll(&egui::Context::default(), &maps, moved);
        assert!(slices.worker.is_some());
        slices.set_span_deg(0.);
        load(&mut state, &maps, moved);
        assert!(state.visible(moved)[0].rays.iter().all(|r| {
            delta(
                r.metrics.launch_az_deg.unwrap(),
                map.archive.nearest_bearing(2.).unwrap(),
            ) < EPS
        }));
    }

    #[test]
    fn reject_unrelated_bearings_and_nonvolume_records() {
        let maps = State::test_geographic_paths();
        let mut map = maps.graph_paths().next().unwrap();
        let path = Section {
            center: map.center,
            az_deg: 0.2,
            max_km: 1500.,
        };
        assert!(Entry::new(&map, path, 0, 0.).is_some());
        map.bearing_step = 0.1;
        assert!(Entry::new(&map, path, 0, 0.).is_none());
        map.volume = false;
        assert!(Entry::new(&map, Section { az_deg: 0., ..path }, 0, 5.).is_none());
    }
}
