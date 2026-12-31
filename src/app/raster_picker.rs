//! Search the layer catalogue without loading or computing any raster grids.

use crate::i18n::tr;
use super::layer_picker::{self, normalized, Item, Search};
use super::{raster_algebra::Operation, DensitySource, Raster};
use crate::geomag::MagLayer;
use crate::realtime::ProfileLayer;
use egui::{RichText, Ui};

// The dropdown, selected operands and slice selector all use the same caption.
// Keep the search fields separate so e.g. a parameter search ignores the source.
struct Description<'a> {
    parameter: &'a str,
    dataset: String,
    units: &'static str,
    sources: &'static str,
    aliases: &'static str,
    model_hint: Option<&'static str>,
}

impl<'a> Description<'a> {
    fn new(raster: Raster, models: &'a [crate::ionomodel::Entry]) -> Option<Self> {
        use Raster::*;
        let config_name =
            |e: &crate::ionomodel::Entry| format!("{}, {}", e.config.name, e.config.model.label());
        let config;
        let mut model_hint = None;
        let (dataset, sources, units, parameter, aliases) = match raster {
            Raytrace(k) => {
                config = k.dataset();
                (config.as_str(), "Raytracing", k.unit(), k.parameter(), "")
            }
            Aurora => ("OVATION", "NOAA SWPC", "%", "Aurora probability", "aurora"),
            Drap => (
                "D-RAP",
                "NOAA SWPC",
                "MHz",
                "D-region absorption",
                "highest affected frequency HAF",
            ),
            Tec => ("GloTEC", "NOAA SWPC", "TECU", "TEC", "total electron content"),
            Fof2 => ("GloTEC", "NOAA SWPC", "MHz", "foF2", "F2 critical frequency"),
            Gim => ("GIM", "UPC IonSAT IONEX", "TECU", "TEC", "total electron content"),
            WamipeTec => ("WAM-IPE", "NOAA NOMADS ipe05", "TECU", "TEC", "total electron content"),
            WamipeFof2 => ("WAM-IPE", "NOAA NOMADS ipe05", "MHz", "foF2", "F2 critical frequency"),
            Glotec(k) | Wamipe(k) => {
                let (name, source) = if matches!(raster, Glotec(_)) {
                    ("GloTEC", "NOAA SWPC")
                } else {
                    ("WAM-IPE", "NOAA NOMADS ipe05")
                };
                let parameter =
                    k.label().split(" (GloTEC)").next()?.split(" from GloTEC").next()?;
                (name, source, k.unit(), parameter, k.key())
            }
            WamProfile(k) => {
                let (parameter, unit) = match k {
                    ProfileLayer::FoE => ("foE", "MHz"),
                    ProfileLayer::HmE => ("hmE", "km"),
                    ProfileLayer::FoF1 => ("foF1", "MHz"),
                    ProfileLayer::HmF1 => ("hmF1", "km"),
                    ProfileLayer::YmF2 => ("F2 bottomside semi-thickness", "km"),
                };
                ("WAM-IPE", "NOAA NOMADS ipe10 profiles", unit, parameter, k.key())
            }
            Magnetic(k) => {
                let (dataset, parameter) = match k {
                    MagLayer::GeospaceDb => ("Geospace", "Magnetic disturbance ΔB"),
                    MagLayer::Efield1d => ("SECS", "Geoelectric field 1-D"),
                    MagLayer::Efield3d => ("SECS", "Geoelectric field 3-D"),
                };
                (dataset, "NOAA SWPC", k.unit(), parameter, k.key())
            }
            SoilMoisture => {
                ("ECMWF", "IFS", "m³/m³", "Soil moisture content", "swvl1 volumetric soil water")
            }
            ClimCcir => ("CCIR", "", "MHz", "foF2 median", "F2 critical frequency"),
            ClimUrsi => ("URSI-88", "", "MHz", "foF2 median", "F2 critical frequency"),
            ClimFoes => ("VOACAP", "", "MHz", "Sporadic E foEs", "critical frequency"),
            ClimNoiseAtmos => ("CCIR 322", "", "dB", "Atmospheric noise", "noise figure"),
            ClimNoiseTotal => ("CCIR 322 + ITU-R P.372", "", "dB", "Total noise", "noise figure"),
            AnomGlotecCcir => ("GloTEC vs CCIR", "NOAA SWPC CCIR", "%", "foF2 anomaly", ""),
            AnomGlotecUrsi => ("GloTEC vs URSI-88", "NOAA SWPC URSI-88", "%", "foF2 anomaly", ""),
            AnomWamipeCcir => ("WAM-IPE vs CCIR", "NOAA NOMADS CCIR", "%", "foF2 anomaly", ""),
            AnomWamipeUrsi => {
                ("WAM-IPE vs URSI-88", "NOAA NOMADS URSI-88", "%", "foF2 anomaly", "")
            }
            AnomSwpcTec => {
                ("WAM-IPE", "NOAA SWPC", "TECU", "TEC anomaly", "total electron content")
            }
            AnomSwpcMuf => {
                ("WAM-IPE", "NOAA SWPC", "MHz", "MUF anomaly", "maximum usable frequency")
            }
            Density(source) => {
                config = match source {
                    DensitySource::Saved(slot) => {
                        let e = models.iter().find(|e| e.slot == slot)?;
                        if !crate::ionomodel::supports_density(&e.config) {
                            return None;
                        }
                        config_name(e)
                    }
                    DensitySource::WamIpe => "WAM-IPE live".into(),
                    DensitySource::Builtin(model) => model.label().into(),
                };
                let provider =
                    if source == DensitySource::WamIpe { "NOAA NOMADS ipe10" } else { "" };
                (
                    config.as_str(),
                    provider,
                    "el/m³ / TECU",
                    "Electron density",
                    "Ne 3D vertical TEC electron content",
                )
            }
            Model(k) => {
                let e = models.iter().find(|e| e.slot == k.slot)?;
                let o = e.outputs.get(k.out as usize)?;
                config = config_name(e);
                model_hint = Some(o.hint);
                (config.as_str(), "", o.unit, o.label.as_str(), o.key)
            }
        };
        let units = if units.is_empty() { "unitless" } else { units };
        Some(Self { parameter, dataset: dataset.into(), units, sources, aliases, model_hint })
    }

