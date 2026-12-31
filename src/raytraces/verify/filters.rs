//! Link filters shared by verification setup and completed results.
use crate::dropdown::DropdownUi;
use crate::units::WithUnit;
use super::data::Point;
use crate::{
    geo::{maidenhead, LatLon},
    i18n::tr,
    locations::SavedLocation,
    places::{self, Mode},
};
use egui::Ui;
use hf_raytracers::Geo;

#[derive(Clone, Copy, Default)]
pub struct LocationSources<'a> {
    pub stations: [Option<LatLon>; 2],
    pub saved: &'a [SavedLocation],
}

#[derive(Default, Debug, PartialEq)]
pub(super) enum Area {
    #[default]
    Anywhere,
    Grid(String),
    Radius {
        center: LatLon,
        km: u32,
        label: String,
    },
}

impl Area {
    pub(super) fn contains(&self, point: Point, locator: &str) -> bool {
        match self {
            Self::Anywhere => true,
            // Site locators and grid filters are both normalized to uppercase.
            Self::Grid(grid) => locator.starts_with(grid),
            Self::Radius { center, km, .. } => {
                point.geo().distance(Geo::new(center.lat, center.lon)) <= f64::from(*km)
            }
        }
    }
}

#[derive(Default, Debug, PartialEq, Clone, Copy)]
pub(super) struct PathLength {
    pub min: Option<u32>,
    pub max: Option<u32>,
}

impl PathLength {
    pub fn contains(self, km: f64) -> bool {
        self.min.is_none_or(|min| km >= f64::from(min))
            && self.max.is_none_or(|max| km <= f64::from(max))
    }

    fn summary(self) -> Option<String> {
        let range = match (self.min, self.max) {
            (None, None) => return None,
            (None, Some(max)) => format!("≤ {max}"),
            (Some(min), None) => format!("≥ {min}"),
            (Some(min), Some(max)) => format!("{min}–{max}"),
        };
        Some(format!("{} {range} km", tr("Path length")))
    }
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct LinkFilters {
    pub send: Area,
    pub receive: Area,
    pub length: PathLength,
}

impl LinkFilters {
    pub fn summary(&self) -> String {
        [("TX", &self.send), ("RX", &self.receive)]
            .into_iter()
            .filter_map(|(end, area)| match area {
                Area::Anywhere => None,
                Area::Grid(grid) => Some(format!("{end} · {grid}")),
                Area::Radius { km, label, .. } => Some(format!("{end} · {label} · {km} km")),
            })
            .chain(self.length.summary())
            .collect::<Vec<_>>()
            .join("     ")
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Anywhere,
    Grid,
    Radius,
}

impl Kind {
    fn label(self) -> &'static str {
        tr(match self {
            Self::Anywhere => "Anywhere",
            Self::Grid => "Maidenhead square",
            Self::Radius => "Radius",
        })
    }
}

struct Choice {
    label: String,
    detail: String,
    center: LatLon,
}

impl Choice {
    fn new(label: String, center: LatLon) -> Self {
        let detail = format!(
            "{}  ·  {:.4}°, {:.4}°",
            maidenhead::encode(center, 6),
            center.lat,
            center.lon
        );
        Self {
            label,
            detail,
            center,
        }
    }

    fn manual(query: &str) -> Option<Self> {
        let found = [Mode::LatLon, Mode::Grid, Mode::H3]
            .into_iter()
            .find_map(|mode| places::parse(mode, query))?;
        Some(Self::new(found.label, found.center))
    }
}

impl LocationSources<'_> {
    fn search(&self, query: &str) -> Vec<Choice> {
        let query = query.trim();
        let lower = query.to_lowercase();
        let mut matches = Vec::new();
        if let Some(hit) = Choice::manual(query) {
            matches.push(hit);
        }
        for (station, location) in ["Station A", "Station B"].into_iter().zip(self.stations) {
            if let Some(center) = location {
                let name = format!("{} · {}", tr(station), maidenhead::encode(center, 6));
                if name.to_lowercase().contains(&lower) {
                    matches.push(Choice::new(name, center));
                }
            }
        }
        for saved in self.saved {
            if saved.name.to_lowercase().contains(&lower)
                || saved.locator().to_lowercase().contains(&lower)
            {
                matches.push(Choice::new(saved.name.clone(), saved.center));
            }
        }
        if !query.is_empty() {
            matches.extend(
                places::place_candidates(query)
                    .into_iter()
                    .take(50)
                    .map(|found| Choice::new(found.label, found.center)),
            );
        }
        matches
    }
}

