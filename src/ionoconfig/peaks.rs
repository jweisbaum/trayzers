//! Geographic peak inputs. A worker holds one immutable publication per
//! input. Only a user capture copies the selected grid into the config.
use super::{applies, Kind, ModelType, Opt, Val, Values};
use crate::{
    geo::LatLon,
    i18n::tr,
    ncload::IonoFile,
    realtime::{Glotec, LatLonGrid},
    wamipe::{Profiles, WamIpe},
};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peak {
    FoF2,
    NmF2,
    HmF2,
    FoE,
    HmE,
    FoF1,
}
use Peak::*;

impl Peak {
    fn name(self) -> &'static str {
        match self {
            FoF2 => "foF2",
            NmF2 => "NmF2",
            HmF2 => "hmF2",
            FoE => "foE",
            HmE => "hmE",
            FoF1 => "foF1",
        }
    }
    fn key(self) -> &'static str {
        match self {
            FoF2 => "fof2_grid",
            NmF2 => "nmf2_grid",
            HmF2 => "hmf2_grid",
            FoE => "foe_grid",
            HmE => "hme_grid",
            FoF1 => "fof1_grid",
        }
    }
    fn f2(self) -> bool {
        matches!(self, FoF2 | NmF2 | HmF2)
    }
}

pub(super) fn add_options(model: ModelType, opts: &mut Vec<Opt>) {
    for (parent, peak) in [
        ("fof2_source", FoF2),
        ("f2_anchor", FoF2),
        ("nmf2_source", NmF2),
        ("hmf2_source", HmF2),
        ("foe_source", FoE),
        ("hme_source", HmE),
        ("fof1_source", FoF1),
    ] {
        let Some(i) = opts.iter().position(|o| o.key == parent) else {
            continue;
        };
        let opt = &mut opts[i];
        let Kind::Choice(list) = &mut opt.kind else {
            continue;
        };
        let mut keys = vec!["wam"];
        if peak.f2() {
            list.push(("glotec", "GloTEC"));
            keys.push("glotec");
        }
        list.push(("wam", "WAM-IPE"));
        let mut grid = Opt {
            key: peak.key(),
            label: peak.name(),
            group: opt.group,
            doc: "GloTEC / WAM-IPE",
            hint:
                "Sample the selected grid at each location. Missing data uses the model estimate.",
            kind: Kind::Peak(peak),
            default: Val::Grid(None),
            when: vec![(parent, keys)],
            sub: true,
        };
        if !peak.f2() {
            grid.doc = "WAM-IPE · ipe10";
        }
        if model == ModelType::NeQuick2 {
            grid.hint = "Use the selected foF2 grid and the model's M(3000)F2 map.";
        }
        opts.insert(i + 1, grid);
    }
}

#[derive(Clone)]
pub struct Saved {
    dataset: String,
    at: i64,
    grid: LatLonGrid,
}

impl std::fmt::Debug for Saved {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_tuple("Peak grid")
            .field(&self.dataset)
            .field(&self.at)
            .finish()
    }
}
impl PartialEq for Saved {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.grid, &other.grid);
        std::ptr::eq(self, other)
            || (self.dataset == other.dataset
                && self.at == other.at
                && (a.nlat, a.nlon, a.lat0, a.lon0, a.dlat, a.dlon)
                    == (b.nlat, b.nlon, b.lat0, b.lon0, b.dlat, b.dlon)
                && a.values
                    .iter()
                    .zip(&b.values)
                    .all(|(x, y)| x == y || (x.is_nan() && y.is_nan())))
    }
}

impl Saved {
    pub fn to_json(&self) -> Value {
        let g = &self.grid;
        json!({"dataset":self.dataset,"valid":self.at,"nlat":g.nlat,"nlon":g.nlon,"lat0":g.lat0,
            "lon0":g.lon0,"dlat":g.dlat,"dlon":g.dlon,"values":g.values})
    }
    pub fn read(v: &Value) -> Option<Arc<Self>> {
        let at = v["valid"].as_i64()?;
        DateTime::from_timestamp(at, 0)?;
        let dataset = v["dataset"].as_str()?;
        if !matches!(dataset, "wam" | "glotec") {
            return None;
        }
        let nlat = usize::try_from(v["nlat"].as_u64()?).ok()?;
        let nlon = usize::try_from(v["nlon"].as_u64()?).ok()?;
        let (dlat, dlon) = (v["dlat"].as_f64()?, v["dlon"].as_f64()?);
        let a = v["values"].as_array()?;
        if !(2..=2048).contains(&nlat)
            || !(2..=4096).contains(&nlon)
            || a.len() != nlat * nlon
            || !(0.0001..=180.).contains(&dlat)
            || !(0.0001..=360.).contains(&dlon)
            || !(-90.01..=90.01).contains(&v["lat0"].as_f64()?)
            || !(-360.0..=360.0).contains(&v["lon0"].as_f64()?)
        {
            return None;
        }
        let grid = LatLonGrid {
            nlat,
            nlon,
            lat0: v["lat0"].as_f64()?,
            lon0: v["lon0"].as_f64()?,
            dlat,
            dlon,
            values: a
                .iter()
                .map(|x| x.as_f64().unwrap_or(f64::NAN) as f32)
                .collect(),
        };
        Some(Arc::new(Self {
            at,
            dataset: dataset.into(),
            grid,
        }))
    }
}

