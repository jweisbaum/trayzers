//! Resolve the same source grids for individual overlays and raster algebra.
//! One cache serves both map projections. Zoom and pan only reproject the result.
use crate::i18n::tr;
use super::{
    raster_algebra::Operation, raster_histogram::HistogramLayer, raster_picker::Choice,
    wamipe_maps, Layers, ModelMaps, Raster, TrayzersApp,
};
use crate::{
    geo::LatLon,
    raster::{Grid, Overlay, ValueRange},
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
}

impl Layer {
    fn new(choice: Choice, (grid, map): SourceGrid) -> Option<Self> {
        let bounds = ValueRange::of_values(grid.values())?;
        let scale = match choice {
            Choice::Algebra(Operation::Difference) => Some(bounds.symmetric()),
            Choice::Layer(Some(Raster::Density(_))) | Choice::Algebra(_) => Some(bounds),
            _ => None,
        };
        Some(Self { choice, grid, map, bounds, scale })
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Appearance {
    transparency: u8,
    threshold: Option<ValueRange>,
}

impl Appearance {
    fn opacity(self) -> f32 {
        (100 - self.transparency) as f32 / 100.
    }

    fn ui(&mut self, ui: &mut egui::Ui, bounds: Option<ValueRange>, unit: Option<&str>) {
        ui.add(egui::Slider::new(&mut self.transparency, 0..=100).suffix("%").text(tr("Transparency")));
        let Some(unit) = unit else { return };
        let mut enabled = self.threshold.is_some();
        let label = if unit.is_empty() || unit == "unitless" {
            tr("Threshold").to_owned()
        } else {
            crate::i18n::msg("Threshold ({0})", &[&unit])
        };
        if ui
            .add_enabled(bounds.is_some() || enabled, egui::Checkbox::new(&mut enabled, label))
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
                            }),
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
    appearance: HashMap<Choice, Appearance>,
    pub missing: Vec<Raster>,
    pub histogram: HistogramLayer,
}

impl Cache {
    pub fn single_scale(&self, raster: Raster) -> Option<ValueRange> {
        self.layer(Choice::Layer(Some(raster)))?.scale
    }

    pub fn scale(&self) -> Option<ValueRange> {
        self.overlays.first()?.scale
    }

    fn layer(&self, choice: Choice) -> Option<&Layer> {
        self.overlays.iter().find(|layer| layer.choice == choice)
    }

    fn appearance(&self, choice: Choice) -> Appearance {
        self.appearance.get(&choice).copied().unwrap_or_default()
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
        if *style != previous && choice != Choice::Algebra(Operation::H3Histogram) {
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
        runs.set_appearance(style.opacity(), style.threshold);
    }

    pub fn draw_histogram(
        &mut self,
        painter: &egui::Painter,
        view: &super::MapView,
        response: &egui::Response,
    ) {
        let opacity = self.appearance(Choice::Algebra(Operation::H3Histogram)).opacity();
        if let Some(hist) = &mut self.histogram.data {
            hist.draw(painter, view, response, opacity);
        }
    }

    pub fn matches(&self, op: Operation, inputs: &[Raster]) -> bool {
        self.key.operation == Some(op)
            && self.key.sources.iter().map(|s| s.0).eq(inputs.iter().copied())
    }

    pub fn overlays(&self) -> Vec<Overlay<'_>> {
        self.overlays
            .iter()
            .filter_map(|layer| {
                let style = self.appearance(layer.choice);
                (style.transparency < 100).then_some(Overlay {
                    grid: &layer.grid,
                    map: layer.map,
                    opacity: style.opacity(),
                    threshold: style.threshold,
                    scale: layer.scale,
                })
            })
            .collect()
    }

