//! The slice can combine traces, backgrounds, height lines and map rasters.
//! Both the popup and the enabled list read the slice's own switches.
use super::{
    density,
    layer_picker::{self, Item, Popup, Search},
    raster_picker, LayerSource, Raster, SliceLayer, TrayzersApp,
};
use crate::{
    ionomodel, modelview,
    raytraces::{self, Section},
    slice::SoilSource,
};
use egui::{Color32, RichText, Ui};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Layer {
    Trace(raytraces::LayerId, Color32),
    RasterRays(raytraces::map::paths::PathId, Color32),
    Density(density::Source),
    Band(SliceLayer, LayerSource),
    Unavailable,
    Soil(SoilSource),
    Flag(usize),
    Raster(Raster),
}

impl Layer {
    fn group(&self) -> (&'static str, Color32) {
        match self {
            Self::Trace(..) => ("Raytraces", Color32::from_rgb(94, 210, 218)),
            Self::RasterRays(..) => ("3D raster rays", Color32::from_rgb(94, 210, 218)),
            Self::Density(_) => ("Electron density", Color32::from_rgb(110, 190, 255)),
            Self::Band(..) | Self::Unavailable => {
                ("Ionosphere bands and heights", Color32::from_rgb(255, 170, 90))
            }
            Self::Soil(_) => ("Ground", Color32::from_rgb(120, 210, 140)),
            Self::Flag(_) => ("Path and overlays", Color32::from_rgb(230, 190, 90)),
            Self::Raster(r) => (r.category().label(), r.category().color()),
        }
    }
}

struct Choice {
    layer: Layer,
    checked: bool,
    disabled: Option<&'static str>,
}

impl Choice {
    fn new(layer: Layer, checked: bool) -> Self {
        Self { layer, checked, disabled: None }
    }
}

fn soil_choice(source: SoilSource, checked: bool) -> Item<Choice> {
    Item::layer(
        Choice::new(Layer::Soil(source), checked),
        "Path soil conductivity",
        source.label(),
        "mS/m / S/m",
        source.hint(),
    )
}

fn selectable_layers(
    ui: &mut Ui,
    popup: Popup,
    search: &mut Search,
    items: &[Item<Choice>],
    by: raytraces::ColorBy,
) -> Option<(Layer, bool)> {
    let (rows, results) = popup.search(ui, search, items, "Search layers or choose a field");
    let mut group = None;
    let mut change = None;
    results.show(ui, search, rows, "No matching layers", |ui, item, selection| {
        let choice = &item.key;
        let (heading, color) = choice.layer.group();
        if group != Some(heading) {
            group = Some(heading);
            ui.add_space(3.0);
            ui.label(RichText::new(crate::i18n::tr(heading)).small().strong().color(color));
        }
        let mut checked = choice.checked;
        let mut checkbox = |ui: &mut Ui| {
            ui.add_enabled(
                choice.disabled.is_none(),
                egui::Checkbox::new(&mut checked, &item.label),
            )
        };
        let mut row = if let Layer::Trace(_, color) | Layer::RasterRays(_, color) = choice.layer {
            ui.horizontal(|ui| {
                raytraces::swatch(ui, color, by);
                checkbox(ui)
            })
            .inner
        } else {
            checkbox(ui)
        };
        super::find::slice_row(&row, &choice.layer);
        if choice.disabled.is_none() && (row.changed() || selection.activate) {
            change = Some((choice.layer.clone(), !choice.checked));
        }
        if selection.highlighted == Some(true) {
            row = row.highlight();
        }
        if let Some(reason) = choice.disabled {
            row.on_disabled_hover_text(crate::i18n::tr(reason))
        } else if item.hint.is_empty() {
            row
        } else {
            row.on_hover_text(&item.hint)
        }
    });
    change
}

impl TrayzersApp {
    pub(super) fn searchable_slice_layers(&mut self) -> Vec<Item<super::find::Target>> {
        let (az_deg, max_km) = self.slice_path();
        let section = Section { center: self.center, az_deg, max_km };
        let label = crate::i18n::logical("Slice layers");
        self.slice_choices(section, false)
            .into_iter()
            .map(|item| {
                let group = item.key.layer.group().0;
                item.map_key(|choice| super::find::Target::Slice(choice.layer))
                    .aliases("", "", &format!("slice {label} {group}"))
            })
            .collect()
    }

