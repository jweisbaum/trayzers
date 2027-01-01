//! Global layer and settings search. Targets identify controls, never actions.
use super::{
    layer_picker::{self, Item},
    raster_algebra::Operation,
    raster_picker::{self, Choice},
    map_rays, slice_picker, Raster, TrayzersApp,
};
use crate::i18n::tr;
use egui::{Align, Color32, Context, Id, Key, Modifiers, Response, Ui};
use std::sync::Arc;

const RASTERS: &str = "Raster layers";
const SLICE: &str = "Slice layers";
const SETTINGS: &str = "Settings";
const MAP: &str = "Map Panel";
const MAP_GROUPS: &[&str] = &[
    "Views",
    RASTERS,
    "Rays",
    "Location search",
    "Grids",
    "Map",
    "Terrain analysis",
    "Sun",
    "Geomagnetic (WMM2025)",
    "Propagation",
    "Realtime propagation",
];

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Target {
    Control(&'static str, &'static str),
    Raster(Choice),
    Slice(slice_picker::Layer),
    Ray(map_rays::Key),
}

impl Target {
    fn section(&self) -> &'static str {
        match self {
            Self::Control(group, _) => group,
            Self::Raster(Choice::Algebra(_)) => "Raster Algebra",
            Self::Raster(_) => RASTERS,
            Self::Slice(_) => SLICE,
            Self::Ray(_) => "Rays",
        }
    }

    fn inside(&self, name: &str) -> bool {
        let group = self.section();
        name == group
            || matches!(self, Self::Control(_, key) if *key == name)
            || match name {
                MAP => MAP_GROUPS.contains(&group) || group == "Raster Algebra",
                RASTERS => group == "Raster Algebra",
                "Slice Panel" => group == SLICE,
                _ => false,
            }
    }
}

const CONTROLS: &[(&str, &[&str])] = &[
    ("Time Panel", &["Show time panel", "UTC"]),
    (
        "Stations",
        &["Station A", "Station B", "Swap stations", "Swap TX/RX"],
    ),
    ("Location search", &["Highlight on the map", "Search by"]),
    (
        "Grids",
        &[
            "Radial direction lines",
            "Distance rings",
            "Latitude lines",
            "Longitude lines",
            "Maidenhead grid",
        ],
    ),
    ("Views", &["Interactive view", "Location view"]),
    (
        "Map",
        &["Country outlines", "Land / sea mask", "Saved locations", "OpenStreetMap tiles"],
    ),
    (
        "Terrain analysis",
        &[
            "Show terrain",
            "Show horizon lines",
            "Show blocked azimuths for angle threshold",
            "Take-off/RX angle threshold",
            "Colour by",
        ],
    ),
    (
        "Sun",
        &[
            "Day / night terminator",
            "Solar zenith angle contours",
            "Terminators at D / E / F height",
        ],
    ),
    (
        "Geomagnetic (WMM2025)",
        &[
            "Geomagnetic lat / lon (dipole)",
            "Magnetic local time grid",
            "Dip equator and inclination",
            "Electron gyrofrequency",
            "Magnetic conjugate point",
        ],
    ),
    (
        "Propagation",
        &[
            "Hop rings, antipode, long path",
            "Account for take-off / arrival angles (terrain)",
        ],
    ),
    (
        "Realtime propagation",
        &[
            "Band",
            "Callsign",
            "Time window",
            "Near a station",
            "TX power",
            "SNR",
            "Path length",
            "WSPR",
            "Reverse Beacon Network",
            "PSK Reporter",
            "Ionosonde MUF(3000) / foF2 (KC2G)",
        ],
    ),
    (
        RASTERS,
        &[
            "Layer options",
            "Display",
            "Contour density",
            "Auto scale",
            "Gradient",
            "Transparency",
            "Threshold",
            "H3 level",
        ],
    ),
    (
        "Slice Panel",
        &[
            "Show slice panel",
            "Path",
            "Earth",
            "Height range",
            "Only show arrivals",
            SLICE,
        ],
    ),
    (
        "Timeseries Panel",
        &[
            "Show timeseries panel",
            "GOES X-ray flux",
            "GOES proton flux",
            "Kp: 3-hour bars, Hp30 nowcast, estimated 1-min Kp",
            "Dst",
            "Solar wind speed and density",
            "IMF Bt and Bz",
            "Ottawa 10.7 cm flux (F10.7)",
            "Sunspot number (SWPC daily, SILSO EISN)",
            "R12: 12-month smoothed sunspot number",
            "R5: 5-day mean sunspot number",
        ],
    ),
    ("Library", &["Python Raytracers"]),
    (
        SETTINGS,
        &[
            "Language",
            "Station A at startup",
            "Shortcuts",
            "Compute Backend",
            "Download cache",
            "Cache size limit",
            "Delete cache",
        ],
    ),
];

