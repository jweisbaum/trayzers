//! Date-indexed space weather for model runs. Keep the daily archive separate
//! from chart series so zooming a chart never scans decades of measurements.
use super::{get_text_timeout, Indices, Series};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use std::{collections::BTreeMap, sync::Arc, time::Duration};

const GFZ: &str = "https://kp.gfz.de/app/files/Kp_ap_Ap_SN_F107_since_1932.txt";
const DAILY: &str = "https://irimodel.org/indices/apf107.dat";
const IRI: &str = "https://irimodel.org/indices/ig_rz.dat";
const DAY: i64 = 86400;
const BLOCK: i64 = 10800;

#[derive(Clone, Default, Debug)]
pub struct History {
    flux: Series,
    iri_flux: Series,
    kp: Series,
    ap: Series,
    monthly: BTreeMap<i32, (f64, f64)>,
}

fn month(t: DateTime<Utc>) -> i32 {
    t.year() * 12 + t.month0() as i32
}

impl History {
    fn parse_gfz(text: &str) -> Result<Self, String> {
        let mut out = Self::default();
        // GFZ Potsdam's blank-separated Kp/ap format. Ignore missing (-1)
        // values, the daily sunspot count and the adjusted flux column.
        for line in text.lines().filter(|s| !s.starts_with('#')) {
            let f: Vec<_> = line.split_whitespace().collect();
            if f.len() != 28 {
                continue;
            }
            let n = |i: usize| f[i].parse::<i32>().ok();
            let Some(day) =
                n(0).and_then(|y| NaiveDate::from_ymd_opt(y, n(1)? as u32, n(2)? as u32))
            else {
                continue;
            };
            let t = day.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
            let read =
                |i: usize, min, max| f[i].parse::<f32>().ok().filter(|x| (min..=max).contains(x));
            for i in 0..8 {
                let at = t + i as i64 * BLOCK;
                if let Some(v) = read(i + 7, 0., 9.) {
                    out.kp.push(at, v);
                }
                if let Some(v) = read(i + 15, 0., 400.) {
                    out.ap.push(at, v);
                }
            }
            if let Some(v) = read(25, 40., 500.) {
                out.flux.push(t + 20 * 3600, v);
            }
        }
        if out.flux.is_empty() || out.ap.is_empty() {
            return Err("Missing GFZ daily measurements.".into());
        }
        out.flux.normalize();
        out.kp.normalize();
        out.ap.normalize();
        Ok(out)
    }

    /// IRI APF107.DAT uses 13I3,3F5.1. Only the first flux field is a
    /// daily value. The other two fields use centred windows.
    fn parse_daily(text: &str) -> Result<Series, String> {
        fn sample(line: &str) -> Option<(i64, f32)> {
            let read = |i: usize| line.get(i..i + 3)?.trim().parse::<u32>().ok();
            let y = read(0)? as i32;
            let year = if y >= 58 { 1900 + y } else { 2000 + y };
            let date = NaiveDate::from_ymd_opt(year, read(3)?, read(6)?)?;
            let x = line.get(39..44)?.trim().parse::<f32>().ok()?;
            (40.0..=500.0)
                .contains(&x)
                .then_some((date.and_hms_opt(20, 0, 0)?.and_utc().timestamp(), x))
        }
        let mut series = Series::default();
        for (t, x) in text.lines().filter_map(sample) {
            series.push(t, x);
        }
        if series.is_empty() {
            return Err("Missing IRI daily flux.".into());
        }
        series.normalize();
        Ok(series)
    }

    fn parse_iri(text: &str) -> Result<BTreeMap<i32, (f64, f64)>, String> {
        // IG_RZ.DAT contains two monthly series with a padding month at both ends.
        let bad = "Invalid IRI monthly indices.";
        let a: Vec<f64> = text
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| bad)?;
        if a.len() < 11
            || !a.iter().all(|v| v.is_finite())
            || ![a[4], a[6]].iter().all(|v| (1800.0..=3000.0).contains(v))
            || ![a[3], a[5]].iter().all(|v| (1.0..=12.0).contains(v))
        {
            return Err(bad.into());
        }
        let first = a[4] as i32 * 12 + a[3] as i32 - 1;
        let last = a[6] as i32 * 12 + a[5] as i32 - 1;
        let n = (last - first + 3) as usize;
        if n < 3 || n > 5000 || a.len() != 7 + 2 * n {
            return Err(bad.into());
        }
        let mut result = BTreeMap::new();
        for i in 1..n - 1 {
            let (ig, r) = (a[7 + i], a[7 + n + i]);
            if (-50.0..=400.).contains(&ig) && (0.0..=400.).contains(&r) {
                result.insert(first + i as i32 - 1, (ig, r));
            }
        }
        if result.is_empty() {
            return Err(bad.into());
        }
        Ok(result)
    }
}

