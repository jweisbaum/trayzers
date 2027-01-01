//! Resolve the same source grids for individual overlays and raster algebra.
//! One cache serves both map projections. Zoom and pan only reproject the result.
use crate::dropdown::DropdownUi;
use super::find::Reveal;
use crate::units::WithUnit;
use super::{
    raster_algebra::Operation,
    raster_histogram::HistogramLayer,
    raster_picker::{Choice, Readout},
    wamipe_maps, Layers, ModelMaps, Raster, TrayzersApp,
};
use crate::i18n::tr;
use crate::{
    geo::LatLon,
    raster::{FieldMode, Gradient, Grid, Overlay, PixelGrid, ValueRange, Vectors},
    realtime::{self, Colormap, LatLonGrid},
    wmm::Wmm,
};
use chrono::{DateTime, Utc};
use std::{collections::HashMap, sync::Arc};

#[derive(Default, PartialEq)]
struct Key {
    operation: Option<Operation>,
    // Preserve order and duplicates. X and Y can even be the same raster.
    sources: Vec<(Raster, u64)>,
    gim_index: Option<usize>,
}

type SourceGrid = (Grid, Colormap);

struct Layer {
    choice: Choice,
    grid: Grid,
    map: Colormap,
    bounds: ValueRange,
    scale: Option<ValueRange>,
    readout: Readout,
    vectors: Option<Vectors>,
    visible_scales: [Option<ValueRange>; 2],
}

impl Layer {
    fn new(
        choice: Choice,
        (mut grid, mut map): SourceGrid,
        mut readout: Readout,
        style: Appearance,
    ) -> Option<Self> {
        let mode = style.mode;
        let vectors = if mode.horizontal() {
            let (magnitude, components) = grid.horizontal_gradient();
            grid = magnitude;
            map = Colormap::Profile { lo_milli: 0, hi_milli: 1000 };
            Some(components)
        } else {
            None
        };
        if mode == FieldMode::Vertical {
            readout.parameter = "Electron density".into();
        }
        if style.category.is_some() {
            readout.unit = "%";
        }
        let mut bounds = ValueRange::of_values(grid.values())?;
        if mode.horizontal() {
            // Interpolated components may cancel between two nonzero nodes.
            bounds.low = 0.;
        }
        let scale = match (mode, choice) {
            (FieldMode::Vertical, _)
            | (FieldMode::Value, Choice::Algebra(Operation::Difference)) => {
                Some(bounds.symmetric())
            }
            (FieldMode::Value, Choice::Layer(Some(Raster::Density(_) | Raster::Raytrace(_)))) => {
                Some(bounds)
            }
            (FieldMode::Value, Choice::Layer(_)) => None,
            _ => Some(bounds),
        };
        Some(Self { choice, grid, map, bounds, scale, vectors, readout, visible_scales: [None; 2] })
    }

    fn scale_for(&self, style: Appearance, slot: usize) -> Option<ValueRange> {
        if style.auto_scale {
            self.visible_scales[slot]
        } else {
            self.scale
        }
    }

    fn overlay(&self, style: Appearance, slot: usize) -> Overlay<'_> {
        Overlay {
            grid: &self.grid,
            mode: style.mode,
            contour_levels: style.contour_density.levels(),
            vectors: self.vectors.as_ref(),
            map: self.map,
            gradient: style.gradient,
            opacity: style.opacity(),
            threshold: style.threshold,
            scale: self.scale_for(style, slot),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
enum ContourDensity {
    Sparse,
    #[default]
    Standard,
    Dense,
    VeryDense,
    Custom(u8),
}

impl ContourDensity {
    // Each successive preset halves the interval and keeps the previous levels.
    fn levels(self) -> u8 {
        match self {
            Self::Sparse => 5,
            Self::Standard => 11,
            Self::Dense => 23,
            Self::VeryDense => 47,
            Self::Custom(n) => n,
        }
    }

    fn label(self) -> String {
        let name = match self {
            Self::Sparse => "Sparse",
            Self::Standard => "Default",
            Self::Dense => "Dense",
            Self::VeryDense => "Very dense",
            Self::Custom(_) => return tr("Custom").to_owned(),
        };
        format!("{} ({})", tr(name), self.levels())
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            super::control_label(ui, tr("Contour density")).reveal("Contour density");
            egui::ComboBox::from_id_salt("contour_density")
                .width(ui.available_width()).truncate()
                .selected_text(self.label())
                .show_ui(ui, |ui| {
                    for density in [
                        Self::Sparse,
                        Self::Standard,
                        Self::Dense,
                        Self::VeryDense,
                        Self::Custom(self.levels()),
                    ] {
                        ui.dropdown_value(self, density, density.label());
                    }
                });
        });
        if let Self::Custom(n) = self {
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 60.).max(70.);
                ui.add(egui::Slider::new(n, 1..=64));
            });
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Appearance {
    contour_density: ContourDensity,
    mode: FieldMode,
    auto_scale: bool,
    category: Option<usize>,
    gradient: Gradient,
    transparency: u8,
    threshold: Option<ValueRange>,
}

impl Appearance {
    fn opacity(self) -> f32 {
        (100 - self.transparency) as f32 / 100.
    }

