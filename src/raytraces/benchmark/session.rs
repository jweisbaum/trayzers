use crate::i18n::tr;
use super::super::{Editor, Endpoint, ReceiverNoise, State};
use super::history::{duration, phase_time};
use super::*;
use crate::terrain::TerrainResult;
use serde_json::json;
use std::time::Instant;

struct Inputs {
    config: IonoConfig,
    drivers: Drivers,
    env: Env,
    ground: Ground,
    coords: [LatLon; 2],
    terrain: [Option<Arc<TerrainResult>>; 2],
    endpoints: [Endpoint; 2],
    antennas: Vec<(Endpoint, f64)>,
    noise: [ReceiverNoise; 2],
}

enum Panel {
    Map(map::State),
    Slice(State),
}

struct Active {
    panel: Panel,
    profile: Profile,
    step: Step,
    seen: bool,
    launched: Option<Instant>,
}

pub(super) struct Session {
    backend: hf_raytracers::Backend,
    pub record: Record,
    start: Instant,
    inputs: Inputs,
    tasks: Vec<Task>,
    current: Option<Active>,
}

impl Session {
    pub(super) fn new(
        plan: Plan,
        locations: &LocationStore,
        configs: &[IonoConfig],
        antennas: &AntennaStore,
        drivers: impl FnOnce(&IonoConfig, DateTime<Utc>) -> Drivers,
        environment: impl FnOnce(&Drivers) -> Env,
        ground: Ground,
        voa: Arc<crate::voacap::Voacap>,
    ) -> Result<Self, String> {
        let start = Instant::now();
        let started = Utc::now();
        let Selection {
            config,
            sites,
            time,
        } = plan.resolve(locations, configs)?;
        let drivers = config.ray_drivers(drivers(config, time));
        let coords = sites.map(|l| l.center);
        let section = plan.section(coords, Kind::Single);
        let placements = [0, 1].map(|i| {
            plan.placements[i]
                .as_ref()
                .and_then(|id| sites[i].placement(id))
                .map(|index| &sites[i].placements[index])
        });
        let capture = |i: usize, p: &crate::locations::Placement| {
            Endpoint::capture(p, antennas, sites[i].ground())
        };
        let endpoints =
            [0, 1].map(|i| placements[i].map_or_else(Endpoint::default, |p| capture(i, p)));
        let heights =
            [0, 1].map(|i| placements[i].map_or(sites[i].antenna_height_m, |p| p.height_agl_m));
        let terrain = [0, 1].map(|i| {
            if !plan.terrain {
                return None;
            }
            let t = locations.load_terrain(locations.find_id(&sites[i].id)?)?;
            if t.center != coords[i] {
                return None;
            }
            Some(Arc::new(if (t.height_agl_m - heights[i]).abs() > 1e-6 {
                t.at_height(heights[i])
            } else {
                t
            }))
        });
        let patterns = map::station_antennas(
            coords[0],
            placements[0],
            heights[0],
            sites[0].ground(),
            antennas,
            locations,
        );
        let noise = sites.map(|l| ReceiverNoise {
            profile: l.noise_profile(),
            voa: Some(voa.clone()),
        });
        let station_data = [0, 1].map(|i| {
            json!({
                "name":sites[i].name,"lat":coords[i].lat,"lon":coords[i].lon,
                "height_m":heights[i],"horizon":terrain[i].is_some(),"saved_at":sites[i].saved_at,
                "antenna":placements[i].map(|p|crate::library::placement_label(p,antennas)),
            })
        });
        let policy = crate::compute::current();
        let backend = policy.rays();
        let inputs = json!({
            "stations":station_data,"model":config.to_json(),
            "utc":time.to_rfc3339(),"r12":drivers.r12,"ig12":drivers.ig12,"kp":drivers.kp,
            "f107":drivers.f107,"f107_27":drivers.f107_27,"dsti":drivers.dsti,"f107_81":drivers.f107_81,"f107_365":drivers.f107_365,"ap_3h":drivers.ap_3h,
            "compute_backend":policy.label(),"backend":format!("{backend:?}"),"threads":rayon::current_num_threads(),
            "map":"3D · Short path · Average land / sea",
        });
        let tasks = plan.tasks();
        let record = Record {
            plan,
            started: utc(started),
            epoch: utc(time),
            path: format!(
                "{} to {} · {:.0} km",
                sites[0].name, sites[1].name, section.max_km
            ),
            source: crate::ionomodel::config_label(config),
            inputs,
            elapsed: 0.,
            cancelled: false,
            steps: Vec::new(),
        };
        Ok(Self {
            backend,
            record,
            start,
            tasks,
            current: None,
            inputs: Inputs {
                config: config.clone(),
                env: environment(&drivers),
                drivers,
                ground,
                coords,
                terrain,
                endpoints,
                antennas: patterns,
                noise,
            },
        })
    }

    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        let index = self.record.steps.len();
        let total = self.tasks.len();
        let plan = &self.record.plan;
        let task = self.tasks[index];
        let active = self
            .current
            .get_or_insert_with(|| Active::new(plan, task, self.backend));
        ui.horizontal_wrapped(|ui| {
            ui.heading(&plan.name);
            ui.separator();
            ui.strong(duration(ms(self.start)));
            if ui
                .add_enabled(
                    !self.record.cancelled,
                    egui::Button::new(tr("Cancel benchmark")),
                )
                .clicked()
            {
                self.record.cancelled = true;
                active.cancel();
            }
        });
        ui.label(format!(
            "{}   ·   {}   ·   {}",
            self.record.path, self.record.source, self.record.epoch
        ));
        ui.add(
            egui::ProgressBar::new(index as f32 / total as f32).text(format!(
                "Step {} of {total}   ·   {}   ·   {}",
                index + 1,
                active.step.test,
                super::super::ui::method_name(task.method)
            )),
        );
        ui.horizontal(|ui| {
            ui.spinner();
            ui.strong(if self.record.cancelled {
                tr("Cancelling…")
            } else {
                active
                    .profile
                    .status()
                    .map(Phase::label)
                    .unwrap_or("Preparing editor and results")
            });
            if let Some(t) = active.launched {
                ui.label(duration(ms(t)));
            }
        });
        if let Some(last) = self.record.steps.last() {
            ui.small(format!(
                "Previous   ·   {}   ·   {}   ·   {}   ·   Wall   {}   ·   {}",
                last.test,
                last.method,
                last.timing_summary(),
                duration(last.time.elapsed),
                last.result
            ));
        }
        if active.launched.is_some() && !self.record.cancelled {
            active.live_ui(ui, plan, task);
        }
        ui.separator();
        // Only the toolbar above accepts input. Render a normal editor frame
        // before requesting its Run action, then leave polling to that panel.
        let done = ui
            .push_id(("benchmark_job", index), |ui| {
                ui.disable();
                active.frame(
                    ui,
                    &self.inputs,
                    plan.section(self.inputs.coords, task.kind),
                    plan.tests.map(task.kind == Kind::Sweep).radius,
                    self.record.cancelled,
                )
            })
            .inner;
        if done {
            let active = self.current.take().unwrap();
            if active.launched.is_some() {
                self.record.steps.push(active.step);
            }
            self.record.elapsed = ms(self.start);
            ui.ctx().request_repaint();
            return self.record.cancelled || self.record.steps.len() == total;
        }
        false
    }
}

