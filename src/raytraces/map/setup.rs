//! One editor for geographic coverage, directed fans and receiver searches.
//! A submission owns a snapshot of the inputs. The two result catalogues stay
//! independent so editing a fan into a search cannot replace an unrelated map.
use crate::dropdown::DropdownUi;
use super::{Geometry, Input, PathPolicy, Request, Settings, State, Sweep};
use crate::{
    i18n::tr,
    ionoconfig::IonoConfig,
    raytraces::{
        self, medium,
        ui::{EditorLayout, MapControls},
        FrequencyPlan, RunMode, Section,
    },
    wamipe,
};
use egui::{ComboBox, Ui};
use crate::units::WithUnit;
use std::sync::Arc;

// A 360-degree fan covers station A through its antipode at every zoom level.
pub(in crate::raytraces) const FULL_MAP_RADIUS_DEG: f64 = 180.;

pub(crate) struct Context<'a> {
    pub section: Section,
    pub target: bool,
    pub tx_is_a: bool,
    pub configs: &'a [IonoConfig],
    pub wam: Option<&'a Arc<wamipe::Density>>,
    pub terrain: bool,
}

pub(crate) enum Submission {
    Map(Request, bool),
    Directed(raytraces::Request, bool),
}

#[derive(Default)]
pub(crate) struct Panel {
    draft: Option<Draft>,
    submitted: bool,
    previous: Option<Draft>,
    new_requested: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ArcChoice {
    Short,
    Long,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Frequency {
    Single,
    List,
    Range,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::raytraces) struct Draft {
    #[serde(with = "saved_settings")]
    pub(in crate::raytraces) settings: Settings,
    homing: bool,
    entire: bool,
    arc: ArcChoice,
    frequency: Frequency,
    list: String,
    increment: f64,
    // The original destination and ID, if editing.
    #[serde(skip)]
    replace: Option<(bool, u64)>,
    #[serde(skip)]
    spot: Option<(f64, Option<f64>)>,
    #[serde(skip)]
    other_radio: Option<(f64, f64)>,
}

// Completed .trz files contain one solver each. A saved benchmark
// instead needs the full ordered selection, including Python solvers.
mod saved_settings {
    use super::*;
    use crate::raytraces::transfer::methods::Id;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Selection<S> {
        #[serde(flatten)]
        settings: S,
        methods: Option<Vec<Id>>,
    }

    pub(super) fn serialize<S: Serializer>(s: &Settings, serializer: S) -> Result<S::Ok, S::Error> {
        Selection {
            settings: s,
            methods: s
                .options
                .checked
                .as_ref()
                .map(|v| v.iter().copied().map(Id).collect()),
        }
        .serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Settings, D::Error> {
        let Selection {
            mut settings,
            methods,
        } = Selection::<Settings>::deserialize(d)?;
        settings.options.checked = methods.map(|v| v.into_iter().map(|id| id.0).collect());
        Ok(settings)
    }
}

fn bearings(increment: f64) -> usize {
    ((360. / increment).round() as usize).clamp(4, 720)
}

fn frequencies(text: &str) -> Result<Vec<u32>, &'static str> {
    let mut hz = Vec::new();
    for token in text
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
    {
        let mhz = token
            .parse::<f64>()
            .ok()
            .filter(|f| (0.01..=70.).contains(f))
            .ok_or("Choose frequencies from 0.01 to 70 MHz.")?;
        hz.push((mhz * 1e6).round() as u32);
    }
    if hz.is_empty() {
        return Err("Choose frequencies from 0.01 to 70 MHz.");
    }
    hz.sort_unstable();
    hz.dedup();
    Ok(hz)
}

fn dropdown<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &'static str,
    value: &mut T,
    choices: &[(T, &str)],
) {
    let selected = choices.iter().find(|(v, _)| v == value).unwrap().1;
    ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .truncate()
        .selected_text(tr(selected))
        .show_ui(ui, |ui| {
            for &(v, name) in choices {
                ui.dropdown_value(value, v, tr(name));
            }
        }).response.on_hover_text(tr(selected));
}

impl Draft {
    pub(in crate::raytraces) fn new(ctx: &Context<'_>) -> Self {
        let mut s = Settings::default();
        s.options.off_gc = s.off_gc;
        if ctx.wam.is_none() {
            s.options.source_id = ctx
                .configs
                .iter()
                .find(|c| medium::supports(c))
                .map(|c| c.id.clone());
        }
        Self::from_settings(s, true, None)
    }