    fn label(&self) -> String {
        crate::i18n::display(&format!(
            "{} ({}) {}",
            crate::i18n::logical(self.parameter), self.dataset, crate::i18n::logical(self.units)
        ))
    }
}

/// Keep the raw labels with a prepared grid so a language change applies
/// immediately and pointer movement never needs to query the model registry.
pub(super) struct Readout {
    pub parameter: String,
    pub dataset: String,
    pub unit: &'static str,
}

impl Readout {
    pub fn title(&self) -> String {
        if self.dataset.is_empty() {
            return tr(&self.parameter).to_owned();
        }
        let name = crate::i18n::logical(&self.parameter);
        crate::i18n::display(&format!("{name} ({})", self.dataset))
    }
}

impl Raster {
    fn models(self) -> Vec<crate::ionomodel::Entry> {
        match self {
            Raster::Model(_) | Raster::Density(DensitySource::Saved(_)) => {
                crate::ionomodel::entries()
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn readout(self, density: &super::raster_density::State) -> Readout {
        let models = self.models();
        let Some(d) = Description::new(self, &models) else {
            return Readout { parameter: self.slice_title(), dataset: String::new(), unit: "" };
        };
        let (parameter, unit) = match self {
            Self::Density(source) => match density.unit(source, false) {
                "TECU" => ("Vertical electron content", "TECU"),
                unit => (d.parameter, unit),
            },
            _ => (d.parameter, d.units),
        };
        Readout { parameter: parameter.to_owned(), dataset: d.dataset, unit }
    }

    pub(super) fn label(self) -> String {
        Description::new(self, &self.models()).map_or_else(|| self.slice_title(), |d| d.label())
    }
}

pub(super) fn raster_item<K>(
    key: K,
    raster: Raster,
    models: &[crate::ionomodel::Entry],
) -> Option<Item<K>> {
    let description = Description::new(raster, models)?;
    let Description { parameter, dataset, units, sources, aliases, model_hint } = description;
    let hint = model_hint.map(str::to_owned).unwrap_or_else(|| raster.hint());
    // Continue to find older names such as "WAM-IPE foF2 from NmF2".
    let alternate = match raster {
        Raster::Model(_) | Raster::Density(DensitySource::Saved(_)) => String::new(),
        _ => raster.slice_title(),
    };
    let category = raster.category().label();
    let item = Item::layer(key, parameter, &dataset, units, hint).aliases(
        sources,
        aliases,
        &format!("{category} {alternate}"),
    );
    Some(match raster {
        Raster::Raytrace(o) => item.with_run_name(&o.name),
        _ => item,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) enum Choice {
    Layer(Option<Raster>),
    Algebra(Operation),
}

pub(super) enum Mode<'a> {
    Main,
    Operand,
    Multiple(&'a mut Vec<Raster>),
}

pub(super) fn units(r: Raster) -> Option<&'static str> {
    let models =
        if matches!(r, Raster::Model(_)) { crate::ionomodel::entries() } else { Vec::new() };
    Description::new(r, &models).map(|d| d.units)
}

#[derive(Default)]
pub(super) struct Picker {
    search: Search,
    items: Vec<Item<Raster>>,
}

impl Picker {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        all: &[Raster],
        current: Choice,
        mut mode: Mode<'_>,
    ) -> Choice {
        let mut pick = current;
        let caption = match current {
            _ if matches!(mode, Mode::Multiple(_)) => tr("Select layers…").to_owned(),
            Choice::Layer(None) => tr("None").to_owned(),
            Choice::Layer(Some(r)) => r.label(),
            Choice::Algebra(op) => tr(op.label()).to_owned(),
        };
        let main = matches!(mode, Mode::Main);
        let button = layer_picker::dropdown(ui, "raster_layer", &caption, |ui, popup| {
            // A run can finish or be replaced while this popup is open.
            if popup.opening || self.items.iter().map(|item| item.key).ne(all.iter().copied()) {
                self.search.cursor = None;
                let models = crate::ionomodel::entries();
                self.items = all.iter().filter_map(|&r| raster_item(r, r, &models)).collect();
            }
            let (rows, results) =
                popup.search(ui, &mut self.search, &self.items, "Search rasters or choose a field");
            let query = self.search.query.trim();
            let mut choices = Vec::new();
            if query.is_empty() && !matches!(mode, Mode::Multiple(_)) {
                choices.push((Choice::Layer(None), None));
            }
            if matches!(mode, Mode::Main) {
                let filter = normalized(query);
                for op in Operation::ALL {
                    let name = normalized(&format!("Raster Algebra {} {} {}", op.label(),
                        crate::i18n::logical("Raster Algebra"), crate::i18n::logical(op.label())));
                    if filter.split_whitespace().all(|word| name.contains(word)) {
                        choices.push((Choice::Algebra(op), None));
                    }
                }
            }
            choices.extend(rows.into_iter().map(|i| (Choice::Layer(Some(i.key)), Some(i))));
            if popup.opening && !popup.requested && !matches!(mode, Mode::Multiple(_)) {
                self.search.cursor = choices.iter().position(|(choice, _)| *choice == current);
            }
            let mut category = None;
            let mut algebra_heading = false;
            results.show(
                ui,
                &mut self.search,
                choices,
                "No matching rasters",
                |ui, (choice, item), selection| {
                    let (text, hint) = match choice {
                        Choice::Layer(None) => (tr("None").into(), ""),
                        Choice::Algebra(op) => {
                            if !algebra_heading {
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(tr("Raster Algebra"))
                                        .small()
                                        .strong()
                                        .color(ui.visuals().hyperlink_color),
                                );
                                algebra_heading = true;
                            }
                            (tr(op.label()).to_owned(), op.hint())
                        }
                        Choice::Layer(Some(r)) => {
                            let item = item.expect("layer row has metadata");
                            let group = r.category();
                            if category != Some(group) {
                                category = Some(group);
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(tr(group.label()))
                                        .small()
                                        .strong()
                                        .color(group.color()),
                                );
                            }
                            let text = if matches!(r, Raster::Raytrace(k) if k.empty) {
                                format!("{} · {}", item.label, tr("empty"))
                            } else {
                                item.label.clone()
                            };
                            (text, item.hint.as_str())
                        }
                    };
                    let highlight = selection.highlighted.unwrap_or(choice == pick);
                    let keyboard = selection.activate;
                    let row = if let Mode::Multiple(selected) = &mut mode {
                        let Choice::Layer(Some(layer)) = choice else { unreachable!() };
                        let position = selected.iter().position(|&r| r == layer);
                        let mut checked = position.is_some();
                        let mut row = ui.checkbox(&mut checked, &text);
                        if row.changed() || keyboard {
                            if let Some(i) = position {
                                selected.remove(i);
                            } else {
                                selected.push(layer);
                            }
                        }
                        if highlight {
                            row = row.highlight();
                        }
                        row
                    } else {
                        let row = ui.selectable_label(highlight, &text);
                        crate::dropdown::reveal_selected(&row, !popup.requested && choice == current);
                        if main {
                            super::find::raster_row(&row, choice);
                        }
                        if row.clicked() || keyboard {
                            pick = choice;
                            ui.close();
                        }
                        row
                    };
                    super::row_hint(row, &text, tr(hint))
                },
            );
        });
        if main {
            super::find::picker_button(super::find::Picker::Raster, &button);
        } else {
            button.on_hover_text(&caption);
        }
        pick
    }
}

#[cfg(test)]
mod tests {
    use super::layer_picker::input::{click, key};
    use super::layer_picker::{completions, matches, Field};
    use super::*;
    use egui::{Event, Key, Pos2, Rect};
    fn test_item(raster: Raster, models: &[crate::ionomodel::Entry]) -> Option<Item<Raster>> {
        raster_item(raster, raster, models)
    }

