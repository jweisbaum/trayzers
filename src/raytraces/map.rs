//! On-demand polar coverage maps. Each completed run owns a snapshot of
//! the results, independent of the slice layers and live feed refreshes.
use crate::i18n::tr;
mod benchmark;
pub(super) use benchmark::{MapPreview, MapResult};
mod compute;
mod display;
mod engine;
mod failure;
mod metrics;
mod outputs;
mod setup;
pub(super) use setup::{Draft, FULL_MAP_RADIUS_DEG};
pub(crate) use setup::{Panel, Submission, Context as SetupContext};
pub(crate) mod paths;
pub(crate) mod slices;
pub use outputs::Output;
mod radio;
#[cfg(test)]
mod tests;
mod ui;
#[cfg(test)]
mod ui_tests;

use super::benchmark::{Phase, Profile};
use super::{uses_fan, Endpoint, Ground, Input, Method, Options, ReceiverNoise};
use crate::geo::{LatLon, EARTH_RADIUS_KM};
use crate::ionomodel::{Drivers, Env};
use crate::layers::{MapView, Style};
use crate::terrain::TerrainResult;
use egui::{Context, Painter, Rect};
use hf_raytracers::{Control, Geometry, Grid, OffGreatCircle, PathPolicy};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Sweep {
    Off,
    HfBands,
    Custom,
}

const HF_BANDS_MHZ: [f64; 10] = [1.9, 3.7, 5.35, 7.1, 10.125, 14.1, 18.1, 21.2, 24.94, 28.5];

fn same_hz(a: f64, b: f64) -> bool {
    (a * 1e6).round() == (b * 1e6).round()
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Settings {
    pub(super) options: Options,
    #[serde(with = "super::transfer::SavedGeometry")]
    geometry: Geometry,
    #[serde(with = "super::transfer::SavedRoute")]
    off_gc: OffGreatCircle,
    long_path: bool,
    launch_bearings: usize,
    adaptive_launches: bool,
    refine: bool,
    #[serde(default)]
    auto_grid: bool,
    #[serde(default)]
    columns: usize,
    #[serde(default)]
    ranges: usize,
    #[serde(default)]
    spacing_deg: usize,
    reverse_w: f64,
    sweep: Sweep,
    best_frequency: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            options: Options {
                max_hops: 6,
                min_deg: 1.,
                max_deg: 90.,
                max_seeds: 24,
                miss_km: 2.,
                ..Options::default()
            },
            geometry: Geometry::Volume,
            off_gc: OffGreatCircle {
                policy: PathPolicy::Automatic,
                az_step_deg: super::DEFAULT_ANGLE_STEP_DEG,
                initial_span_deg: 10.,
                max_span_deg: 40.,
                max_extra: 32,
                ..Default::default()
            },
            long_path: false,
            launch_bearings: super::DEFAULT_BEARINGS,
            adaptive_launches: false,
            refine: false,
            auto_grid: true,
            columns: 48,
            ranges: 48,
            spacing_deg: 5,
            reverse_w: 100.,
            sweep: Sweep::Off,
            best_frequency: false,
        }
    }
}

impl Settings {
    fn sampling(&self, grid: &Grid) -> hf_raytracers::Adaptive {
        self.sampling_for(grid.bearings * grid.elevations.len())
    }

    fn sampling_for(&self, base: usize) -> hf_raytracers::Adaptive {
        let mut sampling = hf_raytracers::Adaptive::default();
        sampling.max_extra = if self.adaptive_launches {
            sampling
                .max_extra
                .min(base)
                .min(2_000_000usize.saturating_sub(base))
        } else {
            0
        };
        // On small fans, avoid dividing a dispatchable batch into tiny rounds.
        sampling.max_rounds = sampling.max_rounds.min((sampling.max_extra / 16).max(1));
        sampling
    }