fn utc(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

impl Active {
    fn new(plan: &Plan, task: Task, backend: hf_raytracers::Backend) -> Self {
        let profile = Profile::benchmark(backend);
        let method = task.method;
        let kind = task.kind;
        let frequencies = plan
            .tests
            .frequencies(kind)
            .map_or(1, |r| r.sweep().map_or(0, |s| s.count()));
        let panel = if let Some(mode) = kind.mode() {
            let mut state = State::default();
            state.editor = Some(Editor {
                options: plan.options(method, mode),
                ..Default::default()
            });
            state.profile = profile.clone();
            Panel::Slice(state)
        } else {
            Panel::Map(plan.map_panel(method, kind == Kind::Sweep, profile.clone()))
        };
        let step = Step {
            kind: Some(kind),
            test: kind.label().into(),
            method: if matches!(method, Method::External(..)) {
                super::super::ui::method_name(method)
            } else {
                format!("{method:?}")
            },
            frequencies,
            ..Default::default()
        };
        Self {
            panel,
            profile,
            step,
            seen: false,
            launched: None,
        }
    }

    fn cancel(&self) {
        match &self.panel {
            Panel::Map(state) => state.cancel(),
            Panel::Slice(state) => {
                if let Some(j) = &state.job {
                    j.progress.control.cancel();
                }
            }
        }
    }

    fn frame(
        &mut self,
        ui: &mut Ui,
        data: &Inputs,
        section: Section,
        radius: f64,
        cancelled: bool,
    ) -> bool {
        let running = match &mut self.panel {
            Panel::Map(state) => {
                state.poll(ui.ctx());
                state.running()
            }
            Panel::Slice(state) => {
                state.poll(ui.ctx());
                state.running()
            }
        };
        if cancelled {
            if running {
                return false;
            }
            self.step.cancelled = true;
            self.step.result = "Cancelled".into();
        } else if self.launched.is_none() || running {
            let submit = self.seen && self.launched.is_none();
            if submit {
                self.launched = Some(Instant::now());
            }
            let configs = std::slice::from_ref(&data.config);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_max_width(400.);
                match &mut self.panel {
                    Panel::Map(state) => {
                        if submit {
                            state.submit();
                        }
                        if let Some(request) = state.ui(
                            ui,
                            section.center,
                            radius,
                            configs,
                            None,
                            data.terrain[0].is_some(),
                        ) {
                            state.start(
                                request,
                                map::Resources {
                                    drivers: data.drivers.clone(),
                                    env: data.env.clone(),
                                    ground: data.ground.clone(),
                                    terrain: data.terrain[0].clone(),
                                    antennas: data.antennas.clone(),
                                    noise: data.noise[0].clone(),
                                },
                            );
                        }
                    }
                    Panel::Slice(state) => {
                        state.queued_submit = submit;
                        if let Some(request) =
                            state.editor_ui(ui, section, true, true, configs, None)
                        {
                            let sites = request.sites(
                                [data.terrain[0].as_deref(), data.terrain[1].as_deref()],
                                data.endpoints.clone(),
                                |i| data.noise[i].clone(),
                            );
                            state.start(
                                request,
                                data.drivers.clone(),
                                data.env.clone(),
                                data.ground.clone(),
                                sites,
                            );
                        }
                    }
                }
            });
            if !self.seen || submit {
                ui.ctx().request_repaint();
            }
            self.seen = true;
            return false;
        } else {
            match &self.panel {
                Panel::Map(state) => state.report(&mut self.step),
                Panel::Slice(state) => slice_result(state, &mut self.step),
            }
        }
        self.step.time = self.profile.timing();
        self.step.python = self.profile.python();
        self.step.compute = Some(self.profile.usage());
        if !self.step.failed && !cancelled {
            let draw = Instant::now();
            self.draw(ui, section, radius);
            self.step.time.draw = ms(draw);
        }
        self.step.time.elapsed = self.launched.map_or(0., ms);
        // Archiving is separate from the measured computation and first draw.
        if !self.step.failed && !cancelled {
            self.step.capture(match &mut self.panel {
                Panel::Map(state) => state.take_result().map(output::Saved::Map),
                Panel::Slice(state) => output::Saved::slice(state),
            });
        }
        true
    }

    fn live_ui(&self, ui: &mut Ui, plan: &Plan, task: Task) {
        let (name, launch) = if let Some(mode) = task.kind.mode() {
            let slice = plan.tests.slice(mode);
            (
                format!(
                    "{} · {} path · {} km tolerance",
                    plan.options(task.method, mode).route_summary(),
                    if slice.long { "Long" } else { "Short" },
                    slice.miss_km
                ),
                &slice.launch,
            )
        } else {
            let map = plan.tests.map(task.kind == Kind::Sweep);
            (
                format!(
                    "3D · {} · {} km threshold · Short path · Average land / sea",
                    map.route.label(),
                    map.threshold_km
                ),
                &map.launch,
            )
        };
        let range = plan.tests.frequencies(task.kind);
        let power = if task.kind == Kind::Ranges {
            plan.tests.ranges.max_w
        } else {
            launch.watts
        };
        let carrier = range.map_or_else(
            || format!("{} MHz", launch.mhz),
            |r| {
                format!(
                    "{}–{} MHz · {} frequencies",
                    r.start_mhz, r.stop_mhz, self.step.frequencies
                )
            },
        );
        ui.separator();
        ui.label(format!(
            "{name}   ·   {carrier}   ·   {power} W   ·   {} hops",
            launch.hops
        ));
        let time = self.profile.timing();
        ui.horizontal_wrapped(|ui| {
            for (name, value) in [
                ("Density", time.density),
                ("Stations", time.sites),
                ("Raytrace", time.raytrace()),
                ("Processing", time.trace - time.raytrace()),
                ("Score", time.score),
                ("Raster creation", time.raster.unwrap_or_default()),
            ] {
                if value > 0. {
                    ui.monospace(format!("{name}  {}    ", phase_time(name, value)));
                }
            }
        });
    }

    fn draw(&mut self, ui: &mut Ui, section: Section, radius: f64) {
        let area = ui.available_rect_before_wrap();
        if area.width() < 100. || area.height() < 100. {
            return;
        }
        let painter = ui.painter_at(area);
        match &mut self.panel {
            Panel::Map(state) => {
                let view = crate::layers::MapView {
                    proj: geo::AzEq::new(section.center),
                    center_px: area.center(),
                    radius_px: area.width().min(area.height()) * 0.46,
                    max_c: radius.to_radians(),
                    rim_label_offset: 0.,
                    top_az_deg: 0.,
                    alt: None,
                };
                state.draw(ui.ctx(), &painter, &view, section.center, true, false);
                state.legend(&painter, area, &Default::default(), section.center, true);
            }
            Panel::Slice(state) => {
                let traces = state.visible(section);
                crate::slice::draw(
                    &painter,
                    area,
                    &crate::slice::trace_axes(section),
                    true,
                    &Default::default(),
                    &mut crate::slice::Hover::new(None),
                    None,
                    &[],
                    &[],
                    &traces,
                    state.color_by,
                    None,
                    None,
                    Default::default(),
                );
            }
        }
    }
}

fn slice_result(state: &State, step: &mut Step) {
    let Some(layer) = state.runs.first().and_then(|r| r.layers.first()) else {
        step.failed = true;
        step.result = "No result".into();
        step.details = state
            .error
            .clone()
            .unwrap_or_else(|| "Slice editor could not submit these inputs.".into());
        return;
    };
    let points: usize = layer.rays.iter().map(|r| r.points.len()).sum();
    step.result = format!("{} rays · {:.1} km peak", layer.rays.len(), layer.peak_km);
    step.details = format!(
        "{} · {points} plotted points\n{}",
        step.result, layer.details
    );
    if let Some(report) = &layer.report {
        let valid = report.samples.iter().filter(|s| s.link.is_ok()).count();
        step.details.push_str(&format!(
            "\n{valid}/{} frequencies with paths · best {} MHz",
            report.samples.len(),
            report.best().mhz
        ));
    }
}