    #[test]
    fn fields_match_their_own_metadata_and_combine_with_text() {
        let items: Vec<_> = Raster::all()
            .into_iter()
            .filter(|r| !matches!(r, Raster::Model(_) | Raster::Density(DensitySource::Saved(_))))
            .map(|r| test_item(r, &[]).unwrap())
            .collect();
        let mut names = std::collections::HashSet::new();
        for item in &items {
            assert_eq!(item.label, format!("{} ({}) {}", item.parameter, item.dataset, item.units));
            assert_eq!(item.key.label(), item.label);
            assert!(names.insert(&item.label), "duplicate {}", item.label);
        }
        assert_eq!(
            Raster::Density(DensitySource::WamIpe).label(),
            "Electron density (WAM-IPE live) el/m³ / TECU"
        );
        let find = |q| matches(&items, q).into_iter().map(|i| i.key).collect::<Vec<_>>();
        assert_eq!(find("dataset:glotec units:mhz parameter:foF2"), [Raster::Fof2]);
        assert_eq!(find("dataset:wamipe PARAM:foE"), [Raster::WamProfile(ProfileLayer::FoE)]);
        let live = Raster::Density(DensitySource::WamIpe);
        assert_eq!(find("dataset:WAM-IPE").first(), Some(&live));
        assert_eq!(find("realtime electron density from WAM-IPE").first(), Some(&live));
        assert_eq!(find("live wamipe density"), [live]);
        assert_eq!(
            find("dataset:wamipe PARAM:Ne units:m^-3"),
            [Raster::Density(DensitySource::WamIpe)]
        );
        assert_eq!(
            find("dataset:wamipe parameter:\"electron density\" units:TECU"),
            [Raster::Density(DensitySource::WamIpe)]
        );
        assert_eq!(find("parameter:\"electron density\" units:m^-3").len(), 4);
        assert!(find("dataset:NEDM parameter:\"electron density\"").is_empty());
        assert_eq!(find("units:m3/m3"), [Raster::SoilMoisture]);
        assert_eq!(find("unit:tecu dataset:UPC"), [Raster::Gim]);
        assert_eq!(find("dataset:GloTEC parameter:\"total electron content\""), [Raster::Tec]);
        assert_eq!(
            find("parameter:hmf2-rate dataset:WAM-IPE"),
            [Raster::Wamipe(crate::realtime::GlotecLayer::HmF2Rate)]
        );
        assert_eq!(find("aurora probability"), [Raster::Aurora]);
        assert_eq!(
            find("nomads units:km semi-thickness"),
            [Raster::WamProfile(ProfileLayer::YmF2)]
        );
        assert!(find("dataset:MHz").is_empty());
        assert!(find("parameter:GloTEC").is_empty());
        assert!(find("dataset:ECMWF units:km").is_empty());
    }

