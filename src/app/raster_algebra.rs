//! Raster algebra operates on physical grid values, before colour mapping.
use super::find::Reveal;
use super::{
    raster_picker::{self, Choice, Mode},
    Raster, TrayzersApp,
};
use crate::i18n::tr;
use crate::raster::{Gradient, Grid};
use crate::realtime::{Colormap, LatLonGrid};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) enum Operation {
    Difference,
    Sum,
    Spread,
    StdDev,
    Mean,
    GeometricMean,
    Max,
    Min,
    Median,
    H3Histogram,
}

impl Operation {
    pub const ALL: [Self; 10] = [
        Self::Difference,
        Self::Sum,
        Self::Spread,
        Self::StdDev,
        Self::Mean,
        Self::GeometricMean,
        Self::Max,
        Self::Min,
        Self::Median,
        Self::H3Histogram,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Difference => "X-Y",
            Self::Sum => "Sum",
            Self::Spread => "Spread",
            Self::StdDev => "Std Dev",
            Self::Mean => "Arithmetic Mean",
            Self::GeometricMean => "Geometric Mean",
            Self::Max => "Max",
            Self::Min => "Min",
            Self::Median => "Median",
            Self::H3Histogram => "H3 Index Histogram",
        }
    }

    /// None means the inputs have incompatible units. The second operand
    /// of X-Y can use an independent density height range.
    pub fn unit(
        self,
        inputs: impl Iterator<Item = Raster>,
        density: &super::raster_density::State,
    ) -> Option<&'static str> {
        let mut units = inputs.enumerate().map(|(i, r)| match r {
            Raster::Density(s) => density.unit(s, self == Self::Difference && i == 1),
            _ => raster_picker::units(r).unwrap_or(""),
        });
        let first = units.next().unwrap_or("");
        units.all(|unit| unit == first).then_some(first)
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Difference => "Subtract Y from X",
            Self::Sum => "Add the selected values",
            Self::Spread => "Maximum minus minimum",
            Self::StdDev => "Population standard deviation across the selected layers",
            Self::Mean => "Sum divided by the number of layers",
            Self::GeometricMean => "Nth root of the product. Negative inputs leave a gap.",
            Self::Max => "Largest selected value",
            Self::Min => "Smallest selected value",
            Self::Median => "Middle value, averaging the two middle values for an even count",
            Self::H3Histogram => {
                "Group raster samples by H3 cell and plot their value distributions"
            }
        }
    }

    fn apply(self, v: &mut [f32]) -> f32 {
        if v.is_empty() || v.iter().any(|x| !x.is_finite()) {
            return f32::NAN;
        }
        let n = v.len() as f64;
        let sum = || v.iter().map(|&x| x as f64).sum::<f64>();
        let max = || v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let min = || v.iter().copied().fold(f32::INFINITY, f32::min);
        let result = match self {
            Self::Difference if v.len() == 2 => v[0] - v[1],
            Self::Difference | Self::H3Histogram => f32::NAN,
            Self::Sum => sum() as f32,
            Self::Spread => max() - min(),
            Self::StdDev => {
                let mean = sum() / n;
                let variance = v.iter().map(|&x| (x as f64 - mean).powi(2)).sum::<f64>() / n;
                variance.sqrt() as f32
            }
            Self::Mean => (sum() / n) as f32,
            Self::GeometricMean if v.iter().any(|&x| x < 0.) => f32::NAN,
            Self::GeometricMean if v.contains(&0.) => 0.,
            Self::GeometricMean => {
                let log_sum = v.iter().map(|&x| (x as f64).ln()).sum::<f64>();
                (log_sum / n).exp() as f32
            }
            Self::Max => max(),
            Self::Min => min(),
            Self::Median => {
                let mid = v.len() / 2;
                v.sort_unstable_by(f32::total_cmp);
                f32::midpoint(v[(v.len() - 1) / 2], v[mid])
            }
        };
        if result.is_finite() {
            result
        } else {
            f32::NAN
        }
    }

    /// A raytrace is a polar receiver grid, often covering a small area.
    /// Use its cell centres directly, sampling other inputs geographically.
    pub fn calculate_grids(self, inputs: &[&Grid]) -> Option<Grid> {
        let mut polar = inputs.iter().filter_map(|grid| match grid {
            Grid::Polar(layout, _) => Some(*layout),
            _ => None,
        });
        let Some(mut layout) = polar.next() else {
            let grids: Vec<_> = inputs
                .iter()
                .filter_map(|g| match g {
                    Grid::Regular(g) => Some(g.as_ref()),
                    _ => None,
                })
                .collect();
            return self.calculate(&grids).map(|g| Grid::Regular(g.into()));
        };
        let mut step = layout.radius_deg / layout.ranges as f64;
        for other in polar {
            if layout.center != other.center {
                return None;
            }
            step = step.min(other.radius_deg / other.ranges as f64);
            layout.radius_deg = layout.radius_deg.min(other.radius_deg);
            layout.columns = layout.columns.max(other.columns);
        }
        layout.ranges = (layout.radius_deg / step).round().max(1.) as usize;
        let map = Colormap::Profile { lo_milli: 0, hi_milli: 1000 };
        let values: Vec<_> = (0..layout.columns * layout.ranges)
            .into_par_iter()
            .map_init(
                || vec![0.; inputs.len()],
                |samples, i| {
                    let point = std::cell::OnceCell::new();
                    for (value, grid) in samples.iter_mut().zip(inputs) {
                        *value = match grid {
                            Grid::Polar(other, values) if *other == layout => values[i],
                            _ => grid.sample(map, *point.get_or_init(|| layout.point(i))),
                        };
                    }
                    self.apply(samples)
                },
            )
            .collect();
        Some(Grid::Polar(layout, values.into()))
    }

    /// Match the finest input spacing on each axis. Aligned grids keep their
    /// exact cells. Sample other grids by geographic position with their masks.
    pub fn calculate(self, grids: &[&LatLonGrid]) -> Option<LatLonGrid> {
        if self == Self::H3Histogram || (self == Self::Difference && grids.len() != 2) {
            return None;
        }
        let y = grids.iter().min_by(|a, b| a.dlat.total_cmp(&b.dlat))?;
        let x = grids.iter().min_by(|a, b| a.dlon.total_cmp(&b.dlon))?;
        let mut out = LatLonGrid {
            nlat: y.nlat,
            lat0: y.lat0,
            dlat: y.dlat,
            nlon: x.nlon,
            lon0: x.lon0,
            dlon: x.dlon,
            values: vec![f32::NAN; y.nlat * x.nlon],
        };
        let inputs: Vec<_> = grids
            .iter()
            .map(|&g| {
                let aligned = g.nlat == out.nlat
                    && g.nlon == out.nlon
                    && g.lat0 == out.lat0
                    && g.lon0 == out.lon0
                    && g.dlat == out.dlat
                    && g.dlon == out.dlon;
                (g, aligned)
            })
            .collect();
        out.values.par_chunks_mut(out.nlon).enumerate().for_each(|(j, row)| {
            let lat = (out.lat0 + j as f64 * out.dlat) as f32;
            let mut samples = vec![0.; inputs.len()];
            for (i, result) in row.iter_mut().enumerate() {
                let lon = (out.lon0 + i as f64 * out.dlon) as f32;
                for (value, &(g, aligned)) in samples.iter_mut().zip(&inputs) {
                    *value =
                        if aligned { g.values[j * g.nlon + i] } else { g.sample_profile(lat, lon) };
                }
                *result = self.apply(&mut samples);
            }
        });
        Some(out)
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Algebra {
    pub operation: Option<Operation>,
    pub pair: [Option<Raster>; 2],
    pub selected: Vec<Raster>,
    pub h3_level: u8,
}

impl Algebra {
    pub fn active(&self) -> impl Iterator<Item = Raster> + '_ {
        let pair = self.operation == Some(Operation::Difference);
        self.pair
            .into_iter()
            .flatten()
            .filter(move |_| pair)
            .chain(self.selected.iter().copied().filter(move |_| self.operation.is_some() && !pair))
    }

    pub fn retain_ray_outputs(
        &mut self,
        runs: &crate::raytraces::map::State,
        center: crate::geo::LatLon,
        tx_is_a: bool,
    ) {
        let valid = |r: &Raster| match *r {
            Raster::Raytrace(key) => runs.outputs(center, tx_is_a).any(|output| output == key),
            _ => true,
        };
        self.retain(valid);
    }

    pub fn retain_available(&mut self) {
        let valid = |r: &Raster| match *r {
            Raster::Model(k) => k.output().is_some(),
            Raster::Density(s) => s.available(),
            _ => true,
        };
        self.retain(valid);
    }

    pub(super) fn retain(&mut self, valid: impl Fn(&Raster) -> bool + Copy) {
        self.selected.retain(valid);
        for input in &mut self.pair {
            *input = input.filter(valid);
        }
    }
}

