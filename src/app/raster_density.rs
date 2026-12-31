//! Horizontal slices and vertical integrals of the same electron density
//! profiles used in the distance/height view.
use crate::units::WithUnit;
use super::{raster_picker::Choice, Raster, TrayzersApp};
use crate::i18n::tr;
use crate::raster::FieldMode;
use crate::{
    geo::LatLon,
    ionoconfig::{IonoConfig, ModelType},
    ionomodel::{self, Drivers, Env},
    realtime::LatLonGrid,
    wamipe::Density,
};
use chrono::{DateTime, Utc};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) enum Source {
    WamIpe,
    Builtin(ModelType),
    Saved(#[serde(with = "crate::ionomodel::saved_slot")] u32),
}

impl Source {
    pub const BUILTINS: [Self; 3] = [
        Self::Builtin(ModelType::Iri2026),
        Self::Builtin(ModelType::NeQuick2),
        Self::Builtin(ModelType::EChaim),
    ];

    pub(super) fn config(self) -> Option<IonoConfig> {
        match self {
            Self::WamIpe => None,
            Self::Saved(slot) => ionomodel::entries()
                .into_iter()
                .find(|e| e.slot == slot && ionomodel::supports_density(&e.config))
                .map(|e| e.config),
            Self::Builtin(model) => Some(IonoConfig::builtin(model)),
        }
    }

    pub fn available(self) -> bool {
        match self {
            Self::WamIpe => true,
            Self::Builtin(_) => Self::BUILTINS.contains(&self),
            Self::Saved(_) => self.config().is_some(),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::WamIpe => "WAM-IPE".into(),
            Self::Builtin(m) => m.label().into(),
            Self::Saved(_) => self
                .config()
                .as_ref()
                .map(ionomodel::config_label)
                .unwrap_or_else(|| "Unavailable model".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Heights {
    low: i32,
    high: i32,
}

impl Default for Heights {
    fn default() -> Self {
        Self { low: 100, high: 500 }
    }
}

impl Heights {
    fn unit(self) -> &'static str {
        if self.low == self.high {
            "el/m³"
        } else {
            "TECU"
        }
    }

    fn clamp(&mut self, bounds: Self) {
        self.low = self.low.clamp(bounds.low, bounds.high);
        self.high = self.high.clamp(self.low, bounds.high);
    }

    fn logarithmic(self) -> bool {
        self.low > 0 && self.high > 2000
    }

    fn ui(&mut self, ui: &mut egui::Ui, bounds: Self) {
        self.clamp(bounds);
        ui.small(tr("Height"));
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width().max(70.);
            super::range_slider::show(
                ui,
                &mut self.low,
                &mut self.high,
                bounds.low..=bounds.high,
                bounds.logarithmic(),
                false,
            );
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.low).range(bounds.low..=self.high).with_unit("km"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::DragValue::new(&mut self.high).range(self.low..=bounds.high).with_unit("km"));
                });
            });
        });
    }

    // Resolve the thin lower layers finely and increase spacing in the
    // topside. Always include both requested endpoints, even 1 km apart.
    fn model_heights(self) -> Vec<f64> {
        let mut h = self.low;
        let mut heights = vec![h as f64];
        while h < self.high {
            let step = match h {
                ..200 => 1,
                ..600 => 2,
                ..1000 => 5,
                ..2000 => 10,
                ..10000 => 50,
                _ => 200,
            };
            h = (h + step).min(self.high);
            heights.push(h as f64);
        }
        heights
    }

    /// Coefficients for piecewise linear interpolation, or for integrating
    /// each segment clipped to the two handles. 1 km / 10^16 = 10^-13 TECU
    /// per electron per cubic metre. Zero weights must never read missing data.
    fn weights(self, z: &[f64]) -> Result<Vec<(usize, f64)>, String> {
        let (lo, hi) = (self.low as f64, self.high as f64);
        if z.is_empty()
            || !z.iter().all(|h| h.is_finite())
            || z.windows(2).any(|p| p[1] <= p[0])
            || lo < z[0]
            || hi > z[z.len() - 1]
            || hi < lo
        {
            return Err("Height outside the available density profile.".into());
        }
        if lo == hi {
            let i = z.partition_point(|&h| h < lo);
            if z[i] == lo {
                return Ok(vec![(i, 1.)]);
            }
            let t = (lo - z[i - 1]) / (z[i] - z[i - 1]);
            return Ok(vec![(i - 1, 1. - t), (i, t)]);
        }
        let mut w = vec![0.; z.len()];
        for (i, pair) in z.windows(2).enumerate() {
            let a = pair[0].max(lo);
            let b = pair[1].min(hi);
            if b > a {
                let t = ((a + b) * 0.5 - pair[0]) / (pair[1] - pair[0]);
                w[i] += (1. - t) * (b - a) * 1e-13;
                w[i + 1] += t * (b - a) * 1e-13;
            }
        }
        Ok(w.into_iter().enumerate().filter(|&(_, w)| w > 0.).collect())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Band(Heights),
    Vertical { at: i32, bounds: Heights },
}