    pub(in crate::raytraces) fn from_settings(
        mut s: Settings,
        entire: bool,
        replace: Option<u64>,
    ) -> Self {
        if entire {
            if s.columns == 0 {
                // Ray-only imports omit the raster sampling settings.
                s.spacing_deg = Settings::default().spacing_deg;
            }
            s.options.off_gc = s.off_gc;
        }
        let homing = !entire && s.options.is_homing();
        let (frequency, list) = match &s.options.plan {
            FrequencyPlan::List(v) => (
                Frequency::List,
                v.iter().map(|&h| f64::from(h) / 1e6).collect(),
            ),
            FrequencyPlan::Range => (Frequency::Range, vec![]),
            // Convert earlier benchmark and imported settings on edit.
            FrequencyPlan::Single if s.sweep == Sweep::HfBands => {
                (Frequency::List, s.frequencies().unwrap_or_default())
            }
            FrequencyPlan::Single
                if s.sweep == Sweep::Custom || s.options.mode == RunMode::Ranges =>
            {
                (Frequency::Range, vec![])
            }
            _ => (Frequency::Single, vec![]),
        };
        Self {
            homing,
            entire,
            arc: if s.long_path {
                ArcChoice::Long
            } else {
                ArcChoice::Short
            },
            frequency,
            list: list
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            increment: 360. / s.launch_bearings.max(4) as f64,
            replace: replace.map(|id| (entire, id)),
            settings: s,
            spot: None,
            other_radio: None,
        }
    }

    pub(in crate::raytraces) fn map(&self) -> bool {
        !self.homing && self.entire
    }

    pub(in crate::raytraces) fn paths(&self) -> &'static [bool] {
        if self.map() {
            return &[false];
        }
        match self.arc {
            ArcChoice::Short => &[false],
            ArcChoice::Long => &[true],
            ArcChoice::Both => &[false, true],
        }
    }

    pub(in crate::raytraces) fn for_job(&self, method: raytraces::Method, long: bool) -> Self {
        let mut job = self.clone();
        let long = long && !self.map();
        job.arc = if long {
            ArcChoice::Long
        } else {
            ArcChoice::Short
        };
        job.settings.long_path = long;
        job.settings.options.select_methods(vec![method]);
        job
    }

    fn sync_spot(&mut self, slices: &raytraces::State, target: bool) {
        let spot = slices
            .link
            .as_ref()
            .filter(|_| target)
            .map(|s| (s.frequency_mhz(), s.power_w()));
        if spot != self.spot {
            let o = &mut self.settings.options;
            if self.homing && self.spot.is_some() {
                if let Some((mhz, watts)) = self.other_radio.take() {
                    (o.mhz, o.power_w) = (mhz, watts);
                }
            }
            self.spot = spot;
            self.other_radio = spot.map(|(mhz, watts)| (mhz, watts.unwrap_or(o.power_w)));
            if spot.is_some() && self.replace.is_none() {
                self.homing = true;
                self.swap_radio();
            } else if self.homing {
                self.other_radio = Some((14., 100.));
            }
        }
    }

    fn swap_radio(&mut self) {
        if let Some((mhz, watts)) = &mut self.other_radio {
            std::mem::swap(mhz, &mut self.settings.options.mhz);
            std::mem::swap(watts, &mut self.settings.options.power_w);
        }
    }