fn controls() -> Vec<Item<Target>> {
    let mut rows = vec![];
    let mut add = |section, name, aliases: &str| {
        let target = Target::Control(section, name);
        let label = if name == "Electron gyrofrequency" {
            crate::i18n::logical("Electron gyrofrequency @ {0} km")
                .replace("{0}", &(super::GYRO_HEIGHT_KM as i64).to_string())
        } else {
            name.to_owned()
        };
        rows.push(Item::layer(target, &label, "", "", "").aliases(
            "",
            "",
            &format!(
                "{section} {} {name} {aliases}",
                crate::i18n::logical(section)
            ),
        ));
    };
    for &section in [
        "Time Panel",
        "Stations",
        MAP,
        "Raytracing",
        "Slice Panel",
        "Timeseries Panel",
        SETTINGS,
    ]
    .iter()
    .chain(MAP_GROUPS)
    {
        let hint = match section {
            "Raytracing" => "raytrace ray tracer coverage map fan homing slice frequency 2D 2.5D 3D",
            SETTINGS => "preferences global version",
            "Location search" => "city country coordinates place",
            MAP => "map layers",
            RASTERS => "raster map dataset",
            "Rays" => "raytrace ray tracer map paths 2D 2.5D 3D color rays by",
            "Timeseries Panel" => "space weather charts",
            "Time Panel" => "clocks to show time zone timezone",
            _ => "",
        };
        add(section, section, hint);
    }
    for &(section, names) in CONTROLS {
        for &name in names {
            add(
                section,
                name,
                match name {
                    "Station A at startup" => "default station saved location launch",
                    "Shortcuts" => "keyboard shortcuts hotkeys key bindings",
                    "Station A" => "centre center transmitter",
                    "Station B" => "far end receiver",
                    "Compute Backend" => "gpu cpu",
                    "Display" => "contours isolines gradient magnitude vector vertical derivative",
                    "Gradient" => "colors colours palette",
                    "Transparency" => "opacity",
                    "Reverse Beacon Network" => "RBN",
                    "OpenStreetMap tiles" => "OSM",
                    "Colour by" => "color gain terrain elevation angle threshold",
                    "Height range" => "flat curved earth",
                    _ => "",
                },
            );
        }
    }
    for kind in crate::clocks::Kind::ALL {
        add("Time Panel", kind.label(), &format!("clocks {} {}", crate::i18n::logical("Clocks to show"), kind.short()));
    }
    for op in Operation::ALL {
        rows.push(
            Item::layer(
                Target::Raster(Choice::Algebra(op)),
                op.label(),
                "",
                "",
                op.hint(),
            )
            .aliases(
                "",
                "",
                &format!("Raster Algebra {}", crate::i18n::logical("Raster Algebra")),
            ),
        );
    }
    rows
}

impl TrayzersApp {
    fn search_catalog(&mut self) -> Vec<Item<Target>> {
        let mut rows = controls();
        let models = crate::ionomodel::entries();
        let all = Raster::all();
        let options: &[&'static str] = match self.current_raster(&all) {
            Choice::Layer(Some(Raster::Density(_))) => &["Height (km)"],
            Choice::Layer(Some(Raster::ClimNoiseTotal)) => &["Noise frequency", "Man-made noise"],
            Choice::Layer(Some(Raster::ClimNoiseAtmos)) => &["Noise frequency"],
            _ => &[],
        };
        for &name in options {
            let parent = if name == "Height (km)" {
                "Electron density"
            } else {
                "Noise"
            };
            rows.push(
                Item::layer(Target::Control(RASTERS, name), name, "", "", "").aliases(
                    "",
                    "",
                    &format!("raster {parent} {}", crate::i18n::logical(parent)),
                ),
            );
        }
        let rasters = all.into_iter().chain(
            self.ray_maps
                .outputs(self.center, self.tx_is_a)
                .map(Raster::Raytrace),
        );
        rows.extend(
            rasters
                .filter_map(|r| {
                    raster_picker::raster_item(Target::Raster(Choice::Layer(Some(r))), r, &models)
                })
                .map(|i| {
                    i.aliases(
                        "",
                        "",
                        &format!("map raster {}", crate::i18n::logical(RASTERS)),
                    )
                }),
        );
        rows.extend(self.map_rays.searchable());
        rows.extend(self.searchable_slice_layers());
        rows
    }

