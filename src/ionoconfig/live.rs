//! Per-input binding between a saved config and the app's space-weather feed.
//! Only measured or published values can be captured. A capture freezes the
//! input (including an entire storm history), never the model clock.
use super::{Kind, ModelType, Opt, Val, Values};
use crate::{i18n::tr, ionomodel::Drivers, realtime::Indices};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Manual,
    Runtime,
    Captured { at: i64, values: Vec<f64> },
}

impl Source {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Runtime => "runtime",
            Self::Captured { .. } => "captured",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    R12,
    Ig,
    Flux,
    Mean27,
    Mean81,
    Mean365,
    ApHistory,
    Dst,
    Previous,
    DailyAp,
    Kp,
    By,
    Bz,
    Speed,
    Density,
}

use Field::*;

impl Field {
    fn info(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            R12 => (
                "live_r12",
                "Smoothed sunspot number",
                "SWPC / IRI · R12",
                "",
            ),
            Ig => ("live_ig", "Ionospheric index IG12", "IRI · IG_RZ.DAT", ""),
            Flux => ("live_f107", "Daily F10.7", "SWPC / GFZ", "sfu"),
            Mean27 => ("live_f107_27", "27-day mean F10.7", "SWPC / GFZ", "sfu"),
            Mean81 => ("live_f107_81", "81-day mean F10.7", "SWPC / GFZ", "sfu"),
            Mean365 => ("live_f107_365", "365-day mean F10.7", "SWPC / GFZ", "sfu"),
            ApHistory => ("live_ap_3h", "3-hourly ap history", "SWPC / GFZ", ""),
            Dst => ("live_dsti", "Integrated Dst", "Kyoto / SWPC", "nT"),
            Previous => ("live_previous", "Previous day's F10.7", "SWPC / GFZ", "sfu"),
            DailyAp => ("live_ap", "Daily Ap", "SWPC / GFZ", ""),
            Kp => ("live_kp", "Planetary Kp", "SWPC / GFZ", ""),
            By => ("live_by", "IMF By (GSM)", "SWPC · L1", "nT"),
            Bz => ("live_bz", "IMF Bz (GSM)", "SWPC · L1", "nT"),
            Speed => ("live_speed", "Solar wind speed", "SWPC · L1", "km/s"),
            Density => ("live_density", "Proton density", "SWPC · L1", "cm⁻³"),
        }
    }

    fn sami_key(self) -> Option<&'static str> {
        Some(match self {
            Previous => "f107",
            Mean81 => "f107_mean",
            DailyAp => "ap",
            Kp => "kp",
            By => "by",
            Bz => "bz",
            Speed => "speed",
            Density => "density",
            _ => return None,
        })
    }

    fn option(self, model: ModelType) -> Opt {
        let (key, label, doc, _) = self.info();
        Opt {
            key,
            label,
            doc,
            group: "Real-time inputs",
            kind: Kind::Driver(self),
            default: Val::Source(if model == ModelType::Sami3 {
                Source::Manual
            } else {
                Source::Runtime
            }),
            hint: "Capture the current value or refresh it when the model runs.",
            when: vec![],
            sub: false,
        }
    }

    pub fn valid(self, src: &Source) -> bool {
        let Source::Captured { at, values } = src else {
            return true;
        };
        let (min, max) = match self {
            R12 => (0., 400.),
            Ig => (-50., 400.),
            Kp => (0., 9.),
            ApHistory | DailyAp => (0., 400.),
            Dst => (-1200., 500.),
            Speed => (1., 3000.),
            Density => (0., 500.),
            By | Bz => (-100., 100.),
            _ => (40., 500.),
        };
        DateTime::from_timestamp(*at, 0).is_some()
            && if self == ApHistory {
                (1..=64).contains(&values.len())
            } else {
                values.len() == 1
            }
            && values.iter().all(|v| (min..=max).contains(v))
    }

    pub(crate) fn read(self, idx: &Indices, time: DateTime<Utc>) -> Option<Source> {
        let t = time.timestamp();
        let wind = |s: &crate::realtime::Series| {
            let (at, x) = s.at(t)?;
            (t - at <= 30 * 60).then_some((at, x as f64))
        };
        let (at, v) = match self {
            R12 => (t, idx.r12_at(time)?),
            Ig => (t, idx.ig_rz(time)?.0),
            Flux => idx.flux(t, 1)?,
            Mean27 => idx.flux(t, 27)?,
            Mean81 => idx.flux(t, 81)?,
            Mean365 => idx.flux(t, 365)?,
            Previous => idx.previous_flux(t)?,
            Kp => idx.planetary_kp(t)?,
            DailyAp => idx.daily_ap(t)?,
            Dst => idx.dst_integrated(t)?,
            ApHistory => {
                let src = Source::Captured {
                    at: t,
                    values: idx.ap_history(t),
                };
                return self.valid(&src).then_some(src);
            }
            By => wind(&idx.sw_by)?,
            Bz => wind(&idx.sw_bz)?,
            Speed => wind(&idx.sw_speed)?,
            Density => wind(&idx.sw_density)?,
        };
        let src = Source::Captured {
            at,
            values: vec![v],
        };
        self.valid(&src).then_some(src)
    }

    fn describe(self, src: &Source) -> String {
        let Source::Captured { at, values } = src else {
            return String::new();
        };
        let Some(time) = DateTime::from_timestamp(*at, 0) else {
            return String::new();
        };
        let value = if self == ApHistory {
            format!(
                "{} × 3 h  ·  ap {:.0}",
                values.len(),
                values.last().unwrap()
            )
        } else {
            format!("{:.2} {}", values[0], self.info().3)
        };
        format!("{value}  ·  {} UTC", time.format("%Y-%m-%d %H:%M"))
    }
}