    pub(super) fn slice_layers_ui(&mut self, ui: &mut Ui, section: Section) {
        if self.slice_target.is_some() && !self.coincident_stations() {
            let slices = &mut self.raytraces.raster_slices;
            slices.sync(&self.ray_maps, section);
            if slices.has_sources {
                ui.label(crate::i18n::tr("3D raster rays"));
                // Commit on release so dragging across a large archive only
                // starts one projection and keeps the current view in place.
                let id = ui.make_persistent_id("raster_ray_azimuth_range");
                let mut span = ui.data_mut(|d| d.remove_temp::<f64>(id))
                    .unwrap_or_else(|| slices.span_deg());
                if raytraces::azimuth_range_ui(ui, &mut span).dragged() {
                    ui.data_mut(|d| d.insert_temp(id, span));
                } else {
                    slices.set_span_deg(span);
                }
            }
        }
        let mut items = Vec::new();
        let caption = crate::i18n::tr("Select layers…");
        let button = layer_picker::dropdown(ui, "slice_layers", caption, |ui, popup| {
            items = self.slice_choices(section, false);
            if let Some((layer, on)) = selectable_layers(
                ui,
                popup,
                &mut self.slice_search,
                &items,
                self.raytraces.color_by,
            ) {
                self.set_slice_layer(layer, on);
                items.clear();
            }
        });
        super::find::picker_button(super::find::Picker::Slice, &button);
        // Keep all selections visible below the picker, even while filtering it.
        if items.is_empty() {
            items = self.slice_choices(section, true);
        } else {
            items.retain(|item| item.key.checked);
        }
        ui.small(crate::i18n::msg("Enabled ({0})", &[&items.len()]));
        for item in items {
            let layer = item.key.layer;
            ui.horizontal_top(|ui| {
                if super::close_button(ui, &format!("Remove {}", item.label)) {
                    self.set_slice_layer(layer.clone(), false);
                }
                let mut label = item.label;
                match &layer {
                    Layer::Trace(_, color) => {
                        raytraces::swatch(ui, *color, self.raytraces.color_by)
                    }
                    Layer::RasterRays(id, color) => {
                        raytraces::swatch(ui, *color, self.raytraces.color_by);
                        let entries = self.raytraces.raster_slices.entries();
                        if let Some(entry) = entries.iter().find(|r| r.id == *id) {
                            if entry.loading() && self.slice_open {
                                ui.spinner();
                            }
                            if let Some(error) = entry.error() {
                                label.push_str(&format!("\n{error}"));
                            }
                        }
                    }
                    Layer::Band(row, source) if !source.thickness() => {
                        if let Some(i) =
                            self.slice_heights.iter().position(|(r, s)| r == row && s == source)
                        {
                            let height = ui.text_style_height(&egui::TextStyle::Body);
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(14., height), egui::Sense::hover());
                            ui.painter().hline(
                                rect.x_range(),
                                rect.center().y,
                                (3., modelview::comparison_color(i)),
                            );
                        }
                    }
                    Layer::Band(row, source) => {
                        let waiting = match source {
                            LayerSource::Glotec { .. } => self.feeds.glotec.data().is_none(),
                            LayerSource::Wamipe { .. } => {
                                self.wamipe_profiles().is_none_or(|p| p.now.is_none())
                                    || (*row == SliceLayer::F && self.feeds.wamipe.data().is_none())
                            }
                            _ => false,
                        };
                        if waiting {
                            label.push_str(crate::i18n::tr(" (waiting for data)"));
                        }
                    }
                    _ => {}
                }
                let response = ui.add(egui::Label::new(label).wrap());
                if !item.hint.is_empty() {
                    response.on_hover_text(item.hint);
                }
            });
        }
        self.slice_density.status(ui, self.slice_open);
    }

    fn set_slice_layer(&mut self, layer: Layer, on: bool) {
        match layer {
            Layer::Unavailable => {}
            Layer::Trace(id, _) => self.raytraces.set_enabled(id, on),
            Layer::RasterRays(id, _) => {
                self.raytraces.raster_slices.set(id, on);
                if on {
                    self.slice_open = true;
                }
            }
            Layer::Density(source) => {
                self.slice_density.enabled = on;
                if on {
                    self.slice_density.source = source;
                    self.slice_open = true;
                }
            }
            Layer::Band(row, source) if source.thickness() => {
                let i = row.index();
                self.model.slice_layer_on[i] = on;
                if on {
                    self.model.slice_layer_src[i] = Some(source);
                }
            }
            Layer::Band(row, source) => {
                let key = (row, source);
                self.slice_heights.retain(|k| *k != key);
                if on {
                    self.slice_heights.push(key);
                }
            }
            Layer::Soil(source) => {
                self.slice_soil = on;
                self.slice_soil_source = source;
            }
            Layer::Flag(i) => *self.slice_flags()[i].3 = on,
            Layer::Raster(r) => {
                if r.flag(&mut self.slice_l).is_none()
                    || matches!(r, Raster::AnomSwpcTec | Raster::AnomSwpcMuf)
                {
                    self.slice_extra.retain(|k| *k != r);
                    if on {
                        self.slice_extra.push(r);
                    }
                } else {
                    r.set(&mut self.slice_l, on);
                }
            }
        }
    }

    fn slice_flags(&mut self) -> [(&'static str, &'static str, &'static str, &mut bool); 22] {
        let l = &mut self.slice_l;
        [
            ("Path midpoints", "Path", "km", &mut self.slice_midpoints),
            ("Distance tick marks", "Path", "km", &mut l.rings),
            ("Day / night terminator", "Sun", "", &mut l.day_night),
            ("Land / sea", "Natural Earth", "", &mut l.land_sea),
            ("Hop ranges", "Path", "km", &mut l.hops),
            ("Hops cleared of terrain only", "Terrain", "", &mut l.hops_terrain),
            ("Terminators at height", "Sun", "km", &mut l.alt_terminators),
            ("Terrain at A", "Terrain", "m", &mut self.slice_terrain_a),
            ("Terrain at B", "Terrain", "m", &mut self.slice_terrain_b),
            ("Take-off/RX angle threshold", "Terrain", "°", &mut l.takeoff),
            ("Ionosondes", "Ionosondes", "km / MHz", &mut l.ionosondes),
            ("Border crossings", "Natural Earth", "", &mut self.slice_borders),
            ("Latitude crossings", "Path", "°", &mut l.latitude),
            ("Longitude crossings", "Path", "°", &mut l.longitude),
            ("Maidenhead crossings", "Maidenhead", "", &mut l.maidenhead),
            ("Solar zenith angle", "Sun", "°", &mut l.solar_zenith),
            ("Geomagnetic latitude", "WMM", "°", &mut l.geomagnetic),
            ("Magnetic local time", "WMM", "h", &mut l.mlt),
            ("Conjugate point", "WMM", "", &mut l.conjugate),
            ("Magnetic dip", "WMM", "°", &mut l.dip),
            ("Gyrofrequency", "WMM", "MHz", &mut l.gyro),
            ("Propagation model hops", "Propagation models", "", &mut self.slice_mirror_hops),
        ]
    }

    fn slice_choices(&mut self, section: Section, enabled_only: bool) -> Vec<Item<Choice>> {
        let mut items = Vec::new();
        for (trace, ensemble) in self.raytraces.layers(section) {
            if enabled_only && !trace.enabled {
                continue;
            }
            let key = Choice::new(Layer::Trace(trace.id, trace.color), trace.enabled);
            let method = trace.id.method_name();
            let group = if ensemble { "Ensemble" } else { "" };
            let dimension = if trace.peak_cross_km.is_some() { "3D" } else { "2D" };
            let dataset = format!("{dimension} Raytrace, {method}");
            let hint = format!("{method}\n{}", trace.details);
            let mut item = Item::layer(key, "Raytrace", &dataset, "MHz", hint).aliases(
                "Raytracing",
                &method,
                &format!("{} {group}", trace.name),
            );
            item.label.clone_from(&trace.name);
            items.push(item);
        }
        if self.slice_target.is_some() && !self.coincident_stations() {
            self.raytraces.raster_slices.sync(&self.ray_maps, section);
            items.extend(raster_ray_choices(&self.raytraces.raster_slices, enabled_only));
        }
        let entries = ionomodel::entries();
        ionosphere_choices(
            &mut items,
            &self.slice_density,
            self.iono_configs.items(),
            &self.model,
            &self.slice_heights,
            &entries,
            enabled_only,
        );
        for source in SoilSource::ALL {
            let checked = self.slice_soil && self.slice_soil_source == source;
            if enabled_only && !checked {
                continue;
            }
            items.push(soil_choice(source, checked));
        }
        for (i, (name, dataset, units, on)) in self.slice_flags().into_iter().enumerate() {
            if enabled_only && !*on {
                continue;
            }
            let hint = match name {
                "Terrain at A" | "Terrain at B" => {
                    "Ground profile and minimum clear angle when the station has terrain analysis."
                }
                "Propagation model hops" => {
                    "Show the estimated mirror hops for each propagation model on this path."
                }
                _ => "",
            };
            let key = Choice::new(Layer::Flag(i), *on);
            let mut item = Item::layer(key, name, dataset, units, hint);
            item.label = crate::i18n::tr(name).into();
            items.push(item);
        }
        // The slice uses a full vertical density profile, not a map height range.
        for raster in Raster::all().into_iter().filter(|r| !matches!(r, Raster::Density(_))) {
            let checked = self.slice_extra.contains(&raster) || raster.is_on(&self.slice_l);
            if enabled_only && !checked {
                continue;
            }
            let key = Choice::new(Layer::Raster(raster), checked);
            items.extend(raster_picker::raster_item(key, raster, &entries));
        }
        items
    }
}