    pub(super) fn find_shortcut(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if shortcut(ctx) {
            self.expanded = None;
            egui::Popup::close_all(ctx);
            self.find.focus = true;
        }
        if self.library.open
            || self.benchmark.open
            || self.graphs.open
            || self.job_log.open
            || self.settings_open
            || self.live_verify.open
            || !self.panel_open
        {
            if self.find.focus || self.find.open {
                egui::Panel::top("find_panel").show(ui, |ui| {
                    ui.set_max_width(520.);
                    self.search_bar(ui);
                });
            }
        }
    }

    pub(super) fn search_bar(&mut self, ui: &mut Ui) {
        let mut bar = std::mem::take(&mut self.find);
        let chosen = bar.show(ui, || self.search_catalog());
        self.find = bar;
        if let Some(target) = chosen {
            let target = match target {
                Target::Control(RASTERS, "H3 level")
                    if self.algebra.operation != Some(Operation::H3Histogram) =>
                {
                    Target::Raster(Choice::Algebra(Operation::H3Histogram))
                }
                other => other,
            };
            self.settings_open = target.section() == SETTINGS;
            self.benchmark.open = false;
            self.graphs.open = false;
            self.job_log.open = false;
            self.live_verify.open = false;
            self.library.open = target.section() == "Library";
            if self.library.open {
                self.library.tab = crate::library::Tab::Python;
            } else if target.section() == "Raytracing" {
                self.right_panel_open = true;
            } else if !self.settings_open {
                self.panel_open = true;
            }
            navigate(ui.ctx(), target);
        }
    }
}

fn shortcut(ctx: &Context) -> bool {
    ctx.input_mut(|i| {
        i.consume_key(Modifiers::COMMAND, Key::F) || i.consume_key(Modifiers::COMMAND, Key::K)
    })
}

#[derive(Default)]
pub(super) struct Bar {
    last_pass: Option<u64>,
    query: String,
    focus: bool,
    open: bool,
    rows: Vec<Item<Target>>,
    cursor: usize,
}

fn results<'a>(rows: &'a [Item<Target>], query: &str) -> Vec<&'a Item<Target>> {
    let mut matches = layer_picker::matches(rows, query);
    let needle = layer_picker::normalized(query.trim());
    if !needle.is_empty() {
        matches.sort_by_cached_key(|r| {
            let label = layer_picker::normalized(&r.label);
            if label == needle {
                0
            } else if label.starts_with(&needle) {
                1
            } else if label.contains(&needle) {
                2
            } else {
                3
            }
        });
    }
    matches
}