struct Endpoint {
    kind: Kind,
    grid: String,
    query: String,
    choice: Option<Choice>,
    km: u32,
}

impl Default for Endpoint {
    fn default() -> Self {
        Self {
            kind: Kind::Anywhere,
            grid: String::new(),
            query: String::new(),
            choice: None,
            km: 100,
        }
    }
}

impl Endpoint {
    fn resolve(&self) -> Option<Area> {
        Some(match self.kind {
            Kind::Anywhere => Area::Anywhere,
            Kind::Grid => {
                let grid = self.grid.trim().to_ascii_uppercase();
                maidenhead::decode(&grid)?;
                Area::Grid(grid)
            }
            Kind::Radius => {
                let manual;
                let selected = match &self.choice {
                    Some(choice) if choice.label == self.query => choice,
                    _ => {
                        manual = Choice::manual(&self.query)?;
                        &manual
                    }
                };
                Area::Radius {
                    center: selected.center,
                    label: selected.label.clone(),
                    km: self.km,
                }
            }
        })
    }

    fn ui(&mut self, ui: &mut Ui, title: &str, sources: LocationSources<'_>) {
        ui.push_id(title, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr(title));
                egui::ComboBox::from_id_salt("area")
                    .width(155.)
                    .selected_text(self.kind.label())
                    .show_ui(ui, |ui| {
                        for kind in [Kind::Anywhere, Kind::Grid, Kind::Radius] {
                            ui.dropdown_value(&mut self.kind, kind, kind.label());
                        }
                    });
                if self.kind == Kind::Radius {
                    ui.add(
                        egui::DragValue::new(&mut self.km)
                            .range(1..=20020)
                            .with_unit(" km"),
                    );
                }
            });
            match self.kind {
                Kind::Anywhere => {}
                Kind::Grid => {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.grid)
                            .hint_text(Mode::Grid.hint())
                            .desired_width(190.),
                    );
                    if self.resolve().is_none() {
                        ui.small(tr("Enter a valid Maidenhead locator."));
                    }
                }
                Kind::Radius => {
                    let chosen = crate::library::picker(
                        ui,
                        ui.scope_id().with("center"),
                        &mut self.query,
                        "Location search",
                        |q| sources.search(q),
                        |hit| {
                            (
                                &hit.label,
                                &hit.detail,
                                self.choice.as_ref().is_some_and(|c| {
                                    c.center == hit.center && c.label == hit.label
                                }),
                            )
                        },
                    );
                    if let Some(hit) = chosen {
                        self.choice = Some(hit);
                    } else if self.choice.as_ref().is_some_and(|c| c.label != self.query) {
                        self.choice = None;
                    }
                    if let Some(choice) = &self.choice {
                        ui.small(&choice.detail);
                    } else if let Some(hit) = Choice::manual(&self.query) {
                        ui.small(hit.detail);
                    } else {
                        ui.small(tr("Choose a location or enter coordinates."));
                    }
                }
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum LengthMode {
    Off,
    AtMost,
    Between,
    AtLeast,
}

struct LengthEditor {
    mode: LengthMode,
    min: u32,
    max: u32,
}

impl Default for LengthEditor {
    fn default() -> Self {
        Self {
            mode: LengthMode::Off,
            min: 1000,
            max: 3000,
        }
    }
}