    fn elevations(&self) -> Result<Vec<f64>, String> {
        let o = &self.options;
        if self.geometry == Geometry::Sweep && self.off_gc.policy == PathPolicy::OffGreatCircleOnly
        {
            return Err("Off-great-circle paths require 3D.".into());
        }
        let elevations = if o.requires_endpoint() {
            // F and J search for an arrival at each receiver. There are no
            // fan launches, but the grid still supplies the cell positions.
            vec![]
        } else {
            if !(4..=720).contains(&self.launch_bearings) {
                return Err("Choose 4 to 720 launch bearings.".into());
            }
            if !(0.0..=90.).contains(&o.min_deg)
                || !(0.0..=90.).contains(&o.max_deg)
                || o.min_deg >= o.max_deg
                || !(0.5..=90.).contains(&o.step_deg)
            {
                return Err("Choose increasing elevations and a step of at least 0.5°.".into());
            }
            let mut elevations = vec![o.min_deg];
            for i in 1..=180 {
                let el = o.min_deg + o.step_deg * i as f64;
                if el >= o.max_deg - 1e-8 {
                    break;
                }
                elevations.push(el);
            }
            elevations.push(o.max_deg);
            elevations
        };
        Ok(elevations)
    }

    fn work(&self, o: &Options) -> Option<super::estimate::Work> {
        let launches = self.launch_bearings * self.elevations().ok()?.len();
        Some(super::estimate::Work::new(
            o,
            self.frequencies().ok()?.len(),
            launches,
            Some(self.sampling_for(launches).max_extra),
            self.refine,
            self.spacing_deg,
        ))
    }

    fn size_for_launches(&mut self) {
        self.auto_grid = true;
        self.columns = self.launch_bearings;
        if let Ok(elevations) = self.elevations() {
            self.ranges = elevations.len();
        }
    }

    fn grid(&self, radius_deg: f64) -> Result<Grid, String> {
        let elevations = self.elevations()?;
        // Each grid point is the centre of a geographic cell. Path length
        // (long/short) never changes which side of the map owns that cell.
        let grid = Grid {
            bearings: self.launch_bearings,
            elevations,
            columns: self.columns,
            ranges: self.ranges,
            radius_km: radius_deg.to_radians() * EARTH_RADIUS_KM,
        };
        if self.columns < 4 || self.ranges == 0 || grid.radius_km < 1. || radius_deg > 180. {
            return Err("Choose a radius of at least 1 km and a valid grid.".into());
        }
        Ok(grid)
    }

    fn pass_count(&self, frequencies: usize) -> usize {
        self.options.methods().len() * frequencies
    }

    fn scanned(&self) -> bool {
        self.sweep != Sweep::Off
    }

    fn best_frequency(&self) -> bool {
        self.scanned() && self.best_frequency
    }

    fn sweep_label(&self) -> String {
        use crate::layers::fmt_deg;
        let r = &self.options.ranges;
        if let super::FrequencyPlan::List(list) = &self.options.plan {
            return crate::i18n::msg("{0} frequencies", &[&list.len()]);
        }
        match self.sweep {
            Sweep::Off => "Single frequency".into(),
            Sweep::HfBands => "HF bands · 160–10 m".into(),
            Sweep::Custom => format!(
                "{}–{} MHz · {} MHz step",
                fmt_deg(r.start_mhz),
                fmt_deg(r.stop_mhz),
                fmt_deg(r.step_mhz)
            ),
        }
    }

    // In a custom sweep an extra fixed carrier must not extend the MUF,
    // split a window or influence failure rates outside the requested samples.
    fn is_sample(&self, mhz: f64) -> bool {
        self.options.plan.multiple() || self.sweep != Sweep::Custom
            || self
                .options
                .ranges
                .sweep()
                .is_ok_and(|mut samples| samples.any(|f| same_hz(f, mhz)))
    }