impl Bar {
    fn show(&mut self, ui: &mut Ui, catalog: impl FnOnce() -> Vec<Item<Target>>) -> Option<Target> {
        let pass = ui.ctx().cumulative_pass_nr();
        if self.last_pass == Some(pass) {
            return None;
        }
        self.last_pass = Some(pass);
        let id = Id::unique("global_find");
        let focus = std::mem::take(&mut self.focus);
        if focus {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let pressed = |key| {
            self.open
                && ui.memory(|m| m.has_focus(id))
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, key))
        };
        let (escape, up, down, enter, tab) = (
            pressed(Key::Escape),
            pressed(Key::ArrowUp),
            pressed(Key::ArrowDown),
            pressed(Key::Enter),
            pressed(Key::Tab),
        );
        let keys = ui
            .ctx()
            .format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::F));
        let mut edit = egui::TextEdit::singleline(&mut self.query)
            .id(id)
            .hint_text(format!("{}   {keys}", tr("Search layers and settings")))
            .lock_focus(true)
            .desired_width(f32::INFINITY)
            .show(ui);
        if escape {
            self.open = false;
            self.query.clear();
            self.rows.clear();
            edit.response.surrender_focus();
        } else if focus
            || edit.response.clicked()
            || edit.response.gained_focus()
            || edit.response.changed()
        {
            if !self.open || focus {
                self.rows = catalog();
                self.cursor = 0;
                ui.ctx().data_mut(|d| d.remove::<Jump>(jump_id()));
            }
            self.open = true;
        }
        if !self.open {
            return None;
        }
        if focus && !self.query.is_empty() {
            edit.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(self.query.chars().count()),
                )));
            edit.state.clone().store(ui.ctx(), id);
        }
        let rows = results(&self.rows, &self.query);
        if edit.response.changed() {
            self.cursor = 0;
        }
        if up {
            self.cursor = self.cursor.saturating_sub(1);
        }
        if down {
            self.cursor += 1;
        }
        self.cursor = self.cursor.min(rows.len().saturating_sub(1));
        let mut chosen = if enter {
            rows.get(self.cursor).map(|item| item.key.clone())
        } else {
            None
        };
        let suggestions = layer_picker::completions(&self.query, &rows);
        let mut complete = if tab { suggestions.first() } else { None };
        let width = (ui.ctx().content_rect().width() - 24.).min(550.);
        egui::Popup::from_response(&edit.response)
            .open_bool(&mut self.open)
            .close_behavior(if edit.response.clicked() {
                egui::PopupCloseBehavior::IgnoreClicks
            } else {
                egui::PopupCloseBehavior::CloseOnClickOutside
            })
            .width(width)
            .show(|ui| {
                ui.set_min_width(ui.available_width());
                for s in suggestions.iter().take(3) {
                    if ui
                        .add(egui::Button::new(&s.label).frame(false).truncate())
                        .clicked()
                    {
                        complete = Some(s);
                    }
                }
                if !suggestions.is_empty() {
                    ui.separator();
                }
                if rows.is_empty() {
                    ui.weak(tr("No matching layers or settings"));
                    return;
                }
                let mut list = egui::ScrollArea::vertical()
                    .id_salt("jump_results")
                    .max_height(ui.available_height().min(340.));
                if edit.response.changed() || focus || complete.is_some() {
                    list = list.vertical_scroll_offset(0.);
                }
                // Saved configurations can contribute hundreds of layers.
                let height = ui.spacing().interact_size.y.max(25.);
                list.show_rows(ui, height, rows.len(), |ui, visible| {
                    if up || down {
                        let dy = (self.cursor as f32 - visible.start as f32)
                            * (height + ui.spacing().item_spacing.y);
                        let rect = egui::Rect::from_min_size(
                            ui.next_widget_position() + egui::vec2(0., dy),
                            egui::vec2(ui.available_width(), height),
                        );
                        ui.scroll_to_rect(rect, None);
                    }
                    for n in visible {
                        let row = rows[n];
                        let section = tr(row.key.section());
                        let mut button = egui::Button::selectable(n == self.cursor, &row.label)
                            .min_size(egui::vec2(ui.available_width(), height))
                            .truncate();
                        if row.label != section {
                            button = button.right_text(egui::RichText::new(section).size(crate::MIN_FONT_PT));
                        }
                        let response = ui.add(button);
                        if response.clicked() {
                            chosen = Some(row.key.clone());
                        }
                        if !row.hint.is_empty() {
                            response.on_hover_text(&row.hint);
                        }
                    }
                });
            });
        if let Some(completion) = complete {
            self.query.clone_from(&completion.query);
            edit.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(self.query.chars().count()),
                )));
            edit.state.store(ui.ctx(), id);
            edit.response.request_focus();
            ui.ctx().request_repaint();
            self.cursor = 0;
        }
        if chosen.is_some() || !self.open {
            self.open = false;
            self.query.clear();
            self.rows.clear();
            edit.response.surrender_focus();
            ui.ctx().request_repaint();
        }
        chosen
    }
}

// A jump spans frames. First expand the parents, then scroll the control
// into view. A layer also needs its popup opened and its inner list scrolled.
#[derive(Clone)]
struct Jump {
    target: Arc<Target>,
    started: f64,
    opened: bool,
    visible: Option<f64>,
}

fn jump_id() -> Id {
    Id::unique("find_destination")
}

pub(super) fn navigate(ctx: &Context, target: Target) {
    let started = ctx.input(|i| i.time);
    egui::Popup::close_all(ctx);
    ctx.data_mut(|d| {
        d.insert_temp(
            jump_id(),
            Jump {
                target: Arc::new(target),
                started,
                opened: false,
                visible: None,
            },
        )
    });
    ctx.request_repaint();
}

