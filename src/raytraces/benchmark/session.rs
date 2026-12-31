use super::super::{Editor, Endpoint, ReceiverNoise, State};
use super::history::{duration, phase_time};
use super::*;
use crate::i18n::tr;
use crate::terrain::TerrainResult;
use serde_json::json;
use std::time::Instant;

struct Inputs {
    input: Input,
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
    draft: Option<map::Draft>,
    profile: Profile,
    step: Step,
    seen: bool,
    launched: Option<Instant>,
}

pub(super) struct Session {
    backend: hf_raytracers::Backend,
    pub record: Record,
    start: Option<Instant>,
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
        wam: Option<&Arc<Density>>,
        drivers: impl FnOnce(&Input, DateTime<Utc>) -> Drivers,
        environment: impl FnOnce(&Drivers) -> Env,
        ground: Ground,
        voa: Arc<crate::voacap::Voacap>,
    ) -> Result<Self, String> {
        let started = Utc::now();
        let Selection {
            config,
            sites,
            time,
        } = plan.resolve_with(locations, configs, wam)?;
        let (input, model, source) = match config {
            Some(c) => (
                Input::Config(c.clone()),
                c.to_json(),
                crate::ionomodel::config_label(c),
            ),
            None => {
                let density = wam.ok_or("WAM-IPE density is unavailable.")?;
                (
                    Input::WamIpe(density.clone()),
                    json!({"model": "WAM-IPE", "valid": density.valid.to_rfc3339()}),
                    format!("WAM-IPE · {}", density.label),
                )
            }
        };
        let drivers = drivers(&input, time);
        let map_only = plan.trace.as_ref().is_some_and(map::Draft::map);
        let use_terrain = plan
            .trace
            .as_ref()
            .map_or(plan.terrain, |t| t.settings.options.terrain);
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
            if !use_terrain || (map_only && i == 1) {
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
            "stations":&station_data[..if map_only {1} else {2}],"model":model,
            "utc":time.to_rfc3339(),"r12":drivers.r12,"ig12":drivers.ig12,"kp":drivers.kp,
            "f107":drivers.f107,"f107_27":drivers.f107_27,"dsti":drivers.dsti,"f107_81":drivers.f107_81,"f107_365":drivers.f107_365,"ap_3h":drivers.ap_3h,
            "compute_backend":policy.label(),"backend":format!("{backend:?}"),"threads":rayon::current_num_threads(),
        });
        let tasks = plan.tasks();
        let record = Record {
            plan,
            started: utc(started),
            epoch: utc(time),
            path: if map_only {
                format!(
                    "{} · {}",
                    sites[0].name,
                    tr(crate::raytraces::FULL_AZIMUTH_LABEL)
                )
            } else {
                format!(
                    "{} to {} · {:.0} km",
                    sites[0].name, sites[1].name, section.max_km
                )
            },
            source,
            inputs,
            elapsed: 0.,
            cancelled: false,
            steps: Vec::new(),
        };
        Ok(Self {
            backend,
            record,
            start: None,
            tasks,
            current: None,
            inputs: Inputs {
                input,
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
        if self.start.is_none() && crate::priority::background_idle() {
            self.start = Some(Instant::now());
        }
        crate::app::action_row(ui, |ui| {
            if ui
                .add_enabled(
                    !self.record.cancelled,
                    egui::Button::new(tr("Cancel benchmark")),
                )
                .clicked()
            {
                self.record.cancelled = true;
                if let Some(active) = self.current.as_ref() {
                    active.cancel();
                }
            }
            ui.strong(duration(self.start.map_or(0., ms)));
            ui.separator();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(&plan.name).heading()).truncate());
            });
        });
        if self.record.cancelled && self.current.is_none() {
            return true;
        }
        let Some(start) = self.start else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Pausing background jobs…"));
            });
            return false;
        };
        let active = self
            .current
            .get_or_insert_with(|| Active::new(plan, task, self.backend));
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
        // The task owns its arc, including when Both was selected.
        let mut section = plan.section(self.inputs.coords, Kind::Single);
        if task.kind.mode().is_some() && task.long {
            section = section.opposite();
        }
        let radius = if plan.trace.is_some() {
            map::FULL_MAP_RADIUS_DEG
        } else {
            plan.tests.map(task.kind == Kind::Sweep).radius
        };
        let done = ui
            .push_id(("benchmark_job", index), |ui| {
                ui.disable();
                active.frame(ui, &self.inputs, section, radius, self.record.cancelled)
            })
            .inner;
        if done {
            let active = self.current.take().unwrap();
            if active.launched.is_some() {
                self.record.steps.push(active.step);
            }
            self.record.elapsed = ms(start);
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
        let draft = plan.trace.as_ref().map(|d| d.for_job(method, task.long));
        let frequencies = if let Some(d) = &draft {
            let o = &d.settings.options;
            o.plan.samples(o).map_or(0, |v| v.len())
        } else {
            plan.tests
                .frequencies(kind)
                .map_or(1, |r| r.sweep().map_or(0, |s| s.count()))
        };
        let panel = if let Some(mode) = kind.mode() {
            let mut state = State::default();
            if draft.is_none() {
                state.editor = Some(Editor {
                    options: plan.options(method, mode),
                    ..Default::default()
                });
            }
            state.profile = profile.clone();
            Panel::Slice(state)
        } else if draft.is_some() {
            Panel::Map(map::State::profiled(profile.clone()))
        } else {
            Panel::Map(plan.map_panel(method, kind == Kind::Sweep, profile.clone()))
        };
        let step = Step {
            kind: Some(kind),
            long: draft.as_ref().map(|_| task.long),
            test: task.label(plan),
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
            draft,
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
            // Submit the exact menu settings. A disabled controls pass would
            // re-edit them after narrowing an ensemble to one solver.
            if running && self.draft.is_some() {
                return false;
            }
            let submit = (self.draft.is_some() || self.seen) && self.launched.is_none();
            if submit {
                self.launched = Some(Instant::now());
            }
            let (configs, wam) = match &data.input {
                Input::Config(c) => (std::slice::from_ref(c), None),
                Input::WamIpe(d) => (&[][..], Some(d)),
            };
            let context = map::SetupContext {
                section,
                configs,
                wam,
                target: section.max_km > 0.0001,
                tx_is_a: true,
                terrain: data.terrain[0].is_some(),
            };
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_max_width(400.);
                let request = self.draft.as_ref().and_then(|draft| draft.submit(&context));
                match &mut self.panel {
                    Panel::Map(state) => {
                        let request = if self.draft.is_some() {
                            if let Some(map::Submission::Map(request, false)) = request {
                                Some(request)
                            } else {
                                None
                            }
                        } else {
                            if submit {
                                state.submit();
                            }
                            state.ui(ui, section.center, radius, configs, None, context.terrain)
                        };
                        if let Some(request) = request {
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
                        let request = if self.draft.is_some() {
                            if let Some(map::Submission::Directed(request, false)) = request {
                                Some(request)
                            } else {
                                None
                            }
                        } else {
                            state.queued_submit = submit;
                            state.editor_ui(ui, section, true, true, configs, None)
                        };
                        if let Some(request) = request {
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
        ui.separator();
        ui.label(plan.summary(task.kind));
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
                    viewport: None,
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
                    None,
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
            .unwrap_or_else(|| "Raytrace editor could not submit these inputs.".into());
        return;
    };
    let run = &state.runs[0];
    if run.layers.len() > 1 {
        let rays: usize = run.layers.iter().map(|l| l.rays.len()).sum();
        step.result = format!("{rays} rays · {} frequencies", run.layers.len());
        step.details = run
            .layers
            .iter()
            .map(|l| format!("{} · {} rays", l.name, l.rays.len()))
            .collect::<Vec<_>>()
            .join("\n");
    } else {
        let points: usize = layer.rays.iter().map(|r| r.points.len()).sum();
        step.result = format!("{} rays · {:.1} km peak", layer.rays.len(), layer.peak_km);
        step.details = format!(
            "{} · {points} plotted points\n{}",
            step.result, layer.details
        );
    }
    for (_, reason) in &run.failures {
        step.details.push_str(&format!("\n{reason}"));
    }
    if let Some(report) = &layer.report {
        let valid = report.samples.iter().filter(|s| s.link.is_ok()).count();
        step.details.push_str(&format!(
            "\n{valid}/{} frequencies with paths · best {} MHz",
            report.samples.len(),
            report.best().mhz
        ));
    }
}