#[derive(Clone)]
enum Map {
    Glotec(Arc<Glotec>),
    Wam(Arc<IonoFile>),
    Profile(Arc<Profiles>),
    Fixed(Arc<Saved>),
}

impl PartialEq for Map {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Glotec(a), Self::Glotec(b)) => Arc::ptr_eq(a, b),
            (Self::Wam(a), Self::Wam(b)) => Arc::ptr_eq(a, b),
            (Self::Profile(a), Self::Profile(b)) => Arc::ptr_eq(a, b),
            (Self::Fixed(a), Self::Fixed(b)) => a == b,
            _ => false,
        }
    }
}

impl Map {
    fn grid(&self, peak: Peak) -> Option<(&LatLonGrid, i64)> {
        match self {
            Self::Glotec(g) => Some((
                match peak {
                    FoF2 => &g.fof2,
                    NmF2 => &g.nmf2,
                    HmF2 => &g.hmf2,
                    _ => return None,
                },
                g.valid?,
            )),
            Self::Wam(g) => Some((
                if peak == HmF2 {
                    g.hmf2.as_ref()?
                } else {
                    g.fof2.as_ref()?
                },
                g.valid?.timestamp(),
            )),
            Self::Profile(p) => Some((
                match peak {
                    FoE => &p.fo_e,
                    HmE => &p.hm_e,
                    FoF1 => &p.fo_f1,
                    _ => return None,
                },
                p.valid.timestamp(),
            )),
            Self::Fixed(s) => Some((&s.grid, s.at)),
        }
    }
}

#[derive(Default)]
pub struct Feeds {
    pub glotec: Option<Arc<Glotec>>,
    pub wam: Option<Arc<WamIpe>>,
}
impl Feeds {
    fn latest(&self, source: &str, peak: Peak, time: DateTime<Utc>) -> Option<Map> {
        let t = time.timestamp();
        let view = if source == "glotec" && peak.f2() {
            let g = self.glotec.as_ref()?;
            Map::Glotec(
                std::iter::once(g)
                    .chain(g.prev.iter())
                    .filter(|item| item.valid.is_some())
                    .min_by_key(|item| t.abs_diff(item.valid.unwrap()))?
                    .clone(),
            )
        } else if source == "wam" {
            let w = self.wam.as_ref()?;
            if peak.f2() {
                Map::Wam(
                    std::iter::once(&w.now)
                        .chain(w.hours.iter())
                        .filter(|g| g.valid.is_some())
                        .min_by_key(|g| t.abs_diff(g.valid.unwrap().timestamp()))?
                        .clone(),
                )
            } else {
                let p = w.profiles.as_ref()?;
                Map::Profile(
                    p.now
                        .iter()
                        .chain(p.hours.iter())
                        .min_by_key(|g| t.abs_diff(g.valid.timestamp()))?
                        .clone(),
                )
            }
        } else {
            return None;
        };
        let (_, valid) = view.grid(peak)?;
        (valid.abs_diff(t) <= 45 * 60).then_some(view)
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Peaks(Vec<(Peak, Map)>);
impl std::fmt::Debug for Peaks {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(p, m)| (p, m.grid(*p).map(|(_, t)| t))))
            .finish()
    }
}

impl Peaks {
    pub fn resolve(model: ModelType, v: &Values, feeds: &Feeds, time: DateTime<Utc>) -> Self {
        let mut out = Vec::new();
        for opt in model.options() {
            let Kind::Peak(peak) = opt.kind else { continue };
            if !applies(model, opt, v) {
                continue;
            }
            let Some(Val::Choice(dataset)) = v.get(opt.when[0].0) else {
                continue;
            };
            let map = match v.get(opt.key) {
                Some(Val::Grid(Some(saved))) if saved.dataset == *dataset => {
                    Some(Map::Fixed(saved.clone()))
                }
                _ => feeds.latest(dataset, peak, time),
            };
            if let Some(m) = map {
                out.push((peak, m));
            }
        }
        Self(out)
    }