fn current(ctx: &Context) -> Option<Jump> {
    let jump = ctx.data(|d| d.get_temp::<Jump>(jump_id()))?;
    let elapsed = ctx.input(|i| i.time) - jump.visible.unwrap_or(jump.started);
    if elapsed > if jump.visible.is_some() { 2.8 } else { 6. } {
        ctx.data_mut(|d| d.remove::<Jump>(jump_id()));
        return None;
    }
    Some(jump)
}

fn scroll(response: &Response) {
    response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
    response.ctx.request_repaint();
}

fn highlight(response: &Response, mut jump: Jump) {
    let ctx = &response.ctx;
    if jump.visible.is_none() {
        scroll(response);
        if !response.interact_rect.contains(response.rect.center()) {
            return;
        }
        jump.visible = Some(ctx.input(|i| i.time));
        ctx.data_mut(|d| d.insert_temp(jump_id(), jump));
        ctx.request_repaint_after(std::time::Duration::from_millis(2850));
    }
    let rect = response.rect.expand(1.);
    let painter = ctx
        .layer_painter(response.layer_id)
        .with_clip_rect(response.interact_rect.expand(2.));
    let color = if ctx.global_style().visuals.dark_mode {
        Color32::from_rgb(255, 201, 76)
    } else {
        Color32::from_rgb(170, 82, 0)
    };
    painter.rect_filled(rect, 4., color.gamma_multiply(0.13));
    painter.rect_stroke(
        rect,
        4.,
        egui::Stroke::new(1.7, color),
        egui::StrokeKind::Inside,
    );
}

pub(crate) trait Reveal {
    fn reveal(self, name: &str) -> Self;
}
impl Reveal for Response {
    fn reveal(self, name: &str) -> Self {
        if let Some(jump) = current(&self.ctx) {
            if matches!(jump.target.as_ref(), Target::Control(_, key) if *key == name) {
                highlight(&self, jump);
            }
        }
        self
    }
}

pub(super) fn check(ui: &mut Ui, value: &mut bool, name: &str) -> Response {
    ui.checkbox(value, tr(name)).reveal(name)
}