pub(super) fn options(model: ModelType, mut opts: Vec<Opt>) -> Vec<Opt> {
    match model {
        ModelType::Sami3 => {
            for field in [Previous, Mean81, DailyAp, Kp, By, Bz, Speed, Density] {
                let i = opts
                    .iter()
                    .position(|o| Some(o.key) == field.sami_key())
                    .unwrap();
                let mut input = field.option(model);
                input.group = opts[i].group;
                input.when = opts[i].when.clone();
                input.hint = opts[i].hint;
                opts[i].when.push((input.key, vec!["manual"]));
                opts[i].sub = true;
                opts.insert(i, input);
            }
        }
        ModelType::Iri2026 => {
            // A user override of either member of each pair also defines
            // the other in IRI_SUB. Do not offer a live control it ignores.
            for field in [R12, Ig] {
                opts.push(
                    field
                        .option(model)
                        .when("rz12_source", &["file"])
                        .when("ig12_source", &["file"])
                        .sub(),
                );
            }
            for field in [Flux, Mean81, Mean365] {
                let mut o = field
                    .option(model)
                    .when("f107d_source", &["file"])
                    .when("f107_81_source", &["file"]);
                if field == Mean365 {
                    o = o.when("cov", &["f107_365"]);
                }
                opts.push(o.sub());
            }
            opts.push(ApHistory.option(model));
        }
        ModelType::EChaim => {
            for field in [Flux, Mean27, Mean81, Ig, ApHistory, Dst] {
                let mut o = field.option(model);
                if field == Dst {
                    o = o.when("storm", &["on"]).sub();
                }
                opts.push(o);
            }
        }
        ModelType::NeQuick2 => {
            opts.push(
                R12.option(model)
                    .when("solar_source", &["table", "live"])
                    .sub(),
            );
            opts.push(Flux.option(model).when("solar_source", &["daily"]).sub());
        }
        ModelType::Nedm => opts.push(Flux.option(model).when("f107_source", &["auto"]).sub()),
        ModelType::Archive(_) | ModelType::WamCapture => {}
    }
    super::peaks::add_options(model, &mut opts);
    opts
}

pub fn control(
    ui: &mut egui::Ui,
    model: ModelType,
    field: Field,
    src: &mut Source,
    idx: Option<&Indices>,
) {
    let current = idx.and_then(|i| field.read(i, Utc::now()));
    ui.horizontal_wrapped(|ui| {
        if model == ModelType::Sami3 {
            ui.selectable_value(src, Source::Manual, tr("Manual"));
        } else {
            ui.selectable_value(src, Source::Runtime, tr("Update at run time"));
        }
        let saved = matches!(src, Source::Captured { .. });
        if ui
            .add_enabled(
                current.is_some(),
                egui::Button::new(tr("Capture now")).selected(saved),
            )
            .on_disabled_hover_text(tr("Live data unavailable"))
            .clicked()
        {
            if let Some(value) = current.clone() {
                *src = value;
            }
        }
        if matches!(src, Source::Captured { .. }) {
            ui.strong(format!("{}  {}", tr("Captured"), field.describe(src)));
        }
        if let Some(v) = current {
            ui.small(format!("{}  {}", tr("Now"), field.describe(&v)));
        } else {
            ui.colored_label(ui.visuals().warn_fg_color, tr("Live data unavailable"));
        }
    });
}

