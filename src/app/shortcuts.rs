//! Keyboard bindings apply only in the map workspace. Persist overrides by
//! action name so new actions get their defaults and translated labels can change.
use super::{raster_picker::Choice, Expanded, Reveal, TrayzersApp, ViewKind};
use crate::i18n::{display, logical, msg, tr};
use egui::{Context, Event, Key, KeyboardShortcut, Modifiers, Ui};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Interactive,
    Location,
    Slice,
    Timeseries,
    Time,
    Path,
    Earth,
    NewRaytrace,
    Rays,
    Returns,
    ClearRaster,
    DefaultStation,
    ExpandAzimuth,
    ExpandLocation,
    ExpandInteractive,
    ExpandSlice,
    ExpandTimeseries,
}

use Action::*;

type Row = (Action, &'static str, KeyboardShortcut);

const fn plain(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

const fn shift(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::SHIFT, key)
}

const VIEWS: &[Row] = &[
    (Interactive, "Interactive view", plain(Key::I)),
    (Location, "Location view", plain(Key::L)),
    (Timeseries, "Show timeseries panel", plain(Key::C)),
    (Time, "Show time panel", plain(Key::T)),
];
const FULL_SCREEN: &[Row] = &[
    (ExpandAzimuth, "Azimuth view", shift(Key::A)),
    (ExpandLocation, "Location view", shift(Key::L)),
    (ExpandInteractive, "Interactive view", shift(Key::I)),
    (ExpandSlice, "Slice Panel", shift(Key::S)),
    (ExpandTimeseries, "Timeseries Panel", shift(Key::C)),
];
const SLICE: &[Row] = &[
    (Slice, "Show slice panel", plain(Key::S)),
    (Path, "Short / long path", plain(Key::P)),
    (Earth, "Curved / flat Earth", plain(Key::F)),
];
const RAYTRACING: &[Row] = &[
    (NewRaytrace, "New raytrace", plain(Key::N)),
    (Rays, "Show rays", plain(Key::R)),
    (Returns, "Show ground returns", plain(Key::G)),
];
const MAP: &[Row] = &[
    (ClearRaster, "Clear map raster", plain(Key::X)),
    (
        DefaultStation,
        "Set station A to default location",
        plain(Key::A),
    ),
];

fn rows() -> impl Iterator<Item = Row> {
    [VIEWS, FULL_SCREEN, MAP, SLICE, RAYTRACING]
        .into_iter()
        .flatten()
        .copied()
}

// The same view names also appear in the visibility group. Keep the
// action clear when the group heading is out of sight in the key dialog.
fn action_label(row: Row) -> String {
    let name = logical(row.1);
    if FULL_SCREEN.contains(&row) {
        format!("{} · {name}", logical("Full screen"))
    } else {
        name.to_owned()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Shortcuts {
    overrides: BTreeMap<Action, Option<KeyboardShortcut>>,
    #[serde(skip)]
    recording: Option<Row>,
    #[serde(skip)]
    error: Option<String>,
    #[serde(skip)]
    notice: Option<(&'static str, f64)>,
}

// egui reports Ctrl+Command on Windows/Linux and MacCmd+Command on
// macOS. Keep just the portable Command bit, retaining a separate Mac Ctrl.
fn pressed(event: &Event) -> Option<KeyboardShortcut> {
    let Event::Key {
        key,
        pressed: true,
        repeat: false,
        modifiers,
        ..
    } = *event
    else {
        return None;
    };
    let mut modifiers = modifiers;
    if modifiers.command && !modifiers.mac_cmd {
        modifiers.ctrl = false;
    }
    modifiers.mac_cmd = false;
    Some(KeyboardShortcut::new(modifiers, key))
}

fn reserved(shortcut: KeyboardShortcut) -> bool {
    matches!(
        shortcut.logical_key,
        Key::Tab | Key::Escape | Key::Copy | Key::Cut | Key::Paste
    ) || (shortcut.modifiers.command
        && matches!(
            shortcut.logical_key,
            Key::F | Key::K | Key::Plus | Key::Equals | Key::Minus | Key::Num0 | Key::Q | Key::W
        ))
}

impl Shortcuts {
    fn binding(&self, (action, _, key): Row) -> Option<KeyboardShortcut> {
        if let Some(binding) = self.overrides.get(&action) {
            return *binding;
        }
        // Keep custom bindings when a later version adds a matching default.
        (!self.overrides.values().any(|b| *b == Some(key))).then_some(key)
    }

    fn lookup(&self, shortcut: KeyboardShortcut) -> Option<Row> {
        rows().find(|&row| self.binding(row) == Some(shortcut))
    }

    fn actions(&self, ctx: &Context) -> Vec<Action> {
        if ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.top_modal_layer().is_some())
        {
            return vec![];
        }
        let mut actions = vec![];
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Some(key) = pressed(event) else {
                    return true;
                };
                if !reserved(key) {
                    if let Some((action, ..)) = self.lookup(key) {
                        actions.push(action);
                        return false;
                    }
                }
                true
            });
        });
        actions
    }

    pub(super) fn recording(&self) -> bool {
        self.recording.is_some()
    }

    pub(super) fn cancel_recording(&mut self) {
        self.recording = None;
        self.error = None;
    }

    fn record(&mut self, ctx: &Context, row: Row) {
        let key = ctx.input_mut(|input| {
            let i = input.events.iter().position(|e| pressed(e).is_some())?;
            pressed(&input.events.remove(i))
        });
        let Some(key) = key else { return };
        let (action, _, default) = row;
        if key.logical_key == Key::Escape {
            self.cancel_recording();
        } else if reserved(key) {
            self.error = Some(tr("This shortcut is reserved.").to_owned());
        } else if let Some(other) = self.lookup(key).filter(|r| r.0 != action) {
            self.error = Some(msg("Already assigned to {0}.", &[&action_label(other)]));
        } else {
            if key == default {
                self.overrides.remove(&action);
            } else {
                self.overrides.insert(action, Some(key));
            }
            self.cancel_recording();
        }
    }

    pub(super) fn ui(&mut self, ui: &mut Ui) -> bool {
        let before = self.overrides.clone();
        ui.set_max_width(ui.available_width().min(1040.));
        ui.horizontal(|ui| {
            ui.strong(tr("Shortcuts")).reveal("Shortcuts");
            if ui
                .add_enabled(
                    !self.overrides.is_empty(),
                    egui::Button::new(tr("Reset all to defaults")).small(),
                )
                .clicked()
            {
                self.overrides.clear();
            }
        });
        crate::i18n::small(
            ui,
            "Click a shortcut to change it. These keys work in the map workspace.",
        );
        ui.add_space(6.);
        let full_screen = format!("{} / {}", tr("Full screen"), tr("Restore layout"));
        let groups: [&[(&str, &[Row])]; 2] = [
            &[(tr("Views"), VIEWS), (&full_screen, FULL_SCREEN)],
            &[
                (tr("Map Panel"), MAP),
                (tr("Slice Panel"), SLICE),
                (tr("Raytracing"), RAYTRACING),
            ],
        ];
        if ui.available_width() >= 780. {
            let spacing = ui.spacing().item_spacing.x;
            ui.spacing_mut().item_spacing.x = 36.;
            ui.columns(2, |columns| {
                for (column, groups) in columns.iter_mut().zip(groups) {
                    column.spacing_mut().item_spacing.x = spacing;
                    for &(title, rows) in groups {
                        self.group(column, title, rows);
                    }
                }
            });
            ui.spacing_mut().item_spacing.x = spacing;
        } else {
            for &(title, rows) in groups.into_iter().flatten() {
                self.group(ui, title, rows);
            }
        }
        crate::i18n::small(
            ui,
            "Ray and ground return shortcuts affect all enabled layers.",
        );
        if let Some(row) = self.recording {
            self.record(ui.ctx(), row);
            if self.recording() {
                let response =
                    egui::Modal::new(egui::Id::unique("record_shortcut")).show(ui.ctx(), |ui| {
                        ui.set_width(320.);
                        ui.strong(display(&action_label(row)));
                        ui.label(tr("Press a key or key combination. Esc cancels."));
                        if let Some(error) = &self.error {
                            ui.colored_label(ui.visuals().warn_fg_color, error);
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            ui.close();
                        }
                    });
                if response.should_close() {
                    self.cancel_recording();
                }
            }
        }
        self.overrides != before
    }

    fn group(&mut self, ui: &mut Ui, title: &str, group: &[Row]) {
        ui.strong(title);
        ui.separator();
        for &row in group {
            let binding = self.binding(row);
            let name =
                binding.map_or_else(|| tr("None").to_owned(), |s| ui.ctx().format_shortcut(&s));
            super::action_row(ui, |ui| {
                if ui
                    .add_enabled(
                        binding.is_some(),
                        egui::Button::new("×")
                            .min_size(egui::Vec2::splat(22.))
                            .frame_when_inactive(false),
                    )
                    .on_hover_text(tr("Clear"))
                    .clicked()
                {
                    self.overrides.insert(row.0, None);
                }
                let size = egui::vec2(102., ui.spacing().interact_size.y);
                if ui
                    .add_sized(size, egui::Button::new(&name).truncate())
                    .on_hover_text(&name)
                    .clicked()
                {
                    self.recording = Some(row);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(tr(row.1)).truncate());
                });
            });
        }
        ui.add_space(8.);
    }
}