impl Selection {
    fn model_heights(self) -> Vec<f64> {
        match self {
            Self::Band(h) => h.model_heights(),
            Self::Vertical { at, bounds } => {
                ((at - 1).max(bounds.low)..=(at + 1).min(bounds.high)).map(f64::from).collect()
            }
        }
    }

    fn weights(self, z: &[f64]) -> Result<Vec<(usize, f64)>, String> {
        let at = match self {
            Self::Band(h) => return h.weights(z),
            Self::Vertical { at, .. } => at as f64,
        };
        if z.len() < 2
            || z.iter().any(|v| !v.is_finite())
            || z.windows(2).any(|v| v[1] <= v[0])
            || at < z[0]
            || at > z[z.len() - 1]
        {
            return Err("Need two valid altitude levels for a vertical derivative.".into());
        }
        let i = z.partition_point(|&h| h < at);
        if i > 0 && i + 1 < z.len() && z[i] == at {
            // Three-point derivative at an interior knot, with nonuniform spacing.
            let a = at - z[i - 1];
            let b = z[i + 1] - at;
            Ok(vec![
                (i - 1, -b / (a * (a + b))),
                (i, (b - a) / (a * b)),
                (i + 1, a / (b * (a + b))),
            ])
        } else {
            // Within a linear segment or at a profile endpoint.
            let j = i.max(1);
            let w = 1. / (z[j] - z[j - 1]);
            Ok(vec![(j - 1, -w), (j, w)])
        }
    }
}

fn combine(weights: &[(usize, f64)], value: impl Fn(usize) -> f64) -> f32 {
    let mut result = 0.;
    for &(i, weight) in weights {
        let n = value(i);
        if !n.is_finite() || n < 0. {
            return f32::NAN;
        }
        result += weight * n;
    }
    result as f32
}

/// Use native horizontal grids and nonuniform altitude knots for all
/// snapshots. Only SAMI3 stores densities in cm⁻³.
struct Volume<'a> {
    z: &'a [f64],
    levels: &'a [LatLonGrid],
    factor: f64,
}

impl<'a> Volume<'a> {
    fn from_density(d: &'a Density) -> Self {
        Self { z: &d.heights, levels: &d.levels, factor: 1. }
    }

    fn from_config(c: &'a IonoConfig) -> Option<Self> {
        if let Some(s) = &c.sami3 {
            Some(Self { z: &s.heights, levels: &s.levels, factor: 1e6 })
        } else if let Some(a) = &c.archive {
            Some(Self::from_density(&a.density))
        } else {
            Some(Self::from_density(&c.capture.as_ref()?.density))
        }
    }

    fn bounds(&self) -> Option<Heights> {
        let low = self.z.first()?.ceil() as i32;
        let high = self.z.last()?.floor() as i32;
        (low <= high).then_some(Heights { low, high })
    }

