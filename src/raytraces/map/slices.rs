//! Slice layers backed by a completed geographic raytrace. The selection
//! follows the run and carrier as B moves. Never retrace or alter the map.
use super::{
    paths::{delta, MapPaths, PathId},
    State,
};
use crate::raytraces::{solve::Plot, Layer, Section};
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
    pub mhz: f64,
    pub long_path: bool,
    pub solver: String,
    pub color: Color32,
    pub detail: String,
    pub enabled: bool,
    pub volume: bool,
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
        if !crate::slice::coincident(map.center, section.center) {
            return None;
        }
        // Zero preserves the original nearest-sample mode. For a range,
        // measure every launch from the slice, never from a snapped bearing.
        let nearest = map.archive.nearest_bearing(section.az_deg)?;
        let difference = delta(nearest, section.az_deg);
        let (window, count) = if !map.volume || span_deg == 0. {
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
            "{} · {} · {} · {} MHz · {angles}",
            crate::raytraces::run_label(map.dimension(), map.run, true),
            crate::i18n::tr(if map.long_path {
                "Long Path"
            } else {
                "Short Path"
            }),
            crate::raytraces::ui::short_name(map.archive.method),
            map.archive.mhz,
        );
        let name = crate::raytraces::named(&map.name, name);
        let when = chrono::DateTime::from_timestamp(map.utc, 0)
            .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_default();
        let solver = map.solver();
        let detail = format!(
            "{solver} · {when}\nNearest launch {nearest:.3}° · path bearing {:.3}° · offset {difference:.3}°",
            section.az_deg
        );
        let color =
            egui::ecolor::Hsva::new((0.105 + index as f32 * 0.618_034).fract(), 0.69, 1., 1.)
                .into();
        Some(Self {
            id: map.id(),
            mhz: map.archive.mhz,
            long_path: map.long_path,
            name,
            solver,
            color,
            detail,
            enabled: false,
            volume: map.volume,
            window,
            result: (count == 0).then(|| Err("No launches in this azimuth range.".into())),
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
    spans: HashMap<PathId, f64>,
    section: Option<Section>,
    revision: u64,
    // Reprojection can change every vertex without changing any layer IDs.
    pub(crate) generation: u64,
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

    pub fn range(&self, id: PathId) -> f64 {
        self.spans
            .get(&id)
            .copied()
            .unwrap_or_else(|| self.span_deg())
    }

    pub fn set_range(&mut self, id: PathId, span: f64, maps: &State, section: Section) {
        if self.range(id) == span {
            return;
        }
        let Some((index, map)) = maps.graph_paths().enumerate().find(|(_, m)| m.id() == id) else {
            return;
        };
        let Some(row) = self.entries.iter_mut().find(|r| r.id == id && r.volume) else {
            return;
        };
        let Some(mut next) = Entry::new(&map, section, index, span) else {
            return;
        };
        self.spans.insert(id, span);
        if let Some(w) = self.worker.as_ref().filter(|w| w.id == id) {
            w.cancelled.store(true, Relaxed);
        }
        next.enabled = row.enabled;
        *row = next;
        self.generation += 1;
    }

    #[cfg(test)]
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
        self.generation += 1;
        self.section = Some(section);
        self.revision = maps.revision();
        if let Some(worker) = &self.worker {
            worker.cancelled.store(true, Relaxed);
        }
        let span = self.span_deg();
        let mut existing = HashSet::new();
        self.entries = maps
            .graph_paths()
            .enumerate()
            .filter_map(|(index, m)| {
                existing.insert(m.id());
                let span = self.spans.get(&m.id()).copied().unwrap_or(span);
                let mut row = Entry::new(&m, section, index, span)?;
                row.enabled = self.selected.contains(&row.id);
                Some(row)
            })
            .collect();
        self.spans.retain(|id, _| existing.contains(id));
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
                self.generation += 1;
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
                let label = format!("Project rays · {name}");
                match std::thread::Builder::new()
                    .name("raster-slice".into())
                    .spawn(move || {
                        crate::priority::retry(|| {
                            let log = crate::job_log::Job::start(&label);
                            let result = project(map.clone(), section, window, name.clone(), color, &cancel);
                            log.complete(&result, cancel.load(Relaxed) || crate::priority::active());
                            result
                        })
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
    // A radial sweep solves independent 2D planes. Keep ground distances
    // in the closest sampled plane instead of inventing cross-track drift.
    let plane = if map.volume {
        section
    } else {
        Section {
            az_deg: window.center,
            ..section
        }
    };
    let mut plot = Plot::new(plane, origin, map.volume);
    let mut reader = map.archive.reader().map_err(|e| e.to_string())?;
    let mut path = vec![];
    let target = origin.destination(section.az_deg, section.max_km);
    let mut ends = HashMap::new();
    for (index, leg) in map.archive.legs().iter().enumerate() {
        if cancelled.load(Relaxed) || crate::priority::active() {
            return Err("Ray projection cancelled.".into());
        }
        let Some(bearing) = leg.metrics.launch_az_deg else {
            continue;
        };
        if leg.count < 2 || !window.contains(bearing) {
            continue;
        }
        path.clear();
        let m = map.read_leg(&mut reader, leg, |_, p| path.push(p))
            .map_err(|e| e.to_string())?;
        // Continue from the actual predecessor even if it was clipped out.
        let start = leg
            .parent
            .and_then(|parent| ends.get(&parent))
            .map(|&(distance, _)| distance)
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
        let first = plot.rays.len();
        let end = plot.project(&path, start, leg.mode, &label, m)?;
        ends.insert(index, (end, first..plot.rays.len()));
        if map.volume
            && leg.stop == hf_raytracers::Stop::Ground
            && m.arrival_hop.is_none_or(|hop| hop == m.hop)
        {
            // Use the archived landing, including overshoots past B. A leg
            // can be split into several runs or clipped out completely.
            let miss = Geo::from_ecef(*path.last().unwrap()).distance(target);
            let mut current = Some(index);
            while let Some(i) = current {
                let Some((_, range)) = ends.get(&i) else {
                    break;
                };
                for ray in &mut plot.rays[range.clone()] {
                    let d = &mut ray.metrics.arrival_miss_km;
                    *d = Some(d.map_or(miss, |old| old.min(miss)));
                }
                current = map.archive.legs()[i].parent.filter(|p| *p < i);
            }
        }
    }
    if plot.rays.is_empty() {
        return Err("No recorded paths intersect the selected bearing range.".into());
    }
    let (peak_km, cross) = plot
        .rays
        .iter()
        .flat_map(|r| &r.points)
        .fold((0_f64, 0_f64), |(z, c), p| {
            (z.max(p.height_km), c.max(p.cross_km.abs()))
        });
    Ok(Layer {
        id: map.id().slice_id(),
        utc: Some(map.utc),
        name,
        color,
        domain: Default::default(),
        rays: plot.rays,
        peak_km,
        peak_cross_km: map.volume.then_some(cross),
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
        assert!(rays.iter().any(|r| {
            let end = r.points.last().unwrap();
            (end.distance_km - near_north.max_km).abs() < 1e-6
                && end.height_km > 0.
                && r.metrics.arrival_miss_km.is_some_and(|miss| miss > 5.)
        }));
        assert!(rays
            .iter()
            .filter(|r| r.metrics.escaped)
            .all(|r| r.metrics.arrival_miss_km.is_none()));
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
    fn per_carrier_windows_only_reproject_the_changed_layer() {
        let maps = State::test_geographic_paths();
        let mut state = crate::raytraces::State::default();
        let section = Section {
            center: LatLon::new(40., -75.),
            az_deg: 0.,
            max_km: 3000.,
        };
        let slices = &mut state.raster_slices;
        slices.sync(&maps, section);
        let a = slices.entries[0].id;
        let b = slices.entries[1].id;
        slices.set(a, true);
        slices.set(b, true);
        load(&mut state, &maps, section);
        let slices = &mut state.raster_slices;
        slices.set_range(a, 30., &maps, section);
        assert_eq!(slices.range(b), 5.);
        assert!(slices.entries[0].loading());
        assert!(!slices.entries[1].loading());
        load(&mut state, &maps, section);
        let traces = state.visible(section);
        assert_eq!(traces.len(), 2);
        for t in traces {
            assert_eq!(
                t.rays
                    .iter()
                    .any(|r| delta(r.metrics.launch_az_deg.unwrap(), 0.) > 5.),
                t.id == a.slice_id()
            );
        }
        // Adaptive launches may fill a nominal gap. Pick an actual empty window.
        let second = maps.graph_paths().find(|m| m.id() == b).unwrap();
        let az_deg = (1..360)
            .map(f64::from)
            .find(|&az| second.archive.bearing_count(az, 0.51) == 0)
            .unwrap();
        let moved = Section { az_deg, ..section };
        state.raster_slices.sync(&maps, moved);
        assert_eq!(state.raster_slices.range(a), 30.);
        state.raster_slices.set_range(b, 0.5, &maps, moved);
        assert!(state.raster_slices.entries[1].error().is_some());
        state.raster_slices.set_range(b, 30., &maps, moved);
        assert!(state.raster_slices.entries[1].loading());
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
    fn radial_sweeps_use_the_nearest_sample_without_lateral_drift() {
        let maps = State::test_map_paths(hf_raytracers::Geometry::Sweep);
        let mut state = crate::raytraces::State::default();
        let section = Section {
            center: maps.graph_paths().next().unwrap().center,
            az_deg: 359.9,
            max_km: 1200.,
        };
        state.raster_slices.sync(&maps, section);
        for map in maps.graph_paths() {
            state.raster_slices.set(map.id(), true);
        }
        load(&mut state, &maps, section);
        let layers = state.visible(section);
        assert_eq!(layers.len(), 2);
        assert!(layers
            .iter()
            .all(|l| l.peak_cross_km.is_none() && !l.rays.is_empty()));
        for ray in layers.iter().flat_map(|l| &l.rays) {
            assert!(delta(ray.metrics.launch_az_deg.unwrap(), 0.) < EPS);
            assert!(ray.points.iter().all(|p| p.cross_km == 0.));
        }
    }

    #[test]
    fn reject_unrelated_bearings_and_accept_nearest_radial_sweep() {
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
        assert!(Entry::new(&map, Section { az_deg: 0., ..path }, 0, 5.).is_some());
    }
}