    fn ui(&mut self, ui: &mut egui::Ui, bounds: Option<ValueRange>, unit: Option<&str>) {
        ui.scope(|ui| self.gradient.picker(ui)).response.reveal("Gradient");
        crate::units::slider(
            ui, egui::Slider::new(&mut self.transparency, 0..=100), "%", tr("Transparency"),
        ).reveal("Transparency");
        let Some(unit) = unit else {
            super::find::unavailable(ui, "Threshold", "");
            return;
        };
        let mut enabled = self.threshold.is_some();
        let label = if unit.is_empty() || unit == "unitless" {
            tr("Threshold").to_owned()
        } else {
            crate::i18n::msg("Threshold ({0})", &[&unit])
        };
        if ui
            .add_enabled(bounds.is_some() || enabled, egui::Checkbox::new(&mut enabled, label))
            .reveal("Threshold")
            .changed()
        {
            self.threshold = if enabled { bounds } else { None };
        }
        if let Some(range) = &mut self.threshold {
            let data = bounds.unwrap_or(*range);
            // A live refresh may narrow the data span. Keep the user's
            // physical limits, even if every new value lies outside them.
            let low = data.low.min(range.low);
            let high = data.high.max(range.high);
            // Reserve the full row so the scroll area cannot shrink onto
            // the right handle when the numeric fields are narrow.
            ui.set_min_width(ui.available_width());
            ui.add_enabled_ui(bounds.is_some() && low < high, |ui| {
                let scroll = &ui.spacing().scroll;
                let width =
                    (ui.available_width() - scroll.bar_width - scroll.bar_inner_margin).max(64.);
                ui.set_width(width);
                ui.spacing_mut().slider_width = width;
                super::range_slider::show(
                    ui,
                    &mut range.low,
                    &mut range.high,
                    low..=high,
                    false,
                    false,
                );
                let value = |ui: &mut egui::Ui, v: &mut f32, limits| {
                    ui.add(
                        egui::DragValue::new(v)
                            .range(limits)
                            .speed((high as f64 - low as f64) / 500.)
                            .custom_formatter(|v, _| {
                                let v = v as f32;
                                if v != 0. && !(0.001..100000.).contains(&v.abs()) {
                                    format!("{v:e}")
                                } else {
                                    v.to_string()
                                }
                            })
                            .with_unit(if unit == "unitless" { "" } else { unit }),
                    );
                };
                ui.horizontal(|ui| {
                    value(ui, &mut range.low, low..=range.high);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        value(ui, &mut range.high, range.low..=high);
                    });
                });
            });
        }
    }
}

#[derive(Default)]
pub(super) struct Cache {
    key: Key,
    pub revision: u64,
    overlays: Vec<Layer>,
    pub(super) appearance: HashMap<Choice, Appearance>,
    pub missing: Vec<Raster>,
    pub histogram: HistogramLayer,
    histogram_unit: &'static str,
    dirty: bool,
}

impl Cache {
    pub fn single_scale(&self, raster: Raster) -> Option<ValueRange> {
        let key = Choice::Layer(Some(raster));
        self.layer(key)?.scale_for(self.appearance(key), 0)
    }

    pub fn single_legend(&self, ui: &mut egui::Ui, raster: Raster, unit: &str) {
        let key = Choice::Layer(Some(raster));
        let Some(scale) = self.single_scale(raster) else {
            return;
        };
        let style = self.appearance(key);
        let map = self.layer(key).filter(|_| style.mode == FieldMode::Value).map(|l| l.map);
        scale.legend(ui, unit, style.gradient, map);
    }

    pub fn scale(&self) -> Option<ValueRange> {
        let layer = self.overlays.first()?;
        layer.scale_for(self.appearance(layer.choice), 0)
    }

    fn layer(&self, choice: Choice) -> Option<&Layer> {
        self.overlays.iter().find(|layer| layer.choice == choice)
    }

    fn appearance(&self, choice: Choice) -> Appearance {
        self.appearance.get(&choice).copied().unwrap_or_default()
    }

    pub fn gradient(&self, choice: Choice) -> Gradient {
        self.appearance(choice).gradient
    }

    pub fn mode(&self, choice: Choice) -> FieldMode {
        self.appearance(choice).mode
    }

    pub fn default_scale(&self, choice: Choice) -> bool {
        let style = self.appearance(choice);
        style.mode == FieldMode::Value && !style.auto_scale
    }

    pub fn display_ui(
        &mut self,
        ui: &mut egui::Ui,
        choice: Choice,
        categories: &[String],
    ) -> FieldMode {
        use FieldMode::*;
        let style = self.appearance.entry(choice).or_default();
        let before = *style;
        ui.push_id(("field", choice), |ui| {
            ui.horizontal(|ui| {
                super::control_label(ui, tr("Display")).reveal("Display");
                egui::ComboBox::from_id_salt("mode")
                    .width(ui.available_width()).truncate()
                    .selected_text(tr(style.mode.label()))
                    .show_ui(ui, |ui| {
                        for mode in [Value, Contours, Vector, Magnitude, Vertical] {
                            if mode != Vertical
                                || matches!(choice, Choice::Layer(Some(Raster::Density(_))))
                            {
                                ui.dropdown_value(&mut style.mode, mode, tr(mode.label()));
                            }
                        }
                    });
            });
            if style.mode == Contours {
                style.contour_density.ui(ui);
            } else {
                super::find::unavailable(ui, "Contour density", "Contours");
            }
            // A categorical output has no ordinal scale. Differentiate the
            // selected category's presence (0 or 100%), never its table index.
            if !categories.is_empty() && style.mode != Value {
                let index = style.category.get_or_insert(0);
                *index = (*index).min(categories.len() - 1);
                egui::ComboBox::from_id_salt("category")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(&categories[*index])
                    .show_ui(ui, |ui| {
                        for (i, name) in categories.iter().enumerate() {
                            ui.dropdown_value(index, i, name);
                        }
                    }).response.on_hover_text(&categories[*index]);
            } else {
                style.category = None;
            }
            if categories.is_empty() || style.mode != Value {
                ui.checkbox(&mut style.auto_scale, tr("Auto scale")).reveal("Auto scale");
            } else {
                super::find::unavailable(ui, "Auto scale", "");
                style.auto_scale = false;
            }
        });
        if style.mode != before.mode || style.category != before.category {
            if style.mode.horizontal() != before.mode.horizontal()
                || style.mode == Vertical
                || before.mode == Vertical
                || style.category != before.category
            {
                style.threshold = None;
            }
            self.dirty = true;
        }
        if *style != before {
            self.revision += 1;
        }
        style.mode
    }

    // The two views can show different hemispheres. Calculate each range
    // only on a texture cache miss, after clipping by the physical threshold.
    pub fn prepare_view(&mut self, pixels: &PixelGrid, slot: usize) {
        for layer in &mut self.overlays {
            let style = self.appearance.get(&layer.choice).copied().unwrap_or_default();
            if style.auto_scale && style.transparency < 100 {
                layer.visible_scales[slot] = layer.overlay(style, slot).visible_range(pixels);
            }
        }
    }