#[derive(Default)]
pub struct Cache {
    history: Arc<History>,
    next_gfz: i64,
    next_iri: i64,
    next_daily: i64,
}

impl Cache {
    pub fn update(&mut self, idx: &mut Indices) {
        let now = Utc::now().timestamp();
        let tomorrow = (now.div_euclid(DAY) + 1) * DAY;
        let timeout = Duration::from_secs(30);
        if self.next_gfz <= now {
            self.next_gfz = tomorrow;
            match get_text_timeout(GFZ, 10 << 20, timeout).and_then(|s| History::parse_gfz(&s)) {
                Ok(new) => {
                    let h = Arc::make_mut(&mut self.history);
                    h.flux = new.flux;
                    h.kp = new.kp;
                    h.ap = new.ap;
                }
                Err(e) => {
                    idx.errors.push(e);
                    self.next_gfz = now + 3600;
                }
            }
        }
        if self.next_iri <= now {
            self.next_iri = tomorrow;
            match get_text_timeout(IRI, 256 << 10, timeout).and_then(|s| History::parse_iri(&s)) {
                Ok(new) => Arc::make_mut(&mut self.history).monthly = new,
                Err(e) => {
                    idx.errors.push(e);
                    self.next_iri = now + 3600;
                }
            }
        }
        if self.next_daily <= now {
            self.next_daily = tomorrow;
            match get_text_timeout(DAILY, 3 << 20, timeout).and_then(|s| History::parse_daily(&s)) {
                Ok(new) => Arc::make_mut(&mut self.history).iri_flux = new,
                Err(e) => {
                    idx.errors.push(e);
                    self.next_daily = now + 3600;
                }
            }
        }
        idx.history = self.history.clone();
        idx.published_at = now;
    }
}

fn latest(series: &Series, t: i64, age: i64, min: f32, max: f32) -> Option<(i64, f64)> {
    let (at, x) = series.at(t)?;
    (t - at < age && (min..=max).contains(&x)).then_some((at, x as f64))
}

impl Indices {
    pub fn has_model_history(&self) -> bool {
        !self.history.monthly.is_empty()
            || !self.history.flux.is_empty()
            || !self.history.iri_flux.is_empty()
    }

    /// Observed noon flux. An archive point never takes precedence over a
    /// measurement for the same day delivered by SWPC.
    fn flux_at(&self, t: i64) -> Option<(i64, f64)> {
        [&self.history.iri_flux, &self.history.flux, &self.f107]
            .into_iter()
            .filter_map(|series| latest(series, t, 2 * DAY, 40., 500.))
            // max_by_key keeps the last match on a tie (SWPC, GFZ, IRI).
            .max_by_key(|(stamp, _)| stamp.div_euclid(DAY))
    }

    pub fn flux(&self, t: i64, days: usize) -> Option<(i64, f64)> {
        let (stamp, v) = self.flux_at(t)?;
        if days == 1 {
            return Some((stamp, v));
        }
        let mut sum = v;
        let day = stamp.div_euclid(DAY);
        for i in 1..days as i64 {
            let (at, value) = self.flux_at((day - i + 1) * DAY - 1)?;
            if at.div_euclid(DAY) != day - i {
                return None;
            }
            sum += value;
        }
        Some((stamp, sum / days as f64))
    }

    pub fn previous_flux(&self, t: i64) -> Option<(i64, f64)> {
        let midnight = t.div_euclid(DAY) * DAY;
        self.flux_at(midnight - 1)
            .filter(|(at, _)| *at >= midnight - DAY)
    }

    pub fn ig_rz(&self, time: DateTime<Utc>) -> Option<(f64, f64)> {
        self.history.monthly.get(&month(time)).copied()
    }

    pub fn r12_at(&self, time: DateTime<Utc>) -> Option<f64> {
        if DateTime::from_timestamp(self.published_at, 0).is_some_and(|t| month(t) == month(time)) {
            if let Some((r, _)) = &self.r12 {
                return Some(*r as f64);
            }
        }
        self.ig_rz(time).map(|(_, r)| r)
    }