    #[test]
    fn saved_model_outputs_use_the_config_name_model_and_output_fields() {
        use crate::ionoconfig::{IonoConfig, ModelType};
        use crate::ionomodel::{Entry, ModelLayer, Output};
        let model = ModelType::Iri2026;
        let entry = Entry {
            slot: 7,
            config: IonoConfig {
                id: "test".into(),
                name: "Morning map".into(),
                model,
                values: model.defaults(),
                saved_at: String::new(),
                sami3: None,
                archive: None,
                capture: None,
            },
            outputs: vec![Output::new(
                "hmf2",
                "F2 peak height",
                "km",
                150.,
                450.,
                "Height of maximum density",
            )],
        };
        let r = Raster::Model(ModelLayer { slot: 7, out: 0 });
        let density = Raster::Density(DensitySource::Saved(entry.slot));
        let mut saved = entry.clone();
        let item = test_item(density, std::slice::from_ref(&saved)).unwrap();
        assert_eq!(item.label, "Electron density (Morning map, IRI-2026) el/m³ / TECU");
        assert_eq!(matches(&[item], "dataset:morning parameter:ne units:tecu").len(), 1);
        saved.config.values.insert("ne".into(), crate::ionoconfig::Val::Toggle(false));
        assert!(test_item(density, &[saved]).is_none());
        let items = [test_item(r, &[entry]).unwrap()];
        assert_eq!(items[0].label, "F2 peak height (Morning map, IRI-2026) km");
        assert_eq!(matches(&items, r#"dataset:"Morning map" parameter:hmf2 units:km"#).len(), 1);
        assert_eq!(matches(&items, "dataset:iri2026 density").len(), 1);
        assert!(matches(&items, "parameter:iri").is_empty());
    }

    #[test]
    fn completions_preserve_filters_and_quote_multiword_names() {
        let items = [Raster::ClimNoiseTotal, Raster::ClimNoiseAtmos, Raster::Drap]
            .map(|r| test_item(r, &[]).unwrap());
        let choices = |q: &str| completions(q, &matches(&items, q));
        assert_eq!(choices("units:dB par")[0].query, "units:dB parameter:");
        let values = choices("units:dB parameter:tot");
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].query, "units:dB parameter:\"Total noise\" ");
        assert_eq!(matches(&items, &values[0].query)[0].key, Raster::ClimNoiseTotal);
        assert_eq!(choices("dataset:D-RAP units:")[0].label, "MHz");
    }