    fn frequencies(&self) -> Result<Vec<f64>, String> {
        let o = &self.options;
        if !(0.000001..=1500.).contains(&o.power_w) {
            return Err("Choose a positive transmit power up to 1,500 W.".into());
        }
        if !(1..=99).contains(&o.ranges.target_pct) || !o.ranges.required_snr_db.is_finite() {
            return Err("Choose a target from 1 to 99% and a valid required SNR.".into());
        }
        let mut freqs = match self.sweep {
            Sweep::Off => Vec::new(),
            Sweep::HfBands => HF_BANDS_MHZ.to_vec(),
            Sweep::Custom if o.plan.multiple() => o.plan.samples(o)?,
            Sweep::Custom => o.ranges.sweep()?.collect(),
        };
        if !self.best_frequency() {
            if !(0.01..=70.).contains(&o.mhz) {
                return Err("Choose an operating frequency from 0.01 to 70 MHz.".into());
            }
            // Use the exact operating value when a sweep sample rounds to the same Hz.
            freqs.retain(|&f| !same_hz(f, o.mhz));
            let i = freqs.partition_point(|&f| f < o.mhz);
            freqs.insert(i, o.mhz);
        }
        Ok(freqs)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum Metric {
    Blocked,
    Reliability,
    Muf,
    Takeoff,
    Arrival,
    SUnits,
    DBw,
    BestBand,
    GroundBounces,
    SkyBounces,
    Snr,
    Rpwrg,
    Sprob,
    Mprob,
    Mode,
    Loss,
    Tgain,
    Window,
    Fot,
    Bounces,
    BestAntenna,
    MinPower,
    Asymmetry,
    Route,
    ArcPreference,
    LongAdvantage,
    Failure,
    TerrainPct,
    IonoPct,
    SignalPct,
    Frequency,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Raster {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    carrier_hz: Option<u32>,
    metric: Metric,
    #[serde(deserialize_with = "benchmark::values")]
    values: Vec<f32>,
    categories: Vec<String>,
    note: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Maps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    elapsed: Option<std::time::Duration>,
    #[serde(skip)]
    paths: Vec<paths::Archive>,
    #[serde(skip)]
    id: u64,
    // Map time belongs to the run, even when there are no raster entries.
    #[serde(skip)]
    valid: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    method_ids: Vec<super::transfer::methods::Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path_samples: Option<Arc<Vec<Vec<Option<super::transfer::Samples>>>>>,
    #[serde(with = "super::transfer::center")]
    center: LatLon,
    radius_deg: f64,
    #[serde(serialize_with = "serialize_map_settings")]
    settings: Settings,
    caption: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "super::transfer::methods")]
    methods: Vec<(Method, Vec<Raster>)>,
    warnings: Vec<String>,
}

// Only the small settings object is adapted. Keep large raster grids and
// binary trajectories streaming directly through the transfer writer.
fn serialize_map_settings<S: serde::Serializer>(s: &Settings, serializer: S) -> Result<S::Ok, S::Error> {
    use serde::Serialize;
    if s.columns != 0 {
        return s.serialize(serializer);
    }
    let mut settings = serde_json::to_value(s).map_err(serde::ser::Error::custom)?;
    if let Some(obj) = settings.as_object_mut() {
        for key in ["columns", "ranges", "spacing_deg", "auto_grid"] {
            obj.remove(key);
        }
    }
    settings.serialize(serializer)
}

#[derive(Clone)]
pub struct Request {
    pub input: Input,
    settings: Settings,
    center: LatLon,
    radius_deg: f64,
    replace: Option<u64>,
}

/// Shared station A inputs for map editor runs and benchmarks.
pub(crate) fn station_antennas(
    center: LatLon,
    selected: Option<&crate::locations::Placement>,
    height_m: f64,
    soil: Option<(f64, f64)>,
    antennas: &crate::antenna::store::AntennaStore,
    locations: &crate::locations::LocationStore,
) -> Vec<(Endpoint, f64)> {
    let capture = |p: &crate::locations::Placement| {
        (Endpoint::capture(p, antennas, soil), p.height_agl_m)
    };
    let first = selected.map_or_else(|| (Endpoint::default(), height_m), capture);
    let mut patterns = vec![first];
    for location in locations.items().iter().filter(|l| l.center == center) {
        for placement in &location.placements {
            if selected.is_none_or(|p| p.id != placement.id) {
                patterns.push(capture(placement));
            }
        }
    }
    patterns
}

#[derive(Clone)]
pub struct Resources {
    pub drivers: Drivers,
    pub env: Env,
    pub ground: Ground,
    pub terrain: Option<Arc<TerrainResult>>,
    /// Selected placement first, followed by other placements at A.
    pub antennas: Vec<(Endpoint, f64)>,
    pub noise: ReceiverNoise,
}

#[derive(Default)]
struct Progress {
    profile: Profile,
    index: usize,
    jobs: usize,
    done: usize,
    total: usize,
    task: String,
}

struct Job {
    valid: chrono::DateTime<chrono::Utc>,
    ctl: Control,
    started: Instant,
    progress: Arc<Mutex<Progress>>,
    worker: std::thread::JoinHandle<Vec<Result<Maps, String>>>,
}

#[derive(Default)]
struct Editor {
    settings: Settings,
    replace: Option<u64>,
}

#[derive(Default)]
pub struct State {
    // Benchmarks populate this same editor and submit through its Run action.
    queued_submit: bool,
    profile: Profile,
    runs: Vec<Maps>,
    next_id: u64,
    editor: Option<Editor>,
    job: Option<Job>,
    error: Option<String>,
    current: Option<(u64, usize, usize)>,
    entries: Vec<outputs::Entry>,
    revision: u64,
    threshold: Option<crate::raster::ValueRange>,
    gradient: crate::raster::Gradient,
    opacity: Option<f32>,
    texture: Option<display::Display>,
}

impl State {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    pub fn start(&mut self, request: Request, resources: Resources) {
        self.start_paths(request, resources, false);
    }

