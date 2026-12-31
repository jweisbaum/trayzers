//! Display filters shared by map lines, map returns and slice paths.
//! Bounds always come from the unfiltered data, so a filter can be widened again.
use super::{ColorBy, RayMetrics};
use crate::i18n::tr;
use egui::{DragValue, Ui};
use hf_raytracers::Mode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Propagation {
    E(usize),
    F2(usize),
    Mixed,
    #[default]
    Unknown,
}

impl Propagation {
    pub(super) const HINT: &'static str = "Hop count and estimated region. Apexes below 150 km count as E, higher ones as F2. Mixed paths visit both.";

    pub(crate) fn from_span(hops: usize, (low, high): (f64, f64)) -> Self {
        if low > high || !low.is_finite() || !high.is_finite() {
            Self::Unknown
        } else if high < 150. {
            Self::E(hops)
        } else if low >= 150. {
            Self::F2(hops)
        } else {
            Self::Mixed
        }
    }

    pub(crate) fn label(self) -> String {
        match self {
            Self::E(n) => format!("{n}E"),
            Self::F2(n) => format!("{n}F2"),
            Self::Mixed => "Mixed".into(),
            Self::Unknown => "N/A".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Signal,
    Loss,
    Absorption,
    Delay,
    Azimuth,
    Elevation,
    TakeoffGain,
    ArrivalGain,
}
use Field::*;
const FIELDS: [Field; 8] = [
    Signal,
    Loss,
    Absorption,
    Delay,
    Azimuth,
    Elevation,
    TakeoffGain,
    ArrivalGain,
];

impl Field {
    fn label(self) -> &'static str {
        match self {
            Signal => "Signal strength",
            Loss => "Path loss",
            Absorption => "Absorption",
            Delay => "Group delay",
            Azimuth => "Azimuth",
            Elevation => "Elevation",
            TakeoffGain => "Takeoff gain",
            ArrivalGain => "Arrival gain",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Signal => "dBm",
            Loss | Absorption => "dB",
            Delay => "ms",
            Azimuth | Elevation => "°",
            TakeoffGain | ArrivalGain => "dBi",
        }
    }

    fn value(self, m: &RayMetrics) -> Option<f64> {
        match self {
            Signal => m.signal_dbm,
            Loss => m.loss_db,
            Absorption => m.absorption_db,
            Delay => m.delay_ms,
            Azimuth => m.launch_az_deg.map(|v| v.rem_euclid(360.)),
            Elevation => Some(m.elevation_deg),
            TakeoffGain => m.takeoff_gain_dbi,
            ArrivalGain => m.arrival_gain_dbi,
        }
        .filter(|v| v.is_finite())
    }

    fn contains(self, [lo, hi]: [f64; 2], m: &RayMetrics) -> bool {
        let Some(v) = self.value(m) else { return false };
        if self == Azimuth {
            let above = v >= lo - 1e-7;
            let below = v <= hi + 1e-7;
            (if lo > hi {
                above || below
            } else {
                above && below
            }) || (hi == 360. && v < 1e-7)
        } else {
            lo <= v && v <= hi
        }
    }
}

fn polarization(m: &RayMetrics, mode: Mode) -> usize {
    if m.unreported_mode {
        return 3;
    }
    match mode {
        Mode::O => 0,
        Mode::X => 1,
        Mode::Scalar => 2,
    }
}

#[derive(Clone, Default)]
pub(crate) struct Domain {
    ranges: [Option<[f64; 2]>; FIELDS.len()],
    pub(crate) max_hop: usize,
    propagation: BTreeSet<Propagation>,
}

impl Domain {
    pub(crate) fn new<'a>(metrics: impl Iterator<Item = &'a RayMetrics>) -> Self {
        let mut data = Self::default();
        for m in metrics {
            data.max_hop = data.max_hop.max(m.hop.max(1));
            data.propagation.insert(m.propagation);
            for field in FIELDS {
                if let Some(v) = field.value(m) {
                    let [lo, hi] = data.ranges[field as usize].get_or_insert([v, v]);
                    *lo = lo.min(v);
                    *hi = hi.max(v);
                }
            }
        }
        data
    }