    pub(in crate::raytraces) fn normalize(&mut self, target: bool) {
        if !target {
            self.entire = true;
            self.homing = false;
        }
        let entire = self.map();
        if entire {
            // A single fan already launches around the full compass.
            self.arc = ArcChoice::Short;
        }
        let s = &mut self.settings;
        let o = &mut s.options;
        o.fan_only = !self.homing;
        o.native_methods = true;
        if o.checked.is_some() {
            let mut selected = o.checked.take().unwrap();
            let had_selection = !selected.is_empty();
            selected.retain(|&m| o.allows(m));
            if had_selection && selected.is_empty() {
                selected.push(raytraces::DEFAULT_METHOD);
            }
            o.select_methods(selected);
        } else if !o.allows(o.method) {
            o.method = raytraces::DEFAULT_METHOD;
        }
        o.mode = match (self.homing, self.frequency) {
            (false, _) => RunMode::Fan,
            (true, Frequency::Single) => RunMode::Homing,
            _ => RunMode::Ranges,
        };
        o.plan = match self.frequency {
            Frequency::Single => FrequencyPlan::Single,
            Frequency::List => FrequencyPlan::List(frequencies(&self.list).unwrap_or_default()),
            Frequency::Range => FrequencyPlan::Range,
        };
        s.sweep = if entire && o.plan.multiple() {
            Sweep::Custom
        } else {
            Sweep::Off
        };
        s.best_frequency = s.scanned();
        s.long_path = self.arc == ArcChoice::Long;
        s.launch_bearings = bearings(self.increment);
        if entire {
            s.size_for_launches();
        }
        s.off_gc = s.options.off_gc;
        s.geometry = if entire && !s.options.volume() {
            Geometry::Sweep
        } else {
            s.options.slice_geometry()
        };
    }

    fn section(&self, current: Section) -> Section {
        if current.long() == self.settings.long_path {
            current
        } else {
            current.opposite()
        }
    }

    pub(in crate::raytraces) fn workload(&self) -> Option<raytraces::estimate::Preview> {
        let settings = &self.settings;
        let work = settings
            .options
            .methods()
            .iter()
            .map(|&m| {
                let mut o = settings.options.for_method(m);
                if self.map() {
                    settings.work(&o)
                } else {
                    o.fan_azimuths = Default::default();
                    raytraces::estimate::Work::directed(&o)
                }
            })
            .collect::<Option<Vec<_>>>()?;
        (!work.is_empty())
            .then(|| raytraces::estimate::Preview::new(&work, self.paths().len() == 2))
    }

    pub(in crate::raytraces) fn validate(&self, ctx: &Context<'_>) -> Result<(), String> {
        let s = &self.settings;
        let o = &s.options;
        if o.methods().is_empty() {
            return Err("Choose at least one raytracer.".into());
        }
        for &method in o.methods() {
            if let Some(problem) = raytraces::python::problem(
                &o.for_method(method),
                s.geometry,
                crate::compute::current().rays(),
            ) {
                return Err(format!(
                    "{} · {}",
                    raytraces::ui::short_name(method),
                    tr(problem)
                ));
            }
        }
        if o.source_id.is_none() && ctx.wam.is_none() {
            return Err("WAM-IPE density is unavailable. Wait for the app to refresh or choose a saved model.".into());
        }
        if o.source_id.as_ref().is_some_and(|id| {
            !ctx.configs
                .iter()
                .any(|c| &c.id == id && medium::supports(c))
        }) {
            return Err("This model is unavailable. Choose another density source.".into());
        }
        if self.frequency == Frequency::List {
            frequencies(&self.list)?;
        }
        if self.map() {
            if !ctx.tx_is_a {
                return Err("For 360° raytracing, set station A to TX under Stations.".into());
            }
            s.grid(FULL_MAP_RADIUS_DEG)?;
            let count = s.frequencies()?.len();
            if o.plan.multiple() {
                // Budget both final f32 grids and per-layer metadata before launching.
                let bytes = (s.columns * s.ranges * 4 + 512) * 32 * o.methods().len();
                if count + 1 > hf_raytracers::BatchResources::current().rows(bytes) {
                    return Err("This sweep exceeds the available memory budget. Increase the step or narrow the range.".into());
                }
            }
        } else {
            if !ctx.target || ctx.section.max_km < 0.0001 {
                return Err("Choose different locations for A and B.".into());
            }
            if (ctx.section.max_km - std::f64::consts::PI * crate::geo::EARTH_RADIUS_KM).abs()
                < 0.0001
            {
                return Err(
                    "Select station B or zoom in. The exact antipode has no unique bearing.".into(),
                );
            }
            if self.homing && o.search_min_deg > o.search_max_deg {
                return Err("Elevation start must be at or below elevation stop.".into());
            }
            if !self.homing && o.min_deg > o.max_deg {
                return Err("Start elevation must be at or below the end elevation.".into());
            }
            if !o.plan.multiple() && !(0.01..=70.).contains(&o.mhz) {
                return Err(
                    "This frequency is outside the raytracer range. Choose 0.01–70 MHz.".into(),
                );
            }
            if o.mode != RunMode::Ranges && !(0.0..=1500.).contains(&o.power_w) {
                return Err(
                    "This transmit power is outside the raytracer range. Choose 0–1,500 W.".into(),
                );
            }
            o.plan.samples(o)?;
        }
        Ok(())
    }