    fn sample(&self, h: Selection, stop: &AtomicBool) -> Result<LatLonGrid, String> {
        let weights = h.weights(self.z)?;
        if self.levels.len() != self.z.len() {
            return Err("Incomplete density volume.".into());
        }
        let first = &self.levels[0];
        if self.levels.iter().any(|g| {
            g.nlat != first.nlat
                || g.nlon != first.nlon
                || g.lat0 != first.lat0
                || g.lon0 != first.lon0
                || g.dlat != first.dlat
                || g.dlon != first.dlon
                || g.values.len() != first.nlat * first.nlon
        }) {
            return Err("Inconsistent density grids.".into());
        }
        let values = (0..first.values.len())
            .into_par_iter()
            .map(|k| {
                if stop.load(Ordering::Relaxed) || crate::priority::active() {
                    return f32::NAN;
                }
                combine(&weights, |i| self.levels[i].values[k] as f64 * self.factor)
            })
            .collect();
        Ok(first.with(values))
    }
}

enum Input {
    Live(Arc<Density>),
    Model(IonoConfig, Drivers),
}

impl Input {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Live(a), Self::Live(b)) => Arc::ptr_eq(a, b),
            (Self::Model(a, d), Self::Model(b, e)) => a == b && d == e,
            _ => false,
        }
    }

    fn sample(
        &self,
        heights: Selection,
        env: Option<&Env>,
        stop: &AtomicBool,
    ) -> Result<LatLonGrid, String> {
        let grid = match self {
            Self::Live(data) => Volume::from_density(data).sample(heights, stop)?,
            Self::Model(config, drivers) => {
                if let Some(volume) = Volume::from_config(config) {
                    volume.sample(heights, stop)?
                } else {
                    let z = heights.model_heights();
                    let weights = heights.weights(&z)?;
                    let column = ionomodel::density_column(
                        config,
                        drivers,
                        env.ok_or("Missing model parameters.")?,
                        &z,
                    )?;
                    let mut grid = ionomodel::sami3::grid(Vec::new());
                    grid.values = (0..grid.nlat * grid.nlon)
                        .into_par_iter()
                        .map(|i| {
                            if stop.load(Ordering::Relaxed) || crate::priority::active() {
                                return f32::NAN;
                            }
                            let point = LatLon::new(
                                grid.lat0 + (i / grid.nlon) as f64 * grid.dlat,
                                grid.lon0 + (i % grid.nlon) as f64 * grid.dlon,
                            );
                            let values = column(point);
                            combine(&weights, |i| values[i])
                        })
                        .collect();
                    grid
                }
            }
        };
        if !grid.values.iter().any(|v| v.is_finite()) {
            return Err("No density coverage at these heights.".into());
        }
        Ok(grid)
    }
}

// Y gets an independent range, even when X and Y use the same source.
type Key = (Source, bool);

#[derive(Default)]
pub(super) struct State {
    pub(super) ranges: HashMap<Key, Heights>,
    pub(super) derivative_heights: HashMap<Source, i32>,
    jobs: HashMap<Key, Job>,
    generation: u64,
}

struct Job {
    input: Arc<Input>,
    heights: Selection,
    stop: Arc<AtomicBool>,
    work: Work,
}