    pub(crate) fn has(&self, by: ColorBy) -> bool {
        let field = match by {
            ColorBy::Layer | ColorBy::Hop | ColorBy::Propagation => return true,
            ColorBy::Signal => Signal,
            ColorBy::Loss => Loss,
            ColorBy::Absorption => Absorption,
            ColorBy::Elevation => Elevation,
            ColorBy::Delay => Delay,
        };
        self.ranges[field as usize].is_some()
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Filters {
    pub(crate) remove_escapees: bool,
    pub(crate) great_circle: bool,
    pub(crate) off_circle: bool,
    pub(crate) hop_limit: Option<usize>,
    min_hop: usize,
    ranges: [Option<[f64; 2]>; FIELDS.len()],
    polarization: [bool; 4],
    excluded_modes: BTreeSet<Propagation>,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            remove_escapees: false,
            great_circle: true,
            off_circle: true,
            hop_limit: None,
            min_hop: 1,
            ranges: [None; FIELDS.len()],
            polarization: [true; 4],
            excluded_modes: BTreeSet::new(),
        }
    }
}

impl Filters {
    pub(crate) fn includes(&self, m: &RayMetrics, mode: Mode) -> bool {
        if (self.remove_escapees && m.escaped)
            || m.hop.max(1) < self.min_hop
            || self.hop_limit.is_some_and(|max| m.hop > max)
            || !(if m.off_circle == Some(true) {
                self.off_circle
            } else {
                self.great_circle
            })
            || !self.polarization[polarization(m, mode)]
            || self.excluded_modes.contains(&m.propagation)
        {
            return false;
        }
        FIELDS
            .into_iter()
            .all(|f| self.ranges[f as usize].is_none_or(|r| f.contains(r, m)))
    }

    fn count(&self) -> usize {
        self.ranges.iter().flatten().count()
            + [
                self.remove_escapees,
                !self.great_circle || !self.off_circle,
                self.hop_limit.is_some() || self.min_hop > 1,
                self.polarization.contains(&false),
                !self.excluded_modes.is_empty(),
            ]
            .into_iter()
            .filter(|b| *b)
            .count()
    }