    // The raytrace renderer retains its detailed readout for numeric values.
    pub fn ray_value(&self) -> bool {
        self.ray_field()
            && self
                .key
                .sources
                .first()
                .is_some_and(|(r, _)| self.mode(Choice::Layer(Some(*r))) == FieldMode::Value)
    }

    pub fn ray_field(&self) -> bool {
        self.key.operation.is_none()
            && self.key.sources.iter().any(|(r, _)| matches!(r, Raster::Raytrace(_)))
    }

    pub fn clear_threshold(&mut self, choice: Choice) {
        if let Some(style) = self.appearance.get_mut(&choice) {
            if style.threshold.take().is_some() {
                self.revision += 1;
            }
        }
    }

    pub fn options(&mut self, ui: &mut egui::Ui, choice: Choice, unit: &str) {
        let bounds = self.layer(choice).map(|layer| layer.bounds);
        let threshold =
            matches!(choice, Choice::Layer(Some(_)) | Choice::Algebra(Operation::Difference));
        let style = self.appearance.entry(choice).or_default();
        let previous = *style;
        ui.push_id(choice, |ui| style.ui(ui, bounds, threshold.then_some(unit)));
        // Changing display settings only invalidates the map textures. H3
        // opacity is applied at draw time and doesn't require recomposition.
        if *style != previous
            && (choice != Choice::Algebra(Operation::H3Histogram) || style.mode != FieldMode::Value)
        {
            self.revision += 1;
        }
    }

    // Raytraces keep their native polar texture, categorical palette and legend.
    pub fn ray_options(
        &mut self,
        ui: &mut egui::Ui,
        output: crate::raytraces::map::Output,
        unit: &str,
        runs: &mut crate::raytraces::map::State,
    ) {
        let choice = Choice::Layer(Some(Raster::Raytrace(output)));
        let style = self.appearance.entry(choice).or_default();
        ui.push_id(choice, |ui| style.ui(ui, runs.bounds(output), Some(unit)));
        self.sync_ray_appearance(choice, runs);
    }

    pub fn sync_ray_appearance(&self, choice: Choice, runs: &mut crate::raytraces::map::State) {
        let style = self.appearance(choice);
        runs.set_appearance(style.opacity(), style.threshold, style.gradient);
    }

    pub fn update_histogram(&mut self, ctx: &egui::Context, level: u8) {
        let op = Operation::H3Histogram;
        if self.key.operation != Some(op) {
            return;
        }
        let choice = Choice::Algebra(op);
        let style = self.appearance(choice);
        let field = style.mode != FieldMode::Value;
        let ready = self.histogram.data.is_some();
        self.histogram.update(ctx, level, field);
        if field && ready != self.histogram.data.is_some() {
            self.overlays.clear();
            if let Some(mean) = self.histogram.data.as_mut().and_then(|h| h.mean.take()) {
                let readout = Readout {
                    parameter: "H3 cell mean".into(),
                    dataset: String::new(),
                    unit: self.histogram_unit,
                };
                let map = Colormap::Profile { lo_milli: 0, hi_milli: 1000 };
                self.overlays.extend(Layer::new(choice, (mean, map), readout, style));
            }
            self.revision += 1;
        }
    }

    pub fn draw_fields(
        &mut self,
        painter: &egui::Painter,
        view: &super::MapView,
    ) {
        let slot = usize::from(view.alt.is_some());
        for (_, overlay) in self.visible(slot) {
            if overlay.mode == FieldMode::Vector {
                if let (Some(vectors), Some(scale)) = (overlay.vectors, overlay.scale) {
                    vectors.draw(painter, view, &overlay, scale);
                }
            }
        }
        let style = self.appearance(Choice::Algebra(Operation::H3Histogram));
        if style.mode != FieldMode::Value {
            return;
        }
        if let Some(hist) = &mut self.histogram.data {
            hist.set_gradient(style.gradient);
            hist.set_auto_scale(style.auto_scale);
            hist.draw(painter, view, style.opacity());
        }
    }

    pub fn matches(&self, op: Operation, inputs: &[Raster]) -> bool {
        self.key.operation == Some(op)
            && self.key.sources.iter().map(|s| s.0).eq(inputs.iter().copied())
    }

    pub(super) fn visible_sources(&self) -> Vec<Raster> {
        if let Some(op) = self.key.operation {
            let style = self.appearance(Choice::Algebra(op));
            if style.transparency == 100 || (self.overlays.is_empty() && self.histogram.data.is_none()) {
                return Vec::new();
            }
            return self.key.sources.iter().map(|s| s.0).collect();
        }
        self.overlays.iter().filter_map(|layer| match layer.choice {
            Choice::Layer(r) if self.appearance(layer.choice).transparency < 100 => r,
            _ => None,
        }).collect()
    }

    fn visible(&self, slot: usize) -> impl DoubleEndedIterator<Item = (&Layer, Overlay<'_>)> {
        self.overlays.iter().filter_map(move |layer| {
            let style = self.appearance(layer.choice);
            (style.transparency < 100).then(|| (layer, layer.overlay(style, slot)))
        })
    }