    #[test]
    fn popup_focuses_completes_and_selects_without_moving_controls_below() {
        let ctx = egui::Context::default();
        let mut picker = Picker::default();
        let center = crate::geo::LatLon::new(40., -75.);
        let runs = crate::raytraces::map::State::test_ensemble(center);
        let mut all = Raster::all();
        all.extend(runs.outputs(center, true).map(Raster::Raytrace));
        let mut current = Some(Raster::Aurora);
        let mut frame = |events: Vec<Event>| {
            let mut below = Rect::NOTHING;
            let mut button = Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 720.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(290.);
                    let id = ui.make_persistent_id(egui::IdSalt::new("raster_layer"));
                    if let Choice::Layer(r) =
                        picker.show(ui, &all, Choice::Layer(current), Mode::Main)
                    {
                        current = r;
                    }
                    button = ui.ctx().read_response(id).unwrap().rect;
                    let r = ui.button("Under the dropdown");
                    assert!(!r.clicked());
                    below = r.rect;
                },
            );
            output.textures_delta.clear();
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect();
            (button.center(), below, labels, current, picker.search.query.clone())
        };
        let (button, before, ..) = frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        let (_, after, labels, ..) = frame(vec![]);
        assert_eq!(before, after);
        let [dataset, units, parameter] =
            Field::ALL.map(|field| labels.iter().find(|(l, _)| l == field.prefix()).unwrap().1);
        assert!(dataset.y < units.y && units.y < parameter.y);
        frame(click(dataset, true));
        assert_eq!(frame(click(dataset, false)).4, "dataset:");
        let (_, _, labels, ..) = frame(vec![]);
        let [ccir, noise] =
            ["CCIR", "CCIR 322"].map(|name| labels.iter().find(|(l, _)| l == name).unwrap().1);
        assert!(ccir.y < noise.y);
        frame(vec![Event::Text("Glo".into())]);
        assert_eq!(frame(key(Key::Tab)).4, "dataset:GloTEC ");
        frame(vec![Event::Text("units:MHz parameter:fof2".into())]);
        let (_, _, labels, ..) = frame(vec![]);
        let result = labels.iter().find(|(l, _)| l.starts_with("foF2 (GloTEC) MHz")).unwrap().1;
        frame(click(result, true));
        assert_eq!(frame(click(result, false)).3, Some(Raster::Fof2));
        let (button, _, labels, ..) = frame(vec![]);
        assert!(!labels.iter().any(|(l, _)| l == "dataset:"));
        frame(click(button, true));
        frame(click(button, false));
        assert_eq!(frame(vec![Event::Text("no such raster".into())]).4, "no such raster");
        assert_eq!(frame(key(Key::Escape)).3, Some(Raster::Fof2));
        frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        frame(vec![Event::Text("soil moisture".into())]);
        assert_eq!(frame(key(Key::Enter)).3, Some(Raster::SoilMoisture));
        let (button, ..) = frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        frame(vec![Event::Text("wamipe".into())]);
        let (_, _, labels, ..) = frame(vec![]);
        let live = Raster::Density(DensitySource::WamIpe);
        let result = labels.iter().find(|(l, _)| l.starts_with(&live.label())).unwrap().1;
        frame(click(result, true));
        assert_eq!(frame(click(result, false)).3, Some(live));
        let (button, ..) = frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        frame(vec![Event::Text("dataset:GloTEC".into())]);
        frame(key(Key::ArrowDown));
        frame(key(Key::ArrowDown));
        assert_eq!(frame(key(Key::Enter)).3, Some(Raster::Fof2));
        let (button, ..) = frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        let (_, _, rows, ..) = frame(vec![]);
        let selected = rows.iter().find(|(l, p)| l == &Raster::Fof2.label() && p.y > before.bottom()).unwrap().1;
        // Scroll back up from the selected raster to None.
        frame(vec![
            Event::PointerMoved(selected),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., 600.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        for _ in 0..20 { frame(vec![]); }
        let (_, _, labels, ..) = frame(vec![]);
        let none = labels.iter().find(|(l, _)| l == "None").unwrap().1;
        frame(click(none, true));
        assert_eq!(frame(click(none, false)).3, None);
        let (button, ..) = frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        frame(vec![Event::Text("raytrace #7 spherical parameter:snr".into())]);
        let (_, _, labels, ..) = frame(vec![]);
        let result =
            labels.iter().find(|(l, _)| l.starts_with("SNR (3D Raytrace #7, G")).unwrap().1;
        frame(click(result, true));
        let selected = frame(click(result, false)).3.unwrap();
        assert_eq!(selected.label(), "SNR (3D Raytrace #7, G · Spherical Snell · Short Path · 14 MHz) dB");
    }

    #[test]
    fn completed_raytraces_are_searchable_by_method_quantity_and_unit() {
        use crate::geo::LatLon;
        let center = LatLon::new(40., -75.);
        let runs = crate::raytraces::map::State::test_ensemble(center);
        let rows = runs
            .outputs(center, true)
            .map(|o| test_item(Raster::Raytrace(o), &[]).unwrap())
            .collect::<Vec<_>>();
        let result = matches(&rows, "dataset:raytrace parameter:snr units:db spherical");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].label, "SNR (3D Raytrace #7, G · Spherical Snell · Short Path · 14 MHz) dB");
        assert_eq!(result[0].key.label(), result[0].label);
        assert_eq!(matches(&rows, "3d raytracing #7").len(), 4);
        assert_eq!(matches(&rows, "dataset:hamiltonian units:%").len(), 1);
        assert_eq!(matches(&rows, "parameter:snr").len(), 2);
    }

    #[test]
    fn algebra_choices_are_only_in_main_and_checks_keep_the_list_open() {
        for mode in ["main", "operand", "multiple"] {
            let ctx = egui::Context::default();
            let mut picker = Picker::default();
            let mut selected = Vec::new();
            let mut current = Choice::Layer(None);
            let layers = [Raster::Fof2, Raster::WamipeFof2];
            let mut frame = |events: Vec<Event>| {
                let mut button = Pos2::ZERO;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 900.))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_width(290.);
                        let id = ui.make_persistent_id(egui::IdSalt::new("raster_layer"));
                        let kind = match mode {
                            "main" => Mode::Main,
                            "operand" => Mode::Operand,
                            _ => Mode::Multiple(&mut selected),
                        };
                        current = picker.show(ui, &layers, current, kind);
                        button = ui.ctx().read_response(id).unwrap().rect.center();
                    },
                );
                output.textures_delta.clear();
                let labels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => {
                            Some((t.galley.text().to_string(), t.visual_bounding_rect().center()))
                        }
                        _ => None,
                    })
                    .collect();
                (button, labels, current, selected.clone())
            };
            let button = frame(vec![]).0;
            frame(click(button, true));
            frame(click(button, false));
            let labels = frame(vec![]).1;
            let position = |text: &str| labels.iter().find(|(s, _)| s.starts_with(text)).unwrap().1;
            if mode == "main" {
                let heading = position("Raster Algebra");
                assert!(position("None").y < heading.y && heading.y < position("X-Y").y);
                for op in Operation::ALL {
                    assert!(position(op.label()).y > heading.y);
                }
                let pos = position("X-Y");
                frame(click(pos, true));
                assert_eq!(frame(click(pos, false)).2, Choice::Algebra(Operation::Difference));
                frame(click(button, true));
                frame(click(button, false));
                let pos =
                    frame(vec![]).1.into_iter().find(|(s, _)| s == "H3 Index Histogram").unwrap().1;
                frame(click(pos, true));
                assert_eq!(frame(click(pos, false)).2, Choice::Algebra(Operation::H3Histogram));
            } else {
                assert!(!labels.iter().any(|(s, _)| s == "Raster Algebra"));
                let x = position("foF2 (GloTEC) MHz");
                frame(click(x, true));
                let (_, _, pick, checked) = frame(click(x, false));
                if mode == "operand" {
                    assert_eq!(pick, Choice::Layer(Some(Raster::Fof2)));
                } else {
                    assert_eq!(checked, [Raster::Fof2]);
                    let y = position("foF2 (WAM-IPE) MHz");
                    frame(click(y, true));
                    assert_eq!(frame(click(y, false)).3, layers);
                    frame(click(x, true));
                    assert_eq!(frame(click(x, false)).3, [Raster::WamipeFof2]);
                }
            }
        }
    }
}