    pub fn planetary_kp(&self, t: i64) -> Option<(i64, f64)> {
        latest(&self.kp_est, t, 15 * 60, 0., 9.).or_else(|| {
            latest(&self.kp, t, BLOCK, 0., 9.)
                .or_else(|| latest(&self.history.kp, t, BLOCK, 0., 9.))
                .filter(|(at, _)| at.div_euclid(BLOCK) == t.div_euclid(BLOCK))
        })
    }

    pub fn ap_history(&self, t: i64) -> Vec<f64> {
        // Use an estimated Kp for the current, unfinished block only. Do
        // not splice together observations across missing three-hour bins.
        const AP: [u16; 28] = [
            0, 2, 3, 4, 5, 6, 7, 9, 12, 15, 18, 22, 27, 32, 39, 48, 56, 67, 80, 94, 111, 132, 154,
            179, 207, 236, 300, 400,
        ];
        let mut ap = Vec::new();
        for i in 0..64 {
            let at = if i == 0 {
                t
            } else {
                (t.div_euclid(BLOCK) - i + 1) * BLOCK - 1
            };
            let Some((_, v)) = latest(&self.ap, at, BLOCK, 0., 400.)
                .or_else(|| latest(&self.history.ap, at, BLOCK, 0., 400.))
                .filter(|(stamp, _)| stamp.div_euclid(BLOCK) == at.div_euclid(BLOCK))
                .or_else(|| {
                    self.planetary_kp(at)
                        .map(|(s, k)| (s, AP[(k * 3.).round() as usize] as f64))
                })
            else {
                break;
            };
            ap.push(v);
        }
        ap.reverse();
        ap
    }

    pub fn daily_ap(&self, t: i64) -> Option<(i64, f64)> {
        let at = t.div_euclid(DAY) * DAY - 1;
        let a = self.ap_history(at);
        let day = a.get(a.len().checked_sub(8)?..)?;
        Some((at, (day.iter().sum::<f64>() / 8.).round()))
    }

