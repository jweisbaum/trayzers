//! Field search, autocomplete and keyboard navigation shared by layer pickers.
use crate::i18n::tr;
use egui::{Key, Modifiers, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Dataset,
    Units,
    Parameter,
    Ray(&'static str),
}

pub(super) const RAY_FIELDS: &[&str] = &[
    "raytracer:", "frequency:", "model:", "mode:", "path:", "restriction:",
    "scope:", "power:", "hops:", "elevation:", "terrain:", "soil:", "run:", "name:",
];

impl Field {
    pub const ALL: [Self; 3] = [Self::Dataset, Self::Units, Self::Parameter];

    pub fn prefix(self) -> &'static str {
        match self {
            Self::Dataset => "dataset:",
            Self::Units => "units:",
            Self::Parameter => "parameter:",
            Self::Ray(prefix) => prefix,
        }
    }

    fn parse(word: &str) -> (Option<Self>, &str) {
        if let Some((name, value)) = word.split_once(':') {
            let field = match name.to_ascii_lowercase().as_str() {
                "dataset" => Self::Dataset,
                "units" | "unit" => Self::Units,
                "parameter" | "param" => Self::Parameter,
                "solver" | "tracer" => Self::Ray("raytracer:"),
                "freq" | "mhz" => Self::Ray("frequency:"),
                "density" | "density_model" => Self::Ray("model:"),
                "arc" => Self::Ray("path:"),
                "route" => Self::Ray("restriction:"),
                _ => {
                    let Some(&prefix) = RAY_FIELDS.iter().find(|p| p.trim_end_matches(':').eq_ignore_ascii_case(name)) else {
                        return (None, word);
                    };
                    Self::Ray(prefix)
                }
            };
            (Some(field), value)
        } else {
            (None, word)
        }
    }
}

// Accept typed equivalents of labels such as WAM-IPE, MUF(3000) and m³/m³.
pub(super) fn normalized(s: &str) -> String {
    s.to_lowercase()
        .replace(['-', '⁻', '(', ')', '^', '"'], "")
        .replace('³', "3")
        .replace('¹', "1")
        .replace("el/m3", "m3")
}

#[derive(Clone)]
pub(super) struct Item<K> {
    pub key: K,
    pub label: String,
    pub hint: String,
    pub dataset: String,
    pub units: &'static str,
    pub parameter: String,
    pub ray_fields: Vec<(&'static str, String)>,
    // Include aliases in searches, but suggest only the display names.
    dataset_search: String,
    parameter_search: String,
    free_text: String,
}

impl<K> Item<K> {
    pub fn layer(
        key: K,
        parameter: &str,
        dataset: &str,
        units: &'static str,
        hint: impl Into<String>,
    ) -> Self {
        let translated = crate::i18n::logical(parameter);
        let mut label = translated.to_owned();
        if !dataset.is_empty() {
            label.push_str(&format!(" ({dataset})"));
        }
        if !units.is_empty() {
            label.push_str(&format!(" {}", crate::i18n::logical(units)));
        }
        let hint = hint.into();
        let translated_hint = crate::i18n::logical(&hint);
        Self {
            key,
            ray_fields: Vec::new(),
            free_text: normalized(&format!("{label} {translated_hint} {parameter} {units} {hint}")),
            label: crate::i18n::display(&label),
            hint: tr(&hint).to_owned(),
            dataset: dataset.into(),
            units,
            parameter: translated.into(),
            dataset_search: normalized(dataset),
            parameter_search: normalized(&format!("{parameter} {translated}")),
        }
    }

    pub fn aliases(mut self, sources: &str, parameters: &str, text: &str) -> Self {
        self.dataset_search.push_str(&normalized(&format!(" {sources}")));
        self.parameter_search.push_str(&normalized(&format!(" {parameters}")));
        self.free_text.push_str(&normalized(&format!(" {sources} {parameters} {text}")));
        self
    }