    pub(crate) fn ui(&mut self, ui: &mut Ui, name: &'static str, data: &Domain) {
        let n = self.count();
        let mut label = tr(name).to_string();
        if n > 0 {
            label.push_str(&format!(" ({n})"));
        }
        egui::CollapsingHeader::new(&label).id_salt(name)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .show(ui, |ui| {
                if ui.add_enabled(n > 0, egui::Button::new(tr("Reset filters"))).clicked() {
                    *self = Self::default();
                }
                ui.checkbox(&mut self.remove_escapees, tr("Remove escapees"));
                ui.horizontal_wrapped(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    ui.checkbox(&mut self.great_circle, tr("Great-circle"));
                    ui.checkbox(&mut self.off_circle, tr("Non-great-circle"));
                });
                if data.max_hop > 0 {
                    crate::app::action_row(ui, |ui| {
                        if ui.add(DragValue::new(&mut self.min_hop).range(1..=data.max_hop)).changed()
                            && self.hop_limit.is_some_and(|max| max < self.min_hop) {
                            self.hop_limit = (self.min_hop < data.max_hop).then_some(self.min_hop);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(tr("Minimum hop number")).truncate());
                        });
                    });
                    super::hop_slider(ui, &mut self.hop_limit, data.max_hop);
                    if let Some(max) = self.hop_limit {
                        self.min_hop = self.min_hop.min(max);
                    }
                }
                for field in FIELDS {
                    self.range_ui(ui, field, data.ranges[field as usize]);
                }
                ui.label(tr("Polarization mode"));
                ui.horizontal_wrapped(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for (on, label) in self.polarization.iter_mut().zip(["O", "X", "Scalar", "N/A"]) {
                        ui.checkbox(on, tr(label));
                    }
                });
                ui.label(tr("Propagation mode")).on_hover_text(tr(Propagation::HINT));
                ui.horizontal_wrapped(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for &mode in data.propagation.union(&self.excluded_modes.clone()) {
                        let mut on = !self.excluded_modes.contains(&mode);
                        if ui.checkbox(&mut on, tr(&mode.label())).changed() {
                            if on { self.excluded_modes.remove(&mode); }
                            else { self.excluded_modes.insert(mode); }
                        }
                    }
                });
            }).header_response.on_hover_text(&label);
    }

    fn range_ui(&mut self, ui: &mut Ui, field: Field, bounds: Option<[f64; 2]>) {
        let range = &mut self.ranges[field as usize];
        if bounds.is_none() && range.is_none() && matches!(field, TakeoffGain | ArrivalGain) {
            return;
        }
        // Keep the two endpoints, separator and unit together. If they
        // cannot fit beside the checkbox, align the pair under its text.
        let inline = bounds.or(*range).is_some_and(|[lo, hi]| {
            let width = |text: &str, style: egui::TextStyle| {
                ui.painter()
                    .layout_no_wrap(text.into(), style.resolve(ui.style()), egui::Color32::WHITE)
                    .size()
                    .x
            };
            let number = |v: f64| {
                let text = egui::emath::format_with_decimals_in_range(v, 0..=3);
                (width(&text, egui::TextStyle::Monospace) + 2. * ui.spacing().button_padding.x)
                    .max(ui.spacing().interact_size.x)
            };
            let title = width(tr(field.label()), egui::TextStyle::Button)
                + ui.spacing().icon_width
                + ui.spacing().icon_spacing;
            title
                + number(lo)
                + number(hi)
                + width(field.unit(), egui::TextStyle::Body)
                + width("–", egui::TextStyle::Body)
                + 16.
                <= ui.available_width()
        });
        let checkbox = |ui: &mut Ui, range: &mut Option<[f64; 2]>| {
            let mut on = range.is_some();
            let row = ui.add_enabled(
                bounds.is_some() || on,
                egui::Checkbox::new(&mut on, tr(field.label())),
            );
            if row.changed() {
                *range = if !on {
                    None
                } else if field == Azimuth {
                    Some([0., 360.])
                } else {
                    bounds.map(|[lo, hi]| [(lo * 100.).floor() / 100., (hi * 100.).ceil() / 100.])
                };
            }
            if field == Azimuth {
                row.on_hover_text(tr(
                    "Launch bearing clockwise from north. Use a larger first angle to cross north.",
                ));
            }
        };
        let editors = |ui: &mut Ui, range: &mut Option<[f64; 2]>| {
            if let Some([lo, hi]) = range {
                let limits = match field {
                    Azimuth => 0.0..=360.,
                    Elevation => 0.0..=90.,
                    _ => f64::NEG_INFINITY..=f64::INFINITY,
                };
                let edit = |v| {
                    DragValue::new(v)
                        .speed(0.05)
                        .max_decimals(3)
                        .range(limits.clone())
                };
                let first = ui.add(edit(lo)).changed();
                ui.label("–");
                ui.add(edit(hi));
                ui.add(egui::Label::new(field.unit()).extend());
                if field != Azimuth && *lo > *hi {
                    if first {
                        *hi = *lo;
                    } else {
                        *lo = *hi;
                    }
                }
            }
        };
        if inline {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                checkbox(ui, range);
                editors(ui, range);
            });
        } else {
            checkbox(ui, range);
            if range.is_some() {
                ui.indent(field.label(), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        editors(ui, range);
                    });
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RayMetrics {
        RayMetrics {
            signal_dbm: Some(-105.),
            loss_db: Some(140.),
            absorption_db: Some(7.),
            delay_ms: Some(6.2),
            launch_az_deg: Some(358.),
            elevation_deg: 27.5,
            takeoff_gain_dbi: Some(3.),
            arrival_gain_dbi: Some(-2.),
            propagation: Propagation::F2(2),
            hop: 2,
            arrival_hop: Some(2),
            ..Default::default()
        }
    }

    #[test]
    fn every_range_is_inclusive_and_missing_values_only_fail_active_filters() {
        let m = sample();
        let mut f = Filters::default();
        assert!(f.includes(&RayMetrics::default(), Mode::O));
        for field in FIELDS {
            let x = field.value(&m).unwrap();
            f.ranges[field as usize] = Some([x + 1., x + 2.]);
            assert!(!f.includes(&m, Mode::O), "{}", field.label());
            f.ranges[field as usize] = Some([x, x]);
            assert!(f.includes(&m, Mode::O), "{}", field.label());
        }
        assert_eq!(f.count(), FIELDS.len());
        assert!(!f.includes(
            &RayMetrics {
                signal_dbm: None,
                ..m
            },
            Mode::O
        ));
        assert!(!f.includes(
            &RayMetrics {
                arrival_gain_dbi: Some(f64::NAN),
                ..m
            },
            Mode::O
        ));
        assert!(f.includes(&m, Mode::X));
    }

    #[test]
    fn bearing_can_cross_north_and_normalizes_signed_launches() {
        let mut f = Filters::default();
        f.ranges[Azimuth as usize] = Some([350., 10.]);
        for (deg, expected) in [
            (-5., true),
            (350., true),
            (0., true),
            (10., true),
            (10.5, false),
            (180., false),
            (360., true),
        ] {
            let m = RayMetrics {
                launch_az_deg: Some(deg),
                ..sample()
            };
            assert_eq!(f.includes(&m, Mode::O), expected, "{deg}");
        }
    }

    #[test]
    fn propagation_polarization_and_leg_number_are_independent() {
        let m = sample();
        let mut f = Filters {
            min_hop: 2,
            hop_limit: Some(2),
            ..Default::default()
        };
        assert!(f.includes(&m, Mode::X));
        for hop in [1, 3] {
            assert!(!f.includes(&RayMetrics { hop, ..m }, Mode::X));
        }
        f.polarization[1] = false;
        assert!(!f.includes(&m, Mode::X));
        assert!(f.includes(&m, Mode::O));
        f.excluded_modes.insert(Propagation::F2(2));
        assert!(!f.includes(&m, Mode::O));
        let mixed = RayMetrics {
            propagation: Propagation::Mixed,
            ..m
        };
        assert!(f.includes(&mixed, Mode::O));
        f.polarization[2] = false;
        assert!(!f.includes(&mixed, Mode::Scalar));
        assert!(f.includes(
            &RayMetrics {
                unreported_mode: true,
                ..mixed
            },
            Mode::Scalar
        ));
    }

    #[test]
    fn options_only_offer_gains_present_in_the_layer() {
        let ctx = egui::Context::default();
        let labels = |m: RayMetrics| {
            let mut f = Filters::default();
            let domain = Domain::new([&m].into_iter());
            let mut output = ctx.run_ui(Default::default(), |ui| {
                for field in FIELDS {
                    f.range_ui(ui, field, domain.ranges[field as usize]);
                }
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let plain = labels(RayMetrics::default());
        assert!(!plain.iter().any(|s| s.contains("gain")));
        let both = labels(sample());
        for field in FIELDS {
            assert!(both.iter().any(|s| s == field.label()));
        }
        let tx = labels(RayMetrics {
            arrival_gain_dbi: None,
            ..sample()
        });
        assert!(tx.iter().any(|s| s == "Takeoff gain"));
        assert!(!tx.iter().any(|s| s == "Arrival gain"));
    }
}
