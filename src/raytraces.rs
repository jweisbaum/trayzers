//! On-demand HF raytraces for vertical slices and geographic coverage maps.
//! Each run freezes its inputs. Projection and zoom are display choices.

mod antenna;
pub mod benchmark;
pub mod verify;
pub mod transfer;
mod color;
pub mod map;
mod medium;
pub(crate) mod python;
mod ranges;
mod receiver;
mod run;
mod solve;
mod ui;
pub use antenna::Endpoint;
use benchmark::{Phase, Profile};
pub use color::{ColorBy, RayScale};
pub use receiver::ReceiverNoise;
pub use ui::swatch;
pub(crate) use ui::azimuth_range_ui;

use crate::geo::LatLon;
use crate::ionoconfig::IonoConfig;
use crate::ionomodel::{Drivers, Env};
use crate::raster::LandMask;
use crate::slice::SoilSource;
use crate::spots::Spot;
use crate::terrain::TerrainResult;
use crate::wamipe;
use egui::Color32;
use hf_raytracers::{
    AccelerationStats, Backend, Control, Engine, Geo, Medium, Method, Mode, OffGreatCircle,
    PathPolicy,
};
use std::sync::{atomic::AtomicUsize, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const DEFAULT_METHOD: Method = Method::K;

#[cfg(test)]
fn ray_backend() -> Backend {
    crate::compute::current().rays()
}

#[cfg(test)]
/// Use the same backend order for single rays, full fans and rebuilt searches.
fn ray_engine(field: &dyn Medium, settings: hf_raytracers::Settings) -> Result<Engine<'_>, String> {
    build_engine(field, settings, None, ray_backend())
}

fn build_engine<'a>(
    field: &'a dyn Medium,
    settings: hf_raytracers::Settings,
    group: Option<&hf_raytracers::Ensemble<'a>>,
    backend: Backend,
) -> Result<Engine<'a>, String> {
    match group {
        Some(g) => g.engine(settings),
        None => Engine::new(field, settings),
    }
    .map(|e| e.with_acceleration(backend).with_gpu_threshold(1))
    .map_err(|e| e.to_string())
}

/// Track successful dispatches separately from exact ensemble reuse.
/// Either can contribute to the backend label for a method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GpuBatches {
    cubecl: usize,
    wgpu: usize,
    reused_cubecl: usize,
    reused_wgpu: usize,
}

impl GpuBatches {
    fn from_stats(stats: &AccelerationStats) -> Self {
        Self {
            cubecl: stats.cubecl_batches,
            reused_cubecl: stats.reused_cubecl_legs,
            wgpu: stats.wgpu_batches,
            reused_wgpu: stats.reused_wgpu_legs,
        }
    }

    fn since(self, prior: Self) -> Self {
        Self {
            cubecl: self.cubecl - prior.cubecl,
            wgpu: self.wgpu - prior.wgpu,
            reused_cubecl: self.reused_cubecl - prior.reused_cubecl,
            reused_wgpu: self.reused_wgpu - prior.reused_wgpu,
        }
    }

    fn label(self) -> Option<&'static str> {
        match (
            self.cubecl > 0 || self.reused_cubecl > 0,
            self.wgpu > 0 || self.reused_wgpu > 0,
        ) {
            (true, true) => Some("CubeCL + direct wgpu"),
            (true, false) => Some("CubeCL"),
            (false, true) => Some("direct wgpu"),
            (false, false) => None,
        }
    }
}