    pub(super) fn map_key<T>(self, map: impl FnOnce(K) -> T) -> Item<T> {
        Item {
            key: map(self.key),
            label: self.label,
            hint: self.hint,
            dataset: self.dataset,
            units: self.units,
            parameter: self.parameter,
            ray_fields: self.ray_fields,
            dataset_search: self.dataset_search,
            parameter_search: self.parameter_search,
            free_text: self.free_text,
        }
    }

    pub fn with_run_name(mut self, name: &str) -> Self {
        if !name.is_empty() {
            self.ray_fields.push(("name:", name.to_owned()));
        }
        self
    }

    pub fn with_ray_fields(
        mut self,
        mut fields: Vec<(&'static str, String)>,
        solver: &str,
        mhz: f64,
        run: u64,
    ) -> Self {
        fields.extend([
            ("raytracer:", solver.to_owned()),
            ("frequency:", format!("{mhz} MHz")),
            ("run:", run.to_string()),
        ]);
        for (_, value) in &fields {
            self.free_text.push(' ');
            self.free_text.push_str(&normalized(value));
        }
        self.ray_fields = fields;
        self
    }

    fn is_ray(&self) -> bool {
        !self.value(Field::Ray("raytracer:")).is_empty()
    }

    pub fn value(&self, field: Field) -> &str {
        match field {
            Field::Dataset => &self.dataset,
            Field::Units => self.units,
            Field::Parameter => &self.parameter,
            Field::Ray(name) => self.ray_fields.iter().find(|(k,_)| *k == name)
                .map_or("", |(_, value)| value.as_str()),
        }
    }
}

/// Keep quoted names with spaces together, including while still typing them.
fn words(query: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    query
        .split(move |c: char| {
            if c == '"' {
                quoted = !quoted;
            }
            c.is_whitespace() && !quoted
        })
        .filter(|s| !s.is_empty())
}

pub(super) fn matches<'a, K>(items: &'a [Item<K>], query: &str) -> Vec<&'a Item<K>> {
    let mut rows: Vec<_> = items.iter().collect();
    for word in words(query) {
        let (field, value) = Field::parse(word);
        let value = normalized(value);
        if value.is_empty() {
            continue;
        }
        // Once a unit is complete, e.g. MHz, exclude rates such as MHz/h.
        let exact_unit =
            field == Some(Field::Units) && items.iter().any(|i| normalized(i.units) == value);
        rows.retain(|item| match field {
            Some(Field::Dataset) => item.dataset_search.contains(&value),
            Some(Field::Parameter) => item.parameter_search.contains(&value),
            Some(Field::Units) if exact_unit => {
                item.units.split(" / ").any(|u| normalized(u) == value)
            }
            Some(Field::Units) => normalized(item.units).contains(&value),
            Some(f @ Field::Ray(name)) => {
                let raw = item.value(f);
                let actual = normalized(raw);
                match name {
                    "raytracer:" if value.len() == 1 => actual.split_whitespace().next() == Some(value.as_str()),
                    "frequency:" | "hops:" | "power:" | "run:" => actual.starts_with(&value),
                    "restriction:" if value.starts_with("great") => actual.starts_with(&value),
                    // Keep searches using the old azimuth range name working.
                    "scope:" if raw == crate::raytraces::FULL_AZIMUTH_LABEL => {
                        actual.contains(&value) || "entire map".contains(&value)
                    }
                    _ => actual.contains(&value),
                }
            }
            None => item.free_text.contains(&value),
        });
    }
    rows
}

pub(super) struct Completion {
    pub label: String,
    pub query: String,
}