    pub(in crate::raytraces) fn submit(&self, ctx: &Context<'_>) -> Option<Submission> {
        self.validate(ctx).ok()?;
        let s = &self.settings;
        let input = match &s.options.source_id {
            Some(id) => Input::Config(ctx.configs.iter().find(|c| &c.id == id)?.clone()),
            None => Input::WamIpe(ctx.wam?.clone()),
        };
        let mut settings = s.clone();
        settings.options.name = settings.options.name.trim().to_owned();
        if self.map() {
            settings.long_path = false;
        }
        settings
            .options
            .select_methods(s.options.methods().to_vec());
        settings.options.density_label = match &input {
            Input::Config(c) => crate::ionomodel::config_label(c),
            Input::WamIpe(_) => "WAM-IPE".into(),
        };
        let replace = self
            .replace
            .filter(|(map, _)| *map == self.map())
            .map(|(_, id)| id);
        let both = self.paths().len() == 2;
        Some(if self.map() {
            Submission::Map(
                Request {
                    input,
                    settings,
                    center: ctx.section.center,
                    radius_deg: FULL_MAP_RADIUS_DEG,
                    replace,
                },
                both,
            )
        } else {
            let mut options = settings.options;
            options.fan_azimuths = Default::default();
            Submission::Directed(
                raytraces::Request {
                    input,
                    options,
                    section: self.section(ctx.section),
                    from_b: self.homing && !ctx.tx_is_a,
                    replace,
                },
                both,
            )
        })
    }

    pub(in crate::raytraces) fn editor(
        &mut self,
        ui: &mut Ui,
        ctx: &Context<'_>,
        layout: EditorLayout,
    ) {
        self.controls(ui, ctx, layout);
        if let Some(preview) = self.workload() {
            preview.show(ui);
        }
    }