    fn replace(&mut self, key: Key, sources: Vec<Option<SourceGrid>>) {
        self.revision += 1;
        self.missing = key
            .sources
            .iter()
            .zip(&sources)
            .filter_map(|(&(layer, _), grid)| grid.is_none().then_some(layer))
            .collect();
        self.key = key;
        self.overlays.clear();
        self.histogram.clear();
        let Some(op) = self.key.operation else {
            for (&(layer, _), source) in self.key.sources.iter().zip(sources) {
                if let Some(source) = source {
                    self.overlays.extend(Layer::new(Choice::Layer(Some(layer)), source));
                }
            }
            return;
        };
        if !self.missing.is_empty() {
            return;
        }
        if op == Operation::H3Histogram {
            self.histogram.inputs.extend(sources.into_iter().flatten().map(|(grid, _)| grid));
            return;
        }
        let inputs: Vec<_> = sources.iter().flatten().map(|(g, _)| g).collect();
        if let Some(grid) = op.calculate_grids(&inputs) {
            let map = Colormap::Profile { lo_milli: 0, hi_milli: 1000 };
            self.overlays.extend(Layer::new(Choice::Algebra(op), (grid, map)));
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
        use Raster::*;
        let requested = self.requested_rasters();
        let is_pair = self.algebra.operation == Some(Operation::Difference);
        self.sync_density_rasters(&requested, is_pair);
        let clim = self.climatology_grids();
        let anom = self.anomaly_grids();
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
        if self.map_rasters.key == key {
            return;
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
                    (self.ray_maps.grid(output)?, Colormap::Profile { lo_milli: 0, hi_milli: 1000 })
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
        self.map_rasters.replace(key, sources);
        self.ctx.request_repaint();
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
    fn density_legend_tracks_physical_values_and_only_the_display_is_normalized() {
        let layer = Raster::Density(super::super::DensitySource::WamIpe);
        let grid = source([1e11, 2e11, 3e11, f32::NAN]).unwrap().0;
        let input = Some((grid.clone(), Colormap::Profile { lo_milli: 0, hi_milli: 1000 }));
        let mut cache = Cache::default();
        let key = || Key { sources: vec![(layer, 1)], ..Default::default() };
        cache.replace(key(), vec![input.clone()]);
        let scale = cache.single_scale(layer).unwrap();
        assert_eq!((scale.low, scale.high), (1e11, 3e11));
        assert!(std::ptr::eq(cache.overlays[0].grid.values(), grid.values()));
        assert_eq!(cache.overlays[0].grid.values()[0], 1e11);
        assert_eq!(cache.overlays[0].grid.values()[2], 3e11);
        assert!(cache.overlays[0].grid.values()[3].is_nan());
        cache.replace(Key { operation: Some(Operation::Sum), ..key() }, vec![input]);
        assert_eq!(cache.scale().unwrap().high, 3e11);
        assert!(cache.single_scale(layer).is_none());
        cache.replace(key(), vec![None]);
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
        cache.replace(key(), vec![x.clone(), y]);
        assert!(cache.overlays().is_empty() && cache.scale().is_none());
        assert_eq!(cache.histogram.inputs.len(), 2);
        assert_eq!(cache.histogram.inputs[1].values(), &[10.; 4]);
        cache.replace(key(), vec![x.clone(), None]);
        assert_eq!(cache.missing, [Raster::WamipeFof2]);
        assert!(cache.histogram.inputs.is_empty());
        cache.replace(Key { sources: vec![(Raster::Fof2, 10)], ..Default::default() }, vec![x]);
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
        cache.replace(key(), vec![x.clone(), y.clone()]);
        assert_eq!(cache.overlays.len(), 1);
        assert!(cache.matches(Operation::Difference, &[Raster::Fof2, Raster::WamipeFof2]));
        assert!(!cache.matches(Operation::Difference, &[Raster::WamipeFof2, Raster::Fof2]));
        let scale = cache.scale().unwrap();
        assert_eq!((scale.low, scale.high), (-2., 2.));
        let grid = PixelGrid {
            size: 2,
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
            Appearance { threshold: Some(ValueRange { low: -2., high: 0. }), transparency: 0 },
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
        assert_eq!(render(&cache), plain);
        cache.appearance.remove(&choice);
        cache.replace(key(), vec![x, None]);
        assert_eq!(cache.missing, [Raster::WamipeFof2]);
        assert_eq!(render(&cache), plain);
        cache.replace(key(), vec![y.clone(), y]);
        assert_eq!((cache.scale().unwrap().low, cache.scale().unwrap().high), (0., 0.));
        assert!(cache.overlays[0].grid.values().iter().all(|&v| v == 0.));
        cache.replace(Key::default(), vec![]);
        assert!(cache.overlays.is_empty());
    }
}