pub(super) fn completions<K>(query: &str, results: &[&Item<K>]) -> Vec<Completion> {
    let last = words(query).last().filter(|word| query.ends_with(word)).unwrap_or("");
    let base = &query[..query.len() - last.len()];
    let (field, partial) = Field::parse(last);
    let partial = normalized(partial);
    if let Some(field) = field {
        let mut values: Vec<_> = results
            .iter()
            .filter(|item| !matches!(field, Field::Parameter | Field::Units) || !item.is_ray())
            .flat_map(|item| {
                let limit = if field == Field::Units { usize::MAX } else { 1 };
                item.value(field).splitn(limit, " / ")
            })
            .filter(|v| !v.is_empty())
            .collect();
        values.sort_unstable();
        values.dedup();
        values.sort_by_key(|v| !normalized(v).starts_with(&partial));
        values
            .into_iter()
            .map(|v| {
                let value = if v.contains(' ') { format!("\"{v}\"") } else { v.to_owned() };
                Completion {
                    label: crate::i18n::display(v),
                    query: format!("{base}{}{value} ", field.prefix()),
                }
            })
            .collect()
    } else {
        // The slice popup mixes trajectories with physical quantities. Once
        // narrowed to non-ray layers, offer the full scientific field list.
        let rays = results.iter().any(|row| row.is_ray());
        RAY_FIELDS.iter().copied()
            .filter(|&key| results.iter().any(|row| !row.value(Field::Ray(key)).is_empty()))
            .map(Field::Ray)
            .chain(Field::ALL.into_iter().filter(|f| !rays || *f == Field::Dataset))
            .filter(|f| f.prefix().starts_with(&partial))
            .map(|f| Completion {
                label: f.prefix().to_owned(),
                query: format!("{base}{}", f.prefix()),
            })
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Search {
    pub query: String,
    pub cursor: Option<usize>,
}

/// One foreground dropdown for map rasters, algebra operands and slice layers.
/// Only construct search metadata while its contents are visible.
pub(super) fn dropdown(
    ui: &mut Ui,
    salt: &'static str,
    caption: impl Into<egui::WidgetText>,
    contents: impl FnOnce(&mut Ui, Popup),
) -> egui::Response {
    let id = ui.make_persistent_id(egui::IdSalt::new(salt));
    let requested = ui.ctx()
        .data_mut(|data| data.remove_temp::<bool>(id.with("reveal")))
        .unwrap_or(false);
    let opening = requested || !egui::ComboBox::is_open(ui.ctx(), id);
    // The combo's outer scroll area remembers its last size. If it shrinks on
    // a narrow search, new completions can push results below its clip rect.
    // Reserve room on the larger side of the button and scroll the lists inside.
    let screen = ui.ctx().content_rect();
    let y = ui.next_widget_position().y;
    let above = y - screen.top();
    let below = screen.bottom() - y - ui.spacing().interact_size.y;
    let height = (above.max(below) - 24.).clamp(155., 470.);
    let combo = egui::ComboBox::from_id_salt(salt)
        .width(ui.available_width() - 8.0)
        .truncate()
        .height(500.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(caption)
        .show_ui(ui, |ui| {
            ui.set_height(height.min(ui.available_height()));
            contents(ui, Popup { id, opening, requested });
        });
    combo.response
}

pub(super) fn layer_name(ui: &mut Ui, name: &str, hint: &str) {
    let row = ui.add(egui::Label::new(name).truncate().show_tooltip_when_elided(false));
    super::row_hint(row, name, hint);
}

pub(super) struct Popup {
    id: egui::Id,
    pub opening: bool,
    /// A settings search jump has its own scroll target.
    pub requested: bool,
}

impl Popup {
    pub fn search<'a, K>(
        &self,
        ui: &mut Ui,
        state: &mut Search,
        items: &'a [Item<K>],
        hint: &str,
    ) -> (Vec<&'a Item<K>>, Results) {
        let opening = self.opening;
        if opening {
            state.query.clear();
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let edit_id = self.id.with("search");
        let pressed = |key| {
            ui.memory(|m| m.has_focus(edit_id))
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, key))
        };
        let (down, up, tab, enter) = (
            pressed(Key::ArrowDown),
            pressed(Key::ArrowUp),
            pressed(Key::Tab),
            pressed(Key::Enter),
        );
        let mut edit = egui::TextEdit::singleline(&mut state.query)
            .id(edit_id)
            .lock_focus(true)
            .desired_width(f32::INFINITY)
            .hint_text(tr(hint))
            .show(ui);
        if opening {
            edit.response.request_focus();
        }
        let mut reset = edit.response.changed() || opening;
        let rows = matches(items, &state.query);
        // A prefix like "par" may match no labels. Keep the field choices
        // scoped to the previous terms instead of falling back to all fields.
        let suggestions = if rows.is_empty() {
            let last = words(&state.query).last().unwrap_or("");
            let base = state.query.strip_suffix(last).unwrap_or(&state.query);
            completions(&state.query, &matches(items, base))
        } else {
            completions(&state.query, &rows)
        };
        let mut complete = if tab { suggestions.first() } else { None };
        if !suggestions.is_empty() {
            let mut area = egui::ScrollArea::vertical()
                .id_salt("completions")
                .max_height((ui.available_height() * 0.32).clamp(48., 116.))
                .auto_shrink([false, true]);
            if reset {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                    for s in &suggestions {
                        if ui.add(egui::Button::selectable(false, &s.label).truncate())
                            .on_hover_text(&s.label).clicked() {
                            complete = Some(s);
                        }
                    }
                });
            });
        }
        if let Some(s) = complete {
            state.query.clone_from(&s.query);
            let end = egui::text::CCursor::new(state.query.chars().count());
            edit.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            edit.state.store(ui.ctx(), edit_id);
            edit.response.request_focus();
            ui.ctx().request_repaint();
            reset = true;
        }

        ui.separator();
        if reset {
            state.cursor = None;
        }

        (rows, Results { edit: edit.response.response, reset, up, down, enter })
    }
}