    pub fn sample(&self, peak: Peak, p: LatLon) -> Option<f64> {
        let (_, m) = self.0.iter().find(|(field, _)| *field == peak)?;
        let (grid, _) = m.grid(peak)?;
        let x = grid.sample_profile(p.lat as f32, p.lon as f32) as f64;
        if !x.is_finite() || x <= 0. {
            return None;
        }
        let wam = matches!(m, Map::Wam(_)) || matches!(m,Map::Fixed(saved) if saved.dataset=="wam");
        Some(if peak == NmF2 && wam {
            1.24e10 * x * x
        } else {
            x
        })
    }

    pub fn iri_at(&self, s: &mut crate::ionomodel::iri::Settings, p: LatLon) {
        for &(peak, _) in &self.0 {
            let Some(value) = self.sample(peak, p) else {
                continue;
            };
            let flag = match peak {
                FoF2 => {
                    s.fof2_user = value;
                    8
                }
                HmF2 => {
                    s.hmf2_user = value;
                    9
                }
                FoE => {
                    s.foe_user = value;
                    15
                }
                HmE => {
                    s.hme_user = value;
                    16
                }
                FoF1 => {
                    s.fof1_user = value;
                    13
                }
                NmF2 => continue,
            };
            s.jf[flag - 1] = false;
        }
    }
}