enum Work {
    Sampling(mpsc::Receiver<Result<LatLonGrid, String>>),
    Ready(u64, Arc<LatLonGrid>),
    Failed(String),
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Job {
    fn status(&self, ui: &mut egui::Ui) {
        match &self.work {
            Work::Sampling(_) => {
                ui.small(tr("Sampling density…"));
            }
            Work::Failed(message) => {
                ui.colored_label(ui.visuals().warn_fg_color, message);
            }
            Work::Ready(..) => {}
        }
    }

    fn start(ctx: egui::Context, input: Input, heights: Selection, env: Option<Env>) -> Self {
        let input = Arc::new(input);
        let sample = Arc::clone(&input);
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&stop);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let name = match sample.as_ref() {
                Input::Live(_) => "WAM-IPE",
                Input::Model(c, _) => &c.name,
            };
            let layer = match heights {
                Selection::Band(h) if h.low == h.high => format!("Electron density · {} km", h.low),
                Selection::Band(h) => format!("Electron content · {}–{} km", h.low, h.high),
                Selection::Vertical { at, .. } => format!("Density derivative · {at} km"),
            };
            let result = crate::priority::retry(|| {
                let activity = crate::job_log::Job::start(format!("{layer} · {name}"));
                let result = sample.sample(heights, env.as_ref(), &cancelled);
                activity.complete(&result, cancelled.load(Ordering::Relaxed) || crate::priority::active());
                result
            });
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
        Self { input, heights, stop, work: Work::Sampling(rx) }
    }
}

impl State {
    pub fn sampling(&self) -> bool {
        self.jobs.values().any(|j| matches!(j.work, Work::Sampling(_)))
    }

    pub fn unit(&self, source: Source, y: bool) -> &'static str {
        self.ranges.get(&(source, y)).copied().unwrap_or_default().unit()
    }

    pub fn generation(&self, source: Source, y: bool) -> u64 {
        match self.jobs.get(&(source, y)).map(|j| &j.work) {
            Some(Work::Ready(generation, _)) => *generation,
            _ => 0,
        }
    }

    pub fn grid(&self, source: Source, y: bool) -> Option<Arc<LatLonGrid>> {
        match &self.jobs.get(&(source, y))?.work {
            Work::Ready(_, grid) => Some(Arc::clone(grid)),
            _ => None,
        }
    }
}

impl TrayzersApp {
    pub(super) fn live_density(&self) -> Option<Arc<Density>> {
        self.wamipe_profiles()?.density.clone()
    }

    pub(super) fn density_time(&self, source: Source) -> Option<DateTime<Utc>> {
        match source {
            Source::WamIpe => Some(self.live_density()?.valid),
            Source::Builtin(_) => Some(Self::model_time()),
            Source::Saved(_) => Some(source.config()?.snapshot_time().unwrap_or_else(Self::model_time)),
        }
    }

    fn density_bounds(&self, source: Source) -> Option<Heights> {
        let model = match source {
            Source::WamIpe => return Volume::from_density(self.live_density()?.as_ref()).bounds(),
            Source::Builtin(m) => m,
            Source::Saved(_) => {
                let config = source.config()?;
                if let Some(volume) = Volume::from_config(&config) {
                    return volume.bounds();
                }
                config.model
            }
        };
        let (low, high) = match model {
            ModelType::Iri2026 => (65, 30000),
            ModelType::NeQuick2 => (60, 40000),
            ModelType::EChaim => (60, 2000),
            _ => return None,
        };
        Some(Heights { low, high })
    }

