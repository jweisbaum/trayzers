//! An immutable copy of one published WAM-IPE nowcast. The 5-minute maps
//! and the matching 10-minute density can have different valid times.
use super::{Band, Bands, LatLon, LatLonGrid, Model, Output};
use crate::wamipe::{Density, Profiles, WamIpe};
use chrono::{DateTime, Utc};
use std::sync::Arc;

pub struct Capture {
    /// The named UTC run cycle, independent of the first output time.
    pub init: DateTime<Utc>,
    pub valid: DateTime<Utc>,
    pub source: String,
    pub tec: LatLonGrid,
    pub fof2: LatLonGrid,
    pub hmf2: LatLonGrid,
    pub profiles: Arc<Profiles>,
    pub density: Arc<Density>,
}

// Config comparisons happen every frame. Clones share an immutable snapshot.
impl PartialEq for Capture {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.metadata().fmt(f)
    }
}

impl Capture {
    /// Only accept a single, complete feed publication. An iSWA fallback
    /// or early peak-map publication cannot supply a raytracing profile.
    pub fn check(w: &WamIpe) -> Result<(), &'static str> {
        let m = &w.now;
        let Some(valid) = m.valid else {
            return Err("Waiting for the WAM-IPE nowcast time.");
        };
        if m.tec.is_none() || m.fof2.is_none() || m.hmf2.is_none() {
            return Err("Waiting for complete WAM-IPE nowcast maps.");
        }
        let Some((p, d)) = w
            .profiles
            .as_ref()
            .and_then(|p| p.now.as_ref().zip(p.density.as_ref()))
        else {
            return Err("Waiting for the matching ipe10 density profile from NOMADS. Peak maps alone cannot be used for raytracing.");
        };
        if p.valid != d.valid
            || crate::wamipe::profile_time(valid) != d.valid
            || d.label != w.now_label
            || p.label != w.now_label
        {
            return Err("Waiting for maps and density from the same WAM-IPE run.");
        }
        Ok(())
    }

    pub fn from_nowcast(w: &WamIpe) -> Result<Self, &'static str> {
        Self::check(w)?;
        let p = w.profiles.as_ref().unwrap();
        Ok(Self {
            init: w.now_cycle,
            valid: w.now.valid.unwrap(),
            source: w.source.into(),
            tec: w.now.tec.clone().unwrap(),
            fof2: w.now.fof2.clone().unwrap(),
            hmf2: w.now.hmf2.clone().unwrap(),
            profiles: p.now.clone().unwrap(),
            density: p.density.clone().unwrap(),
        })
    }

    pub fn metadata(&self) -> serde_json::Value {
        serde_json::json!({
            "init": self.init.to_rfc3339(),
            "valid": self.valid.to_rfc3339(),
            "density_valid": self.density.valid.to_rfc3339(),
            "run": self.density.label,
            "source": self.source,
        })
    }

    pub fn times(&self) -> String {
        let fmt = "%Y-%m-%d %H:%M";
        let mut s = format!(
            "Init {} UTC · Valid {} UTC",
            self.init.format(fmt),
            self.valid.format(fmt)
        );
        if self.valid != self.density.valid {
            s.push_str(&format!(
                " · Density valid {} UTC",
                self.density.valid.format(fmt)
            ));
        }
        s
    }

    /// Same order as outputs(). Never resample these maps onto the grid
    /// used for the analytic models.
    pub fn maps(&self) -> [&LatLonGrid; 8] {
        let p = &self.profiles;
        [
            &self.tec, &self.fof2, &self.hmf2, &p.fo_e, &p.hm_e, &p.fo_f1, &p.hm_f1, &p.ym_f2,
        ]
    }
}

pub fn outputs() -> Vec<Output> {
    use crate::realtime::ProfileLayer as P;
    vec![
        Output::new(
            "tec",
            "TEC",
            "TECU",
            0.,
            80.,
            "Total electron content from the captured ipe05 map.",
        ),
        Output::new(
            "fof2",
            "foF2",
            "MHz",
            2.,
            16.,
            "F2 critical frequency from the captured ipe05 peak density.",
        ),
        Output::new(
            "hmf2",
            "hmF2",
            "km",
            150.,
            500.,
            "Height of the F2 peak from the captured ipe05 map.",
        ),
        Output::new("foe", "foE", "MHz", 0., 5., P::FoE.hint()),
        Output::new("hme", "hmE", "km", 95., 130., P::HmE.hint()),
        Output::new("fof1", "foF1", "MHz", 2., 7., P::FoF1.hint()),
        Output::new("hmf1", "hmF1", "km", 140., 240., P::HmF1.hint()),
        Output::new("ymf2", "ymF2", "km", 30., 220., P::YmF2.hint()),
    ]
}

impl Model for Arc<Capture> {
    fn eval(&self, p: LatLon) -> Vec<f32> {
        self.maps()
            .iter()
            .enumerate()
            .map(|(i, grid)| {
                let (lat, lon) = (p.lat as f32, p.lon as f32);
                if i < 3 {
                    grid.sample(lat, lon)
                } else {
                    grid.sample_profile(lat, lon)
                }
            })
            .collect()
    }

    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        wam_column(&self.density, &[h_km]).map_or(f64::NAN, |f| f(p)[0])
    }

    fn note(&self) -> String {
        format!(
            "WAM-IPE · {} · {} · {}",
            self.source,
            self.density.label,
            self.times()
        )
    }

    fn bands(&self, p: LatLon) -> Bands {
        let at = |g: &LatLonGrid| g.sample_profile(p.lat as f32, p.lon as f32) as f64;
        let pr = &self.profiles;
        let hm = self.hmf2.sample(p.lat as f32, p.lon as f32) as f64;
        let fo = self.fof2.sample(p.lat as f32, p.lon as f32) as f64;
        let ym = at(&pr.ym_f2);
        [
            None,
            Band::new(at(&pr.hm_e), at(&pr.e_lo), at(&pr.e_hi), at(&pr.fo_e)),
            Band::new(at(&pr.hm_f1), at(&pr.f1_lo), at(&pr.f1_hi), at(&pr.fo_f1)),
            Band::new(hm, hm - ym, hm + ym, fo),
        ]
    }
}

/// Sample each native WAM-IPE level once per column, then interpolate on
/// the model's nonuniform altitude knots without extrapolating either end.
pub(crate) fn wam_column<'a>(
    density: &'a Density,
    heights: &[f64],
) -> Result<super::DensityColumn<'a>, String> {
    let z = &density.heights;
    if z.len() < 2
        || z.len() != density.levels.len()
        || !z
            .windows(2)
            .all(|h| h[0].is_finite() && h[0] < h[1] && h[1].is_finite())
    {
        return Err("Invalid WAM-IPE density levels.".into());
    }
    let brackets: Vec<_> = heights
        .iter()
        .map(|&h| {
            let hi = z.partition_point(|&k| k < h);
            if z.get(hi) == Some(&h) {
                Some((hi, hi, 0.))
            } else if hi == 0 || hi == z.len() {
                None
            } else {
                Some((hi - 1, hi, (h - z[hi - 1]) / (z[hi] - z[hi - 1])))
            }
        })
        .collect();
    Ok(Box::new(move |p| {
        let ne: Vec<_> = density
            .levels
            .iter()
            .map(|level| level.sample_profile(p.lat as f32, p.lon as f32) as f64)
            .collect();
        brackets
            .iter()
            .map(|b| b.map_or(f64::NAN, |(lo, hi, t)| ne[lo] + t * (ne[hi] - ne[lo])))
            .collect()
    }))
}