fn raster_ray_choices(
    slices: &raytraces::map::slices::Slices,
    enabled_only: bool,
) -> impl Iterator<Item = Item<Choice>> + '_ {
    slices.entries().iter().filter(move |e| !enabled_only || e.enabled).map(|e| {
        let key = Choice::new(Layer::RasterRays(e.id, e.color), e.enabled);
        let dataset = format!("3D Raytrace, {}", e.solver);
        let mut item = Item::layer(key, "3D raster rays", &dataset, "MHz", &e.detail)
            .aliases("3D raster map raytracing", "raytrace", &e.name);
        item.label.clone_from(&e.name);
        item
    })
}

fn ionosphere_choices(
    items: &mut Vec<Item<Choice>>,
    density: &density::State,
    configs: &[crate::ionoconfig::IonoConfig],
    model: &modelview::ModelSettings,
    heights: &[(SliceLayer, LayerSource)],
    entries: &[ionomodel::Entry],
    enabled_only: bool,
) {
    for (source, name, disabled) in density::choices(configs) {
        let checked = density.enabled && density.source == source;
        if enabled_only && !checked {
            continue;
        }
        let key = Choice { layer: Layer::Density(source), checked, disabled };
        items.push(
            Item::layer(
                key,
                "Electron density",
                &name,
                "el/m³",
                "Show electron density by distance and altitude. Select one background at a time.",
            )
            .aliases("", "Ne", ""),
        );
    }
    for row in SliceLayer::ALL {
        let i = row.index();
        let mut sources = LayerSource::fixed_for(row.band())
            .into_iter()
            .map(|(s, name, hint)| (s, name.to_owned(), hint))
            .collect::<Vec<_>>();
        for e in entries {
            let c = &e.config;
            if ionomodel::layer_support(c.model, &c.values)[row.band().index()] {
                for thickness in [true, false] {
                    sources.push((
                        LayerSource::Config { id: c.id.clone(), thickness },
                        format!("{}, {}", c.name, c.model.label()),
                        ionomodel::layer_source_hint(c.model),
                    ));
                }
            }
        }
        let original = format!("{} layer", row.label());
        let name = crate::i18n::logical("{0} layer").replace("{0}", row.label());
        if sources.is_empty() && !enabled_only {
            let key = Choice {
                layer: Layer::Unavailable,
                checked: false,
                disabled: Some("Save a compatible ionosphere model in the Library first."),
            };
            items.push(Item::layer(key, &name, "", "km", "").aliases("", &original, ""));
        }
        sources.sort_by_key(|(s, _, _)| !s.thickness());
        for (source, dataset, hint) in sources {
            let band = source.thickness();
            let checked = if band {
                model.slice_layer_on[i] && model.slice_layer_src[i].as_ref() == Some(&source)
            } else {
                heights.iter().any(|(r, s)| *r == row && *s == source)
            };
            if enabled_only && !checked {
                continue;
            }
            let key = Choice::new(Layer::Band(row, source), checked);
            let (label, aliases) = if band {
                (name.clone(), format!("{original} band height and thickness"))
            } else {
                let height = crate::i18n::logical("{0} layer height only").replace("{0}", row.label());
                (height, format!("{original} height only peak line"))
            };
            items.push(Item::layer(key, &label, &dataset, "km", hint).aliases("", &aliases, ""));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Pos2, Rect};
    use layer_picker::{
        input::{click, key},
        matches,
    };

    #[test]
    fn raster_rays_can_be_found_and_checked_individually() {
        let maps = raytraces::map::State::test_geographic_paths();
        let section = Section {
            center: maps.graph_paths().next().unwrap().center,
            az_deg: 30.,
            max_km: 2000.,
        };
        let mut slices = raytraces::map::slices::Slices::default();
        slices.sync(&maps, section);
        let items: Vec<_> = raster_ray_choices(&slices, false).collect();
        assert_eq!(items.len(), 2);
        let results = matches(&items, "parameter:rays dataset:scalar units:MHz 14");
        assert_eq!(results.len(), 1);
        let Layer::RasterRays(id, _) = results[0].key.layer else { unreachable!() };
        assert_eq!(raster_ray_choices(&slices, true).count(), 0);
        slices.set(id, true);
        let chosen: Vec<_> = raster_ray_choices(&slices, true).collect();
        assert_eq!(chosen.len(), 1);
        assert!(chosen[0].key.checked && chosen[0].label.contains("30.00°"));
        slices.set(id, false);
        assert!(!slices.enabled());
    }

    #[test]
    fn conductivity_only_offers_ecmwf_in_combination_with_soilgrids() {
        let choices = SoilSource::ALL.map(|source| soil_choice(source, false));
        assert_eq!(
            choices.each_ref().map(|item| item.dataset.as_str()),
            ["SoilGrids 250 m + ECMWF", "Average land / sea",]
        );
        for query in ["ecmwf", "dataset:ecmwf", "parameter:conductivity soilgrids"] {
            let found = matches(&choices, query);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].key.layer, Layer::Soil(SoilSource::Combined));
        }
        let mut items = Vec::from(choices);
        let water = Raster::SoilMoisture;
        items.push(
            raster_picker::raster_item(Choice::new(Layer::Raster(water), false), water, &[])
                .unwrap(),
        );
        assert_eq!(matches(&items, "soil conductivity").len(), 2);
        assert_eq!(matches(&items, "ecmwf conductivity").len(), 1);
        assert_eq!(matches(&items, "parameter:moisture")[0].key.layer, Layer::Raster(water));
    }

    #[test]
    fn search_finds_sources_and_keeps_band_and_height_checks_separate() {
        let mut model = modelview::ModelSettings::default();
        let i = SliceLayer::F.index();
        model.slice_layer_on[i] = true;
        model.slice_layer_src[i] = Some(LayerSource::Glotec { thickness: true });
        let heights = [(SliceLayer::F, LayerSource::Wamipe { thickness: false })];
        let mut density = density::State::default();
        assert!(density.select("wamipe", &[]));
        let catalogue = |model: &modelview::ModelSettings, active| {
            let mut items = Vec::new();
            ionosphere_choices(&mut items, &density, &[], model, &heights, &[], active);
            items
        };
        let all = catalogue(&model, false);
        let line = matches(&all, r#"dataset:wamipe parameter:"F layer" units:km height only"#);
        assert_eq!(line.len(), 1);
        assert!(line[0].key.checked);
        assert_eq!(line[0].label, "F layer height only (WAM-IPE) km");
        let background = matches(&all, "parameter:ne dataset:wamipe units:m^-3");
        assert_eq!(background.len(), 1);
        assert!(background[0].key.checked);
        assert!(matches(&all, "parameter:wamipe").is_empty());
        assert_eq!(catalogue(&model, true).len(), 3);
        model.slice_layer_src[i] = Some(LayerSource::Wamipe { thickness: true });
        let active = catalogue(&model, true);
        assert_eq!(matches(&active, "dataset:wamipe").len(), 3);
        assert!(matches(&active, "dataset:glotec").is_empty());
    }

    #[test]
    fn slice_popup_overlays_controls_completes_fields_and_keeps_multiple_checks() {
        let ctx = egui::Context::default();
        let mut search = Search::default();
        let mut items = Vec::new();
        ionosphere_choices(
            &mut items,
            &density::State::default(),
            &[],
            &Default::default(),
            &[],
            &[],
            false,
        );
        let key_fof2 = Choice::new(Layer::Raster(Raster::Fof2), false);
        items.push(raster_picker::raster_item(key_fof2, Raster::Fof2, &[]).unwrap());
        let mut frame = |events| {
            let mut below = Rect::NOTHING;
            let mut button = Pos2::ZERO;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 720.))),
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(290.);
                    let id = ui.make_persistent_id(egui::IdSalt::new("slice_layers"));
                    let caption = crate::i18n::tr("Select layers…");
                    let picker = layer_picker::dropdown(ui, "slice_layers", caption, |ui, popup| {
                        if let Some((layer, checked)) =
                            selectable_layers(ui, popup, &mut search, &items, Default::default())
                        {
                            items
                                .iter_mut()
                                .find(|item| item.key.layer == layer)
                                .unwrap()
                                .key
                                .checked = checked;
                        }
                    });
                    super::super::find::picker_button(super::super::find::Picker::Slice, &picker);
                    button = ctx.read_response(id).unwrap().rect.center();
                    let behind = ui.add_sized([270., 320.], egui::Button::new("Behind the picker"));
                    assert!(!behind.clicked());
                    below = behind.rect;
                },
            );
            out.textures_delta.clear();
            let labels: std::collections::HashMap<_, _> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect();
            let selected = items
                .iter()
                .filter(|i| i.key.checked)
                .map(|i| i.key.layer.clone())
                .collect::<Vec<_>>();
            (button, below, labels, search.query.clone(), selected)
        };
        let (button, before, ..) = frame(vec![]);
        frame(click(button, true));
        frame(click(button, false));
        let (_, after, labels, ..) = frame(vec![]);
        assert_eq!(before, after);
        assert!(labels["dataset:"].y < labels["units:"].y);
        assert!(labels["units:"].y < labels["parameter:"].y);
        let field = labels["dataset:"];
        assert!(after.contains(field));
        frame(click(field, true));
        assert_eq!(frame(click(field, false)).3, "dataset:");
        let suggestions = frame(vec![]).2;
        assert!(suggestions["GloTEC"].y < suggestions["WAM-IPE"].y);
        frame(vec![Event::Text("Glo".into())]);
        assert_eq!(frame(key(Key::Tab)).3, "dataset:GloTEC ");
        let rows = frame(vec![]).2;
        let band = rows["F layer (GloTEC) km"];
        let trace = rows["foF2 (GloTEC) MHz"];
        frame(click(band, true));
        let checked = frame(click(band, false)).4;
        assert_eq!(checked, [Layer::Band(SliceLayer::F, LayerSource::Glotec { thickness: true })]);
        frame(click(trace, true));
        let checked = frame(click(trace, false)).4;
        assert_eq!(checked.len(), 2);
        frame(vec![Event::Text("parameter:fof2 units:MHz".into())]);
        assert_eq!(frame(key(Key::Enter)).4.len(), 1);
        frame(key(Key::Escape));
        assert!(!frame(vec![]).2.contains_key("dataset:"));

        // A global jump clears the old popup filter and preserves every checkbox.
        use super::super::find::{navigate, Target};
        let before = frame(vec![]).4;
        navigate(&ctx, Target::Slice(Layer::Raster(Raster::Fof2)));
        for _ in 0..4 {
            frame(vec![]);
        }
        let (_, _, labels, query, selected) = frame(vec![]);
        assert!(query.is_empty());
        assert!(labels.contains_key("foF2 (GloTEC) MHz"));
        assert_eq!(selected, before);
    }
}