pub(super) struct Results {
    edit: egui::Response,
    reset: bool,
    up: bool,
    down: bool,
    enter: bool,
}

pub(super) struct Selection {
    pub highlighted: Option<bool>,
    pub activate: bool,
}

impl Results {
    /// Highlight the keyboard cursor when present, otherwise the current selection.
    pub fn show<T>(
        self,
        ui: &mut Ui,
        state: &mut Search,
        choices: Vec<T>,
        empty: &str,
        mut draw: impl FnMut(&mut Ui, T, Selection) -> egui::Response,
    ) {
        let Self { edit, reset, up, down, enter } = self;
        let count = choices.len();
        if count == 0 {
            ui.weak(tr(empty));
            state.cursor = None;
            return;
        }
        state.cursor = state.cursor.filter(|&i| i < count);
        if down {
            state.cursor = Some(state.cursor.map_or(0, |i| (i + 1).min(count - 1)));
        } else if up {
            state.cursor = Some(state.cursor.unwrap_or(count).saturating_sub(1));
        }
        let mut list = egui::ScrollArea::vertical()
            .id_salt("results")
            .max_height(ui.available_height().max(64.))
            .auto_shrink([false, true]);
        if reset {
            list = list.vertical_scroll_offset(0.0);
        }
        list.show(ui, |ui| {
            for (index, choice) in choices.into_iter().enumerate() {
                let highlighted = state.cursor.map(|i| i == index);
                let activate = enter && state.cursor.unwrap_or(0) == index;
                let row = draw(ui, choice, Selection { highlighted, activate });
                if (row.clicked() || activate) && ui.will_parent_close() {
                    edit.surrender_focus();
                    break;
                }
                if (up || down) && highlighted == Some(true) {
                    row.scroll_to_me(None);
                }
                if row.changed() || activate {
                    edit.request_focus();
                }
            }
        });
    }
}

#[test]
fn translated_search_preserves_original_names_and_user_data() {
    for code in ["fr", "ja", "ar", "he"] {
        crate::i18n::with_language(code, || {
            let items = [Item::layer((), "Electron density", "My site", "el/m³", "")];
            let translated = crate::i18n::logical("Electron density");
            assert_ne!(translated, "Electron density");
            for name in ["Electron density", translated] {
                assert_eq!(matches(&items, name).len(), 1);
                assert_eq!(matches(&items, &format!("parameter:\"{name}\"")).len(), 1);
            }
            assert_eq!(items[0].dataset, "My site");
            assert!(items[0].label.contains("My site"));
        });
    }
}

#[cfg(test)]
pub(super) mod input {
    use egui::{Event, Key, Modifiers, Pos2};
    pub fn click(pos: Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    pub fn key(key: Key) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    }
}