fn lookup(
    field: Field,
    values: &Values,
    idx: Option<&Indices>,
    time: DateTime<Utc>,
) -> Option<Vec<f64>> {
    if let Some(Val::Source(Source::Captured { values, .. })) = values.get(field.info().0) {
        return Some(values.clone());
    }
    let Source::Captured { values, .. } = field.read(idx?, time)? else {
        return None;
    };
    Some(values)
}

/// Resolve once for a solve. Never replace the requested modelling time
/// with the timestamp of a captured input.
pub fn drivers(
    model: ModelType,
    values: &Values,
    idx: Option<&Indices>,
    time: DateTime<Utc>,
) -> Drivers {
    let get = |field| lookup(field, values, idx, time).map(|v| v[0]);
    let r12 = get(R12).unwrap_or(70.);
    let median = crate::ionomodel::nequick::flux_from_r12(r12);
    let f107 = get(Flux).unwrap_or(median);
    let f107_81 = if matches!(model, ModelType::Iri2026 | ModelType::EChaim) {
        get(Mean81).unwrap_or(median)
    } else {
        f107
    };
    let ap_3h = if matches!(model, ModelType::Iri2026 | ModelType::EChaim) {
        lookup(ApHistory, values, idx, time).unwrap_or_default()
    } else {
        Vec::new()
    };
    Drivers {
        time,
        r12,
        ig12: get(Ig).unwrap_or_else(|| (-0.0031 * r12 + 1.5332) * r12 - 11.5634),
        f107,
        f107_81,
        peaks: Default::default(),
        f107_27: (model == ModelType::EChaim).then(|| get(Mean27)).flatten(),
        f107_365: if model == ModelType::Iri2026 {
            get(Mean365).unwrap_or(median)
        } else {
            median
        },
        kp: get(Kp).unwrap_or(2.),
        ap_3h,
        dsti: (model == ModelType::EChaim).then(|| get(Dst)).flatten(),
    }
}

/// Retire legacy automatic bindings without replacing an already generated
/// result's drivers with today's feed. Without a run, keep the saved numbers.
pub(super) fn freeze_sami_inputs(
    values: &mut Values,
    used: Option<&std::collections::BTreeMap<String, f64>>,
) {
    for opt in ModelType::Sami3.options() {
        let Kind::Driver(field) = opt.kind else {
            continue;
        };
        if !matches!(values.get(opt.key), Some(Val::Source(Source::Runtime))) {
            continue;
        }
        values.insert(opt.key.into(), Val::Source(Source::Manual));
        let key = field.sami_key().unwrap();
        if let Some(n) = used.and_then(|u| u.get(key)) {
            if let Some(value) = ModelType::Sami3
                .option(key)
                .unwrap()
                .checked(&Val::Number(*n))
            {
                values.insert(key.into(), value);
            }
        }
    }
}