    #[cfg(test)]
    fn overlays(&self) -> Vec<Overlay<'_>> {
        self.overlays_at(0)
    }

    pub fn overlays_at(&self, slot: usize) -> Vec<Overlay<'_>> {
        self.visible(slot).map(|(_, overlay)| overlay).collect()
    }

    pub fn hover(&self, response: &egui::Response, slot: usize, p: LatLon) {
        if let Some(hist) = &self.histogram.data {
            let style = self.appearance(Choice::Algebra(Operation::H3Histogram));
            if style.mode == FieldMode::Value && style.opacity() > 0. {
                hist.hover(response, slot, p, self.histogram_unit);
            }
        }
        if self.ray_value() {
            return;
        }
        let mut samples = self
            .visible(slot)
            .rev()
            .filter_map(|(layer, overlay)| overlay.value(p).map(|value| (layer, value)))
            .peekable();
        if samples.peek().is_none() {
            return;
        }
        egui::Tooltip::for_widget(response).at_pointer().show(|ui| {
            for (layer, value) in samples {
                let mode = self.mode(layer.choice);
                ui.add(egui::Label::new(egui::RichText::new(layer.readout.title()).small()).truncate());
                if mode != FieldMode::Value {
                    ui.small(tr(mode.label()));
                }
                let unit = mode.unit(tr(layer.readout.unit));
                ui.strong(format!("{} {unit}", super::raster_algebra::value_text(value)));
                if mode == FieldMode::Vector && value > 0. {
                    if let Some((_, bearing)) = layer.vectors.as_ref().and_then(|v| v.sample(p)) {
                        ui.label(format!("{bearing:.1}°"));
                    }
                }
            }
        });
    }

    fn replace(
        &mut self,
        key: Key,
        sources: Vec<Option<SourceGrid>>,
        density: &super::raster_density::State,
    ) {
        self.revision += 1;
        self.missing = key
            .sources
            .iter()
            .zip(&sources)
            .filter_map(|(&(layer, _), grid)| grid.is_none().then_some(layer))
            .collect();
        self.key = key;
        self.dirty = false;
        self.overlays.clear();
        self.histogram.clear();
        let Some(op) = self.key.operation else {
            for (&(layer, _), source) in self.key.sources.iter().zip(sources) {
                if let Some(source) = source {
                    let choice = Choice::Layer(Some(layer));
                    let style = self.appearance(choice);
                    self.overlays.extend(Layer::new(choice, source, layer.readout(density), style));
                }
            }
            return;
        };
        if !self.missing.is_empty() {
            return;
        }
        let rasters = self.key.sources.iter().map(|&(r, _)| r);
        let unit = op.unit(rasters, density).unwrap_or("Mixed units");
        if op == Operation::H3Histogram {
            self.histogram_unit = unit;
            self.histogram.inputs.extend(sources.into_iter().flatten().map(|(grid, _)| grid));
            return;
        }
        let inputs: Vec<_> = sources.iter().flatten().map(|(g, _)| g).collect();
        if let Some(grid) = op.calculate_grids(&inputs) {
            let map = Colormap::Profile { lo_milli: 0, hi_milli: 1000 };
            let readout = Readout { parameter: op.label().into(), dataset: String::new(), unit };
            let choice = Choice::Algebra(op);
            let style = self.appearance(choice);
            self.overlays.extend(Layer::new(choice, (grid, map), readout, style));
        }
    }
}

impl TrayzersApp {
    /// Include algebra operands in the shared climatology and anomaly requests.
    pub(super) fn raster_dependencies(&self) -> Layers {
        let mut layers = self.layers;
        for r in self.algebra.active() {
            r.set(&mut layers, true);
        }
        layers
    }

    fn requested_rasters(&self) -> Vec<Raster> {
        use Raster::*;
        if self.algebra.operation == Some(Operation::Difference)
            && self.algebra.pair.contains(&None)
        {
            return vec![];
        }
        if self.algebra.operation.is_some() {
            return self.algebra.active().collect();
        }
        if let Some(output) = self.ray_maps.current_output(self.center, self.tx_is_a) {
            let raster = Raytrace(output);
            if !self.map_rasters.default_scale(Choice::Layer(Some(raster))) {
                return vec![raster];
            }
        }
        // Command-line launches can turn on several overlays. Keep their
        // original drawing order, from the ground to the aurora.
        let l = &self.layers;
        [
            SoilMoisture,
            ClimNoiseTotal,
            ClimNoiseAtmos,
            ClimCcir,
            ClimUrsi,
            ClimFoes,
            AnomGlotecCcir,
            AnomGlotecUrsi,
            AnomWamipeCcir,
            AnomWamipeUrsi,
            AnomSwpcTec,
            AnomSwpcMuf,
            Gim,
            WamipeTec,
            WamipeFof2,
            Tec,
            Fof2,
        ]
        .into_iter()
        .filter(|r| r.is_on(l))
        .chain(l.glotec_extra.map(Glotec))
        .chain(l.wamipe_extra.map(Wamipe))
        .chain(l.magnetic.map(Magnetic))
        .chain(l.model.map(Model))
        .chain(l.density.map(Density))
        .chain(l.wamipe_profile.map(WamProfile))
        .chain([Drap, Aurora].into_iter().filter(|r| r.is_on(l)))
        .collect()
    }

    pub(super) fn prepare_map_rasters(&mut self, now: DateTime<Utc>) {
        let requested = self.requested_rasters();
        let is_pair = self.algebra.operation == Some(Operation::Difference);
        self.sync_density_rasters(&requested, is_pair);
        if let Some((key, sources)) = self.resolve_grids(requested, now, false) {
            self.map_rasters.replace(key, sources, &self.raster_density);
            self.ctx.request_repaint();
        }
    }

    /// Resolve physical values independently of map visibility and display transforms.
    pub(super) fn graph_grid(&mut self, raster: Raster) -> Option<Grid> {
        let (_, grids) = self.resolve_grids(vec![raster], Utc::now(), true)?;
        Some(grids.into_iter().next()??.0)
    }