    fn controls(&mut self, ui: &mut Ui, ctx: &Context<'_>, layout: EditorLayout) {
        self.normalize(ctx.target);
        let was_homing = self.homing;
        let width = ui.available_width();
        let station_b_choice = |ui: &mut Ui, selected: &mut bool, value: bool, label: &str| {
            ui.add_enabled_ui(ctx.target, |ui| {
                ui.dropdown_value(selected, value, tr(label));
            })
            .response
            .on_disabled_hover_text(tr("Choose different locations for A and B."));
        };
        ui.label(tr("Mode"));
        ComboBox::from_id_salt("trace_mode")
            .width(width)
            .selected_text(tr(if self.homing { "Homing" } else { "Ray Fan" }))
            .show_ui(ui, |ui| {
                ui.dropdown_value(&mut self.homing, false, tr("Ray Fan"));
                station_b_choice(ui, &mut self.homing, true, "Homing");
            });
        if self.homing != was_homing {
            self.swap_radio();
        }
        if !self.homing {
            let full = raytraces::FULL_AZIMUTH_LABEL;
            let restricted = "Restrict to Station B Azimuth";
            ui.label(tr("Azimuth Range"));
            ComboBox::from_id_salt("fan_scope")
                .width(width)
                .truncate()
                .selected_text(tr(if self.entire { full } else { restricted }))
                .show_ui(ui, |ui| {
                    ui.dropdown_value(&mut self.entire, true, tr(full));
                    station_b_choice(ui, &mut self.entire, false, restricted);
                }).response.on_hover_text(tr(if self.entire { full } else { restricted }));
        }
        ui.label(tr("Great-Circle Restrictions"));
        dropdown(
            ui,
            "route",
            &mut self.settings.options.off_gc.policy,
            &[
                (PathPolicy::Automatic, "Great-Circle or Non-GC"),
                (PathPolicy::GreatCircleOnly, "Great-circle only"),
                (PathPolicy::OffGreatCircleOnly, "Non-great-circle only"),
            ],
        );
        let map = self.map();
        if !map {
            ui.label(tr("Path Options"));
            dropdown(
                ui,
                "trace_arc",
                &mut self.arc,
                &[
                    (ArcChoice::Short, "Short Path"),
                    (ArcChoice::Long, "Long Path"),
                    (ArcChoice::Both, "Both"),
                ],
            );
        }
        self.normalize(ctx.target);
        if !map {
            let section = self.section(ctx.section);
            for path in [section, section.opposite()]
                .into_iter()
                .take(if self.arc == ArcChoice::Both { 2 } else { 1 })
            {
                let reverse = self.homing && !ctx.tx_is_a;
                let az = if reverse {
                    path.reversed().az_deg
                } else {
                    path.az_deg
                };
                ui.small(format!(
                    "{} · {az:.2}° · {:.1} km",
                    if reverse { "B → A" } else { "A → B" },
                    path.max_km
                ));
            }
        }
        ui.label(tr("Raytracer"));
        let o = &mut self.settings.options;
        o.solver_picker(ui, map, true);
        let config = o.sources(ui, ctx.configs, ctx.wam);
        ui.separator();
        ui.label(tr("Frequency Mode"));
        dropdown(
            ui,
            "frequency_mode",
            &mut self.frequency,
            &[
                (Frequency::Single, "Single Frequency"),
                (Frequency::List, "List"),
                (Frequency::Range, "Range"),
            ],
        );
        match self.frequency {
            Frequency::Single => {}
            Frequency::List => {
                ui.label(tr("Frequencies"));
                let width = (ui.available_width() - 54.).max(60.);
                ui.add(
                    egui::TextEdit::multiline(&mut self.list)
                        .desired_rows(2)
                        .desired_width(width)
                        .hint_text("7.1, 14.1, 21.2")
                        .with_unit("MHz"),
                );
            }
            Frequency::Range => {}
        }
        self.normalize(ctx.target);
        let s = &mut self.settings;
        let coverage = map.then_some(MapControls {
            best_frequency: s.best_frequency,
            azimuth_increment: Some(&mut self.increment),
            remote_power: &mut s.reverse_w,
            launch_bearings: &mut s.launch_bearings,
            adaptive_launches: &mut s.adaptive_launches,
            refine: &mut s.refine,
        });
        s.options.parameters(ui, coverage, layout);
        if map {
            s.launch_bearings = bearings(self.increment);
            s.size_for_launches();
            if !ctx.terrain && s.options.terrain {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    tr("Download terrain at station A to check for blockage."),
                );
            }
            s.analysis_ui(
                ui,
                FULL_MAP_RADIUS_DEG,
                config.is_some_and(|c| c.snapshot_time().is_none()),
            );
        }
    }
}

impl Panel {
    pub(crate) fn request_new(&mut self) {
        self.new_requested = true;
    }

    pub(crate) fn preferences(&self) -> serde_json::Value {
        // Store the active editor (if any) and the settings for the next job.
        // Never restore a pending submission, spot link, or replacement ID.
        let draft = self.draft.as_ref().filter(|_| !self.submitted);
        serde_json::json!({ "draft": draft, "previous": self.previous })
    }

    pub(crate) fn restore(&mut self, saved: &serde_json::Value) {
        self.draft = serde_json::from_value(saved["draft"].clone()).ok();
        self.previous = serde_json::from_value(saved["previous"].clone()).ok();
    }

