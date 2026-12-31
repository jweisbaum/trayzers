//! Benchmarks use the same editor and requests as the menu in an isolated
//! workspace. Each method gets a fresh worker and the same frozen inputs.
mod config;
mod form;
mod output;
use config::{Kind, Tests};
mod history;
mod profile;
mod session;
#[cfg(test)]
mod tests;

use super::{
    map, ranges, Drivers, Env, Ground, Input, IonoConfig, Method, Options, PathPolicy, RunMode,
    Section, SoilSource,
};
use crate::antenna::store::AntennaStore;
use crate::geo::{self, LatLon, EARTH_RADIUS_KM};
use crate::locations::{LocationStore, SavedLocation};
use crate::wamipe::Density;
use chrono::{DateTime, NaiveDateTime, Utc};
use egui::Ui;
pub(super) use history::Step;
use history::{Book, Record};
pub(super) use profile::{Phase, Profile};
use serde::{Deserialize, Serialize};
use session::Session;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Route {
    GreatCircle,
    OffCircle,
    Either,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Launch {
    mhz: f64,
    watts: f64,
    hops: usize,
    start: f64,
    end: f64,
    interval: f64,
    search: f64,
}

impl Launch {
    pub(super) fn options(&self, method: Method, model: &str, terrain: bool) -> Options {
        Options {
            method,
            mhz: self.mhz,
            power_w: self.watts,
            max_hops: self.hops,
            min_deg: self.start,
            max_deg: self.end,
            step_deg: self.interval,
            search_step_deg: self.search,
            source_id: Some(model.to_owned()),
            soil: SoilSource::LandSea,
            terrain,
            ..Options::default()
        }
    }
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            mhz: 14.,
            watts: 100.,
            hops: 6,
            start: 1.,
            end: 90.,
            interval: super::DEFAULT_ANGLE_STEP_DEG,
            search: super::DEFAULT_ANGLE_STEP_DEG,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::raytraces) struct Plan {
    name: String,
    #[serde(default)]
    trace: Option<map::Draft>,
    // Only read when reopening plans from the old five-test editor.
    #[serde(default)]
    pub(super) model: String,
    stations: [String; 2],
    placements: [Option<String>; 2],
    /// None means use the current time when saving a new draft.
    utc: Option<String>,
    #[serde(default = "terrain_default")]
    pub(super) terrain: bool,
    /// In Method::ALL order. Older plans and reports always ran every method.
    #[serde(default = "all_methods")]
    methods: [bool; Method::ALL.len()],
    #[serde(flatten, deserialize_with = "config::read_tests")]
    tests: Tests,
}

fn terrain_default() -> bool {
    true
}

fn all_methods() -> [bool; Method::ALL.len()] {
    [true; Method::ALL.len()]
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            name: "New benchmark".into(),
            trace: None,
            model: String::new(),
            stations: Default::default(),
            placements: Default::default(),
            utc: None,
            terrain: true,
            methods: all_methods(),
            tests: Tests::default(),
        }
    }
}

struct Selection<'a> {
    config: Option<&'a IonoConfig>,
    sites: [&'a SavedLocation; 2],
    time: DateTime<Utc>,
}

#[derive(Clone, Copy, Debug)]
struct Task {
    method: Method,
    kind: Kind,
    long: bool,
}

fn utc_input(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%d %H:%M:%S").to_string()
}

impl Plan {
    fn tasks(&self) -> Vec<Task> {
        if let Some(trace) = &self.trace {
            let o = &trace.settings.options;
            let kind = if trace.map() {
                if o.plan.multiple() {
                    Kind::Sweep
                } else {
                    Kind::Single
                }
            } else {
                match o.mode() {
                    RunMode::Fan => Kind::Fan,
                    RunMode::Homing => Kind::Homing,
                    RunMode::Ranges => Kind::Ranges,
                }
            };
            return trace
                .paths()
                .iter()
                .flat_map(|&long| {
                    o.methods()
                        .iter()
                        .map(move |&method| Task { method, kind, long })
                })
                .collect();
        }
        self.tests
            .enabled()
            .flat_map(|kind| {
                self.methods_for(kind).map(move |method| Task {
                    method,
                    kind,
                    long: kind.mode().is_some_and(|m| self.tests.slice(m).long),
                })
            })
            .collect()
    }