    fn resolve_grids(&mut self, requested: Vec<Raster>, now: DateTime<Utc>, graph: bool)
        -> Option<(Key, Vec<Option<SourceGrid>>)> {
        use Raster::*;
        let is_pair = !graph && self.algebra.operation == Some(Operation::Difference);
        let clim = self.climatology_grids(&requested);
        let anom = self.anomaly_grids(&requested);
        let mut models = HashMap::new();
        for r in &requested {
            if let Model(k) = r {
                models.entry(k.slot).or_insert_with(|| self.model_maps(k.slot));
            }
        }
        let feeds = &self.feeds;
        let gim = requested.contains(&Gim).then(|| feeds.gim.data()).flatten();
        let gim_index = gim.as_ref().and_then(|m| m.index_for_time_of_day(now.timestamp()));
        let generation = |i: usize, r: Raster| match r {
            Raytrace(_) => self.ray_maps.revision(),
            Density(source) => self.raster_density.generation(source, is_pair && i == 1),
            Aurora => feeds.ovation.generation(),
            Drap => feeds.drap.generation(),
            SoilMoisture => feeds.soil_moisture.generation(),
            Gim => feeds.gim.generation(),
            Tec | Fof2 | Glotec(_) => feeds.glotec.generation(),
            WamipeTec | WamipeFof2 | Wamipe(_) | WamProfile(_) => feeds.wamipe.generation(),
            Magnetic(k) => feeds.magnetic(k).generation(),
            Model(k) => models[&k.slot].as_ref().map_or(0, |m| m.0),
            ClimNoiseAtmos | ClimNoiseTotal | ClimCcir | ClimUrsi | ClimFoes => {
                clim.as_ref().map_or(0, |m| m.0)
            }
            AnomGlotecCcir | AnomGlotecUrsi | AnomWamipeCcir | AnomWamipeUrsi => {
                anom.as_ref().map_or(0, |m| m.0)
            }
            AnomSwpcTec | AnomSwpcMuf => feeds.wam_anomaly.generation(),
        };
        let key = Key {
            operation: self.algebra.operation,
            sources: requested.iter().enumerate().map(|(i, &r)| (r, generation(i, r))).collect(),
            gim_index,
        };
        if !graph && self.map_rasters.key == key && !self.map_rasters.dirty {
            return None;
        }

        let glotec = feeds.glotec.data();
        let wam = feeds.wamipe.data();
        let derived = std::cell::OnceCell::new();
        let wmm = std::cell::OnceCell::new();
        let fh = |lat: f64, lon: f64, h: f64| {
            wmm.get_or_init(|| self.wmm.at(Wmm::decimal_year(now)))
                .field(LatLon::new(lat, lon), h)
                .gyrofrequency_mhz()
        };
        let noise_map = {
            let (lo, hi) = crate::climatology::noise_range(self.model.f_mhz);
            Colormap::Noise { lo, hi }
        };
        let clim = clim.as_ref().map(|c| c.1.as_ref());
        let anom = anom.as_ref().map(|a| a.1.as_ref());
        let resolve = |(i, r)| -> Option<SourceGrid> {
            let copy = |g: &LatLonGrid, c| (Grid::Regular(Arc::new(g.clone())), c);
            Some(match r {
                Raytrace(output) => {
                    let mut grid = self.ray_maps.grid(output)?;
                    if !graph && self.algebra.operation.is_none() {
                        let category = self.map_rasters.appearance(Choice::Layer(Some(r))).category;
                        if let (Some(index), Grid::Polar(_, values)) = (category, &mut grid) {
                            for value in Arc::make_mut(values).iter_mut().filter(|v| v.is_finite())
                            {
                                *value = if *value == index as f32 { 100. } else { 0. };
                            }
                        }
                    }
                    (grid, Colormap::Profile { lo_milli: 0, hi_milli: 1000 })
                }
                Density(source) => (
                    Grid::Regular(self.raster_density.grid(source, is_pair && i == 1)?),
                    Colormap::Profile { lo_milli: 0, hi_milli: 1000 },
                ),
                Aurora => copy(&feeds.ovation.data()?.grid, Colormap::Aurora),
                Drap => copy(&feeds.drap.data()?.grid, Colormap::Absorption),
                SoilMoisture => (
                    Grid::Regular(Arc::clone(&feeds.soil_moisture.data()?.grid)),
                    Colormap::SoilMoisture,
                ),
                Gim => copy(gim.as_ref()?.maps.get(gim_index?)?, Colormap::Tec),
                Tec => copy(&glotec.as_ref()?.tec, Colormap::Tec),
                Fof2 => copy(&glotec.as_ref()?.fof2, Colormap::Fof2),
                WamipeTec => copy(wam.as_ref()?.now.tec.as_ref()?, Colormap::Tec),
                WamipeFof2 => copy(wam.as_ref()?.now.fof2.as_ref()?, Colormap::Fof2),
                Glotec(k) => {
                    (Grid::Regular(Arc::new(k.grid(glotec.as_deref()?, &fh)?)), k.colormap())
                }
                Wamipe(k) => {
                    let g = derived.get_or_init(|| wamipe_maps(wam.as_deref()?)).as_ref()?;
                    (Grid::Regular(Arc::new(k.grid(g, &fh)?)), k.colormap())
                }
                WamProfile(k) => {
                    use realtime::ProfileLayer::*;
                    let p = wam.as_ref()?.profiles.as_ref()?.now.as_ref()?;
                    let grid = match k {
                        FoE => &p.fo_e,
                        HmE => &p.hm_e,
                        FoF1 => &p.fo_f1,
                        HmF1 => &p.hm_f1,
                        YmF2 => &p.ym_f2,
                    };
                    copy(grid, k.colormap())
                }
                Magnetic(k) => copy(&feeds.magnetic(k).data()?.grid, k.colormap()),
                Model(k) => {
                    let maps: &ModelMaps = &models[&k.slot].as_ref()?.1;
                    let i = k.out as usize;
                    copy(maps.grids.get(i)?, maps.scales.get(i)?.0)
                }
                ClimCcir => copy(clim?.fof2_ccir.as_ref()?, Colormap::Fof2),
                ClimUrsi => copy(clim?.fof2_ursi.as_ref()?, Colormap::Fof2),
                ClimFoes => copy(clim?.foes.as_ref()?, Colormap::FoEs),
                ClimNoiseAtmos => copy(clim?.noise_atmos.as_ref()?, noise_map),
                ClimNoiseTotal => copy(clim?.noise_total.as_ref()?, noise_map),
                AnomGlotecCcir => copy(anom?.glotec_ccir.as_ref()?, Colormap::Anomaly),
                AnomGlotecUrsi => copy(anom?.glotec_ursi.as_ref()?, Colormap::Anomaly),
                AnomWamipeCcir => copy(anom?.wamipe_ccir.as_ref()?, Colormap::Anomaly),
                AnomWamipeUrsi => copy(anom?.wamipe_ursi.as_ref()?, Colormap::Anomaly),
                AnomSwpcTec => copy(
                    &feeds.wam_anomaly.data()?.tec,
                    Colormap::Difference { full: crate::swpcanom::TEC_FULL as i16 },
                ),
                AnomSwpcMuf => copy(
                    &feeds.wam_anomaly.data()?.muf,
                    Colormap::Difference { full: crate::swpcanom::MUF_FULL as i16 },
                ),
            })
        };
        let sources = requested.into_iter().enumerate().map(resolve).collect();
        Some((key, sources))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{self, Basemap, ComposeOptions, PixelGrid};

    fn source(values: [f32; 4]) -> Option<SourceGrid> {
        Some((
            Grid::Regular(Arc::new(LatLonGrid {
                nlat: 2,
                nlon: 2,
                lat0: -45.,
                dlat: 90.,
                lon0: 0.,
                dlon: 180.,
                values: values.into(),
            })),
            Colormap::Fof2,
        ))
    }

    #[test]
    fn display_selector_tracks_units_and_only_offers_vertical_for_volumes() {
        use super::super::layer_picker::input::click;
        use egui::Shape;
        for source in [Raster::Fof2, Raster::Density(super::super::DensitySource::WamIpe)] {
            let mut cache = Cache::default();
            let key = Choice::Layer(Some(source));
            cache.appearance.entry(key).or_default().threshold =
                Some(ValueRange { low: 1., high: 3. });
            let ctx = egui::Context::default();
            let frame = |cache: &mut Cache, events| {
                let mut output =
                    ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                        ui.set_width(266.);
                        let mode = cache.display_ui(ui, key, &[]);
                        cache.options(ui, key, &mode.unit("MHz"));
                    });
                output.textures_delta.clear();
                output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(t) => {
                            Some((t.galley.text().to_owned(), t.visual_bounding_rect().center()))
                        }
                        _ => None,
                    })
                    .collect::<HashMap<_, _>>()
            };
            let press = |cache: &mut Cache, pos| {
                frame(cache, click(pos, true));
                frame(cache, click(pos, false));
            };
            let controls = frame(&mut cache, vec![]);
            press(&mut cache, controls["Auto scale"]);
            assert!(cache.appearance(key).auto_scale);
            press(&mut cache, controls["Value"]);
            let menu = frame(&mut cache, vec![]);
            let volume = matches!(source, Raster::Density(_));
            assert_eq!(menu.contains_key("Vertical derivative"), volume);
            assert!(menu.contains_key("Contours") && menu.contains_key("Gradient vector"));
            let mode = if volume { FieldMode::Vertical } else { FieldMode::Magnitude };
            press(&mut cache, menu[mode.label()]);
            assert_eq!(cache.mode(key), mode);
            assert!(cache.appearance(key).threshold.is_none());
            let labels = frame(&mut cache, vec![]);
            assert!(labels.contains_key(if volume {
                "Threshold (el/m³/km)"
            } else {
                "Threshold (MHz/km)"
            }));
        }
    }

    #[test]
    fn contour_density_changes_only_the_display_and_is_remembered_per_layer() {
        use super::super::layer_picker::input::click;
        use egui::Shape;
        let mut cache = Cache::default();
        let choice = Choice::Layer(Some(Raster::Fof2));
        let ctx = egui::Context::default();
        let frame = |cache: &mut Cache, events| {
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                ui.set_width(266.);
                cache.display_ui(ui, choice, &[]);
            });
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect::<HashMap<_, _>>()
        };
        let press = |cache: &mut Cache, label: &str| {
            let labels = frame(cache, vec![]);
            let pos = labels[label];
            frame(cache, click(pos, true));
            frame(cache, click(pos, false));
        };
        assert!(!frame(&mut cache, vec![]).contains_key("Contour density"));
        press(&mut cache, "Value");
        press(&mut cache, "Contours");
        cache.replace(
            Key { sources: vec![(Raster::Fof2, 1)], ..Default::default() },
            vec![source([2., 6., 10., 14.])],
            &Default::default(),
        );
        let initial = cache.revision;
        assert_eq!(cache.overlays()[0].contour_levels, 11);
        press(&mut cache, "Default (11)");
        press(&mut cache, "Dense (23)");
        assert_eq!(cache.overlays()[0].contour_levels, 23);
        assert!(cache.revision > initial && !cache.dirty);
        press(&mut cache, "Dense (23)");
        press(&mut cache, "Custom");
        assert!(frame(&mut cache, vec![]).contains_key("23"));
        assert_eq!(cache.appearance(choice).contour_density, ContourDensity::Custom(23));
        press(&mut cache, "Contours");
        press(&mut cache, "Value");
        assert!(!frame(&mut cache, vec![]).contains_key("Contour density"));
        assert_eq!(cache.appearance(choice).contour_density.levels(), 23);
        assert_eq!(cache.appearance(Choice::Layer(Some(Raster::Tec))).contour_density.levels(), 11);
    }

    #[test]
    fn auto_scale_is_independent_per_view_and_preserves_the_source() {
        let mut cache = Cache::default();
        let choice = Choice::Layer(Some(Raster::Fof2));
        cache.replace(
            Key { sources: vec![(Raster::Fof2, 1)], ..Default::default() },
            vec![source([2., 6., 10., 14.])],
            &Default::default(),
        );
        cache.appearance.insert(choice, Appearance { auto_scale: true, ..Default::default() });
        let view = |lat| PixelGrid {
            size: [2; 2],
            max_c: 1.,
            coords: vec![[lat, 0.], [lat, 180.], [lat, 90.], [f32::NAN; 2]],
        };
        cache.prepare_view(&view(-45.), 0);
        cache.prepare_view(&view(45.), 1);
        assert_eq!(cache.overlays_at(0)[0].scale, Some(ValueRange { low: 2., high: 6. }));
        assert_eq!(cache.overlays_at(1)[0].scale, Some(ValueRange { low: 10., high: 14. }));
        cache.appearance.get_mut(&choice).unwrap().threshold =
            Some(ValueRange { low: 4., high: 7. });
        cache.prepare_view(&view(-45.), 0);
        assert_eq!(cache.overlays_at(0)[0].scale, Some(ValueRange { low: 4., high: 6. }));
        assert_eq!(cache.overlays_at(0)[0].grid.values(), &[2., 6., 10., 14.]);
    }

    #[test]
    fn gradient_menu_recolors_only_the_selected_layer_and_hover_keeps_its_units() {
        use super::super::layer_picker::input::click;
        use egui::{pos2, Event, Shape};
        let mut cache = Cache::default();
        let layer = Choice::Layer(Some(Raster::Fof2));
        cache.replace(
            Key { sources: vec![(Raster::Fof2, 1)], ..Default::default() },
            vec![source([2., 6., 10., 14.])],
            &Default::default(),
        );
        let ctx = egui::Context::default();
        let frame = |cache: &mut Cache, events| {
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                ui.set_width(266.);
                cache.options(ui, layer, "MHz");
                let (_, map) = ui.allocate_exact_size(egui::vec2(260., 240.), egui::Sense::hover());
                if let Some(pos) = map.hover_pos() {
                    cache.hover(&map, 0, LatLon::new(0., pos.x as f64 - 60.));
                }
            });
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect::<HashMap<_, _>>()
        };
        let revision = cache.revision;
        let menu = frame(&mut cache, vec![])["Default"];
        frame(&mut cache, click(menu, true));
        frame(&mut cache, click(menu, false));
        let item = frame(&mut cache, vec![])["Viridis"];
        frame(&mut cache, click(item, true));
        frame(&mut cache, click(item, false));
        assert!(cache.revision > revision);
        assert_eq!(cache.visible_sources(), [Raster::Fof2]);
        assert_eq!(cache.overlays()[0].gradient, Gradient::Viridis);
        assert_eq!(cache.gradient(Choice::Layer(Some(Raster::Tec))), Gradient::Native);
        // Let egui retire the popup covering the mock map before moving onto it.
        frame(&mut cache, vec![]);
        frame(&mut cache, vec![Event::PointerMoved(pos2(150., 200.))]);
        let labels = frame(&mut cache, vec![]);
        assert!(labels.contains_key("foF2 (GloTEC)"), "{labels:?}");
        assert!(labels.contains_key("8 MHz"));
        let moved = frame(&mut cache, vec![Event::PointerMoved(pos2(60., 200.))]);
        assert!(moved.contains_key("6 MHz"));
        assert!(!moved.contains_key("8 MHz"));
        cache.appearance.get_mut(&layer).unwrap().transparency = 100;
        assert!(cache.visible_sources().is_empty());
        assert!(!frame(&mut cache, vec![]).contains_key("6 MHz"));
    }

    #[test]
    fn density_legend_tracks_physical_values_and_only_the_display_is_normalized() {
        let layer = Raster::Density(super::super::DensitySource::WamIpe);
        let grid = source([1e11, 2e11, 3e11, f32::NAN]).unwrap().0;
        let input = Some((grid.clone(), Colormap::Profile { lo_milli: 0, hi_milli: 1000 }));
        let mut cache = Cache::default();
        let key = || Key { sources: vec![(layer, 1)], ..Default::default() };
        cache.replace(key(), vec![input.clone()], &Default::default());
        assert_eq!(cache.overlays[0].readout.unit, "TECU");
        assert_eq!(cache.overlays[0].readout.parameter, "Vertical electron content");
        let scale = cache.single_scale(layer).unwrap();
        assert_eq!((scale.low, scale.high), (1e11, 3e11));
        assert!(std::ptr::eq(cache.overlays[0].grid.values(), grid.values()));
        assert_eq!(cache.overlays[0].grid.values()[0], 1e11);
        assert_eq!(cache.overlays[0].grid.values()[2], 3e11);
        assert!(cache.overlays[0].grid.values()[3].is_nan());
        cache.replace(
            Key { operation: Some(Operation::Sum), ..key() },
            vec![input],
            &Default::default(),
        );
        assert_eq!(cache.scale().unwrap().high, 3e11);
        assert!(cache.single_scale(layer).is_none());
        cache.replace(key(), vec![None], &Default::default());
        assert!(cache.overlays.is_empty() && cache.scale().is_none());
    }

    #[test]
    fn controls_are_per_layer_and_only_offer_thresholds_for_sources_and_subtraction() {
        use egui::{Event, Shape};
        let mut cache = Cache::default();
        let layer = Choice::Layer(Some(Raster::Fof2));
        cache.replace(
            Key { sources: vec![(Raster::Fof2, 1)], ..Default::default() },
            vec![source([2., 6., 10., 14.])],
            &Default::default(),
        );
        let ctx = egui::Context::default();
        let frame = |cache: &mut Cache, choice, events| {
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                ui.set_width(266.);
                egui::ScrollArea::vertical().max_height(180.).show(ui, |ui| {
                    cache.options(ui, choice, "MHz");
                    ui.add_space(500.);
                });
            });
            out.textures_delta.clear();
            let labels = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            let circles = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Circle(c) => Some(c.center),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let label = |name| labels.iter().find(|(l, _)| l == name).map(|(_, pos)| *pos);
            assert!(label("Transparency").is_some());
            (label("Threshold (MHz)"), circles)
        };
        let button = |pos, pressed| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ]
        };
        let revision = cache.revision;
        let (toggle, _) = frame(&mut cache, layer, vec![]);
        let toggle = toggle.unwrap();
        frame(&mut cache, layer, button(toggle, true));
        frame(&mut cache, layer, button(toggle, false));
        assert_eq!(cache.appearance(layer).threshold, Some(ValueRange { low: 2., high: 14. }));
        assert!(cache.revision > revision);
        let (_, handles) = frame(&mut cache, layer, vec![]);
        let [low, high] = handles[handles.len() - 2..] else { panic!("missing threshold handles") };
        for (start, t) in [(low, 0.25), (high, 0.75)] {
            let end = low.lerp(high, t);
            frame(&mut cache, layer, button(start, true));
            frame(&mut cache, layer, vec![Event::PointerMoved(end)]);
            frame(&mut cache, layer, button(end, false));
        }
        let range = cache.overlays()[0].threshold.unwrap();
        assert!(range.low > 2. && range.high < 14. && range.low < range.high);
        // Grab off-centre in the blue span. Both endpoints move as one,
        // including when dragging past either end of the rail.
        let (_, handles) = frame(&mut cache, layer, vec![]);
        let [left, right] = handles[handles.len() - 2..] else {
            panic!("missing threshold handles")
        };
        let grab = left.lerp(right, 0.35);
        frame(&mut cache, layer, button(grab, true));
        assert_eq!(cache.overlays()[0].threshold, Some(range));
        for dx in [15., 450., -450., 0.] {
            frame(&mut cache, layer, vec![Event::PointerMoved(grab + egui::vec2(dx, 0.))]);
            let moved = cache.overlays()[0].threshold.unwrap();
            assert!(((moved.high - moved.low) - (range.high - range.low)).abs() < 1e-5);
            match dx {
                15. => assert!(moved.low > range.low),
                450. => assert_eq!(moved.high, 14.),
                -450. => assert_eq!(moved.low, 2.),
                _ => assert_eq!(moved, range),
            }
        }
        frame(&mut cache, layer, button(grab, false));
        for op in Operation::ALL {
            let choice = Choice::Algebra(op);
            assert_eq!(frame(&mut cache, choice, vec![]).0.is_some(), op == Operation::Difference);
            assert!(cache.appearance(choice).threshold.is_none());
        }
        assert_eq!(cache.overlays()[0].threshold, Some(range));
        frame(&mut cache, layer, vec![]);
        frame(&mut cache, layer, button(toggle, true));
        frame(&mut cache, layer, button(toggle, false));
        assert!(cache.overlays()[0].threshold.is_none());
    }

    #[test]
    fn histogram_keeps_raw_values_and_clears_when_sources_change() {
        let mut cache = Cache::default();
        let key = || Key {
            operation: Some(Operation::H3Histogram),
            sources: vec![(Raster::Fof2, 10), (Raster::WamipeFof2, 10)],
            gim_index: None,
        };
        let x = source([5.; 4]);
        let y = source([10.; 4]);
        cache.replace(key(), vec![x.clone(), y], &Default::default());
        assert!(cache.overlays().is_empty() && cache.scale().is_none());
        assert_eq!(cache.histogram_unit, "MHz");
        assert_eq!(cache.histogram.inputs.len(), 2);
        assert_eq!(cache.histogram.inputs[1].values(), &[10.; 4]);
        cache.replace(key(), vec![x.clone(), None], &Default::default());
        assert_eq!(cache.missing, [Raster::WamipeFof2]);
        assert!(cache.visible_sources().is_empty());
        assert!(cache.histogram.inputs.is_empty());
        cache.replace(
            Key { sources: vec![(Raster::Fof2, 10)], ..Default::default() },
            vec![x],
            &Default::default(),
        );
        assert_eq!(cache.overlays().len(), 1);
        assert!(cache.histogram.inputs.is_empty());
    }

    #[test]
    fn subtraction_paints_one_overlay_and_missing_inputs_clear_the_previous_result() {
        let mut cache = Cache::default();
        let key = || Key {
            operation: Some(Operation::Difference),
            sources: vec![(Raster::Fof2, 10), (Raster::WamipeFof2, 10)],
            gim_index: None,
        };
        let x = source([2., 4., 6., f32::NAN]);
        let y = source([4.; 4]);
        cache.replace(key(), vec![x.clone(), y.clone()], &Default::default());
        assert_eq!(cache.overlays.len(), 1);
        assert_eq!(cache.overlays[0].readout.unit, "MHz");
        assert!(cache.matches(Operation::Difference, &[Raster::Fof2, Raster::WamipeFof2]));
        assert_eq!(cache.visible_sources(), [Raster::Fof2,Raster::WamipeFof2]);
        assert!(!cache.matches(Operation::Difference, &[Raster::WamipeFof2, Raster::Fof2]));
        let scale = cache.scale().unwrap();
        assert_eq!((scale.low, scale.high), (-2., 2.));
        let grid = PixelGrid {
            size: [2; 2],
            max_c: 1.,
            coords: vec![[-45., 0.], [-45., 180.], [45., 0.], [45., 180.]],
        };
        let map = Basemap::embedded();
        let render = |cache: &Cache| {
            raster::compose(
                &grid,
                &ComposeOptions {
                    basemap: &map,
                    tiles: None,
                    subsolar: None,
                    land_mask: None,
                    overlays: cache.overlays(),
                },
            )
        };
        let painted = render(&cache);
        let plain = render(&Cache::default());
        assert!(painted[2] > painted[0]); // negative is blue
        assert!(painted[8] > painted[10]); // positive is red
        assert_eq!(painted[12..], plain[12..]); // missing data is transparent
        let choice = Choice::Algebra(Operation::Difference);
        cache.appearance.insert(
            choice,
            Appearance { threshold: Some(ValueRange { low: -2., high: 0. }), ..Default::default() },
        );
        let filtered = render(&cache);
        assert_eq!(filtered[..8], painted[..8]);
        assert_eq!(filtered[8..], plain[8..]);
        cache.appearance.get_mut(&choice).unwrap().transparency = 50;
        let faded = render(&cache);
        for i in 0..8 {
            let midpoint = (painted[i] as f32 + plain[i] as f32) * 0.5;
            assert!((faded[i] as f32 - midpoint).abs() <= 1.);
        }
        assert_eq!(faded[8..], plain[8..]);
        cache.appearance.get_mut(&choice).unwrap().transparency = 100;
        assert!(cache.visible_sources().is_empty());
        assert_eq!(render(&cache), plain);
        cache.appearance.remove(&choice);
        cache.replace(key(), vec![x, None], &Default::default());
        assert_eq!(cache.missing, [Raster::WamipeFof2]);
        assert_eq!(render(&cache), plain);
        cache.replace(key(), vec![y.clone(), y], &Default::default());
        assert_eq!((cache.scale().unwrap().low, cache.scale().unwrap().high), (0., 0.));
        assert!(cache.overlays[0].grid.values().iter().all(|&v| v == 0.));
        cache.replace(Key::default(), vec![], &Default::default());
        assert!(cache.overlays.is_empty());
    }
}