pub(super) fn value_text(v: f32) -> String {
    if v == 0. {
        "0".into()
    } else if !(0.01..10000.).contains(&v.abs()) {
        format!("{v:.3e}")
    } else {
        format!("{v:.3}").trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

impl crate::raster::ValueRange {
    pub fn legend(self, ui: &mut egui::Ui, unit: &str, gradient: Gradient, map: Option<Colormap>) {
        let (bar, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.), egui::Sense::hover());
        let flat = self.low == self.high;
        let color = |t| {
            let [r, g, b] = map.map_or_else(|| gradient.rgb(t), |m| m.color(t, gradient));
            egui::Color32::from_rgb(r as u8, g as u8, b as u8)
        };
        if flat {
            ui.painter().rect_filled(bar, 0., color(0.5));
        } else if map.is_some() && gradient == Gradient::Native {
            for i in 0..64 {
                let x = |j| egui::lerp(bar.x_range(), j as f32 / 64.);
                let segment = egui::Rect::from_x_y_ranges(x(i)..=x(i + 1) + 0.5, bar.y_range());
                ui.painter().rect_filled(segment, 0., color(i as f32 / 63.));
            }
        } else {
            gradient.paint(ui.painter(), bar);
        }
        response.on_hover_text(if flat {
            format!("{} {unit}", value_text(self.low))
        } else {
            format!("{} – {} {unit}", value_text(self.low), value_text(self.high))
        });
    }
}

impl TrayzersApp {
    pub(super) fn algebra_controls(&mut self, ui: &mut egui::Ui, op: Operation, all: &[Raster]) {
        let previous: Vec<_> = self.algebra.active().collect();
        if op == Operation::Difference {
            for (index, label) in ["X", "Y"].into_iter().enumerate() {
                ui.push_id(label, |ui| {
                    ui.strong(label);
                    let current = self.algebra.pair[index];
                    if let Choice::Layer(layer) =
                        self.raster_picker.show(ui, all, Choice::Layer(current), Mode::Operand)
                    {
                        if layer != current {
                            self.map_rasters.clear_threshold(Choice::Algebra(op));
                        }
                        self.algebra.pair[index] = layer;
                        if let Some(valid) = layer.and_then(|r| self.raster_valid_time(r)) {
                            ui.small(crate::i18n::msg("Valid time  {0}", &[&valid]));
                        }
                        if let Some(Raster::Density(source)) = layer {
                            self.density_options(ui, source, index == 1);
                        }
                    }
                });
            }
        } else {
            ui.push_id("algebra_layers", |ui| {
                self.raster_picker.show(
                    ui,
                    all,
                    Choice::Layer(None),
                    Mode::Multiple(&mut self.algebra.selected),
                );
            });
            let mut remove = None;
            for index in 0..self.algebra.selected.len() {
                let r = self.algebra.selected[index];
                ui.horizontal_top(|ui| {
                    if super::close_button(ui, "Remove layer") {
                        remove = Some(index);
                    }
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(r.label()).truncate());
                        if let Some(valid) = self.raster_valid_time(r) {
                            ui.small(crate::i18n::msg("Valid time  {0}", &[&valid]));
                        }
                    });
                });
                if let Raster::Density(source) = r {
                    self.density_options(ui, source, false);
                }
            }
            if let Some(i) = remove {
                self.algebra.selected.remove(i);
            }
        }
        let inputs: Vec<_> = self.algebra.active().collect();
        for &r in &inputs {
            if !previous.contains(&r) {
                self.retry_raster(r);
            }
        }
        let unit = op.unit(inputs.iter().copied(), &self.raster_density);
        let mixed = unit.is_none();
        let unit = unit.unwrap_or("");
        let ready = !inputs.is_empty()
            && (op != Operation::Difference || inputs.len() == 2)
            && self.map_rasters.matches(op, &inputs);
        ui.add_space(4.);
        let heading = ui.strong(tr("Layer options")).reveal("Layer options");
        let mode = self.map_rasters.display_ui(ui, Choice::Algebra(op), &[]);
        let unit = mode.unit(unit);
        let unit = unit.as_str();
        self.map_rasters.options(ui, Choice::Algebra(op), unit);
        let gradient = self.map_rasters.gradient(Choice::Algebra(op));
        let details = if op == Operation::H3Histogram {
            let slider = ui
                .add(egui::Slider::new(&mut self.algebra.h3_level, 0..=6).text(tr("H3 level")))
                .reveal("H3 level");
            if mode != crate::raster::FieldMode::Value {
                ui.small(tr("H3 cell mean"));
                if let Some(scale) = self.map_rasters.scale().filter(|_| ready) {
                    scale.legend(ui, unit, gradient, None);
                }
            } else if let Some(data) = self.map_rasters.histogram.data.as_mut().filter(|_| ready) {
                data.set_gradient(gradient);
                data.preview_total(ui);
            }
            slider
        } else {
            if let Some(scale) = self.map_rasters.scale().filter(|_| ready) {
                scale.legend(ui, unit, gradient, None);
            }
            heading
        };
        if ready && (mixed || self.map_rasters.scale().is_none()) {
            details.on_hover_ui(|ui| {
                if mixed {
                    ui.small(tr("Mixed units. Values are combined without conversion."));
                }
                if !self.map_rasters.missing.is_empty() {
                    for &r in &self.map_rasters.missing {
                        ui.small(crate::i18n::msg("No data for {0}", &[&r.label()]));
                    }
                } else if op == Operation::H3Histogram {
                    self.map_rasters.histogram.legend(ui, self.algebra.h3_level, unit);
                } else if self.map_rasters.scale().is_none() {
                    ui.small(tr("No valid values in the shared coverage."));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Operation::*;

    #[test]
    fn statistics_use_values_including_zeros_and_both_middle_samples() {
        for (op, expected) in [
            (Sum, 16.),
            (Spread, 7.),
            (StdDev, 6.5_f32.sqrt()),
            (Mean, 4.),
            (GeometricMean, 96_f32.powf(0.25)),
            (Max, 8.),
            (Min, 1.),
            (Median, 3.5),
        ] {
            let actual = op.apply(&mut [4., 8., 1., 3.]);
            assert!((actual - expected).abs() < 1e-5, "{op:?}: {actual}");
        }
        assert_eq!(Median.apply(&mut [7., 5., 1.]), 5.);
        assert_eq!(Difference.apply(&mut [2., 7.]), -5.);
        assert_eq!(StdDev.apply(&mut [4.]), 0.);
        assert_eq!(GeometricMean.apply(&mut [0., 4.]), 0.);
        assert!(GeometricMean.apply(&mut [-1., 0.]).is_nan());
        assert!((GeometricMean.apply(&mut [1e30, 1e30]) / 1e30 - 1.).abs() < 1e-6);
        for op in Operation::ALL {
            assert!(op.apply(&mut [1., f32::NAN]).is_nan());
            assert!(op.calculate(&[]).is_none());
        }
    }

    #[test]
    fn raytrace_algebra_uses_native_cells_and_preserves_gaps() {
        use crate::{geo::LatLon, raster::Polar};
        let layout =
            Polar { center: LatLon::new(0., 179.), radius_deg: 10., columns: 4, ranges: 2 };
        let ray = Grid::Polar(layout, vec![1., 2., 3., 4., 5., f32::NAN, 7., 8.].into());
        let regular = Grid::Regular(
            LatLonGrid {
                nlat: 2,
                nlon: 2,
                lat0: -45.,
                lon0: -180.,
                dlat: 90.,
                dlon: 180.,
                values: vec![2.; 4],
            }
            .into(),
        );
        let result = Difference.calculate_grids(&[&ray, &regular]).unwrap();
        assert!(result.aligned(&ray));
        assert_eq!(&result.values()[..5], &[-1., 0., 1., 2., 3.]);
        assert!(result.values()[5].is_nan());
        for i in 0..8 {
            assert_eq!(layout.index(result.point(i)), Some(i));
        }
        assert!(result.sample(Colormap::Fof2, LatLon::new(30., 179.)).is_nan());
        let other = Grid::Polar(Polar { ranges: 1, ..layout }, vec![2., 4., 6., 8.].into());
        let sum = Sum.calculate_grids(&[&ray, &other]).unwrap();
        assert_eq!(&sum.values()[..5], &[3., 4., 7., 8., 11.]);
    }

    #[test]
    fn samples_geographic_positions_and_wraps_longitude_on_different_grids() {
        let coarse = LatLonGrid {
            nlat: 2,
            nlon: 2,
            lat0: -45.,
            lon0: -180.,
            dlat: 90.,
            dlon: 180.,
            values: vec![2., 4., 6., 8.],
        };
        let fine = LatLonGrid {
            nlat: 3,
            nlon: 4,
            lat0: -45.,
            lon0: 0.,
            dlat: 45.,
            dlon: 90.,
            values: vec![1.; 12],
        };
        let result = Difference.calculate(&[&coarse, &fine]).unwrap();
        assert_eq!(result.values, [3., 2., 1., 2., 5., 4., 3., 4., 7., 6., 5., 6.]);
        let reverse = Difference.calculate(&[&fine, &coarse]).unwrap();
        assert!(result.values.iter().zip(&reverse.values).all(|(x, y)| *x == -*y));
        assert!(Difference.calculate(&[&fine]).is_none());
        let masked = fine.with(vec![f32::NAN; 12]);
        assert!(Sum.calculate(&[&masked, &fine]).unwrap().values.iter().all(|x| x.is_nan()));
    }
}