    pub fn dst_integrated(&self, t: i64) -> Option<(i64, f64)> {
        // E-CHAIM's hourly Dst persistence factor (Themens et al. 2017).
        let (last, _) = latest(&self.dst, t, 3 * 3600, -1200., 500.)?;
        let (mut sum, mut weight, mut w) = (0., 0., 1.);
        for i in 0..168 {
            let Some((_, v)) = latest(&self.dst, last - i * 3600, 3600, -1200., 500.) else {
                break;
            };
            sum += w * v;
            weight += w;
            w *= 0.95;
        }
        Some((last, sum / weight))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn histories_use_the_requested_date_and_never_cross_a_gap() {
        let mut idx = Indices::default();
        let t = Utc
            .with_ymd_and_hms(2026, 12, 29, 20, 10, 0)
            .unwrap()
            .timestamp();
        for i in (0..=365).rev() {
            idx.f107.push(t - i * DAY, 100. + i as f32);
        }
        idx.f107.push(t + 300, 200.);
        assert_eq!(idx.flux(t, 27), Some((t, 113.)));
        assert_eq!(idx.flux(t, 81), Some((t, 140.)));
        assert_eq!(idx.flux(t, 365), Some((t, 282.)));
        assert_eq!(idx.previous_flux(t), Some((t - DAY, 101.)));
        assert_eq!(idx.flux(t - 2 * DAY, 81), Some((t - 2 * DAY, 142.)));
        idx.f107.v[326] = f32::NAN;
        assert!(idx.flux(t, 81).is_none());
        let midnight = t.div_euclid(DAY) * DAY;
        for i in -16..6 {
            idx.ap.push(midnight + i * BLOCK, 7.);
        }
        idx.hp30.push(t, 8.);
        assert!(idx.planetary_kp(t).is_none());
        idx.kp_est.push(t, 3.);
        assert_eq!(idx.planetary_kp(t), Some((t, 3.)));
        assert_eq!(idx.ap_history(t).last(), Some(&15.));
        assert_eq!(idx.daily_ap(t), Some((midnight - 1, 7.)));
        idx.ap.v[20] = -1.;
        assert_eq!(idx.ap_history(t), [7., 15.]);
        idx.dst.push(t - 3600, -20.);
        idx.dst.push(t, -80.);
        assert!((idx.dst_integrated(t).unwrap().1 + 99. / 1.95).abs() < 1e-9);
        assert!(idx.dst_integrated(t + 4 * 3600).is_none());
    }

    #[test]
    fn dated_files_distinguish_ig_sunspots_flux_and_ap() {
        let mut history=History::parse_gfz("2026 12 28 34695 34695.5 2637 10 1.0 1.0 0.667 1.333 2.0 2.333 1.667 2.0 4 4 3 5 7 9 6 7 6 67 105.3 101.9 0").unwrap();
        history.iri_flux =
            History::parse_daily(" 26  5  9  9  5  3  5  3  5  3  3  5-11130.3127.2137.1").unwrap();
        let day = Utc
            .with_ymd_and_hms(2026, 5, 9, 20, 0, 0)
            .unwrap()
            .timestamp();
        assert_eq!(history.iri_flux.at(day), Some((day, 130.3)));
        history.monthly =
            History::parse_iri("8,19,2025,\n12,2026,1,2027,\n 98,99,100,101,\n60,61,62,63,")
                .unwrap();
        let idx = Indices {
            history: Arc::new(history),
            ..Default::default()
        };
        let t = Utc.with_ymd_and_hms(2026, 12, 28, 23, 0, 0).unwrap();
        assert_eq!(idx.ig_rz(t), Some((99., 61.)));
        assert_eq!(idx.ig_rz(t + chrono::Duration::days(6)), Some((100., 62.)));
        assert!((idx.flux(t.timestamp(), 1).unwrap().1 - 105.3).abs() < 0.001);
        assert_eq!(
            idx.ap_history(t.timestamp()),
            [4., 4., 3., 5., 7., 9., 6., 7.]
        );
        assert!(idx.flux(t.timestamp(), 81).is_none());
    }

    #[test]
    #[ignore = "loads a live NOAA GloTEC grid over HTTPS"]
    fn live_peak_sources() {
        use crate::ionoconfig::{
            peaks::{Feeds, Peak, Peaks},
            ModelType, Val,
        };
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let g = super::super::fetch_glotec().unwrap();
        let t = DateTime::from_timestamp(g.valid.unwrap(), 0).unwrap();
        let feeds = Feeds {
            glotec: Some(Arc::new(g)),
            wam: None,
        };
        let model = ModelType::Iri2026;
        let mut values = model.defaults();
        for field in ["fof2_source", "hmf2_source"] {
            values.insert(field.into(), Val::Choice("glotec".into()));
        }
        let peaks = Peaks::resolve(model, &values, &feeds, t);
        let p = crate::geo::LatLon::new(45., -75.);
        let fo = peaks.sample(Peak::FoF2, p).unwrap();
        let hm = peaks.sample(Peak::HmF2, p).unwrap();
        eprintln!("GloTEC {t} foF2 {fo:.2} MHz, hmF2 {hm:.2} km");
        assert!((0.1..40.).contains(&fo) && (100.0..800.).contains(&hm));
    }

    #[test]
    #[ignore = "checks the current SWPC, IRI and GFZ data formats over HTTPS"]
    fn live_weather_sources() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let idx = super::super::fetch_indices(&mut Cache::default()).unwrap();
        let time = Utc::now();
        let t = time.timestamp();
        let flux = idx.flux(t, 81);
        let mut sami = crate::ionoconfig::ModelType::Sami3.defaults();
        for opt in crate::ionoconfig::ModelType::Sami3.options() {
            if let crate::ionoconfig::Kind::Driver(field) = opt.kind {
                let value = field.read(&idx, time).expect(opt.label);
                sami.insert(opt.key.into(), crate::ionoconfig::Val::Source(value));
            }
        }
        let resolved = crate::ionoconfig::live::sami_values(&sami);
        eprintln!(
            "SAMI3: {:?}",
            resolved.as_ref().map(|values| [
                "f107",
                "f107_mean",
                "ap",
                "kp",
                "by",
                "bz",
                "speed",
                "density"
            ]
            .map(|k| (k, &values[k])))
        );
        assert!(resolved.is_ok());
        eprintln!("F10.7 {:?} mean81 {flux:?} mean365 {:?} IG/Rz {:?} ap count {} Dst {:?} IMF By {:?} errors {:?}",idx.flux(t,1),idx.flux(t,365),idx.ig_rz(time),idx.ap_history(t).len(),idx.dst_integrated(t),idx.sw_by.last(),idx.errors);
        assert!(flux.is_some() && idx.ig_rz(time).is_some() && idx.ap_history(t).len() >= 13);
        assert!(idx.sw_by.last().is_some() && idx.dst_integrated(t).is_some());
    }
}