    pub(super) fn density_options(
        &mut self,
        ui: &mut egui::Ui,
        source: Source,
        y: bool,
    ) -> &'static str {
        let key = (source, y);
        let bounds = self.density_bounds(source);
        let heights = self.raster_density.ranges.entry(key).or_default();
        let vertical = self.algebra.operation.is_none()
            && self.map_rasters.mode(Choice::Layer(Some(Raster::Density(source))))
                == FieldMode::Vertical;
        if vertical {
            let at = self
                .raster_density
                .derivative_heights
                .entry(source)
                .or_insert((heights.low + heights.high) / 2);
            let range = bounds.unwrap_or(Heights { low: 60, high: 2000 });
            *at = (*at).clamp(range.low, range.high);
            ui.small(tr("Height"));
            let response = ui.add_enabled(
                bounds.is_some(),
                egui::Slider::new(at, range.low..=range.high)
                    .logarithmic(range.logarithmic())
                    .with_unit(" km"),
            );
            response.on_hover_ui(|ui| {
                if bounds.is_none() {
                    ui.small(tr("Waiting for the density profile…"));
                }
                if let Some(job) = self.raster_density.jobs.get(&key) {
                    job.status(ui);
                }
            });
            return "el/m³/km";
        }
        let old_unit = heights.unit();
        let slider = ui.push_id(key, |ui| {
            if let Some(bounds) = bounds {
                heights.ui(ui, bounds);
            } else {
                ui.add_enabled_ui(false, |ui| heights.ui(ui, Heights { low: 60, high: 2000 }));
            }
        });
        slider.response.on_hover_ui(|ui| {
            if bounds.is_none() {
                ui.small(tr("Waiting for the density profile…"));
                return;
            }
            ui.small(if heights.low == heights.high {
                tr("Electron density · el/m³")
            } else {
                tr("Vertical electron content · TECU")
            });
            if let Some(job) = self.raster_density.jobs.get(&key) {
                job.status(ui);
            }
        });
        if heights.unit() != old_unit {
            use super::{raster_algebra::Operation, raster_picker::Choice};
            let layer = Raster::Density(source);
            if !y {
                self.map_rasters.clear_threshold(Choice::Layer(Some(layer)));
            }
            if self.algebra.pair[usize::from(y)] == Some(layer) {
                self.map_rasters.clear_threshold(Choice::Algebra(Operation::Difference));
            }
        }
        heights.unit()
    }

    pub(super) fn sync_density_rasters(&mut self, requested: &[Raster], pair: bool) {
        let sources =
            requested
                .iter()
                .enumerate()
                .filter_map(|(i, r)| {
                    if let Raster::Density(s) = r {
                        Some((*s, pair && i == 1))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
        self.raster_density.jobs.retain(|key, _| sources.contains(key));
        for key @ (source, _) in sources {
            let input = match source {
                Source::WamIpe => self.live_density().map(Input::Live),
                _ => source.config().map(|c| {
                    let drivers = self.config_drivers(&c);
                    Input::Model(c, drivers)
                }),
            };
            let (Some(input), Some(bounds)) = (input, self.density_bounds(source)) else {
                self.raster_density.jobs.remove(&key);
                continue;
            };
            let heights = self.raster_density.ranges.entry(key).or_default();
            heights.clamp(bounds);
            let heights = if self.algebra.operation.is_none()
                && self.map_rasters.mode(Choice::Layer(Some(Raster::Density(source))))
                    == FieldMode::Vertical
            {
                let at = self
                    .raster_density
                    .derivative_heights
                    .entry(source)
                    .or_insert((heights.low + heights.high) / 2);
                *at = (*at).clamp(bounds.low, bounds.high);
                Selection::Vertical { at: *at, bounds }
            } else {
                Selection::Band(*heights)
            };
            if self
                .raster_density
                .jobs
                .get(&key)
                .is_none_or(|job| job.heights != heights || !job.input.same(&input))
            {
                // Keep only the latest requested height while tracing.
                if crate::priority::active() {
                    self.raster_density.jobs.remove(&key);
                    continue;
                }
                let env = match &input {
                    Input::Model(c, d) if c.snapshot_time().is_none() => Some(self.model_env(d)),
                    _ => None,
                };
                self.raster_density
                    .jobs
                    .insert(key, Job::start(self.ctx.clone(), input, heights, env));
                self.ctx.request_repaint();
            }
            let job = self.raster_density.jobs.get_mut(&key).unwrap();
            if let Work::Sampling(rx) = &job.work {
                let result = match rx.try_recv() {
                    Ok(result) => result,
                    Err(mpsc::TryRecvError::Empty) => continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Err("Density sampling stopped.".into())
                    }
                };
                job.work = match result {
                    Ok(grid) => {
                        self.raster_density.generation += 1;
                        Work::Ready(self.raster_density.generation, Arc::new(grid))
                    }
                    Err(e) => Work::Failed(e),
                };
                self.ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn readout_units_follow_each_density_height_selection() {
        use super::super::raster_algebra::Operation;
        let mut state = State::default();
        let source = Source::WamIpe;
        let layer = Raster::Density(source);
        let pair_unit =
            |state: &State| Operation::Difference.unit([layer, layer].into_iter(), state);
        assert_eq!(layer.readout(&state).unit, "TECU");
        assert_eq!(pair_unit(&state), Some("TECU"));
        let slice = Heights { low: 300, high: 300 };
        state.ranges.insert((source, false), slice);
        assert_eq!(layer.readout(&state).unit, "el/m³");
        assert_eq!(pair_unit(&state), None);
        state.ranges.insert((source, true), slice);
        assert_eq!(pair_unit(&state), Some("el/m³"));
    }

    fn layer(x: f32, y: f32) -> LatLonGrid {
        LatLonGrid {
            nlat: 1,
            nlon: 2,
            lat0: 15.,
            lon0: 30.,
            dlat: 1.,
            dlon: 180.,
            values: vec![x, y],
        }
    }

    #[test]
    fn native_levels_use_exact_endpoints_nonuniform_spacing_and_masks() {
        let field = Arc::new(Density {
            label: "test".into(),
            valid: DateTime::UNIX_EPOCH,
            heights: vec![100., 150., 300.],
            levels: vec![layer(0., f32::NAN), layer(2e11, 3e11), layer(2e11, 1e11)],
        });
        let input = Input::Live(Arc::clone(&field));
        let stop = AtomicBool::new(false);
        let get =
            |low, high| input.sample(Selection::Band(Heights { low, high }), None, &stop).unwrap();
        let at = get(150, 150);
        assert_eq!(at.values, [2e11, 3e11]);
        assert_eq!((at.lat0, at.lon0, at.dlon), (15., 30., 180.));
        assert_eq!(get(125, 125).values[0], 1e11);
        // 25 km with mean 1.5e11 plus 50 km with mean 2e11.
        let partial = get(125, 200);
        assert!((partial.values[0] - 1.375).abs() < 1e-6);
        assert!(partial.values[1].is_nan());
        // The values in each source grid have already been rounded to f32.
        assert!(get(150, 300).values.iter().all(|v| (v - 3.).abs() < 1e-6));
        assert!(input
            .sample(Selection::Band(Heights { low: 99, high: 123 }), None, &stop)
            .is_err());
        assert!(input
            .sample(Selection::Band(Heights { low: 222, high: 301 }), None, &stop)
            .is_err());
        assert!(input.same(&Input::Live(field)));
    }

    #[test]
    fn derivative_uses_km_nonuniform_levels_and_one_sided_edges() {
        let z = [100., 130., 200.];
        let levels = [layer(10000., 10.), layer(16900., 7.), layer(40000., 0.)];
        let volume = Volume { z: &z, levels: &levels, factor: 1e6 };
        let bounds = volume.bounds().unwrap();
        for (at, slope) in [(100, 230.), (130, 260.), (155, 330.), (200, 330.)] {
            let sel = Selection::Vertical { at, bounds };
            let grid = volume.sample(sel, &AtomicBool::new(false)).unwrap();
            assert!((grid.values[0] - slope * 1e6).abs() < 32.);
            assert_eq!(grid.values[1], -1e5);
            let knots = sel.model_heights();
            let weights = sel.weights(&knots).unwrap();
            assert_eq!(combine(&weights, |i| 500. - 2. * knots[i]), -2.);
        }
    }

    #[test]
    fn native_sami3_converts_cm_to_m_once() {
        let levels = [layer(1e5, 0.), layer(3e5, f32::NAN)];
        let volume = Volume { z: &[200., 300.], levels: &levels, factor: 1e6 };
        let stop = AtomicBool::new(false);
        let at = volume.sample(Selection::Band(Heights { low: 250, high: 250 }), &stop).unwrap();
        assert_eq!(at.values[0], 2e11);
        let tec = volume.sample(Selection::Band(Heights { low: 200, high: 300 }), &stop).unwrap();
        assert_eq!(tec.values[0], 2.);
        assert!(tec.values[1].is_nan());
    }

    #[test]
    fn analytic_profiles_integrate_in_tecu_and_preserve_thin_intervals() {
        for (low, high) in [(100, 101), (183, 672), (65, 30000), (250, 350), (299, 300)] {
            let h = Heights { low, high };
            let z = h.model_heights();
            let w = h.weights(&z).unwrap();
            assert_eq!(combine(&w, |_| 1e11), ((high - low) as f64 * 0.01) as f32);
            assert_eq!(h.unit(), "TECU");
        }
        let h = Heights { low: 300, high: 300 };
        assert_eq!(h.unit(), "el/m³");
        assert_eq!(h.weights(&h.model_heights()).unwrap(), [(0, 1.)]);
    }

    #[test]
    fn builtins_are_usable_and_match_their_point_profiles() {
        let time = Utc.with_ymd_and_hms(2026, 6, 21, 12, 0, 0).unwrap();
        let env = Env::embedded(time);
        let drivers = Drivers::quiet(time);
        for source in Source::BUILTINS {
            let c = source.config().unwrap();
            assert!(ionomodel::supports_density(&c));
            let point = LatLon::new(70., 0.);
            let v = ionomodel::build(&c, &drivers, &env).unwrap().density(point, 300.);
            assert!(v.is_finite() && v > 0., "{source:?}");
            let input = Input::Model(c, drivers.clone());
            let grid = input
                .sample(
                    Selection::Band(Heights { low: 300, high: 300 }),
                    Some(&env),
                    &AtomicBool::new(false),
                )
                .unwrap();
            let actual = grid.sample_profile(point.lat as f32, point.lon as f32);
            assert!((actual as f64 / v - 1.).abs() < 1e-5, "{source:?} {actual} {v}");
        }
    }

    #[test]
    fn slider_drag_moves_the_band_and_keeps_independent_handles() {
        use egui::{Event, PointerButton};
        for bounds in [Heights { low: 90, high: 1000 }, Heights { low: 65, high: 30000 }] {
            let ctx = egui::Context::default();
            let frame = |h: &mut Heights, events| {
                let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                    ui.set_width(266.);
                    h.ui(ui, bounds);
                });
                out.textures_delta.clear();
                out.shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Circle(c) => Some(c.center),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let button = |pos, pressed| {
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Default::default(),
                    },
                ]
            };
            let mut h = Heights::default();
            let initial = h;
            let handles = frame(&mut h, vec![]);
            assert_eq!(handles.len(), 2);
            let middle = handles[0].lerp(handles[1], 0.5);
            frame(&mut h, button(middle, true));
            assert_eq!(h, initial);
            for dx in [10., 500., -500., 0.] {
                frame(&mut h, vec![Event::PointerMoved(middle + egui::vec2(dx, 0.))]);
                assert_eq!(h.high - h.low, initial.high - initial.low);
                match dx {
                    10. => assert!(h.low > initial.low),
                    500. => assert_eq!(h.high, bounds.high),
                    -500. => assert_eq!(h.low, bounds.low),
                    _ => assert_eq!(h, initial),
                }
            }
            let mut handles = frame(&mut h, button(middle, false));
            for i in 0..2 {
                let old = h;
                let start = handles[i];
                let end = start + egui::vec2(10., 0.);
                frame(&mut h, button(start, true));
                frame(&mut h, vec![Event::PointerMoved(end)]);
                handles = frame(&mut h, button(end, false));
                assert_eq!(h.low != old.low, i == 0);
                assert_eq!(h.high != old.high, i == 1);
            }
            assert_eq!(h.unit(), "TECU");
            h.low = h.high;
            frame(&mut h, vec![]);
            assert_eq!(h.unit(), "el/m³");
        }
    }
}