impl TrayzersApp {
    pub(super) fn workspace_shortcuts(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if self.map_menu.is_none() {
            for action in self.shortcuts.actions(ctx) {
                self.shortcuts.notice = self
                    .apply_shortcut(ctx, action)
                    .map(|text| (text, now + 2.5));
                ctx.request_repaint();
            }
        }
        if let Some((text, until)) = self.shortcuts.notice.filter(|(_, until)| now < *until) {
            egui::Area::new(egui::Id::unique("shortcut_notice"))
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0., 10.))
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(tr(text)));
                });
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
        }
    }

    fn apply_shortcut(&mut self, ctx: &Context, action: Action) -> Option<&'static str> {
        match action {
            Slice | Path | Earth | ExpandSlice if self.slice_target.is_none() => {
                return Some("Station B is not set")
            }
            Rays | Returns if !self.map_rays.selected() => return Some("Select raytraces"),
            ExpandAzimuth => self.expand_shortcut(ctx, Expanded::Map(ViewKind::Azimuth)),
            ExpandLocation => self.expand_shortcut(ctx, Expanded::Map(ViewKind::Location)),
            ExpandInteractive => self.expand_shortcut(ctx, Expanded::Map(ViewKind::Interactive)),
            ExpandSlice => self.expand_shortcut(ctx, Expanded::Slice),
            ExpandTimeseries => self.expand_shortcut(ctx, Expanded::Charts),
            Interactive => self.interactive ^= true,
            Location => self.location_view ^= true,
            Slice => self.slice_open ^= true,
            Timeseries => self.layers.indices ^= true,
            Time => {
                let has_b = self.slice_target.is_some();
                let visible = self.expanded.is_none() && self.time_panel.visible(has_b);
                self.time_panel.set_visible(!visible, has_b);
            }
            Path => self.slice_long_path ^= true,
            Earth => self.slice_curved ^= true,
            NewRaytrace => {
                self.right_panel_open = true;
                self.ray_panel.request_new();
            }
            ClearRaster => self.select_raster(Choice::Layer(None)),
            Rays => self.map_rays.toggle_rays(),
            Returns => self.map_rays.toggle_returns(),
            DefaultStation => {
                let Some(id) = self
                    .default_station_a
                    .as_ref()
                    .filter(|id| self.locations.find_id(id).is_some())
                else {
                    return Some("Choose Station A at startup in Settings.");
                };
                self.use_station(0, id.clone(), None);
            }
        }
        // A layout command should reveal its result even in a maximized pane.
        match action {
            Interactive | Location | Slice | Timeseries | Time | NewRaytrace => {
                self.expanded = None
            }
            Path | Earth if self.expanded != Some(Expanded::Slice) => self.expanded = None,
            _ => {}
        }
        None
    }

    fn expand_shortcut(&mut self, ctx: &Context, pane: Expanded) {
        if self.view_windows.contains(pane) {
            ctx.send_viewport_cmd_to(pane.viewport_id(), egui::ViewportCommand::Focus);
        } else {
            pane.toggle(&mut self.expanded);
        }
    }
}

#[cfg(test)]
mod tests;