    pub(super) fn coverage(&self, sweep: bool) -> (&config::Coverage, Option<&ranges::Settings>) {
        (self.tests.map(sweep), sweep.then_some(&self.tests.sweep))
    }

    fn section(&self, [a, b]: [LatLon; 2], kind: Kind) -> Section {
        let long = kind.mode().is_some_and(|mode| self.tests.slice(mode).long);
        let angle = geo::angular_distance(a, b);
        let az = geo::bearing(a, b);
        Section {
            center: a,
            az_deg: if long {
                (az + 180.).rem_euclid(360.)
            } else {
                az
            },
            max_km: if long {
                std::f64::consts::TAU - angle
            } else {
                angle
            } * EARTH_RADIUS_KM,
        }
    }

    fn options(&self, method: Method, mode: RunMode) -> Options {
        let slice = self.tests.slice(mode);
        let mut o = slice.launch.options(method, &self.model, self.terrain);
        o.mode = mode;
        if mode != RunMode::Fan {
            o.search_min_deg = slice.launch.start;
            o.search_max_deg = slice.launch.end;
        }
        o.ranges = self.tests.ranges.clone();
        o.off_gc.policy = slice.route.policy();
        o.off_gc.threshold_km = slice.threshold_km;
        o.miss_km = slice.miss_km;
        o
    }

    fn context<'a>(
        &self,
        locations: &LocationStore,
        configs: &'a [IonoConfig],
        wam: Option<&'a Arc<Density>>,
    ) -> map::SetupContext<'a> {
        let [a, b] = self.stations.each_ref().map(|id| locations.find_id(id));
        let center = a.map_or(LatLon::new(0., 0.), |i| locations.items()[i].center);
        let other = b.map_or(center, |i| locations.items()[i].center);
        let section = self.section([center, other], Kind::Single);
        map::SetupContext {
            section,
            target: a.is_some() && b.is_some() && section.max_km > 0.0001,
            tx_is_a: true,
            configs,
            wam,
            terrain: a.is_some_and(|i| locations.items()[i].terrain_file.is_some()),
        }
    }

    fn model_id(&self) -> Option<&str> {
        match &self.trace {
            Some(t) => t.settings.options.source_id.as_deref(),
            None => Some(&self.model),
        }
    }

    #[cfg(test)]
    fn resolve<'a>(
        &self,
        locations: &'a LocationStore,
        configs: &'a [IonoConfig],
    ) -> Result<Selection<'a>, String> {
        self.resolve_with(locations, configs, None)
    }

    fn resolve_with<'a>(
        &self,
        locations: &'a LocationStore,
        configs: &'a [IonoConfig],
        wam: Option<&Arc<Density>>,
    ) -> Result<Selection<'a>, String> {
        if self.name.trim().is_empty() {
            return Err("Name the benchmark.".into());
        }
        if let Some(trace) = &self.trace {
            trace.validate(&self.context(locations, configs, wam))?;
        } else {
            self.validate_tests()?;
        }
        let config = self
            .model_id()
            .map(|id| {
                configs
                    .iter()
                    .find(|c| c.id == id && super::medium::supports(c))
                    .ok_or("Choose a saved model with an available electron density profile.")
            })
            .transpose()?;
        let get = |i: usize, label: &str| {
            let loc = locations
                .items()
                .iter()
                .find(|l| l.id == self.stations[i])
                .ok_or_else(|| format!("Choose station {label}."))?;
            if self.placements[i]
                .as_ref()
                .is_some_and(|id| loc.placement(id).is_none())
            {
                return Err(format!("Choose an available antenna for station {label}."));
            }
            Ok(loc)
        };
        let a = get(0, "A")?;
        let map = self.trace.as_ref().is_some_and(map::Draft::map);
        // The map worker only consumes station A. Keep a fixed-size pair for
        // the shared resource builder, without requiring a second location.
        let sites = [a, if map { a } else { get(1, "B")? }];
        let d = geo::angular_distance(sites[0].center, sites[1].center);
        if !map && (!d.is_finite() || d.min(std::f64::consts::PI - d) * EARTH_RADIUS_KM < 0.0001) {
            return Err("Choose distinct stations with a unique bearing.".into());
        }
        let time = if config.is_none() {
            wam.ok_or("WAM-IPE density is unavailable.")?.valid
        } else if let Some(epoch) = config.and_then(IonoConfig::snapshot_time) {
            epoch
        } else if let Some(utc) = &self.utc {
            NaiveDateTime::parse_from_str(utc.trim(), "%Y-%m-%d %H:%M:%S")
                .or_else(|_| NaiveDateTime::parse_from_str(utc.trim(), "%Y-%m-%d %H:%M"))
                .map_err(|_| "Enter a valid UTC date and time, e.g. 2026-12-23 13:00.")?
                .and_utc()
        } else {
            Utc::now()
        };
        Ok(Selection {
            config,
            sites,
            time,
        })
    }
}