    pub(crate) fn ui(
        &mut self,
        ui: &mut Ui,
        slices: &mut raytraces::State,
        maps: &mut State,
        ctx: Context<'_>,
    ) -> Option<Submission> {
        let busy = slices.running() || maps.running();
        let requested = std::mem::take(&mut self.new_requested);
        if requested {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        ui.add_enabled_ui(!busy && self.draft.is_none(), |ui| {
            slices.report_ui(ui, ctx.section, ctx.target && !ctx.tx_is_a);
        });
        if self.submitted && !busy {
            self.submitted = false;
            if slices.error.is_none() && maps.error.is_none() {
                self.draft = None;
            }
        }
        let mut request = None;
        if busy {
            maps.progress_ui(ui);
            if let Some(job) = &slices.job {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    let count = job
                        .progress
                        .completed
                        .load(std::sync::atomic::Ordering::Relaxed);
                    ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                    if let Some(draft) = &self.draft {
                        let o = &draft.settings.options;
                        let n = o.plan.samples(o).map_or(1, |v| v.len());
                        let total = n * o.methods().len() * draft.paths().len();
                        if total > 1 {
                            ui.label(crate::i18n::msg("{0} / {1} passes", &[&count, &total]));
                        }
                    }
                    if ui
                        .add_enabled(
                            !job.progress.control.cancelled(),
                            egui::Button::new(tr("Cancel")),
                        )
                        .clicked()
                    {
                        job.progress.control.cancel();
                    }
                });
            }
        } else {
            egui::Frame::group(ui.style()).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(draft) = &mut self.draft {
                    draft.sync_spot(slices, ctx.target);
                    let mut cancel = false;
                    ui.push_id("raytrace_editor", |ui| {
                        ui.label(tr("Raytrace name"));
                        ui.add(egui::TextEdit::singleline(&mut draft.settings.options.name)
                            .char_limit(32).desired_width(f32::INFINITY));
                        ui.add_space(5.);
                        draft.editor(ui, &ctx, EditorLayout::Panel);
                        let error = draft.validate(&ctx).err();
                        if let Some(problem) = &error {
                            ui.colored_label(ui.visuals().warn_fg_color, tr(problem));
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(error.is_none(), egui::Button::new(tr("Run raytrace")))
                                .clicked()
                            {
                                request = draft.submit(&ctx);
                            }
                            cancel = ui.button(tr("Cancel")).clicked();
                        });
                    });
                    if request.is_some() {
                        let mut previous = draft.clone();
                        previous.settings.options.name.clear();
                        previous.replace = None;
                        previous.spot = None;
                        previous.other_radio = None;
                        self.previous = Some(previous);
                    }
                    if cancel || request.is_some() {
                        slices.error = None;
                        maps.error = None;
                        if cancel {
                            self.draft = None;
                        }
                        self.submitted = request.is_some();
                    }
                } else if requested || ui.button(tr("New raytrace")).clicked() {
                    slices.error = None;
                    maps.error = None;
                    self.draft = Some(self.previous.clone().unwrap_or_else(|| Draft::new(&ctx)));
                    ui.ctx().request_repaint();
                }
            });
            if let Some(message) = slices.error.as_ref().or(maps.error.as_ref()) {
                ui.colored_label(ui.visuals().warn_fg_color, tr(message));
            }
        }

        if !slices.runs.is_empty() || !maps.runs.is_empty() {
            ui.add_space(14.);
            ui.separator();
            ui.add_space(8.);
        }
        ui.add_enabled_ui(!busy && self.draft.is_none(), |ui| {
            slices.runs_ui(ui, ctx.section);
            maps.results_ui(ui, ctx.section.center);
        });
        if let Some(ed) = maps.editor.take() {
            self.draft = Some(Draft::from_settings(ed.settings, true, ed.replace));
        } else if let Some(ed) = slices.editor.take() {
            let long_path = slices
                .runs
                .iter()
                .find(|r| Some(r.id) == ed.replace)
                .map_or(ctx.section.long(), |r| r.section.long());
            let mut draft = Draft::from_settings(
                Settings {
                    long_path,
                    options: ed.options,
                    ..Default::default()
                },
                false,
                ed.replace,
            );
            draft.other_radio = ed.other_radio;
            draft.spot = slices
                .link
                .as_ref()
                .map(|s| (s.frequency_mhz(), s.power_w()));
            self.draft = Some(draft);
        }
        request
    }
}

#[cfg(test)]
mod tests;