    pub fn start_paths(&mut self, request: Request, resources: Resources, both: bool) {
        if self.job.is_some() {
            return;
        }
        let valid = resources.drivers.time;
        let id = request.replace.unwrap_or(self.next_id + 1);
        let jobs = request.settings.options.jobs();
        let ids = super::run_ids(id, self.next_id, jobs.len(), both);
        let last_id = self.next_id.max(*ids.last().unwrap());
        let ctl = Control::default();
        let progress = Arc::new(Mutex::new(Progress {
            profile: self.profile.for_run(),
            jobs: ids.len(),
            ..Default::default()
        }));
        let control = ctl.clone();
        let status = progress.clone();
        self.error = None;
        let s = &request.settings;
        let geometry = if s.geometry == Geometry::Volume { "3D" } else { "2.5D" };
        let frequency = if s.scanned() { s.sweep_label() } else { format!("{} MHz", s.options.mhz) };
        let priority = crate::priority::trace();
        match std::thread::Builder::new()
            .name("raytrace-map".into())
            .spawn(move || {
                let _priority = priority;
                let mut results = Vec::new();
                let mut ids = ids.into_iter();
                let mut shared = super::medium::SharedField::default();
                for long in [request.settings.long_path, true].into_iter().take(if both { 2 } else { 1 }) {
                    let arc = if long { "long" } else { "short" };
                    for o in &jobs {
                        if control.cancelled() { return results; }
                        let id = ids.next().unwrap();
                        let label = o.job_label(&request.input, frequency.clone());
                        let activity = crate::job_log::Job::start(format!(
                            "{geometry} raytrace #{id} · 360° · {arc} path · {label}"
                        ));
                        status.lock().unwrap().index = results.len();
                        let mut task = request.clone();
                        task.settings.options = o.clone();
                        task.settings.long_path = long;
                        let work = task.settings.work(o);
                        let started = Instant::now();
                        let mut result = task.compute_shared(id, resources.clone(), &control, &status, &mut shared);
                        let elapsed = started.elapsed();
                        if let Ok(run) = &mut result {
                            run.elapsed = Some(elapsed);
                        }
                        let cancelled = control.cancelled();
                        activity.complete(&result, cancelled);
                        if result.is_ok() && !cancelled {
                            if let Some(work) = work { work.record(elapsed, shared.preparation); }
                        }
                        results.push(result.map_err(|e| super::job_error(e, o, arc, both, jobs.len())));
                    }
                }
                results
            })
        {
            Ok(worker) => {
                self.next_id = last_id;
                self.job = Some(Job {
                    valid,
                    ctl,
                    progress,
                    worker,
                    started: Instant::now(),
                })
            }
            Err(e) => self.error = Some(format!("Could not start raytracer. {e}")),
        }
    }

    pub fn poll(&mut self, ctx: &Context) {
        let Some(job) = &self.job else {
            return;
        };
        if !job.worker.is_finished() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
            return;
        }
        let job = self.job.take().unwrap();
        let result = job
            .worker
            .join()
            .unwrap_or_else(|_| vec![Err("Raytrace stopped unexpectedly.".into())]);
        if job.ctl.cancelled() {
            return;
        }
        for run in result.into_iter().rev() {
            match run {
                Ok(maps) => self.install(maps, job.valid),
                Err(e) => super::append_error(&mut self.error, e),
            }
        }
    }

    pub(crate) fn settings(&self, run: u64) -> &Options {
        &self.runs.iter().find(|r| r.id == run).expect("catalogue run").settings.options
    }