pub type StationDefaults<'a> = [Option<(&'a str, Option<&'a str>)>; 2];

#[derive(Default)]
enum View {
    #[default]
    Home,
    Editor {
        index: Option<usize>,
        plan: Box<Plan>,
    },
    Results {
        index: usize,
        viewer: output::Viewer,
    },
}

const BUSY: &str = "Finish or cancel the current raytrace before starting a benchmark.";

#[derive(Default)]
pub struct Page {
    pub open: bool,
    book: Book,
    loaded: bool,
    view: View,
    confirm_delete: bool,
    notice: Option<String>,
    session: Option<Box<Session>>,
    activity: Option<crate::job_log::Job>,
    priority: Option<crate::priority::Trace>,
}

impl Page {
    pub fn new(open: bool) -> Self {
        Self {
            open,
            ..Default::default()
        }
    }

    pub fn toggle(&mut self) {
        if !self.active() {
            self.open = !self.open;
            self.confirm_delete = false;
            self.view = View::Home;
            self.notice = None;
        }
    }

    pub fn active(&self) -> bool {
        self.session.is_some()
    }

    pub fn start(
        &mut self,
        index: usize,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
        wam: Option<&Arc<Density>>,
        drivers: impl FnOnce(&Input, DateTime<Utc>) -> Drivers,
        environment: impl FnOnce(&Drivers) -> Env,
        ground: Ground,
        voa: Arc<crate::voacap::Voacap>,
        busy: bool,
    ) {
        if self.active() {
            return;
        }
        if busy {
            self.notice = Some(BUSY.into());
            return;
        }
        let Some(plan) = self.book.plans.get(index).cloned() else {
            return;
        };
        // Hold through setup, every worker, archiving and cancellation.
        let priority = crate::priority::trace();
        let activity = crate::job_log::Job::start(format!("Raytrace benchmark · {}", plan.name));
        match Session::new(
            plan,
            locations,
            configs,
            antennas,
            wam,
            drivers,
            environment,
            ground,
            voa,
        ) {
            Ok(s) => {
                self.view = View::Home;
                self.notice = None;
                self.activity = Some(activity);
                self.priority = Some(priority);
                self.session = Some(Box::new(s));
            }
            Err(err) => {
                activity.fail(&err);
                self.notice = Some(err);
            }
        }
    }

    pub fn running_ui(&mut self, ui: &mut Ui) {
        if let Some(s) = &mut self.session {
            let before = s.record.steps.len();
            let finished = s.show(ui);
            if s.record.steps.len() != before {
                self.book.archive(s.record.steps.last_mut().unwrap());
            }
            if finished {
                let s = self.session.take().unwrap();
                let cancelled = s.record.cancelled;
                let failure =
                    s.record.steps.iter().find(|step| step.failed).map(|step| {
                        format!("{} · {} · {}", step.method, step.result, step.details)
                    });
                self.book.history.push(s.record);
                self.notice = self.book.save().err();
                if let Some(activity) = self.activity.take() {
                    if cancelled {
                        activity.cancel();
                    } else if let Some(err) = failure.as_ref().or(self.notice.as_ref()) {
                        activity.fail(err);
                    } else {
                        activity.succeed();
                    }
                }
                self.priority = None;
                ui.ctx().request_repaint();
            } else if s.record.steps.len() != before {
                // Include completed steps on disk between methods. An interrupted
                // run can be inspected after restart, without duplicate rows.
                self.book.history.push(s.record.clone());
                self.notice = self.book.save().err();
                self.book.history.pop();
            }
            if let Some(err) = &self.notice {
                ui.colored_label(ui.visuals().warn_fg_color, err);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
}