impl std::ops::AddAssign for GpuBatches {
    fn add_assign(&mut self, other: Self) {
        self.cubecl += other.cubecl;
        self.wgpu += other.wgpu;
        self.reused_cubecl += other.reused_cubecl;
        self.reused_wgpu += other.reused_wgpu;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Section {
    #[serde(with = "transfer::center")]
    pub center: LatLon,
    pub az_deg: f64,
    pub max_km: f64,
}

impl Section {
    /// Cross track is positive to the transmitter's left, even when the
    /// section is drawn A to B and the transmitter is B.
    pub(crate) fn location(self, point: &RayPoint, from_b: bool) -> LatLon {
        use crate::geo::{bearing, destination, EARTH_RADIUS_KM as R};
        let along = destination(self.center, self.az_deg, point.distance_km / R);
        if point.cross_km == 0. {
            return along;
        }
        let pole = destination(
            self.center,
            self.az_deg + if from_b { 90. } else { -90. },
            std::f64::consts::FRAC_PI_2,
        );
        destination(along, bearing(along, pole), point.cross_km / R)
    }


    // Reconstructing station B from an exported bearing and distance incurs
    // roundoff, even when the same great-circle path is selected again.
    fn same_path(self, other: Self) -> bool {
        self.center == other.center
            && (self.max_km - other.max_km).abs() < 1e-6
            && ((self.az_deg - other.az_deg + 180.).rem_euclid(360.) - 180.).abs() < 1e-7
    }

    fn reversed(self) -> Self {
        let a = Geo::new(self.center.lat, self.center.lon);
        let b = a.destination(self.az_deg, self.max_km);
        let long = self.max_km > std::f64::consts::PI * hf_raytracers::EARTH;
        Self {
            center: LatLon::new(b.lat, b.lon),
            az_deg: (b.bearing(a) + if long { 180. } else { 0. }).rem_euclid(360.),
            max_km: self.max_km,
        }
    }
}

/// Ground data captured at Run, independent of the visibility of the soil strip.
#[derive(Clone)]
pub struct Ground {
    pub land: Arc<LandMask>,
    pub points: crate::predict::GroundPoints,
    pub moisture: Option<Arc<crate::ecmwf::SoilMoisture>>,
}

#[cfg(test)]
impl Ground {
    fn test_land_sea() -> Self {
        Self {
            land: Arc::new(LandMask::embedded()),
            points: Default::default(),
            moisture: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum RunMode {
    Fan,
    Homing,
    Ranges,
}

/// Launch settings for a new volumetric fan. Older exported runs and
/// benchmarks traced a single bearing. Homing has its own bearing search.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct FanAzimuths {
    half_deg: f64,
    step_deg: f64,
}

impl Default for FanAzimuths {
    fn default() -> Self {
        Self { half_deg: 0., step_deg: 1. }
    }
}

impl FanAzimuths {
    fn side_count(self) -> Option<i32> {
        if !(0.0..=90.).contains(&self.half_deg) || !(0.5..=90.).contains(&self.step_deg) {
            return None;
        }
        Some((self.half_deg / self.step_deg).ceil() as i32)
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Options {
    #[serde(with = "transfer::SavedMethod")]
    method: Method,
    ensemble: bool,
    mode: RunMode,
    /// Slice route selection. The map has its own geometry and route settings.
    #[serde(with = "transfer::SavedRoute")]
    off_gc: OffGreatCircle,
    #[serde(default)]
    fan_azimuths: FanAzimuths,
    ranges: ranges::Settings,
    mhz: f64,
    power_w: f64,
    soil: SoilSource,
    max_hops: usize,
    min_deg: f64,
    max_deg: f64,
    step_deg: f64,
    // Homing limits are independent of the ray fan when switching modes.
    search_min_deg: f64,
    search_max_deg: f64,
    search_step_deg: f64,
    step_km: f64,
    tolerance: f64,
    miss_km: f64,
    width_km: f64,
    bandwidth_hz: f64,
    max_seeds: usize,
    branch_floor: f64,
    max_legs: usize,
    terrain: bool,
    /// A Library configuration ID, or None for the live WAM-IPE profile.
    source_id: Option<String>,
}

/// F and J need a specific receiver even when the other methods launch fans.
fn uses_fan(method: Method) -> bool {
    !matches!(method, Method::F | Method::J)
}

impl Options {
    fn slice_geometry(&self) -> hf_raytracers::Geometry {
        if self.volume() {
            hf_raytracers::Geometry::Volume
        } else {
            hf_raytracers::Geometry::Section
        }
    }

    fn volume(&self) -> bool {
        self.off_gc.policy != PathPolicy::GreatCircleOnly
    }

    fn route_label(&self) -> &'static str {
        match self.off_gc.policy {
            PathPolicy::GreatCircleOnly => "Great-circle only",
            PathPolicy::OffGreatCircleOnly => "Non-great-circle only",
            PathPolicy::Automatic => "Either",
        }
    }

    fn job_label(&self, input: &Input, frequency: String) -> String {
        let method = if self.ensemble { "Ensemble".into() } else { ui::method_name(self.method) };
        let model = match input {
            Input::Config(c) => c.name.as_str(),
            Input::WamIpe(_) => "WAM-IPE",
        };
        format!("{method} · {model} · {frequency}")
    }

    fn methods(&self) -> &[Method] {
        if self.ensemble {
            &Method::ALL
        } else {
            std::slice::from_ref(&self.method)
        }
    }

    fn for_method(&self, method: Method) -> Self {
        Self {
            method,
            ensemble: false,
            ..self.clone()
        }
    }

    fn requires_endpoint(&self) -> bool {
        !self.ensemble && !uses_fan(self.method)
    }

    fn mode(&self) -> RunMode {
        if self.mode == RunMode::Fan && self.requires_endpoint() {
            RunMode::Homing
        } else {
            self.mode
        }
    }

    fn is_homing(&self) -> bool {
        self.mode() != RunMode::Fan
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            method: DEFAULT_METHOD,
            ensemble: false,
            mode: RunMode::Fan,
            off_gc: OffGreatCircle {
                policy: PathPolicy::GreatCircleOnly,
                ..OffGreatCircle::default()
            },
            fan_azimuths: FanAzimuths::default(),
            ranges: ranges::Settings::default(),
            mhz: 14.,
            power_w: 100.,
            soil: SoilSource::Combined,
            max_hops: 2,
            min_deg: 5.,
            max_deg: 55.,
            step_deg: 5.,
            search_min_deg: 1.,
            search_max_deg: 90.,
            search_step_deg: 1.,
            step_km: 20.,
            tolerance: 1e-6,
            miss_km: 0.5,
            width_km: 1.,
            bandwidth_hz: 3000.,
            max_seeds: 96,
            max_legs: 48,
            branch_floor: 1e-6,
            terrain: true,
            source_id: None,
        }
    }
}

/// Fan values describe the landing at this hop. Homed values describe
/// the complete path to the receiver, shared by all its plotted legs.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct RayMetrics {
    /// A homed solution repeats its complete link budget on each plotted leg.
    #[serde(default)]
    pub arrival_hop: Option<usize>,
    #[serde(default)]
    pub launch_az_deg: Option<f64>,
    #[serde(default)]
    pub escaped: bool,
    /// Exit legs have coordinates and a stop reason but no mode history.
    #[serde(default)]
    pub unreported_mode: bool,
    #[serde(default)]
    pub surface_km: Option<f64>,
    pub signal_dbm: Option<f64>,
    pub loss_db: Option<f64>,
    pub absorption_db: Option<f64>,
    pub delay_ms: Option<f64>,
    pub elevation_deg: f64,
    pub hop: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RayPoint {
    /// Distance along the slice from station A.
    pub distance_km: f64,
    pub height_km: f64,
    /// Surface offset from the slice, positive to the left looking from
    /// the transmitter along the selected arc. Zero for 2D traces.
    pub cross_km: f64,
}

/// Use the same hundredth-of-a-kilometre precision as the peak readout.
/// A 3D ray in the slice plane can have a tiny floating-point residual.
pub fn cross_track_side(km: f64) -> Option<&'static str> {
    if km >= 0.005 {
        Some("left")
    } else if km <= -0.005 {
        Some("right")
    } else {
        None
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Mode")]
enum SavedMode {
    Scalar,
    O,
    X,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Ray {
    pub points: Vec<RayPoint>,
    pub label: String,
    #[serde(with = "SavedMode")]
    pub mode: Mode,
    pub metrics: RayMetrics,
}

struct Output {
    rays: Vec<Ray>,
    summary: String,
}

/// A run can have up to sixteen separately visible slice layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LayerId {
    #[serde(skip)]
    run: u64,
    #[serde(with = "transfer::SavedMethod")]
    method: Method,
}

impl LayerId {
    pub(crate) fn run(self) -> u64 {
        self.run
    }


    pub fn method_name(self) -> String {
        ui::method_name(self.method)
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Layer {
    #[serde(default)]
    pub utc: Option<i64>,
    pub id: LayerId,
    pub name: String,
    #[serde(with = "transfer::color")]
    pub color: Color32,
    pub rays: Vec<Ray>,
    pub peak_km: f64,
    /// Only a completed 3D trace has a cross-track extent. Zero is valid
    /// when an Either search happens to stay in the A–B plane.
    pub peak_cross_km: Option<f64>,
    pub from_b: bool,
    pub enabled: bool,
    pub details: String,
    report: Option<ranges::Report>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Run {
    #[serde(skip)]
    id: u64,
    section: Section,
    from_b: bool,
    options: Options,
    layers: Vec<Layer>,
    #[serde(with = "transfer::methods")]
    failures: Vec<(Method, String)>,
}

#[derive(Default)]
struct Editor {
    replace: Option<u64>,
    options: Options,
    // Only while a spot is loaded. Keep the other mode's settings so a
    // switch never overwrites a user's fan or edited homing values.
    other_radio: Option<(f64, f64)>,
}

impl Editor {
    fn swap_radio(&mut self) {
        if let Some((mhz, watts)) = &mut self.other_radio {
            std::mem::swap(mhz, &mut self.options.mhz);
            std::mem::swap(watts, &mut self.options.power_w);
        }
    }

    fn set_link(&mut self, spot: Option<&Spot>) {
        let homing = self.options.is_homing();
        if homing {
            self.swap_radio();
        }
        self.other_radio = spot.map(|s| {
            (
                s.frequency_mhz(),
                s.power_w().unwrap_or(self.options.power_w),
            )
        });
        if homing {
            self.swap_radio();
        }
    }
}

pub struct Request {
    section: Section,
    pub input: Input,
    options: Options,
    from_b: bool,
    replace: Option<u64>,
}

/// A run keeps the app's current density snapshot or saved config
/// even if the feed refreshes while the solver is active.
pub enum Input {
    WamIpe(Arc<wamipe::Density>),
    Config(IonoConfig),
}

enum Source<'a> {
    WamIpe(&'a wamipe::Density),
    Config(&'a IonoConfig),
}

#[derive(Clone, Default)]
struct Progress {
    profile: Profile,
    control: Control,
    completed: Arc<AtomicUsize>,
}

struct Job {
    progress: Progress,
    started: Instant,
    worker: JoinHandle<Result<Run, String>>,
}

#[derive(Default)]
pub struct Sites {
    horizons: [Option<Arc<[f32]>>; 2],
    antennas: [Endpoint; 2],
    noise: ReceiverNoise,
}

impl Request {
    pub fn sites(
        &self,
        terrain: [Option<&TerrainResult>; 2],
        antennas: [Endpoint; 2],
        noise: impl FnOnce(usize) -> ReceiverNoise,
    ) -> Sites {
        let horizons = terrain.map(|t| {
            t.filter(|t| self.options.terrain && !t.horizon_angle_deg.is_empty())
                .map(|t| Arc::from(t.horizon_angle_deg.as_slice()))
        });
        let noise = if self.options.mode() == RunMode::Ranges {
            noise(usize::from(!self.from_b))
        } else {
            ReceiverNoise::default()
        };
        Sites {
            horizons,
            antennas,
            noise,
        }
    }

    fn compute(
        self,
        id: u64,
        drivers: Drivers,
        env: Env,
        ground: Ground,
        sites: Sites,
        progress: &Progress,
    ) -> Result<Run, String> {
        let _worker = progress.profile.worker();
        let Self {
            section,
            input,
            options,
            from_b,
            ..
        } = self;
        let path = if from_b { section.reversed() } else { section };
        let mut field = if options.volume() {
            // A bent ray needs the full horizontal gradients and local
            // magnetic field. Reuse the geographic map preparation once per
            // run, including WAM-IPE's native grid and the shared snapshot.
            medium::prepare_map(
                &input,
                &drivers,
                &env,
                ground,
                options.soil,
                5,
                &progress.control,
            )?
        } else {
            let source = match &input {
                Input::WamIpe(density) => Source::WamIpe(density),
                Input::Config(config) => Source::Config(config),
            };
            let mut field = medium::prepare(
                &path,
                source,
                &drivers,
                &env,
                ground,
                options.soil,
                &progress.control,
            )?;
            if options.is_homing()
                && options
                    .methods()
                    .iter()
                    .any(|m| m.splits_modes(hf_raytracers::Geometry::Section))
            {
                field.tabulate_field(&path);
            }
            field
        };
        if !options.ensemble {
            field.python = python::Session::start(
                options.method,
                options.slice_geometry(),
                &field,
                &progress.profile,
                &progress.control,
                drivers.time.timestamp(),
                options.max_hops,
            )?;
        }
        let run = Run {
            id,
            section,
            from_b,
            options,
            layers: Vec::new(),
            failures: Vec::new(),
        };
        let result = run.solve(&field, drivers.time, sites, progress);
        if let Some(session) = &field.python {
            session.check()?;
        }
        result
    }
}

/// Only one worker runs at a time. Replacing a layer commits on success,
/// so errors and cancellations leave its previous result intact.
#[derive(Default)]
pub struct State {
    // Benchmarks populate this same editor and submit through its Run action.
    queued_submit: bool,
    profile: Profile,
    runs: Vec<Run>,
    pub(crate) revision: u64,
    pub color_by: ColorBy,
    pub(crate) raster_slices: map::slices::Slices,
    link: Option<Spot>,
    next_id: u64,
    editor: Option<Editor>,
    job: Option<Job>,
    open_report: Option<u64>,
    report_method: Option<Method>,
    error: Option<String>,
}

impl State {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    pub fn set_link(&mut self, link: Option<Spot>) {
        if self.link.is_none() && link.is_none() {
            return;
        }
        if let Some(editor) = &mut self.editor {
            editor.set_link(link.as_ref());
        }
        self.link = link;
        self.error = None;
    }

    /// A range scan retains geometry only for its winning frequency.
    pub(crate) fn graph_layers(&self) -> impl Iterator<Item = (Section, &Layer, f64, bool)> {
        self.runs.iter().flat_map(|run| run.layers.iter().map(move |l| {
            let mhz = l.report.as_ref().map_or(run.options.mhz, |r| r.best().mhz);
            (run.section, l, mhz, run.options.volume())
        }))
    }

    /// Include unchecked traces in the slice picker so they can be restored.
    pub fn layers(&self, section: Section) -> impl Iterator<Item = (&Layer, bool)> {
        self.runs
            .iter()
            .filter(move |run| run.section.same_path(section))
            .flat_map(|run| run.layers.iter().map(|layer| (layer, run.options.ensemble)))
    }

    pub fn visible(&self, section: Section) -> Vec<&Layer> {
        self.layers(section)
            .filter_map(|(l, _)| l.enabled.then_some(l))
            .chain(self.raster_slices.visible(section))
            .collect()
    }

    pub fn set_enabled(&mut self, id: LayerId, enabled: bool) {
        if let Some(layer) = self
            .runs
            .iter_mut()
            .flat_map(|run| &mut run.layers)
            .find(|l| l.id == id)
        {
            layer.enabled = enabled;
        }
    }

    pub fn start(
        &mut self,
        request: Request,
        drivers: Drivers,
        env: Env,
        ground: Ground,
        sites: Sites,
    ) {
        if self.job.is_some() {
            return;
        }
        let id = request.replace.unwrap_or(self.next_id + 1);
        let progress = Progress {
            profile: self.profile.for_run(),
            ..Default::default()
        };
        let worker_progress = progress.clone();
        self.error = None;
        let o = &request.options;
        let mode = match o.mode() {
            RunMode::Fan => "fan",
            RunMode::Homing => "homing",
            RunMode::Ranges => "frequency ranges",
        };
        let frequency = if o.mode() == RunMode::Ranges {
            format!("{}–{} MHz", o.ranges.start_mhz, o.ranges.stop_mhz)
        } else {
            format!("{} MHz", o.mhz)
        };
        let label = o.job_label(&request.input, frequency);
        let geometry = if o.volume() { "3D" } else { "2D" };
        let activity = crate::job_log::Job::start(format!(
            "{geometry} raytrace #{id} · slice {mode} · {label}"
        ));
        let worker = std::thread::Builder::new()
            .name("slice-raytrace".into())
            .spawn(move || {
                let result = request.compute(id, drivers, env, ground, sites, &worker_progress);
                activity.complete(&result, worker_progress.control.cancelled());
                result
            });
        match worker {
            Ok(worker) => {
                self.next_id = self.next_id.max(id);
                self.job = Some(Job {
                    progress,
                    worker,
                    started: Instant::now(),
                })
            }
            Err(e) => self.error = Some(format!("Could not start raytrace. {e}")),
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        if !job.worker.is_finished() {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let job = self.job.take().unwrap();
        let result = job
            .worker
            .join()
            .unwrap_or_else(|_| Err("Raytrace stopped unexpectedly.".into()));
        if job.progress.control.cancelled() {
            return;
        }
        match result {
            Ok(run) => self.install(run),
            Err(message) => self.error = Some(message),
        }
    }

    fn install(&mut self, run: Run) {
        self.revision += 1;
        if run.options.mode() == RunMode::Ranges {
            self.open_report = Some(run.id);
            self.report_method = None;
        } else if self.open_report == Some(run.id) {
            self.open_report = None;
        }
        if let Some(old) = self.runs.iter_mut().find(|old| old.id == run.id) {
            *old = run;
        } else {
            self.next_id = self.next_id.max(run.id);
            self.runs.push(run);
        }
        self.editor = None;
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.progress.control.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ionoconfig::ModelType;
    use chrono::{TimeZone, Utc};
    use egui::{Context, Event, PointerButton, RawInput, Shape};

    const PATH: Section = Section {
        center: LatLon::new(40., -75.),
        az_deg: 90.,
        max_km: 3500.,
    };

    // Exercise the real controls in a side panel, including their hit targets.
    fn click(ctx: &Context, state: &mut State, label: &str) -> Option<Request> {
        click_at(ctx, state, label, PATH)
    }

    fn click_at(
        ctx: &Context,
        state: &mut State,
        label: &str,
        section: Section,
    ) -> Option<Request> {
        let model = ModelType::NeQuick2;
        let config = IonoConfig {
            id: "test".to_owned(),
            name: "Saved".to_owned(),
            model,
            values: model.defaults(),
            saved_at: String::new(),
            sami3: None,
            archive: None,
            capture: None,
        };
        click_on(ctx, state, label, section, &[config], None)
    }

    fn click_on(
        ctx: &Context,
        state: &mut State,
        label: &str,
        section: Section,
        configs: &[IonoConfig],
        wam: Option<&Arc<wamipe::Density>>,
    ) -> Option<Request> {
        let mut request = None;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                ui.set_width(270.);
                // Exercise a loaded link with its transmitter at the far end.
                let from_b = state.link.is_some();
                if let Some(r) = state.editor_ui(ui, section, from_b, !from_b, configs, wam) {
                    request = Some(r);
                }
                state.runs_ui(ui, section);
            })
        };
        let mut out = frame(vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        out.textures_delta.clear();
        for pressed in [true, false] {
            let mut out = frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
            out.textures_delta.clear();
        }
        request
    }

    #[test]
    fn selects_each_new_tracer_from_the_dropdown() {
        let ctx = Context::default();
        let mut state = State::default();
        let mut press = |label: &str| click(&ctx, &mut state, label);
        press("New raytrace slice");
        let mut current = "K · PHaRLAP-like";
        for (label, expected) in [
            ("L · AU-Ray", Method::L),
            ("M · IONORT", Method::M),
            ("N · IonoTrace", Method::N),
            ("O · AutoNVIS", Method::O),
            ("P · PyRayHF", Method::P),
        ] {
            press(current);
            press(label);
            let options = press("Run raytrace").unwrap().options;
            assert_eq!(options.methods(), &[expected]);
            current = label;
        }
    }

    #[test]
    fn slice_path_type_survives_mode_changes_and_ensemble_selection() {
        let ctx = Context::default();
        let mut state = State::default();
        let mut press = |label: &str| click(&ctx, &mut state, label);
        press("New raytrace slice");
        let default = press("Run raytrace").unwrap();
        assert_eq!(default.options.methods(), &[Method::K]);
        assert!(!default.options.volume());
        assert_eq!(default.options.off_gc.policy, PathPolicy::GreatCircleOnly);
        press("Great-circle only");
        press("Non-great-circle only");
        for mode in ["Ray fan", "Homing solver", "Homing Ranges"] {
            press(mode);
            let req = press("Run raytrace").unwrap();
            assert!(req.options.volume());
            assert_eq!(req.options.off_gc.policy, PathPolicy::OffGreatCircleOnly);
            assert_eq!(req.options.off_gc.threshold_km, 5.);
        }
        press("K · PHaRLAP-like");
        press("Ensemble");
        press("Non-great-circle only");
        press("Either");
        let req = press("Run raytrace").unwrap();
        assert_eq!(req.options.methods().len(), Method::ALL.len());
        for method in Method::ALL {
            let o = req.options.for_method(method);
            assert!(o.volume());
            assert_eq!(o.off_gc.policy, PathPolicy::Automatic);
        }
        press("Either");
        press("Great-circle only");
        assert!(!press("Run raytrace").unwrap().options.volume());
    }

    #[test]
    fn spot_defaults_survive_mode_changes_without_replacing_manual_or_fan_settings() {
        let ctx = Context::default();
        let mut state = State::default();
        let wspr =
            crate::spots::parse_wspr("1797641760\tTX\t41\t-40\tRX\t40\t-75\t14097100\t-26\t1\t23")
                .pop()
                .unwrap();
        state.set_link(Some(wspr.clone()));
        click(&ctx, &mut state, "New raytrace slice");
        let run = |state: &mut State| click(&ctx, state, "Run raytrace").unwrap();
        let req = run(&mut state);
        assert!(req.options.is_homing() && req.from_b);
        assert!((req.options.mhz - 14.0971).abs() < 1e-10);
        assert!((req.options.power_w - 0.19952623).abs() < 1e-8);
        state.editor.as_mut().unwrap().options.power_w = 13.;
        click(&ctx, &mut state, "Ray fan");
        let fan = run(&mut state);
        assert!(!fan.options.is_homing() && !fan.from_b);
        assert_eq!((fan.options.mhz, fan.options.power_w), (14., 100.));
        click(&ctx, &mut state, "Homing solver");
        assert_eq!(run(&mut state).options.power_w, 13.);

        state.set_link(Some(wspr.clone()));
        let mut rbn = wspr.clone();
        rbn.source = crate::spots::Source::Rbn;
        rbn.khz = 3589.4;
        rbn.power_dbm = None;
        state.set_link(Some(rbn));
        let req = run(&mut state);
        assert!((req.options.mhz - 3.5894).abs() < 1e-10);
        assert_eq!(req.options.power_w, 100.);

        click(&ctx, &mut state, "Ray fan");
        state.editor.as_mut().unwrap().options.power_w = 42.;
        let psk = crate::spots::parse_psk(
            br#"{"f":14075528,"rp":-7,"t":20,"sc":"TX","sl":"GH53nw","rc":"RX","rl":"EN41WT"}"#,
            20,
        )
        .unwrap();
        state.set_link(Some(psk));
        assert_eq!(run(&mut state).options.mhz, 14.);
        click(&ctx, &mut state, "K · PHaRLAP-like");
        click(&ctx, &mut state, "F · Stationary paths");
        let req = run(&mut state);
        assert!(req.options.is_homing() && req.from_b);
        assert!((req.options.mhz - 14.075528).abs() < 1e-10);
        assert_eq!(req.options.power_w, 42.);
        state.set_link(None);
        assert_eq!(run(&mut state).options.mhz, 14.);
    }

    #[test]
    fn out_of_band_spots_keep_the_reported_frequency_until_edited() {
        let ctx = Context::default();
        let mut state = State::default();
        let spot = crate::spots::parse_psk(
            br#"{"f":144174341,"t":20,"sc":"TX","sl":"GH53nw","rc":"RX","rl":"EN41WT"}"#,
            20,
        )
        .unwrap();
        state.set_link(Some(spot));
        click(&ctx, &mut state, "New raytrace slice");
        assert!(click(&ctx, &mut state, "Run raytrace").is_none());
        // A spot sets the single-frequency draft, never the sweep bounds.
        click(&ctx, &mut state, "Homing Ranges");
        let ranges = click(&ctx, &mut state, "Run raytrace").unwrap();
        assert!(ranges.from_b);
        assert_eq!(ranges.options.mode(), RunMode::Ranges);
        assert_eq!(ranges.options.ranges.start_mhz, 3.);
        ranges.sites([None, None], Default::default(), |slot| {
            assert_eq!(slot, 0);
            ReceiverNoise::default()
        });
        click(&ctx, &mut state, "Homing solver");
        let draft = &mut state.editor.as_mut().unwrap().options;
        assert!((draft.mhz - 144.174341).abs() < 1e-10);
        draft.mhz = 50.;
        assert_eq!(
            click(&ctx, &mut state, "Run raytrace").unwrap().options.mhz,
            50.
        );
    }

    #[test]
    fn ensemble_picker_layers_and_range_comparison() {
        let ctx = Context::default();
        let mut state = State::default();
        let section = Section {
            center: LatLon::new(0., 175.),
            az_deg: 90.,
            max_km: 1238.18115646,
        };
        let press = |state: &mut State, label| click_at(&ctx, state, label, section);
        press(&mut state, "New raytrace slice");
        press(&mut state, "K · PHaRLAP-like");
        press(&mut state, "Ensemble");
        let fan = press(&mut state, "Run raytrace").unwrap();
        assert!(fan.options.ensemble);
        assert_eq!(fan.options.mode(), RunMode::Fan);
        press(&mut state, "Homing Ranges");
        let o = &mut state.editor.as_mut().unwrap().options;
        o.max_hops = 1;
        o.ranges.start_mhz = 14.;
        o.ranges.stop_mhz = 50.;
        o.ranges.step_mhz = 36.;
        let request = press(&mut state, "Run raytrace").unwrap();
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        // Use the same known low/high pair as the solver tests so that
        // every method has a row, independently of model conditions.
        let run = Run {
            id: 1,
            section: request.section,
            from_b: request.from_b,
            options: request.options,
            layers: vec![],
            failures: vec![],
        }
        .solve(
            &hf_raytracers::Chapman::default(),
            time,
            Sites::default(),
            &Progress::default(),
        )
        .unwrap();
        state.install(run);
        let run = &state.runs[0];
        let count = run.layers.len();
        assert!(count > 1);
        assert_eq!(count + run.failures.len(), Method::ALL.len());
        assert_eq!(state.open_report, Some(1));
        let first = run.layers[0].id;
        state.set_enabled(first, false);
        assert_eq!(state.visible(section).len(), count - 1);
        press(&mut state, "Ensemble #1");
        assert_eq!(state.visible(section).len(), count);
        press(&mut state, "View ranges");
        assert_eq!(state.report_method, Some(first.method));
        press(&mut state, "Use best");
        let single = press(&mut state, "Run raytrace").unwrap();
        assert!(!single.options.ensemble);
        assert_eq!(single.options.method, first.method);
        assert_eq!(single.options.mode(), RunMode::Homing);
        press(&mut state, "Cancel");
        press(&mut state, "Edit");
        let rerun = press(&mut state, "Run again").unwrap();
        assert!(rerun.options.ensemble);
        assert_eq!(rerun.replace, Some(1));
        state.start(
            rerun,
            Drivers::quiet(time),
            Env::embedded(time),
            Ground::test_land_sea(),
            Sites::default(),
        );
        press(&mut state, "Cancel");
        finish_job(&mut state, &ctx);
        assert_eq!(state.visible(section).len(), count);
        assert_eq!(state.runs.len(), 1);
    }

    #[test]
    fn range_layer_opens_results_and_prefills_a_single_homing_draft() {
        let ctx = Context::default();
        let mut state = State::default();
        click(&ctx, &mut state, "New raytrace slice");
        click(&ctx, &mut state, "Homing Ranges");
        let options = &mut state.editor.as_mut().unwrap().options;
        options.method = Method::G;
        options.ranges.start_mhz = 10.;
        options.ranges.stop_mhz = 14.;
        let request = click(&ctx, &mut state, "Run raytrace").unwrap();
        assert_eq!(request.options.mode(), RunMode::Ranges);
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        let sites = request.sites([None, None], Default::default(), |slot| {
            assert_eq!(slot, 1);
            ReceiverNoise::default()
        });
        state.start(
            request,
            Drivers::quiet(time),
            Env::embedded(time),
            Ground::test_land_sea(),
            sites,
        );
        finish_job(&mut state, &ctx);
        assert!(state.error.is_none(), "{:?}", state.error);
        assert_eq!(state.open_report, Some(1));
        let layer = state.visible(PATH)[0];
        let report = layer.report.as_ref().unwrap();
        assert_eq!(report.samples.len(), 5);
        let first = report.samples.iter().find(|s| s.link.is_ok()).unwrap();
        let mhz = first.mhz;
        let watts = first.link.as_ref().unwrap().min_w.unwrap_or(100.);
        click(&ctx, &mut state, "View ranges");
        click(&ctx, &mut state, "Use");
        assert!(state.open_report.is_none());
        let single = click(&ctx, &mut state, "Run raytrace").unwrap();
        assert_eq!(single.options.mode(), RunMode::Homing);
        assert_eq!((single.options.mhz, single.options.power_w), (mhz, watts));
        assert!(single.replace.is_none());
        assert_eq!(state.visible(PATH).len(), 1);
    }

    #[test]
    fn b_to_a_homing_keeps_the_original_section_coordinates() {
        let a = Geo::new(37.9838, 23.7275);
        let b = Geo::new(51.5074, -0.1278);
        let section = Section {
            center: LatLon::new(a.lat, a.lon),
            az_deg: a.bearing(b),
            max_km: a.distance(b),
        };
        for arc in [
            section,
            Section {
                az_deg: (section.az_deg + 180.).rem_euclid(360.),
                max_km: std::f64::consts::TAU * hf_raytracers::EARTH - section.max_km,
                ..section
            },
        ] {
            let reverse = arc.reversed();
            assert!(b.distance(Geo::new(reverse.center.lat, reverse.center.lon)) < 1e-6);
            assert!(a.distance(b.destination(reverse.az_deg, reverse.max_km)) < 1e-6);
        }
        let model = ModelType::NeQuick2;
        let request = Request {
            section,
            from_b: true,
            replace: None,
            input: Input::Config(IonoConfig {
                id: "test".into(),
                name: "Test".into(),
                model,
                values: model.defaults(),
                saved_at: String::new(),
                sami3: None,
                archive: None,
                capture: None,
            }),
            options: Options {
                mode: RunMode::Homing,
                mhz: 7.1,
                max_hops: 1,
                ..Default::default()
            },
        };
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 20, 50, 0).unwrap();
        let result = request
            .compute(
                1,
                Drivers::quiet(time),
                Env::embedded(time),
                Ground::test_land_sea(),
                Sites::default(),
                &Progress::default(),
            )
            .unwrap();
        assert!(result.layers[0].details.contains("B → A"));
        assert!(result.layers[0].from_b);
        assert_eq!(result.layers[0].peak_cross_km, None);
        assert_eq!(result.section, section);
        for ray in &result.layers[0].rays {
            assert!((ray.points[0].distance_km - section.max_km).abs() < 0.001);
            assert!(ray.points.last().unwrap().distance_km <= 0.5);
        }
    }

    #[test]
    fn either_uses_a_geographic_library_volume_in_the_slice() {
        let ctx = Context::default();
        let mut state = State::default();
        click(&ctx, &mut state, "New raytrace slice");
        click(&ctx, &mut state, "Great-circle only");
        click(&ctx, &mut state, "Either");
        let req = click(&ctx, &mut state, "Run raytrace").unwrap();
        let time = Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap();
        let run = req
            .compute(
                1,
                Drivers::quiet(time),
                Env::embedded(time),
                Ground::test_land_sea(),
                Sites::default(),
                &Progress::default(),
            )
            .unwrap();
        let layer = &run.layers[0];
        assert!(layer.details.contains("Saved (NeQuick 2)"));
        assert!(
            layer.details.contains("5.00° density grid"),
            "{}",
            layer.details
        );
        assert!(
            layer
                .rays
                .iter()
                .any(|r| r.label.contains("Non-great-circle")),
            "{}",
            layer.details
        );
        assert!(layer
            .rays
            .iter()
            .flat_map(|r| &r.points)
            .all(|p| (0.0..=PATH.max_km).contains(&p.distance_km)
                && p.height_km.is_finite()
                && p.cross_km.is_finite()));
    }

    #[test]
    fn wam_runs_share_the_current_profile_and_keep_their_snapshot_on_refresh() {
        let ctx = Context::default();
        let mut state = State::default();
        let snapshot = |valid| {
            Arc::new(wamipe::Density {
                valid,
                label: "wrs 12z".into(),
                heights: vec![90., 150., 300., 600., 1002.],
                levels: [1e8, 5e9, 1e12, 8e10, 1e10]
                    .into_iter()
                    .map(|n| crate::realtime::LatLonGrid {
                        nlat: 5,
                        nlon: 8,
                        lat0: -90.,
                        lon0: 0.,
                        dlat: 45.,
                        dlon: 45.,
                        values: vec![n; 40],
                    })
                    .collect(),
            })
        };
        let current = snapshot(Utc.with_ymd_and_hms(2026, 12, 21, 20, 50, 0).unwrap());
        let press =
            |state: &mut State, label| click_on(&ctx, state, label, PATH, &[], Some(&current));
        press(&mut state, "New raytrace slice");
        let draft = &mut state.editor.as_mut().unwrap().options;
        draft.power_w = 25.;
        draft.step_deg = 3.;
        press(&mut state, "Homing solver");
        let home = press(&mut state, "Run raytrace").unwrap();
        assert!(home.options.is_homing());
        assert_eq!(home.options.search_step_deg, 1.);
        assert_eq!(home.options.power_w, 25.);
        assert_eq!(home.options.soil, SoilSource::Combined);
        assert!(matches!(&home.input, Input::WamIpe(d) if Arc::ptr_eq(d, &current)));
        press(&mut state, "Ray fan");
        press(&mut state, "Great-circle only");
        press(&mut state, "Either");
        let fan = press(&mut state, "Run raytrace").unwrap();
        assert!(!fan.options.is_homing());
        assert!(fan.options.volume());
        assert_eq!(fan.options.step_deg, 3.);
        assert_eq!(fan.options.fan_azimuths.half_deg, 5.);
        assert_eq!(fan.options.fan_azimuths.step_deg, 1.);
        assert_eq!(fan.options.power_w, 25.);
        // An unavailable feed must not become some other model silently.
        assert!(click_on(&ctx, &mut state, "Run raytrace", PATH, &[], None).is_none());
        let next = snapshot(current.valid + chrono::Duration::minutes(10));
        let rerun = click_on(&ctx, &mut state, "Run raytrace", PATH, &[], Some(&next)).unwrap();
        assert!(matches!(&rerun.input, Input::WamIpe(d) if Arc::ptr_eq(d, &next)));
        assert!(matches!(&fan.input, Input::WamIpe(d) if Arc::ptr_eq(d, &current)));

        // The worker can finish the earlier request entirely offline.
        state.start(
            fan,
            Drivers::quiet(current.valid),
            Env::embedded(current.valid),
            Ground::test_land_sea(),
            Sites::default(),
        );
        finish_job(&mut state, &ctx);
        assert!(state.error.is_none(), "{:?}", state.error);
        let layer = state.visible(PATH)[0];
        assert!(layer.details.contains("2026-12-21 20:50 UTC"));
        assert!(layer.details.contains("WAM-IPE ipe10 · wrs 12z"));
        assert!(layer.details.contains("ECMWF unavailable"));
        assert!(layer.details.contains("3D · Either"));
        assert!(crate::slice::cross_track_extent(&state.visible(PATH)).is_some());
        let other = Section {
            az_deg: PATH.az_deg + 1.,
            ..PATH
        };
        assert!(crate::slice::cross_track_extent(&state.visible(other)).is_none());
        assert!(layer
            .rays
            .iter()
            .any(|r| r.label.contains("peak cross-track")));
        press(&mut state, "Edit");
        let edited = press(&mut state, "Run again").unwrap();
        assert_eq!(edited.options.off_gc.policy, PathPolicy::Automatic);
        let id = state.visible(PATH)[0].id;
        state.set_enabled(id, false);
        assert!(crate::slice::cross_track_extent(&state.visible(PATH)).is_none());
    }

    fn finish_job(state: &mut State, ctx: &Context) {
        let until = Instant::now() + Duration::from_secs(30);
        while state.job.is_some() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
            state.poll(ctx);
        }
    }

    #[test]
    fn run_toggle_edit_cancel_and_remove_a_layer() {
        let mut state = State::default();
        let ctx = Context::default();
        let drivers = Drivers::quiet(Utc.with_ymd_and_hms(2026, 12, 21, 16, 0, 0).unwrap());
        let env = Env::embedded(drivers.time);
        let ground = Ground::test_land_sea();
        let start = |state: &mut State, req| {
            state.start(
                req,
                drivers.clone(),
                env.clone(),
                ground.clone(),
                Sites::default(),
            );
        };
        click(&ctx, &mut state, "New raytrace slice");
        let request = click(&ctx, &mut state, "Run raytrace").unwrap();
        assert!(matches!(&request.input, Input::Config(c) if c.id == "test"));
        start(&mut state, request);
        finish_job(&mut state, &ctx);
        assert!(state.error.is_none(), "{:?}", state.error);
        let layer = state.visible(PATH)[0];
        assert!(layer.details.contains("Saved (NeQuick 2)"));
        assert!(layer.details.contains("Ray fan · 100 W"));
        assert!(layer.peak_km > 100. && !layer.rays.is_empty());
        let name = layer.name.clone();
        let original_rays = layer.rays.as_ptr();
        click(&ctx, &mut state, "Layer");
        click(&ctx, &mut state, "Signal strength");
        assert_eq!(state.color_by, ColorBy::Signal);
        assert!(state.job.is_none());
        assert_eq!(state.visible(PATH)[0].rays.as_ptr(), original_rays);
        assert!(state
            .visible(Section {
                az_deg: 270.,
                ..PATH
            })
            .is_empty());
        let id = state.layers(PATH).next().unwrap().0.id;
        state.set_enabled(id, false);
        assert!(state.visible(PATH).is_empty());
        assert!(!state.layers(PATH).next().unwrap().0.enabled);
        state.set_enabled(id, true);
        assert_eq!(state.visible(PATH).len(), 1);

        click(&ctx, &mut state, "Edit");
        state.editor.as_mut().unwrap().options.mhz = 10.;
        let request = click(&ctx, &mut state, "Run again").unwrap();
        start(&mut state, request);
        click(&ctx, &mut state, "Cancel");
        finish_job(&mut state, &ctx);
        assert_eq!(state.visible(PATH)[0].name, name);

        let request = click(&ctx, &mut state, "Run again").unwrap();
        start(&mut state, request);
        finish_job(&mut state, &ctx);
        assert_eq!(state.runs.len(), 1);
        assert_eq!(state.runs[0].options.mhz, 10.);
        assert_eq!(state.color_by, ColorBy::Signal);
        click(&ctx, &mut state, "Signal strength");
        click(&ctx, &mut state, "Layer");
        assert_eq!(state.color_by, ColorBy::Layer);
        click(&ctx, &mut state, "×");
        assert!(state.runs.is_empty());
    }
}