    fn selected(&self) -> Option<(&Maps, &Raster)> {
        let (id, m, r) = self.current?;
        let run = self.runs.iter().find(|g| g.id == id)?;
        Some((run, run.methods.get(m)?.1.get(r)?))
    }

    fn visible(&self, center: LatLon, tx_is_a: bool) -> Option<(&Maps, &Raster)> {
        self.selected()
            .filter(|(run, _)| tx_is_a && self.opacity != Some(0.) && run.center == center)
    }

    pub fn showing(&self, center: LatLon, tx_is_a: bool) -> bool {
        self.visible(center, tx_is_a).is_some()
    }

    pub fn draw(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        view: &MapView,
        center: LatLon,
        tx_is_a: bool,
        alt: bool,
    ) {
        let Some((maps, raster)) = self.visible(center, tx_is_a) else {
            return;
        };
        let radius = maps.radius_deg;
        if self.texture.is_none() {
            self.texture = Some(display::Display::new(
                ctx,
                raster,
                maps.settings.columns,
                maps.settings.ranges,
                self.opacity.unwrap_or(0.78),
                self.threshold,
                self.gradient,
            ));
        }
        let display = self.texture.as_mut().unwrap();
        if alt {
            display.draw_alt(painter, view, center, radius);
        } else {
            display.draw(painter, view, radius);
        }
    }

    pub fn legend(
        &self,
        painter: &Painter,
        area: Rect,
        style: &Style,
        center: LatLon,
        tx_is_a: bool,
    ) {
        if let (Some(display), Some((run, raster))) = (&self.texture, self.visible(center, tx_is_a)) {
            display.legend(painter, area, style, raster, &run.settings.options.name);
        }
    }

    pub fn hover(&self, response: &egui::Response, p: LatLon, center: LatLon, tx_is_a: bool) {
        let Some((maps, raster)) = self.visible(center, tx_is_a) else {
            return;
        };
        let Some(idx) = maps.index(p) else {
            return;
        };
        if self.threshold.is_some_and(|t| !(t.low..=t.high).contains(&raster.values[idx])) {
            return;
        }
        let value = display::value_text(raster, idx);
        egui::Tooltip::for_widget(response).at_pointer().show(|ui| {
            ui.strong(format!("{} · {value}", tr(raster.metric.label())));
            let (_, m, _) = self.current.unwrap();
            let (method, rasters) = &maps.methods[m];
            ui.small(format!(
                "{} · {}",
                super::ui::short_name(*method),
                maps.caption
            ));
            if let Some(hz) = raster.carrier_hz {
                ui.small(format!("{} MHz", f64::from(hz)/1e6));
            }
            let related = || rasters.iter().filter(|r| r.carrier_hz == raster.carrier_hz);
            for other in related().filter(|r| {
                r.metric != raster.metric
                    && ((raster.metric == Metric::ArcPreference
                        && r.metric == Metric::LongAdvantage)
                        || matches!(
                            r.metric,
                            Metric::Frequency
                                | Metric::Reliability
                                | Metric::Snr
                                | Metric::Mode
                                | Metric::Route
                                | Metric::ArcPreference
                                | Metric::Failure
                        ))
            }) {
                if other.values[idx].is_finite() {
                    ui.label(format!(
                        "{} · {}",
                        other.metric.label(),
                        display::value_text(other, idx)
                    ));
                }
            }
            if raster.metric == Metric::ArcPreference && raster.values[idx].is_finite() {
                let has = |metric| {
                    related().any(|r| r.metric == metric && r.values[idx].is_finite())
                };
                if !has(Metric::LongAdvantage) {
                    let long = maps.settings.long_path == has(Metric::Frequency);
                    ui.label(if long {
                        tr("Only the long path returned.")
                    } else {
                        tr("Only the short path returned.")
                    });
                }
            }
            if let Some(reason) = related().find_map(|r| failure::Reason::at(r, idx)) {
                ui.add(egui::Label::new(tr(reason.hint())).wrap());
            }
        });
    }
}

impl Maps {
    fn index(&self, p: LatLon) -> Option<usize> {
        display::index(
            self.center,
            self.radius_deg,
            self.settings.columns,
            self.settings.ranges,
            p,
        )
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.ctl.cancel();
        }
    }
}