/// A generated SAMI3 run only uses settings that the user can see in the
/// editor. Captured inputs must continue to work offline on regeneration.
pub fn sami_values(values: &Values) -> Result<Values, String> {
    let mut resolved = values.clone();
    for opt in ModelType::Sami3.options() {
        let Kind::Driver(field) = opt.kind else {
            continue;
        };
        if !super::applies(ModelType::Sami3, opt, values) {
            continue;
        }
        match values.get(opt.key) {
            None | Some(Val::Source(Source::Manual)) => {}
            Some(Val::Source(src @ Source::Captured { values: sample, .. }))
                if field.valid(src) =>
            {
                resolved.insert(field.sami_key().unwrap().into(), Val::Number(sample[0]));
            }
            _ => return Err(format!("{} · Choose Manual or Capture now.", opt.label)),
        }
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ionoconfig::IonoConfigStore;
    use chrono::TimeZone;

    #[test]
    fn automatic_inputs_follow_feed_while_captures_survive_refresh_and_reopening() {
        let time = Utc.with_ymd_and_hms(2026, 12, 29, 15, 0, 0).unwrap();
        let mut idx = Indices::default();
        let dir = tempfile::tempdir().unwrap();
        let mut store = IonoConfigStore::open(Some(dir.path().to_owned()));
        let t = time.timestamp();
        idx.f107.push(t, 125.);
        for i in (0..20).rev() {
            idx.ap.push(t - i * 10800, 10.);
        }
        for model in [
            ModelType::Nedm,
            ModelType::Iri2026,
            ModelType::NeQuick2,
            ModelType::EChaim,
        ] {
            let mut values = model.defaults();
            if model == ModelType::NeQuick2 {
                values.insert("solar_source".into(), Val::Choice("daily".into()));
            }
            assert_eq!(drivers(model, &values, Some(&idx), time).f107, 125.);
            for field in [Flux, ApHistory] {
                if let Some(opt) = model.option(field.info().0) {
                    assert!(super::super::applies(model, opt, &values));
                    values.insert(opt.key.into(), Val::Source(field.read(&idx, time).unwrap()));
                }
            }
            store.create(model.key(), model, &values).unwrap();
        }
        let store = IonoConfigStore::open(Some(dir.path().to_owned()));
        let env = crate::ionomodel::Env::embedded(time);
        idx.f107.push(t + 300, 170.);
        let next = time + chrono::Duration::minutes(5);
        for c in store.items() {
            let saved = drivers(c.model, &c.values, None, next);
            assert_eq!(saved.time, next);
            assert_eq!(saved.f107, 125.);
            if c.model.option("live_ap_3h").is_some() {
                assert_eq!(saved.ap_3h, vec![10.; 20]);
            }
            let mut values = c.values.clone();
            values.insert("live_f107".into(), Val::Source(Source::Runtime));
            let latest = drivers(c.model, &values, Some(&idx), next);
            assert_eq!(latest.f107, 170.);
            assert_eq!(drivers(c.model, &values, Some(&idx), time).f107, 125.);
            if c.model != ModelType::EChaim {
                let model = crate::ionomodel::build(c, &saved, &env).unwrap();
                assert!(model.note().contains("125.0"), "{}", model.note());
                let mut automatic = c.clone();
                automatic.values = values;
                let model = crate::ionomodel::build(&automatic, &latest, &env).unwrap();
                assert!(model.note().contains("170.0"), "{}", model.note());
            } else {
                use crate::ionomodel::echaim::Indices;
                assert_eq!(Indices::from_drivers(&saved).f10, 125.);
                assert_eq!(Indices::from_drivers(&latest).f10, 170.);
            }
        }
    }

    #[test]
    fn sami_uses_fixed_inputs_even_when_weather_changes() {
        let time = Utc.with_ymd_and_hms(2026, 12, 29, 15, 0, 0).unwrap();
        let t = time.timestamp();
        let mut idx = Indices::default();
        idx.f107.push(t - 86400, 150.);
        idx.f107.push(t, 210.);
        idx.sw_by.push(t, 3.);
        idx.sw_speed.push(t, 500.);
        let mut values = ModelType::Sami3.defaults();
        assert_eq!(sami_values(&values).unwrap(), values);
        for field in [Previous, By, Speed] {
            values.insert(
                field.info().0.into(),
                Val::Source(field.read(&idx, time).unwrap()),
            );
        }
        idx.sw_by.push(t + 10, 8.);
        idx.sw_speed.push(t + 10, 580.);
        let r = sami_values(&values).unwrap();
        assert_eq!(r["f107"], Val::Number(150.));
        assert_eq!(r["by"], Val::Number(3.));
        assert_eq!(r["speed"], Val::Number(500.));
        values.insert("live_speed".into(), Val::Source(Source::Runtime));
        assert!(sami_values(&values).is_err());
        values.insert("convection".into(), Val::Choice("none".into()));
        assert!(sami_values(&values).is_ok());
    }

    #[test]
    fn sami_offers_manual_and_capture_only() {
        for (model, manual) in [(ModelType::Sami3, true), (ModelType::Iri2026, false)] {
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let mut source = if manual {
                    Source::Manual
                } else {
                    Source::Runtime
                };
                control(ui, model, Mean81, &mut source, None);
            });
            out.textures_delta.clear();
            let shown = |label: &str| {
                out.shapes.iter().any(
                    |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == tr(label)),
                )
            };
            assert_eq!(shown("Manual"), manual);
            assert_eq!(shown("Update at run time"), !manual);
            assert!(shown("Capture now"));
        }
    }
}
