//! Live verification against same-slot WSPR reports. The solver receives only
//! physical endpoints and carriers. Observations enter after the coverage calculation.
mod data;
mod fan;
mod filters;
mod history;
mod page;
mod results_map;
use filters::LinkFilters;
pub use filters::LocationSources;

use super::{medium, python, ui::method_name, Drivers, Env, Ground, Input, Profile, SoilSource};
use crate::job_log::Job;
use chrono::{DateTime, Utc};
use data::{Data, Selection, ALL, BANDS};
use hf_raytracers::{
    Control, FrequencyBatch, Geometry, Medium, Method, Search, Service, Settings, Station,
};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    mpsc, Arc, Mutex,
};
use std::time::{Duration, Instant};

const HOPS: usize = 3;
const MISS_KM: f64 = 10.;
const STEP_KM: f64 = 40.;

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(into = "u8", from = "u8")]
struct Prediction {
    reached: bool,
    limited: bool,
}
// A run can contain millions of predictions. Keep one flag byte per
// route per model/algorithm instead of serializing two named booleans.
impl From<Prediction> for u8 {
    fn from(p: Prediction) -> Self {
        u8::from(p.reached) | (u8::from(p.limited) << 1)
    }
}
impl From<u8> for Prediction {
    fn from(flags: u8) -> Self {
        Self {
            reached: flags & 1 != 0,
            limited: flags & 2 != 0,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Score {
    tp: usize,
    tn: usize,
    fp: usize,
    missed: usize,
    limited: usize,
}
impl Score {
    fn add(&mut self, heard: bool, p: Prediction) {
        match (heard, p.reached) {
            (true, true) => self.tp += 1,
            (true, false) => self.missed += 1,
            (false, true) => self.fp += 1,
            (false, false) => self.tn += 1,
        }
        self.limited += usize::from(p.limited);
    }
    fn correct(self) -> usize {
        self.tp + self.tn
    }
    fn count(self) -> usize {
        self.correct() + self.fp + self.missed
    }
    fn accuracy(self) -> f64 {
        100. * self.correct() as f64 / self.count().max(1) as f64
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct ResultRow {
    name: String,
    model: usize,
    #[serde(skip)]
    receivers: Arc<results_map::Breakdown>,
    #[serde(skip)]
    scores: [Score; ALL + 1],
    predictions: Arc<[Prediction]>,
    elapsed: Duration,
}
impl ResultRow {
    fn new(
        name: String,
        model: usize,
        data: &Data,
        predictions: impl Into<Arc<[Prediction]>>,
        elapsed: Duration,
    ) -> Self {
        let predictions = predictions.into();
        let mut scores = [Score::default(); ALL + 1];
        let mut receivers = results_map::Breakdown::default();
        for row in &data.rows {
            let p = predictions[row.route];
            receivers.record(row, data.routes[row.route].to, p);
            scores[row.band].add(row.heard, p);
            scores[ALL].add(row.heard, p);
        }
        Self {
            name,
            model,
            receivers: Arc::new(receivers),
            scores,
            predictions,
            elapsed,
        }
    }
}

struct Batch {
    tx: Station,
    hz: u32,
    routes: Vec<usize>,
}

fn batches(data: &Data) -> Vec<Batch> {
    let mut jobs = Vec::new();
    let mut scheduled = vec![false; data.routes.len()];
    // Rows are in transmission order, then bearing order. Identical listener
    // sets and co-located calls can share routes, but still score separately.
    for rows in data
        .rows
        .chunk_by(|a, b| (a.band, a.slot, a.tx) == (b.band, b.slot, b.tx))
    {
        let routes: Vec<_> = rows
            .iter()
            .map(|r| r.route)
            .filter(|&id| !std::mem::replace(&mut scheduled[id], true))
            .collect();
        if let Some(&id) = routes.first() {
            let r = &data.routes[id];
            jobs.push(Batch {
                tx: Station::at(r.from.geo()),
                hz: r.hz,
                routes,
            });
        }
    }
    jobs.sort_by_key(|b| std::cmp::Reverse(b.routes.len()));
    jobs
}

fn predict(
    field: &dyn Medium,
    method: Method,
    geometry: Geometry,
    profile: &Profile,
    data: &Data,
    jobs: &[Batch],
    ctl: &Control,
    done: &AtomicUsize,
) -> Result<Vec<Prediction>, String> {
    let sweep = FrequencyBatch::new(field, profile.backend);
    let mut predictions = vec![Prediction::default(); data.routes.len()];
    let search = Search {
        step_deg: super::DEFAULT_ANGLE_STEP_DEG,
        max_seeds: 16,
        miss_km: MISS_KM,
        long_path: false,
        ..Default::default()
    };
    // No display samples or link budgets. The same endpoint solver and
    // diffraction criteria as the map apply, irrespective of the reports.
    let settings = |b: &Batch| Settings {
        method,
        geometry,
        mhz: b.hz as f64 / 1e6,
        max_hops: HOPS,
        paths: false,
        step_km: STEP_KM,
        tolerance: 1e-4,
        max_legs: 48,
        branch_floor: 1e-6,
        ..Default::default()
    };
    let targets = |b: &Batch| {
        b.routes
            .iter()
            .map(|&id| data.routes[id].to.geo())
            .collect::<Vec<_>>()
    };
    let mut wave = rayon::current_num_threads().clamp(4, 16) * 4;
    // At most one radial per distinct listener, even on the busiest band.
    if super::uses_fan(method) {
        let max_radials = jobs.first().map_or(1, |b| b.routes.len());
        wave = wave.min((4096 / max_radials).max(1));
    }
    for group in jobs.chunks(wave) {
        if ctl.cancelled() {
            return Err("Cancelled".into());
        }
        let results = if super::uses_fan(method) && geometry == Geometry::Sweep {
            let engines = group
                .iter()
                .map(|b| sweep.engine(settings(b)).map_err(|e| e.to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let stations = group
                .iter()
                .zip(&engines)
                .map(|(b, e)| (e, &b.tx, targets(b)))
                .collect::<Vec<_>>();
            let rows = fan::sweeps(&sweep, &stations, ctl)?;
            done.fetch_add(rows.iter().map(Vec::len).sum(), Relaxed);
            rows
        } else {
            sweep
                .map(group, |shared, b| -> Result<Vec<Prediction>, String> {
                    if ctl.cancelled() {
                        return Err("Cancelled".into());
                    }
                    let engine = shared.engine(settings(b)).map_err(|e| e.to_string())?;
                    let targets = targets(b);
                    let rows = if super::uses_fan(method) {
                        fan::external(&engine, &b.tx, &targets, ctl)?
                    } else if method == Method::J {
                        let stations: Vec<_> = targets.into_iter().map(Station::at).collect();
                        engine
                            .diffraction_arc_batch(
                                &b.tx,
                                &stations,
                                &Service::default(),
                                1.,
                                search,
                                ctl,
                            )
                            .map_err(|e| e.to_string())?
                            .into_iter()
                            .map(|(folds, limited)| Prediction {
                                reached: !folds.is_empty(),
                                limited,
                            })
                            .collect()
                    } else {
                        engine
                            .connect_arc_batch(&b.tx, &targets, search, ctl)
                            .map_err(|e| e.to_string())?
                            .into_iter()
                            .map(|paths| Prediction {
                                reached: !paths.paths.is_empty(),
                                limited: paths.limited,
                            })
                            .collect()
                    };
                    done.fetch_add(b.routes.len(), Relaxed);
                    Ok(rows)
                })
                .into_iter()
                .collect::<Result<Vec<_>, _>>()?
        };
        for (batch, rows) in group.iter().zip(results) {
            if rows.len() != batch.routes.len() {
                return Err("Incomplete raytrace batch.".into());
            }
            for (&id, p) in batch.routes.iter().zip(rows) {
                predictions[id] = p;
            }
        }
        if ctl.cancelled() {
            return Err("Cancelled".into());
        }
    }
    Ok(predictions)
}

enum Event {
    Loaded(Arc<Data>),
    Preparing(String),
    Tracing(String),
    Ranked(ResultRow),
    Failure(String),
}
pub struct Scenario {
    pub input: Input,
    pub drivers: Drivers,
    pub env: Env,
}
impl Scenario {
    fn label(&self) -> String {
        match &self.input {
            Input::Config(c) if c.id == format!("default-{}", c.model.key()) => c.name.clone(),
            Input::Config(c) => crate::ionomodel::config_label(c),
            Input::WamIpe(_) => "WAM-IPE".into(),
        }
    }
}

struct Request {
    filters: LinkFilters,
    window: std::ops::Range<i64>,
    scenarios: Vec<Scenario>,
    ground: Ground,
    bands: Selection,
    methods: Vec<Method>,
    profile: Profile,
}

impl Request {
    #[cfg(test)]
    fn run(
        self,
        ctl: &Control,
        done: &AtomicUsize,
        events: &mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let data = Arc::new(data::fetch(
            self.bands,
            self.window.clone(),
            &self.filters,
            ctl,
        )?);
        self.run_loaded(data, ctl, done, events)
    }

    fn run_loaded(
        &self,
        data: Arc<Data>,
        ctl: &Control,
        done: &AtomicUsize,
        events: &mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let _ = events.send(Event::Loaded(data.clone()));
        if data.rows.is_empty() || ctl.cancelled() {
            return Ok(());
        }
        let jobs = batches(&data);
        let mut failed = 0;
        // One observation set and one batch plan for the whole comparison.
        // Retain one density volume at a time, shared by all its raytracers.
        for (model, scenario) in self.scenarios.iter().enumerate() {
            if ctl.cancelled() {
                break;
            }
            let label = scenario.label();
            let _ = events.send(Event::Preparing(label.clone()));
            let preparation = Job::start(format!("Live Verify · {label} · density"));
            let field = medium::prepare_map(
                &scenario.input,
                &scenario.drivers,
                &scenario.env,
                self.ground.clone(),
                SoilSource::LandSea,
                2,
                ctl,
            );
            preparation.complete(&field, ctl.cancelled());
            if ctl.cancelled() {
                break;
            }
            let mut field = match field {
                Ok(field) => field,
                Err(e) => {
                    failed += self.methods.len();
                    done.store(
                        (model + 1) * self.methods.len() * data.routes.len(),
                        Relaxed,
                    );
                    let _ = events.send(Event::Failure(format!("{label} · {e}")));
                    continue;
                }
            };
            for (offset, &method) in self.methods.iter().enumerate() {
                let index = model * self.methods.len() + offset;
                if ctl.cancelled() {
                    break;
                }
                let name = method_name(method);
                let _ = events.send(Event::Tracing(format!("{label} · {name}")));
                let start = Instant::now();
                let job = Job::start(format!("Live Verify · {label} · {name}"));
                let result = (|| {
                    let geometry = python::verification_geometry(method);
                    field.python = python::Session::start(
                        method,
                        geometry,
                        &field,
                        &self.profile,
                        ctl,
                        scenario.drivers.time.timestamp(),
                        HOPS,
                    )?;
                    let out = predict(
                        &field,
                        method,
                        geometry,
                        &self.profile,
                        &data,
                        &jobs,
                        ctl,
                        done,
                    );
                    if let Some(worker) = field.python.take() {
                        worker.check()?;
                    }
                    out
                })();
                job.complete(&result, ctl.cancelled());
                if ctl.cancelled() {
                    break;
                }
                done.store((index + 1) * data.routes.len(), Relaxed);
                let _ = events.send(match result {
                    Ok(p) => Event::Ranked(ResultRow::new(name, model, &data, p, start.elapsed())),
                    Err(e) => {
                        failed += 1;
                        Event::Failure(format!("{label} · {name} · {e}"))
                    }
                });
            }
        }
        if failed > 0 {
            return Err(format!(
                "{failed} model and raytracer combination(s) failed. Only completed results are ranked."
            ));
        }
        Ok(())
    }
}

struct Active {
    started: Instant,
    ctl: Control,
    attempt: Arc<Mutex<Control>>,
    done: Arc<AtomicUsize>,
    total: usize,
    events: mpsc::Receiver<Event>,
    worker: Option<std::thread::JoinHandle<Result<(), String>>>,
}
impl Drop for Active {
    fn drop(&mut self) {
        self.ctl.cancel();
        self.attempt.lock().unwrap().cancel();
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct RunInfo {
    started_ms: i64,
    description: String,
    models: Vec<(String, String)>,
    methods: Vec<String>,
    bands: Selection,
    slots: u8,
    stage: String,
    elapsed: Duration,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Report {
    #[serde(skip)]
    info: RunInfo,
    data: Option<Arc<Data>>,
    ranked: Vec<ResultRow>,
    errors: Vec<String>,
}

struct Filtered {
    filters: LinkFilters,
    data: Data,
    ranked: Vec<ResultRow>,
}

pub struct Page {
    filters: filters::Editor,
    result_filters: filters::Editor,
    filtered: Option<Filtered>,
    pub open: bool,
    methods: [bool; Method::ALL.len()],
    external: Vec<u64>,
    bands: Selection,
    slots: u8,
    models: std::collections::HashSet<String>,
    model_filter: Option<usize>,
    algorithm_filter: Option<String>,
    map: results_map::ReceiverMap,
    active: Option<Active>,
    report: Report,
    history: history::History,
    loading: Option<std::thread::JoinHandle<Result<Report, String>>>,
    band: usize,
    selected: usize,
    search: String,
    comparison: usize,
    visible: Vec<usize>,
    setup: bool,
    refresh: bool,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            open: false,
            filters: Default::default(),
            result_filters: Default::default(),
            filtered: None,
            methods: Method::ALL.map(|m| m == super::DEFAULT_METHOD),
            external: Vec::new(),
            bands: BANDS.map(|(id, _)| id == 14),
            slots: data::MAX_SLOTS,
            models: ["default-iri-2026".into()].into(),
            model_filter: None,
            algorithm_filter: None,
            map: Default::default(),
            active: None,
            report: Report::default(),
            history: Default::default(),
            loading: None,
            band: ALL,
            selected: 0,
            search: String::new(),
            comparison: 0,
            visible: vec![],
            setup: true,
            refresh: true,
        }
    }
}

impl Page {
    pub fn start(&mut self, scenarios: Vec<Scenario>, ground: Ground, now: DateTime<Utc>) {
        if self.active.is_some() || scenarios.is_empty() {
            return;
        }
        let Some(filters) = self.filters.resolve() else {
            return;
        };
        let mut methods = self.chosen();
        // Keep the expensive point-to-point solvers from delaying fan results.
        methods.sort_by_key(|m| !super::uses_fan(*m));
        let total = methods.len() * scenarios.len();
        if total == 0 {
            return;
        }
        let models = scenarios
            .iter()
            .map(|s| {
                (
                    s.label(),
                    s.drivers.time.format("%Y-%m-%d %H:%M").to_string(),
                )
            })
            .collect();
        let info = RunInfo {
            started_ms: now.timestamp_millis(),
            description: filters.summary(),
            models,
            methods: methods.iter().copied().map(method_name).collect(),
            bands: self.bands,
            slots: self.slots,
            stage: "Loading WSPR reports…".into(),
            ..Default::default()
        };
        let request = Request {
            filters,
            window: data::window(now.timestamp(), self.slots),
            scenarios,
            ground,
            bands: self.bands,
            methods,
            profile: Profile::default(),
        };
        self.enter_report(Report {
            info,
            ..Default::default()
        });
        let ctl = Control::default();
        let done = Arc::new(AtomicUsize::new(0));
        let (sender, events) = mpsc::channel();
        let (cancel, progress) = (ctl.clone(), done.clone());
        let attempt = Arc::new(Mutex::new(Control::default()));
        let current = attempt.clone();
        let worker = std::thread::Builder::new()
            .name("live-verify".into())
            .spawn(move || {
                // Keep the original WSPR window and the loaded reports on restart.
                let mut reports = None;
                crate::priority::verify(|| {
                    let control = Control::default();
                    *current.lock().unwrap() = control.clone();
                    if cancel.cancelled() { return Ok(()); }
                    let activity = Job::start("Live Verify");
                    progress.store(0, Relaxed);
                    let res = (|| {
                        if reports.is_none() {
                            reports = Some(Arc::new(data::fetch(request.bands, request.window.clone(), &request.filters, &control)?));
                        }
                        request.run_loaded(reports.as_ref().unwrap().clone(), &control, &progress, &sender)
                    })();
                    activity.complete(&res, control.cancelled() || crate::priority::tracing());
                    res
                })
            });
        match worker {
            Ok(worker) => {
                self.active = Some(Active {
                    started: Instant::now(),
                    ctl,
                    attempt,
                    done,
                    total,
                    events,
                    worker: Some(worker),
                })
            }
            Err(e) => {
                self.report.errors.push(e.to_string());
                self.finish("Failed");
            }
        }
    }

    fn enter_report(&mut self, report: Report) {
        self.report = report;
        self.result_filters = Default::default();
        self.filtered = None;
        self.band = ALL;
        self.model_filter = None;
        self.algorithm_filter = None;
        self.map = Default::default();
        self.selected = 0;
        self.comparison = 0;
        self.search.clear();
        self.visible.clear();
        self.setup = false;
        self.refresh = true;
    }

    fn back_to_setup(&mut self) {
        if self.running() {
            return;
        }
        self.loading = None;
        self.enter_report(Report::default());
        self.setup = true;
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.back_to_setup();
        }
    }

    fn finish(&mut self, status: &str) {
        self.report.info.stage = status.into();
        self.history.record(&self.report);
    }

    fn cancel(&mut self) {
        // Disconnect this run's event queue immediately. A pending WSPR
        // download can finish in the background without changing the report.
        if let Some(job) = self.active.take() {
            job.ctl.cancel();
            self.report.info.elapsed = job.started.elapsed();
            self.finish("Cancelled");
        }
    }

    fn filter_results(&mut self, filters: LinkFilters) {
        use rayon::prelude::*;
        let Some(source) = &self.report.data else {
            return;
        };
        self.filtered = if filters == LinkFilters::default() {
            None
        } else {
            let data = source.subset(&filters);
            let ranked = self
                .report
                .ranked
                .par_iter()
                .map(|row| {
                    ResultRow::new(
                        row.name.clone(),
                        row.model,
                        &data,
                        row.predictions.clone(),
                        row.elapsed,
                    )
                })
                .collect();
            Some(Filtered {
                filters,
                data,
                ranked,
            })
        };
        self.refresh = true;
        self.visible.clear();
        self.map = Default::default();
    }

    pub fn progress(&self) -> Option<f32> {
        let job = self.active.as_ref()?;
        let n = self.report.data.as_ref()?.routes.len() * job.total;
        Some(job.done.load(Relaxed) as f32 / n.max(1) as f32)
    }
    pub fn running(&self) -> bool {
        self.active.is_some()
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.history.poll(ctx);
        if let Some(loader) = &self.loading {
            if loader.is_finished() {
                let loaded = self
                    .loading
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err("Unable to read verification.".into()));
                match loaded {
                    Ok(report) => self.enter_report(report),
                    Err(e) => self.report.errors.push(e),
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
        let Some(job) = self.active.as_ref() else {
            return;
        };
        self.report.info.elapsed = job.started.elapsed();
        if crate::priority::tracing() {
            job.attempt.lock().unwrap().cancel();
        }
        let finished = job.worker.as_ref().unwrap().is_finished();
        for event in job.events.try_iter() {
            match event {
                Event::Loaded(d) => {
                    self.report.ranked.clear();
                    self.report.errors.clear();
                    self.filtered = None;
                    self.visible.clear();
                    self.refresh = true;
                    self.report.data = Some(d);
                    self.report.info.stage = "Preparing density…".into();
                }
                Event::Preparing(model) => {
                    self.report.info.stage =
                        format!("{} · {model}", crate::i18n::tr("Preparing density…"))
                }
                Event::Tracing(name) => self.report.info.stage = name,
                Event::Ranked(row) => {
                    self.refresh |= self.report.ranked.is_empty();
                    self.report.ranked.push(row);
                }
                Event::Failure(e) => self.report.errors.push(e),
            }
        }
        if finished {
            let mut job = self.active.take().unwrap();
            let cancelled = job.ctl.cancelled();
            let result = job
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Verification worker stopped unexpectedly.".into()));
            if cancelled {
                self.finish("Cancelled");
            } else if let Err(e) = result {
                self.report.errors.push(e);
                self.finish("Failed");
            } else {
                self.finish("Completed");
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }
    fn chosen(&self) -> Vec<Method> {
        Method::ALL
            .into_iter()
            .zip(self.methods)
            .filter_map(|(m, on)| on.then_some(m))
            .chain(
                python::registered()
                    .into_iter()
                    .filter(|r| self.external.contains(&r.key) && r.backend_problem(crate::compute::current().rays()).is_none())
                    .map(|r| r.method()),
            )
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_verification_selects_only_k() {
        assert_eq!(Page::default().chosen(), [Method::K]);
    }

    #[test]
    #[ignore = "requires PYTRAZERS_PYTHON with pytrazers installed"]
    fn python_live_verify_scores_listener_pairs() {
        let key = python::register_fixture();
        let mut page = Page::default();
        page.methods.fill(false);
        page.external.push(key);
        let methods = page.chosen();
        assert_eq!(methods, [Method::External(key, true)]);
        let capture = crate::wamipe::capture_fixture();
        let density = capture.profiles.unwrap().density.clone().unwrap();
        let time = density.valid;
        let request = Request {
            filters: LinkFilters::default(),
            window: data::window(720, 5),
            scenarios: vec![Scenario {
                input: Input::WamIpe(density),
                drivers: Drivers::quiet(time),
                env: Env::embedded(time),
            }],
            ground: Ground::test_land_sea(),
            bands: [true; ALL],
            methods,
            profile: Profile::default(),
        };
        let (send, recv) = mpsc::channel();
        let result = request.run_loaded(
            Arc::new(data::sample()), &Control::default(),
            &AtomicUsize::new(0), &send,
        );
        let mut ranked = 0;
        for event in recv.try_iter() {
            match event {
                Event::Ranked(row) => {
                    ranked += 1;
                    assert_eq!(row.name, "Python · Virtual");
                    assert_eq!(row.scores[ALL].count(), 5);
                }
                Event::Failure(reason) => panic!("{reason}"),
                _ => {}
            }
        }
        result.unwrap();
        assert_eq!(ranked, 1);
    }

    #[test]
    fn each_report_has_one_vote_and_nothing_is_fitted() {
        let data = data::sample();
        let mut answers = vec![Prediction::default(); data.routes.len()];
        for row in &data.rows {
            answers[row.route].reached = data.calls[row.rx] == "RX1";
        }
        let result = ResultRow::new("A".into(), 0, &data, answers, Duration::ZERO);
        assert_eq!(
            result.scores[ALL],
            Score {
                tp: 1,
                tn: 1,
                fp: 1,
                missed: 2,
                limited: 0
            }
        );
        assert_eq!(result.scores[5].accuracy(), 50.);
        assert_eq!(result.scores[ALL].accuracy(), 40.);
    }

    #[test]
    fn every_builtin_solves_the_same_station_pairs_and_respects_cancel() {
        let data = data::sample();
        let jobs = batches(&data);
        let mut profile = Profile::default();
        profile.backend = hf_raytracers::Backend::Cpu;
        let field = hf_raytracers::Chapman::default();
        let ctl = Control::default();
        for method in Method::ALL {
            let done = AtomicUsize::new(0);
            let rows = predict(
                &field,
                method,
                Geometry::Sweep,
                &profile,
                &data,
                &jobs,
                &ctl,
                &done,
            )
            .unwrap();
            assert_eq!(rows.len(), data.routes.len());
            assert_eq!(done.load(Relaxed), rows.len());
        }
        ctl.cancel();
        assert!(predict(
            &field,
            Method::C,
            Geometry::Sweep,
            &profile,
            &data,
            &jobs,
            &ctl,
            &AtomicUsize::default()
        )
        .is_err());
    }
    fn scenarios(time: DateTime<Utc>) -> Vec<Scenario> {
        use crate::ionoconfig::{IonoConfig, ModelType};
        let env = Env::embedded(time);
        [ModelType::Iri2026, ModelType::NeQuick2]
            .into_iter()
            .map(|model| Scenario {
                input: Input::Config(IonoConfig::builtin(model)),
                drivers: Drivers::quiet(time),
                env: env.clone(),
            })
            .collect()
    }

    #[test]
    fn two_models_and_two_algorithms_rank_the_same_observations() {
        let time = DateTime::from_timestamp(1798588800, 0).unwrap();
        let mut profile = Profile::default();
        profile.backend = hf_raytracers::Backend::Cpu;
        let data = Arc::new(data::sample());
        let req = Request {
            filters: LinkFilters::default(),
            window: data.start..data.end,
            scenarios: scenarios(time),
            ground: Ground::test_land_sea(),
            bands: data.selected,
            methods: vec![Method::A, Method::C],
            profile,
        };
        let (tx, rx) = mpsc::channel();
        let done = AtomicUsize::default();
        req.run_loaded(data.clone(), &Control::default(), &done, &tx)
            .unwrap();
        let mut pairs = std::collections::HashSet::new();
        let mut loaded = 0;
        for event in rx.try_iter() {
            match event {
                Event::Loaded(d) => {
                    loaded += 1;
                    assert!(Arc::ptr_eq(&data, &d));
                }
                Event::Ranked(row) => {
                    assert_eq!(row.scores[ALL].count(), data.rows.len());
                    assert_eq!(
                        row.scores[ALL].tp + row.scores[ALL].missed,
                        data.stats[ALL].heard
                    );
                    assert!(pairs.insert((row.model, row.name)));
                }
                Event::Failure(e) => panic!("{e}"),
                _ => {}
            }
        }
        assert_eq!(loaded, 1);
        assert_eq!(pairs.len(), 4);
        assert_eq!(done.load(Relaxed), 4 * data.routes.len());
    }

    #[test]
    #[ignore = "queries wspr.live and verifies a real band against IRI-2026 and NeQuick 2"]
    fn live_wspr_verify() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let now = Utc::now();
        let profile = Profile::default();
        let band = std::env::var("VERIFY_BAND")
            .ok()
            .and_then(|x| x.parse::<i16>().ok())
            .unwrap_or(5);
        let request = Request {
            filters: LinkFilters::default(),
            window: data::window(now.timestamp(), 2),
            scenarios: scenarios(now),
            ground: Ground::test_land_sea(),
            bands: BANDS.map(|(id, _)| id == band),
            methods: vec![Method::C],
            profile,
        };
        let (tx, rx) = mpsc::channel();
        let done = AtomicUsize::default();
        let start = Instant::now();
        let result = request.run(
            &Control::default().with_timeout(Duration::from_secs(120)),
            &done,
            &tx,
        );
        let mut n = 0;
        let mut ranked = 0;
        for e in rx.try_iter() {
            match e {
                Event::Loaded(d) => {
                    n = d.rows.len();
                    eprintln!("{} stations, {} transmissions, {} comparisons, {} reports, {} routes, {} invalid",d.stats[ALL].stations,d.stats[ALL].transmissions,n,d.stats[ALL].heard,d.routes.len(),d.excluded);
                }
                Event::Ranked(row) => {
                    eprintln!(
                        "model {} score {:?} in {:?}",
                        row.model, row.scores[ALL], row.elapsed
                    );
                    assert_eq!(row.scores[ALL].count(), n);
                    ranked += 1;
                }
                Event::Failure(e) => panic!("{e}"),
                _ => {}
            }
        }
        eprintln!(
            "{} routes finished in {:?}",
            done.load(Relaxed),
            start.elapsed()
        );
        result.unwrap();
        assert!(ranked == 2 && n > 0 && done.load(Relaxed) > 0);
    }
}