pub(super) fn group_header(name: &'static str, top: bool) -> egui::CollapsingHeader<'static> {
    let text = egui::RichText::new(tr(name));
    let title = if top { text.strong().size(15.) } else { text };
    egui::CollapsingHeader::new(title).id_salt(name)
}

pub(super) fn revealing_arrivals(ctx: &Context) -> bool {
    current(ctx).is_some_and(|j| j.visible.is_none() &&
        matches!(j.target.as_ref(), Target::Control("Slice Panel", "Only show arrivals")))
}

pub(super) fn slice_group(
    ui: &mut Ui,
    has_b: bool,
    default_open: bool,
    body: impl FnOnce(&mut Ui),
) {
    if has_b {
        group(ui, "Slice Panel", true, default_open, body);
        return;
    }
    // Keep the user's expansion state for when a station is selected again.
    let header = group_header("Slice Panel", true)
        .id_salt("slice_without_station_b")
        .enabled(false)
        .show(ui, |_| {})
        .header_response
        .on_disabled_hover_text(tr("Station B is not set"));
    if let Some(jump) = current(ui.ctx()).filter(|j| j.target.inside("Slice Panel")) {
        highlight(&header, jump);
    }
}

pub(super) fn group(
    ui: &mut Ui,
    name: &'static str,
    top: bool,
    default_open: bool,
    body: impl FnOnce(&mut Ui),
) {
    let expanding = current(ui.ctx()).is_some_and(|j| j.visible.is_none() && j.target.inside(name));
    let response = group_header(name, top)
        .default_open(default_open)
        .open(expanding.then_some(true))
        .show(ui, body);
    response.header_response.reveal(name);
}

pub(super) fn missing(ui: &mut Ui, section: &str, hint: &str) {
    if let Some(jump) = current(ui.ctx()) {
        if let Target::Control(group, name) = jump.target.as_ref() {
            if *group == section && name != group {
                let row = ui.add_enabled(false, egui::Label::new(tr(name)));
                highlight(&row, jump);
                if !hint.is_empty() {
                    ui.small(tr(hint));
                }
            }
        }
    }
}

pub(super) fn unavailable(ui: &mut Ui, name: &str, prerequisite: &str) {
    if current(ui.ctx())
        .is_some_and(|j| matches!(j.target.as_ref(), Target::Control(RASTERS, key) if *key == name))
    {
        let mut label = tr(name).to_owned();
        if !prerequisite.is_empty() {
            label.push_str(&format!(" ({})", tr(prerequisite)));
        }
        ui.add_enabled(false, egui::Label::new(label)).reveal(name);
    }
}

pub(super) enum Picker {
    Rays,
    Raster,
    Slice,
}

pub(super) fn picker_button(kind: Picker, button: &Response) {
    let Some(mut jump) = current(&button.ctx) else {
        return;
    };
    if jump.opened
        || !matches!(
            (kind, jump.target.as_ref()),
            (Picker::Raster, Target::Raster(_)) | (Picker::Slice, Target::Slice(_))
                | (Picker::Rays, Target::Ray(_))
        )
    {
        return;
    }
    scroll(button);
    if !button.interact_rect.contains(button.rect.center()) {
        return;
    }
    jump.opened = true;
    button.ctx.data_mut(|d| d.insert_temp(jump_id(), jump));
    button
        .ctx
        .data_mut(|d| d.insert_temp(button.id.with("reveal"), true));
    egui::Popup::open_id(&button.ctx, egui::Popup::default_response_id(button));
}

pub(super) fn raster_row(row: &Response, key: Choice) {
    if let Some(jump) = current(&row.ctx) {
        if jump.opened
            && matches!(jump.target.as_ref(), Target::Raster(selected) if *selected == key)
        {
            highlight(row, jump);
        }
    }
}
pub(super) fn ray_row(row: &Response, key: map_rays::Key) {
    if let Some(jump) = current(&row.ctx) {
        if jump.opened && matches!(jump.target.as_ref(), Target::Ray(selected) if *selected == key) {
            highlight(row, jump);
        }
    }
}

pub(super) fn slice_row(row: &Response, key: &slice_picker::Layer) {
    if let Some(jump) = current(&row.ctx) {
        if jump.opened && matches!(jump.target.as_ref(), Target::Slice(selected) if selected == key)
        {
            highlight(row, jump);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, Rect};
    use layer_picker::input::{click, key};

    fn frame(
        ctx: &Context,
        events: Vec<Event>,
        mut draw: impl FnMut(&mut Ui),
    ) -> Vec<(String, Pos2)> {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(790., 500.))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(290.);
                draw(ui);
            },
        );
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    let center = t.visual_bounding_rect().center();
                    if s.clip_rect.contains(center) {
                        return Some((t.galley.text().to_string(), center));
                    }
                }
                None
            })
            .collect()
    }

    fn command(key: Key) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]
    }

    #[test]
    fn find_by_shortcut_click_and_keyboard() {
        let ctx = Context::default();
        let mut bar = Bar::default();
        let mut run = |events| {
            let mut chosen = None;
            let labels = frame(&ctx, events, |ui| {
                if shortcut(ui.ctx()) {
                    bar.focus = true;
                }
                if let Some(target) = bar.show(ui, controls) {
                    chosen = Some(target);
                }
            });
            (bar.open, chosen, labels)
        };
        run(vec![]);
        assert!(run(command(Key::F)).0);
        run(vec![Event::Text("station a".into())]);
        run(key(Key::ArrowDown));
        assert_eq!(
            run(key(Key::Enter)).1,
            Some(Target::Control(SETTINGS, "Station A at startup"))
        );
        assert!(!run(vec![]).0);
        assert!(run(command(Key::K)).0);
        run(vec![Event::Text("distance rings".into())]);
        let labels = run(vec![]).2;
        let pos = labels
            .iter()
            .find(|(t, _)| t == "Distance rings")
            .unwrap()
            .1;
        run(click(pos, true));
        assert_eq!(
            run(click(pos, false)).1,
            Some(Target::Control("Grids", "Distance rings"))
        );
        run(command(Key::F));
        assert!(!run(key(Key::Escape)).0);
    }

    #[test]
    fn mouse_focus_and_autocomplete_preserve_query() {
        let ctx = Context::default();
        let mut bar = Bar::default();
        let mut run = |events| {
            let labels = frame(&ctx, events, |ui| {
                bar.show(ui, controls);
            });
            (bar.open, bar.query.clone(), labels)
        };
        let pos = run(vec![]).2[0].1;
        run(click(pos, true));
        assert!(run(click(pos, false)).0);
        run(vec![Event::Text("par".into())]);
        assert_eq!(run(key(Key::Tab)).1, "parameter:");
        run(click(pos, true));
        assert_eq!(run(click(pos, false)).1, "parameter:");
        let outside = egui::pos2(700., 450.);
        run(click(outside, true));
        assert!(!run(click(outside, false)).0);
    }

    #[test]
    fn finds_in_both_languages_and_by_raster_fields() {
        crate::i18n::with_language("fr", || {
            let mut rows = controls();
            let expected = Target::Control("Grids", "Distance rings");
            for term in ["Distance rings", crate::i18n::logical("Distance rings")] {
                assert_eq!(results(&rows, term)[0].key, expected);
            }
            let r = Raster::Fof2;
            let map = Target::Raster(Choice::Layer(Some(r)));
            let slice = Target::Slice(slice_picker::Layer::Raster(r));
            for target in [map.clone(), slice.clone()] {
                rows.push(raster_picker::raster_item(target, r, &[]).unwrap());
            }
            let hits = results(&rows, "dataset:GloTEC units:MHz parameter:foF2");
            assert_eq!(hits.len(), 2);
            assert_eq!(hits[0].key, map);
            assert_eq!(hits[1].key, slice);
        });
    }

    #[test]
    fn slice_needs_station_b_even_when_opened_from_search() {
        let ctx = Context::default();
        let draw = |has_b, events| {
            frame(&ctx, events, |ui| {
                slice_group(ui, has_b, true, |ui| {
                    assert!(has_b);
                    ui.label("Show slice panel");
                });
            })
        };
        let settings = |has_b| {
            draw(has_b, vec![])
                .iter()
                .any(|(s, _)| s == "Show slice panel")
        };
        let header = draw(false, vec![])
            .into_iter()
            .find(|(s, _)| s == "Slice Panel")
            .unwrap()
            .1;
        draw(false, click(header, true));
        draw(false, click(header, false));
        assert!(!settings(false));
        navigate(
            &ctx,
            Target::Slice(slice_picker::Layer::Raster(Raster::Fof2)),
        );
        assert!(!settings(false));
        let jump = current(&ctx).unwrap();
        assert!(jump.visible.is_some() && !jump.opened);
        assert!(settings(true));
        assert!(!settings(false));
        assert!(settings(true));
    }

    #[test]
    fn opens_closed_parents_and_scrolls_without_toggling() {
        let ctx = Context::default();
        let mut on = false;
        let mut draw = || {
            frame(&ctx, vec![], |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(950.);
                    group(ui, MAP, true, false, |ui| {
                        ui.add_space(750.);
                        group(ui, "Grids", false, false, |ui| {
                            check(ui, &mut on, "Distance rings");
                        });
                    });
                    ui.add_space(600.);
                });
            })
        };
        draw();
        navigate(&ctx, Target::Control("Grids", "Distance rings"));
        for _ in 0..25 {
            draw();
        }
        assert!(draw().iter().any(|(s, _)| s == "Distance rings"));
        assert!(current(&ctx).unwrap().visible.is_some());
        assert!(!on);
    }

    #[test]
    fn reveal_scrolls_inside_raster_picker_and_preserves_selection() {
        let ctx = Context::default();
        let mut picker = raster_picker::Picker::default();
        let all = Raster::all();
        let original = Choice::Layer(Some(Raster::Aurora));
        let wanted = Raster::AnomSwpcMuf;
        let mut draw = || {
            frame(&ctx, vec![], |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(800.);
                    group(ui, MAP, true, false, |ui| {
                        ui.add_space(450.);
                        group(ui, RASTERS, false, false, |ui| {
                            let pick = picker.show(ui, &all, original, raster_picker::Mode::Main);
                            assert_eq!(pick, original);
                        });
                    });
                    ui.add_space(650.);
                });
            })
        };
        draw();
        navigate(&ctx, Target::Raster(Choice::Layer(Some(wanted))));
        for _ in 0..25 {
            draw();
        }
        let labels = draw();
        let jump = current(&ctx).unwrap();
        assert!(jump.opened);
        assert!(jump.visible.is_some(), "{labels:?}");
        assert!(
            labels.iter().any(|(t, _)| t == &wanted.label()),
            "{labels:?}"
        );
    }
}