impl LengthEditor {
    fn resolve(&self) -> PathLength {
        use LengthMode::*;
        PathLength {
            min: matches!(self.mode, AtLeast | Between).then_some(self.min),
            max: matches!(self.mode, AtMost | Between).then_some(self.max),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        use LengthMode::*;
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr("Path length"));
            ui.selectable_value(&mut self.mode, Off, tr("Off"));
            ui.selectable_value(&mut self.mode, AtMost, "≤")
                .on_hover_text(tr("at most"));
            ui.selectable_value(&mut self.mode, Between, tr("Between"));
            ui.selectable_value(&mut self.mode, AtLeast, "≥")
                .on_hover_text(tr("at least"));
            let distance = |ui: &mut Ui, km: &mut u32| {
                ui.add(
                    egui::DragValue::new(km)
                        .range(0..=20020)
                        .speed(5.)
                        .with_unit(" km"),
                )
                .changed()
            };
            if matches!(self.mode, AtLeast | Between) && distance(ui, &mut self.min) {
                self.max = self.max.max(self.min);
            }
            if self.mode == Between {
                ui.label("–");
            }
            if matches!(self.mode, AtMost | Between) && distance(ui, &mut self.max) {
                self.min = self.min.min(self.max);
            }
        });
    }
}

#[derive(Default)]
pub(super) struct Editor {
    send: Endpoint,
    receive: Endpoint,
    length: LengthEditor,
}

impl Editor {
    pub fn resolve(&self) -> Option<LinkFilters> {
        Some(LinkFilters {
            send: self.send.resolve()?,
            receive: self.receive.resolve()?,
            length: self.length.resolve(),
        })
    }

    pub fn ui(&mut self, ui: &mut Ui, sources: LocationSources<'_>) {
        ui.columns(2, |columns| {
            self.send.ui(&mut columns[0], "Transmitter", sources);
            self.receive.ui(&mut columns[1], "Receiver", sources);
        });
        self.length.ui(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_is_an_area_and_requires_a_valid_locator() {
        let mut editor = Editor::default();
        assert_eq!(editor.resolve(), Some(LinkFilters::default()));
        editor.send.kind = Kind::Grid;
        for invalid in ["", "FM1", "FM19zz", "SS00aa", "FM19pj0"] {
            editor.send.grid = invalid.into();
            assert!(editor.resolve().is_none());
        }
        for grid in ["fm", "Fm19", " FM19pj ", "FM19pj00"] {
            editor.send.grid = grid.into();
            let filters = editor.resolve().unwrap();
            assert_eq!(filters.send, Area::Grid(grid.trim().to_ascii_uppercase()));
            assert_eq!(filters.receive, Area::Anywhere);
        }
    }

    #[test]
    fn radius_center_accepts_stations_saved_places_and_manual_locations() {
        let center = LatLon::new(40., -74.);
        let mut saved = SavedLocation::unsaved(center);
        saved.name = "My home".into();
        let sources = LocationSources {
            stations: [None, Some(center)],
            saved: &[saved],
        };
        assert_eq!(sources.search("")[0].center, center);
        let hit = sources.search("my home").remove(0);
        let mut end = Endpoint {
            kind: Kind::Radius,
            query: hit.label.clone(),
            choice: Some(hit),
            ..Default::default()
        };
        assert!(matches!(end.resolve(),Some(Area::Radius {center:c,..}) if c == center));
        end.query = "unfinished text".into();
        assert_eq!(end.resolve(), None);
        end.query = "40, -74".into();
        assert!(matches!(end.resolve(),Some(Area::Radius {center:c,..}) if c == center));
        assert!(sources
            .search("Berlin")
            .iter()
            .any(|c| c.label.contains("Berlin")));
        assert_eq!(
            sources.search("fm19pj")[0].center,
            maidenhead::decode("FM19pj").unwrap()
        );
    }
}