pub fn control(
    ui: &mut egui::Ui,
    peak: Peak,
    dataset: &str,
    saved: &mut Option<Arc<Saved>>,
    feeds: &Feeds,
) {
    let current = feeds.latest(dataset, peak, Utc::now());
    let grid = current.as_ref().and_then(|m| m.grid(peak));
    let stamp = |t| {
        DateTime::from_timestamp(t, 0)
            .unwrap()
            .format("%Y-%m-%d %H:%M UTC")
            .to_string()
    };
    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(saved.is_none(), tr("Update at run time"))
            .clicked()
        {
            *saved = None;
        }
        if ui
            .add_enabled(
                grid.is_some(),
                egui::Button::new(tr("Capture now")).selected(saved.is_some()),
            )
            .clicked()
        {
            if let Some((g, at)) = grid {
                *saved = Some(Arc::new(Saved {
                    dataset: dataset.into(),
                    at,
                    grid: g.clone(),
                }));
            }
        }
        if let Some(s) = saved.as_ref() {
            ui.strong(format!("{}  {}", tr("Captured"), stamp(s.at)));
        }
        if let Some((_, t)) = grid {
            ui.small(format!("{}  {}", tr("Now"), stamp(t)));
        } else {
            ui.colored_label(ui.visuals().warn_fg_color, tr("Live data unavailable"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ionoconfig::IonoConfigStore,
        ionomodel::{self, Drivers, Env},
    };
    use chrono::{Duration, TimeZone};

    fn glotec(t: DateTime<Utc>, low: f32) -> Feeds {
        let g = LatLonGrid {
            nlat: 2,
            nlon: 2,
            lat0: 55.,
            dlat: 15.,
            lon0: 0.,
            dlon: 180.,
            values: vec![f32::NAN, low, low, low + 2.],
        };
        let map = Glotec {
            valid: Some(t.timestamp()),
            time: t.to_string(),
            prev: None,
            nmf2: g.with(g.values.iter().map(|x| x * x * 1.24e10).collect()),
            hmf2: g.with(vec![275., 300., 320., 340.]),
            fof2: g.clone(),
            tec: g.clone(),
            anomaly: g,
        };
        Feeds {
            glotec: Some(Arc::new(map)),
            wam: None,
        }
    }

    #[test]
    fn spatial_inputs_reach_profiles_and_captures_survive_offline() {
        let time = Utc.with_ymd_and_hms(2026, 12, 14, 15, 0, 0).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut store = IonoConfigStore::open(Some(dir.path().to_owned()));
        let feeds = glotec(time, 6.);
        let env = Env::embedded(time);
        for (model, parent, peak) in [
            (ModelType::Iri2026, "fof2_source", FoF2),
            (ModelType::NeQuick2, "f2_anchor", FoF2),
            (ModelType::EChaim, "nmf2_source", NmF2),
        ] {
            let mut values = model.defaults();
            for (source, field) in [(parent, peak), ("hmf2_source", HmF2)] {
                if model.option(source).is_none() {
                    continue;
                }
                values.insert(source.into(), Val::Choice("glotec".into()));
                let map = feeds.latest("glotec", field, time).unwrap();
                let (grid, at) = map.grid(field).unwrap();
                let saved = Saved {
                    dataset: "glotec".into(),
                    at,
                    grid: grid.clone(),
                };
                values.insert(field.key().into(), Val::Grid(Some(Arc::new(saved))));
            }
            store.create(model.key(), model, &values).unwrap();
        }
        let store = IonoConfigStore::open(Some(dir.path().to_owned()));
        assert_eq!(store.items().len(), 3);
        let next = time + Duration::days(1);
        for c in store.items() {
            let mut d = Drivers::quiet(next);
            d.peaks = Peaks::resolve(c.model, &c.values, &Feeds::default(), next);
            let m = ionomodel::build(c, &d, &env).unwrap();
            let outputs = ionomodel::outputs(c.model, &c.values);
            let idx = |key: &str| outputs.iter().position(|o| o.key == key).unwrap();
            for (lon, freq, height) in [(0., 6., 320.), (180., 8., 340.)] {
                let p = LatLon::new(70., lon);
                let row = m.eval(p);
                assert!(
                    (row[idx("fof2")] - freq).abs() < 0.02,
                    "{:?} {row:?}",
                    c.model
                );
                if c.model != ModelType::NeQuick2 {
                    assert!((row[idx("hmf2")] - height).abs() < 0.01);
                }
                // Slices draw the band, and raytrace workers and density
                // rasters request vertical columns at their own positions.
                let band = m.bands(p)[3].unwrap();
                assert!((band.fo - freq as f64).abs() < 0.02, "{:?}", c.model);
                let heights = [row[idx("hmf2")] as f64];
                let column = ionomodel::density_column(c, &d, &env, &heights).unwrap();
                let n = m.density(p, heights[0]);
                assert!((column(p)[0] / n - 1.).abs() < 1e-5, "{:?}", c.model);
                assert!(
                    (n / (1.24e10 * (freq as f64).powi(2)) - 1.).abs() < 0.08,
                    "{:?} {n}",
                    c.model
                );
            }
            let mut runtime = c.values.clone();
            let field = if c.model == ModelType::EChaim {
                NmF2
            } else {
                FoF2
            };
            runtime.insert(field.key().into(), Val::Grid(None));
            let old = Peaks::resolve(c.model, &runtime, &feeds, next);
            assert_eq!(old.sample(field, LatLon::new(70., 0.)), None);
            let fresh = Peaks::resolve(c.model, &runtime, &glotec(next, 9.), next);
            assert_eq!(fresh.sample(field, LatLon::new(55., 0.)), None);
            let p = LatLon::new(70., 0.);
            assert!(fresh.sample(field, p).unwrap() > d.peaks.sample(field, p).unwrap());
        }
    }

    #[test]
    fn wam_uses_peak_frequency_for_density_and_profiles_for_e_and_f1() {
        let mut wam = crate::wamipe::capture_fixture();
        let time = wam.now.valid.unwrap();
        // The synthetic profile has an E peak but no F1 ledge.
        // Add one at just one cell to test the presence mask.
        let profiles = Arc::get_mut(wam.profiles.as_mut().unwrap()).unwrap();
        let layer = Arc::get_mut(profiles.now.as_mut().unwrap()).unwrap();
        let index = 2 * layer.fo_f1.nlon;
        layer.fo_f1.values[index] = 4.5;
        let feeds = Feeds {
            wam: Some(Arc::new(wam)),
            glotec: None,
        };
        let p = LatLon::new(0., 0.);
        let sample = |peak| {
            Peaks(vec![(peak, feeds.latest("wam", peak, time).unwrap())])
                .sample(peak, p)
                .unwrap()
        };
        assert_eq!(sample(NmF2), 1.24e10 * sample(FoF2).powi(2));
        assert!(sample(HmF2) > 200.);
        assert!(sample(FoE) > 0. && sample(HmE) > 90.);
        assert_eq!(sample(FoF1), 4.5);
        let f1 = Peaks(vec![(FoF1, feeds.latest("wam", FoF1, time).unwrap())]);
        assert_eq!(f1.sample(FoF1, LatLon::new(0., 45.)), None);
    }
}
