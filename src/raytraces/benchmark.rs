//! Library benchmarks drive the interactive map and slice editors in an isolated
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
    map, ranges, Drivers, Env, Ground, IonoConfig, Method, Options, PathPolicy, RunMode, Section,
    SoilSource,
};
use crate::antenna::store::AntennaStore;
use crate::geo::{self, LatLon, EARTH_RADIUS_KM};
use crate::locations::{LocationStore, SavedLocation};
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
            interval: 1.,
            search: 1.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::raytraces) struct Plan {
    name: String,
    pub(super) model: String,
    stations: [String; 2],
    placements: [Option<String>; 2],
    /// None means use the current time when saving a new draft.
    utc: Option<String>,
    pub(super) terrain: bool,
    /// In Method::ALL order. Older plans and reports always ran every method.
    #[serde(default = "all_methods")]
    methods: [bool; Method::ALL.len()],
    #[serde(flatten, deserialize_with = "config::read_tests")]
    tests: Tests,
}

fn all_methods() -> [bool; Method::ALL.len()] {
    [true; Method::ALL.len()]
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            name: "New benchmark".into(),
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
    config: &'a IonoConfig,
    sites: [&'a SavedLocation; 2],
    time: DateTime<Utc>,
}

#[derive(Clone, Copy, Debug)]
struct Task {
    method: Method,
    kind: Kind,
}

fn utc_input(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%d %H:%M:%S").to_string()
}

impl Plan {
    fn tasks(&self) -> Vec<Task> {
        self.tests
            .enabled()
            .flat_map(|kind| {
                self.methods_for(kind)
                    .map(move |method| Task { method, kind })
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

    fn resolve<'a>(
        &self,
        locations: &'a LocationStore,
        configs: &'a [IonoConfig],
    ) -> Result<Selection<'a>, String> {
        if self.name.trim().is_empty() {
            return Err("Name the benchmark.".into());
        }
        self.validate_tests()?;
        let config = configs
            .iter()
            .find(|c| c.id == self.model && super::medium::supports(c))
            .ok_or("Choose a saved model with an available electron density profile.")?;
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
        let sites = [get(0, "A")?, get(1, "B")?];
        let d = geo::angular_distance(sites[0].center, sites[1].center);
        if !d.is_finite() || d.min(std::f64::consts::PI - d) * EARTH_RADIUS_KM < 0.0001 {
            return Err("Choose distinct stations with a unique bearing.".into());
        }
        let time = if let Some(epoch) = config.snapshot_time() {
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

#[derive(Default)]
pub struct Page {
    book: Book,
    loaded: bool,
    selected: Option<usize>,
    draft: Option<Plan>,
    viewing: Option<usize>,
    editing: Kind,
    viewer: output::Viewer,
    notice: Option<String>,
    session: Option<Box<Session>>,
    activity: Option<crate::job_log::Job>,
}

impl Page {
    pub fn active(&self) -> bool {
        self.session.is_some()
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
    ) -> bool {
        if !self.loaded {
            self.loaded = true;
            self.book = Book::load(locations.dir());
        }
        self.form(ui, locations, configs, antennas)
    }

    pub fn start(
        &mut self,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
        drivers: impl FnOnce(&IonoConfig, DateTime<Utc>) -> Drivers,
        environment: impl FnOnce(&Drivers) -> Env,
        ground: Ground,
        voa: Arc<crate::voacap::Voacap>,
        busy: bool,
    ) {
        if busy || self.active() {
            self.notice =
                Some("Finish or cancel the current raytrace before starting a benchmark.".into());
            return;
        }
        let Some(plan) = self.draft.clone() else {
            return;
        };
        let activity = crate::job_log::Job::start(format!("Raytrace benchmark · {}", plan.name));
        match Session::new(
            plan,
            locations,
            configs,
            antennas,
            drivers,
            environment,
            ground,
            voa,
        ) {
            Ok(s) => {
                self.viewing = None;
                self.notice = None;
                self.activity = Some(activity);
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
                self.viewer = Default::default();
                self.viewing = Some(self.book.history.len());
                let cancelled = s.record.cancelled;
                let failure = s.record.steps.iter().find(|step| step.failed)
                    .map(|step| format!("{} · {} · {}", step.method, step.result, step.details));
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
