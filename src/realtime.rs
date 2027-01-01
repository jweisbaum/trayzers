//! Near-real-time space-weather feeds: background polling, parsing and grids.
//!
//! Sources (all open, no login):
//! - NOAA SWPC OVATION aurora probability, 1° global grid, ~5 min cadence.
//! - NOAA SWPC D-RAP highest affected frequency, 2°×4° global grid, ~1 min.
//! - NOAA SWPC GloTEC total electron content and NmF2, 2.5°×5° grid, 10 min.
//! - KC2G ionosonde summary (GIRO, NOAA/NCEI, BoM, INGV), station points, 15 min.
//! - NOAA SWPC indices: planetary Kp, Kyoto Dst, GOES X-ray and proton flux,
//!   L1 solar wind summary.

use crate::geo::{normalize_lon, LatLon};
use crate::raster::Gradient;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!(
    env!("CARGO_PKG_NAME"),
    "/",
    env!("CARGO_PKG_VERSION"),
    " (ham radio azimuthal map)"
);

/// Regular latitude/longitude grid of f32 values; longitude wraps.
#[derive(Clone)]
pub struct LatLonGrid {
    pub nlat: usize,
    pub nlon: usize,
    pub lat0: f64,
    pub dlat: f64,
    pub lon0: f64,
    pub dlon: f64,
    /// Row-major, row = latitude index (ascending latitude). NaN = no data.
    pub values: Vec<f32>,
}

impl LatLonGrid {
    /// A grid of the same layout with other values.
    pub fn with(&self, values: Vec<f32>) -> LatLonGrid {
        LatLonGrid {
            nlat: self.nlat,
            nlon: self.nlon,
            lat0: self.lat0,
            dlat: self.dlat,
            lon0: self.lon0,
            dlon: self.dlon,
            values,
        }
    }

    /// Bilinear sample; NaN outside the latitude range.
    #[inline]
    pub fn sample(&self, lat: f32, lon: f32) -> f32 {
        self.interpolate(lat, lon, false)
    }

    /// A profile may lack a particular peak. Preserve the nearest grid cell's
    /// presence mask, then interpolate only the valid neighbours. In particular
    /// a missing corner with zero weight must not erase an exact grid sample.
    pub fn sample_profile(&self, lat: f32, lon: f32) -> f32 {
        self.interpolate(lat, lon, true)
    }

    #[inline]
    fn interpolate(&self, lat: f32, lon: f32, masked: bool) -> f32 {
        let fy = (lat as f64 - self.lat0) / self.dlat;
        let fx = (normalize_lon(lon as f64 - self.lon0).rem_euclid(360.0)) / self.dlon;
        if fy < -0.5 || fy > self.nlat as f64 - 0.5 {
            return f32::NAN;
        }
        let fy = fy.clamp(0.0, (self.nlat - 1) as f64);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(self.nlat - 1);
        let ty = (fy - y0 as f64) as f32;
        let x0 = (fx.floor() as usize) % self.nlon;
        let x1 = (x0 + 1) % self.nlon;
        let tx = (fx - fx.floor()) as f32;
        let v = |y: usize, x: usize| self.values[y * self.nlon + x];
        if masked {
            let nearest = v(
                if ty < 0.5 { y0 } else { y1 },
                if tx < 0.5 { x0 } else { x1 },
            );
            if !nearest.is_finite() {
                return f32::NAN;
            }
            let mut sum = 0.;
            let mut weight = 0.;
            for (y, wy) in [(y0, 1. - ty), (y1, ty)] {
                for (x, wx) in [(x0, 1. - tx), (x1, tx)] {
                    let z = v(y, x);
                    if z.is_finite() {
                        sum += wx * wy * z;
                        weight += wx * wy;
                    }
                }
            }
            return sum / weight;
        }
        let top = v(y0, x0) + (v(y0, x1) - v(y0, x0)) * tx;
        let bot = v(y1, x0) + (v(y1, x1) - v(y1, x0)) * tx;
        top + (bot - top) * ty
    }
}

/// How a grid is painted over the map: colour and opacity per value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colormap {
    /// Aurora probability in percent: transparent below a few percent, green to red.
    Aurora,
    /// D-RAP highest affected frequency in MHz: transparent at 0, yellow to red.
    Absorption,
    /// TEC in TECU, 0 to 80.
    Tec,
    /// foF2 in MHz, 2 to 16.
    Fof2,
    /// Sporadic-E critical frequency in MHz, 1 to 9.
    FoEs,
    /// Volumetric soil water, m³/m³: dry brown through green to wet blue.
    SoilMoisture,
    /// Noise figure in dB above kT₀, over the given range.
    Noise { lo: i16, hi: i16 },
    /// Percent difference from climatology: −50 blue, 0 clear, +50 red.
    Anomaly,
    /// A difference in the quantity's own units: −`full` blue, 0 clear,
    /// +`full` red.
    Difference { full: i16 },
    /// Blue to red over a range given in tenths of the quantity's unit.
    Span { lo10: i16, hi10: i16 },
    /// Range in thousandths for a single model run, with a presence mask
    /// for layers that only resolve over part of the globe.
    Profile { lo_milli: i32, hi_milli: i32 },
    /// A strength from nothing: clear at 0, yellow to red at `full` and
    /// above, on a square-root scale so weak values still show.
    Rise { full: i16 },
}

impl Colormap {
    #[inline]
    pub fn sample(self, grid: &LatLonGrid, lat: f32, lon: f32) -> f32 {
        match self {
            Self::Profile { .. } => grid.sample_profile(lat, lon),
            _ => grid.sample(lat, lon),
        }
    }

    /// Returns (rgb, alpha) or `None` for fully transparent.
    #[inline]
    pub fn rgba(self, v: f32) -> Option<([f32; 3], f32)> {
        self.rgba_with_gradient(v, Gradient::Native)
    }

    /// Return colour position and opacity separately. A local colour
    /// stretch must leave the physical visibility and quiet zones unchanged.
    #[inline]
    pub fn transfer(self, v: f32) -> Option<(f32, f32)> {
        if !v.is_finite() {
            return None;
        }
        let (t, alpha) = match self {
            Self::Aurora => {
                if v < 3. {
                    return None;
                }
                let t = ((v - 3.) / 60.).min(1.);
                (t, 0.15 + 0.7 * t)
            }
            Self::Absorption => {
                if v <= 0.05 {
                    return None;
                }
                let t = (v / 35.).min(1.);
                (t, 0.2 + 0.6 * t)
            }
            Self::Tec => (v / 80., 0.5),
            Self::Fof2 => ((v - 2.) / 14., 0.5),
            Self::FoEs => ((v - 1.) / 8., 0.5),
            Self::SoilMoisture => (v / 0.5, 0.6),
            Self::Anomaly | Self::Difference { .. } => {
                let full = match self {
                    Self::Difference { full } => full.max(1) as f32,
                    _ => 50.,
                };
                let t = (v / full).clamp(-1., 1.);
                if t.abs() < 0.04 {
                    return None;
                }
                (0.5 + 0.5 * t, 0.15 + 0.6 * t.abs())
            }
            Self::Noise { lo, hi } => ((v - lo as f32) / (hi - lo).max(1) as f32, 0.5),
            Self::Span { lo10, hi10 } => {
                let (lo, hi) = (lo10 as f32 / 10., hi10 as f32 / 10.);
                ((v - lo) / (hi - lo).max(1e-3), 0.5)
            }
            Self::Profile { lo_milli, hi_milli } => {
                let t = if hi_milli > lo_milli {
                    (v * 1000. - lo_milli as f32) / (hi_milli as f32 - lo_milli as f32)
                } else {
                    0.5
                };
                (t, 0.65)
            }
            Self::Rise { full } => {
                let t = (v / full.max(1) as f32).clamp(0., 1.).sqrt();
                if t < 0.2 {
                    return None;
                }
                (t, 0.15 + 0.6 * t)
            }
        };
        Some((t.clamp(0., 1.), alpha))
    }

    #[inline]
    pub fn color(self, t: f32, gradient: Gradient) -> [f32; 3] {
        gradient.rgb_or(t, || match self {
            Self::Aurora => ramp(
                &[
                    (0.0, [40.0, 230.0, 110.0]),
                    (0.5, [230.0, 240.0, 60.0]),
                    (1.0, [255.0, 60.0, 40.0]),
                ],
                t,
            ),
            Self::Absorption => ramp(
                &[
                    (0.0, [255.0, 235.0, 90.0]),
                    (0.5, [255.0, 140.0, 40.0]),
                    (1.0, [220.0, 30.0, 30.0]),
                ],
                t,
            ),
            Self::SoilMoisture => ramp(
                &[
                    (0.0, [150.0, 95.0, 40.0]),
                    (0.3, [225.0, 200.0, 90.0]),
                    (0.6, [70.0, 185.0, 95.0]),
                    (1.0, [30.0, 80.0, 220.0]),
                ],
                t,
            ),
            Self::Rise { .. } => ramp(
                &[
                    (0.0, [255.0, 240.0, 120.0]),
                    (0.5, [255.0, 150.0, 40.0]),
                    (1.0, [215.0, 25.0, 35.0]),
                ],
                t,
            ),
            Self::Anomaly | Self::Difference { .. } => {
                let end = if t < 0.5 {
                    [30., 70., 220.]
                } else {
                    [225., 35., 35.]
                };
                let m = (2. * t - 1.).abs().sqrt();
                [0, 1, 2].map(|i| 245. + (end[i] - 245.) * m)
            }
            _ => spectral(t),
        })
    }

    pub fn rgba_with_gradient(self, v: f32, gradient: Gradient) -> Option<([f32; 3], f32)> {
        self.transfer(v).map(|(t, a)| (self.color(t, gradient), a))
    }

    pub fn legend(self) -> &'static str {
        match self {
            Colormap::Aurora => "aurora probability: 3 % faint green to 60 %+ red",
            Colormap::Absorption => "highest affected frequency: 0 MHz clear to 35 MHz red",
            Colormap::Tec => "TEC: 0 blue to 80 TECU red",
            Colormap::Fof2 => "foF2: 2 MHz blue to 16 MHz red",
            Colormap::FoEs => "foEs: 1 MHz blue to 9 MHz red",
            Colormap::SoilMoisture => {
                "soil water: 0 brown (dry), 0.15 yellow, 0.3 green, 0.5 m³/m³ and above blue (wet)"
            }
            Colormap::Noise { .. } => "noise figure: low blue to high red",
            Colormap::Anomaly => {
                "foF2 anomaly: −50 % blue (depleted), 0 clear, +50 % red (enhanced)"
            }
            Colormap::Difference { .. } => "difference: blue below, clear at none, red above",
            Colormap::Span { .. } | Colormap::Profile { .. } => "low blue to high red",
            Colormap::Rise { .. } => "clear at none, yellow to red",
        }
    }
}

fn ramp(stops: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return [
                c0[0] + (c1[0] - c0[0]) * f,
                c0[1] + (c1[1] - c0[1]) * f,
                c0[2] + (c1[2] - c0[2]) * f,
            ];
        }
    }
    stops[stops.len() - 1].1
}

pub fn spectral(t: f32) -> [f32; 3] {
    ramp(
        &[
            (0.0, [30.0, 60.0, 200.0]),
            (0.25, [40.0, 190.0, 220.0]),
            (0.5, [60.0, 200.0, 80.0]),
            (0.75, [240.0, 220.0, 60.0]),
            (1.0, [230.0, 40.0, 40.0]),
        ],
        t,
    )
}

/// One ionosonde station's latest sounding.
#[derive(Clone, Debug)]
#[allow(dead_code)] // name, hmF2, time and source are kept for future readouts
pub struct Station {
    pub code: String,
    pub name: String,
    pub pos: LatLon,
    pub fof2_mhz: Option<f32>,
    pub muf3000_mhz: Option<f32>,
    pub hmf2_km: Option<f32>,
    pub confidence: f32,
    pub time: String,
    pub age_min: f64,
    pub source: String,
}

/// A time series: UNIX seconds (ascending) and values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub t: Vec<i64>,
    pub v: Vec<f32>,
}

impl Series {
    pub fn is_empty(&self) -> bool {
        self.t.is_empty()
    }

    pub fn push(&mut self, t: i64, v: f32) {
        self.t.push(t);
        self.v.push(v);
    }

    /// Sort by time and drop exact duplicate timestamps (keeping the last).
    pub fn normalize(&mut self) {
        let mut idx: Vec<usize> = (0..self.t.len()).collect();
        idx.sort_by_key(|&i| self.t[i]);
        let mut t = Vec::with_capacity(idx.len());
        let mut v = Vec::with_capacity(idx.len());
        for i in idx {
            if t.last() == Some(&self.t[i]) {
                *v.last_mut().unwrap() = self.v[i];
            } else {
                t.push(self.t[i]);
                v.push(self.v[i]);
            }
        }
        self.t = t;
        self.v = v;
    }

    pub fn last(&self) -> Option<(i64, f32)> {
        Some((*self.t.last()?, *self.v.last()?))
    }

    /// Latest sample at or before `t`.
    pub fn at(&self, t: i64) -> Option<(i64, f32)> {
        let n = self.t.partition_point(|&x| x <= t);
        if n == 0 {
            None
        } else {
            Some((self.t[n - 1], self.v[n - 1]))
        }
    }

    /// Samples with `t0 <= t <= t1`, as a slice range.
    pub fn range(&self, t0: i64, t1: i64) -> std::ops::Range<usize> {
        let a = self.t.partition_point(|&x| x < t0);
        let b = self.t.partition_point(|&x| x <= t1);
        a..b.max(a)
    }
}

/// Parse an SWPC time tag (`2026-12-12T22:25:00`, optionally with `Z`, a
/// fractional second or a space separator) to UNIX seconds.
pub fn parse_time_tag(s: &str) -> Option<i64> {
    let s = s.trim().trim_end_matches('Z');
    let s = s.split('.').next().unwrap_or(s);
    let s = s.replacen(' ', "T", 1);
    chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M"))
        .ok()
        .map(|d| d.and_utc().timestamp())
}

pub mod conditions;

/// Space-weather index histories (NOAA SWPC, GFZ and IRI).
#[derive(Clone, Debug, Default)]
pub struct Indices {
    pub published_at: i64,
    pub history: Arc<conditions::History>,
    pub ap: Series,
    pub sw_by: Series,
    /// Planetary Kp, 3-hourly, about a week.
    pub kp: Series,
    /// SWPC estimated planetary Kp, 1-minute, last few hours.
    pub kp_est: Series,
    /// GFZ Hp30 nowcast (half-hourly Kp-like index), about a month.
    pub hp30: Series,
    /// SWPC (SESC) daily sunspot number, 30 days, stamped at 12:00 UTC.
    pub ssn_swpc: Series,
    /// SILSO estimated international sunspot number, current month, 12:00 UTC.
    pub ssn_silso: Series,
    /// Kyoto Dst, hourly, nT, about a week.
    pub dst: Series,
    /// GOES 0.1–0.8 nm X-ray flux, W/m², 1-minute, three days.
    pub xray_long: Series,
    /// GOES 0.05–0.4 nm X-ray flux, W/m².
    pub xray_short: Series,
    /// GOES ≥10 MeV integral proton flux, pfu, 5-minute, three days.
    pub protons_10: Series,
    /// GOES ≥100 MeV integral proton flux, pfu.
    pub protons_100: Series,
    /// L1 solar wind speed, km/s, 1-minute, one day.
    pub sw_speed: Series,
    /// L1 proton density, cm⁻³.
    pub sw_density: Series,
    /// L1 IMF magnitude, nT.
    pub sw_bt: Series,
    /// L1 IMF Bz (GSM), nT.
    pub sw_bz: Series,
    /// Penticton 10.7 cm flux, sfu, daily noon value, about six weeks.
    pub f107: Series,
    /// 12-month smoothed sunspot number for the current month (SWPC predicted
    /// smoothed value, or the last observed smoothed value) and its source.
    pub r12: Option<(f32, String)>,
    /// 12-month smoothed sunspot number (SWPC predicted smoothed values),
    /// one point a day drawn between the monthly values, last 60 days.
    pub r12_series: Series,
    /// R5: 5-day running mean of the SWPC daily sunspot number, daily at
    /// 12:00 UTC, last 60 days.
    pub r5: Series,
    /// Problems with individual sources, for the status line.
    pub errors: Vec<String>,
}

impl Indices {
    pub fn is_empty(&self) -> bool {
        self.kp.is_empty()
            && self.dst.is_empty()
            && self.xray_long.is_empty()
            && self.protons_10.is_empty()
            && self.sw_speed.is_empty()
            && self.sw_bt.is_empty()
            && self.f107.is_empty()
    }
}

/// GloTEC gives TEC and NmF2 on the same grid; foF2 is derived from NmF2.
pub struct Glotec {
    pub tec: LatLonGrid,
    pub fof2: LatLonGrid,
    pub hmf2: LatLonGrid,
    /// Peak density, electrons per m³.
    pub nmf2: LatLonGrid,
    /// TEC less its 30-day median, TECU.
    pub anomaly: LatLonGrid,
    pub time: String,
    /// Unix time the map is valid at.
    pub valid: Option<i64>,
    /// The map of about an hour earlier, for the rates of change.
    pub prev: Option<Arc<Glotec>>,
}

/// The further maps made from a GloTEC file: its other fields, what
/// follows from them, and their change over the last hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GlotecLayer {
    NmF2,
    HmF2,
    FxF2,
    M3000,
    Muf3000,
    Fot3000,
    Slab,
    TecAnomaly,
    TecPercent,
    HmF2Gradient,
    TecRate,
    Fof2Rate,
    HmF2Rate,
    Muf3000Rate,
    SlabRate,
    TecAnomalyRate,
}

impl GlotecLayer {
    pub const ALL: [GlotecLayer; 16] = [
        GlotecLayer::NmF2,
        GlotecLayer::HmF2,
        GlotecLayer::FxF2,
        GlotecLayer::M3000,
        GlotecLayer::Muf3000,
        GlotecLayer::Fot3000,
        GlotecLayer::Slab,
        GlotecLayer::TecAnomaly,
        GlotecLayer::TecPercent,
        GlotecLayer::HmF2Gradient,
        GlotecLayer::TecRate,
        GlotecLayer::Fof2Rate,
        GlotecLayer::HmF2Rate,
        GlotecLayer::Muf3000Rate,
        GlotecLayer::SlabRate,
        GlotecLayer::TecAnomalyRate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GlotecLayer::NmF2 => "NmF2 (GloTEC)",
            GlotecLayer::HmF2 => "hmF2 (GloTEC)",
            GlotecLayer::FxF2 => "fxF2 from GloTEC",
            GlotecLayer::M3000 => "M(3000)F2 from GloTEC hmF2",
            GlotecLayer::Muf3000 => "MUF(3000) from GloTEC",
            GlotecLayer::Fot3000 => "FOT(3000) from GloTEC",
            GlotecLayer::Slab => "Slab thickness (GloTEC)",
            GlotecLayer::TecAnomaly => "TEC anomaly vs 30-day median (GloTEC)",
            GlotecLayer::TecPercent => "TEC deviation, percent (GloTEC)",
            GlotecLayer::HmF2Gradient => "hmF2 gradient magnitude (GloTEC)",
            GlotecLayer::TecRate => "TEC change rate (GloTEC)",
            GlotecLayer::Fof2Rate => "foF2 change rate (GloTEC)",
            GlotecLayer::HmF2Rate => "hmF2 rate (GloTEC)",
            GlotecLayer::Muf3000Rate => "MUF(3000) rate (GloTEC)",
            GlotecLayer::SlabRate => "Slab thickness rate (GloTEC)",
            GlotecLayer::TecAnomalyRate => "TEC anomaly rate (GloTEC)",
        }
    }

    /// Its name on the command line, after `glotec-`.
    pub fn key(self) -> &'static str {
        match self {
            GlotecLayer::NmF2 => "nmf2",
            GlotecLayer::HmF2 => "hmf2",
            GlotecLayer::FxF2 => "fxf2",
            GlotecLayer::M3000 => "m3000",
            GlotecLayer::Muf3000 => "muf3000",
            GlotecLayer::Fot3000 => "fot3000",
            GlotecLayer::Slab => "slab",
            GlotecLayer::TecAnomaly => "tec-anomaly",
            GlotecLayer::TecPercent => "tec-percent",
            GlotecLayer::HmF2Gradient => "hmf2-gradient",
            GlotecLayer::TecRate => "tec-rate",
            GlotecLayer::Fof2Rate => "fof2-rate",
            GlotecLayer::HmF2Rate => "hmf2-rate",
            GlotecLayer::Muf3000Rate => "muf3000-rate",
            GlotecLayer::SlabRate => "slab-rate",
            GlotecLayer::TecAnomalyRate => "tec-anomaly-rate",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            GlotecLayer::NmF2 => "Peak electron density of the F2 layer, as GloTEC gives it.",
            GlotecLayer::HmF2 => "Height of the F2 peak, as GloTEC gives it.",
            GlotecLayer::FxF2 => "Critical frequency of the extraordinary wave: fH/2 + √(foF2² + fH²/4), with the gyrofrequency fH from the World Magnetic Model at the height of the peak. About foF2 + fH/2.",
            GlotecLayer::M3000 => "The MUF factor for a 3000 km hop, from the peak height by Shimazaki's relation: 1490 ÷ (hmF2 + 176). The correction for the E layer below is left out, so by day it is a few percent high.",
            GlotecLayer::Muf3000 => "Highest frequency the F2 layer returns over a 3000 km hop: foF2 × M(3000)F2.",
            GlotecLayer::Fot3000 => "Optimum working frequency over a 3000 km hop: 0.85 × MUF(3000).",
            GlotecLayer::Slab => "TEC ÷ NmF2: how thick the ionosphere would be if it had its peak density throughout. TEC counts the topside and plasmasphere too.",
            GlotecLayer::TecAnomaly => "GloTEC's own anomaly field: TEC less its median of the last 30 days.",
            GlotecLayer::TecPercent => "The TEC anomaly as a percent of the 30-day median: 100 × anomaly ÷ (TEC − anomaly).",
            GlotecLayer::HmF2Gradient => "How steeply the peak height changes across the ground, in km of height per 100 km: where the layer is tilted and paths leave the great circle.",
            GlotecLayer::TecRate => "Change of TEC over the last hour.",
            GlotecLayer::Fof2Rate => "Change of foF2 over the last hour.",
            GlotecLayer::HmF2Rate => "Change of the peak height over the last hour: the layer rising or falling.",
            GlotecLayer::Muf3000Rate => "Change of MUF(3000) over the last hour: a band opening or closing.",
            GlotecLayer::SlabRate => "Change of the slab thickness over the last hour.",
            GlotecLayer::TecAnomalyRate => "Change of the TEC anomaly over the last hour: a disturbance growing or fading, with the daily cycle mostly taken out.",
        }
    }

    /// Whether it is made from GloTEC's anomaly field, which other models
    /// do not have.
    pub fn needs_anomaly(self) -> bool {
        matches!(
            self,
            GlotecLayer::TecAnomaly | GlotecLayer::TecPercent | GlotecLayer::TecAnomalyRate
        )
    }

    /// Whether it is the change between two maps.
    pub fn is_rate(self) -> bool {
        matches!(
            self,
            GlotecLayer::TecRate
                | GlotecLayer::Fof2Rate
                | GlotecLayer::HmF2Rate
                | GlotecLayer::Muf3000Rate
                | GlotecLayer::SlabRate
                | GlotecLayer::TecAnomalyRate
        )
    }

    pub fn unit(self) -> &'static str {
        match self {
            GlotecLayer::NmF2 => "×10¹¹ el/m³",
            GlotecLayer::HmF2 | GlotecLayer::Slab => "km",
            GlotecLayer::FxF2 | GlotecLayer::Muf3000 | GlotecLayer::Fot3000 => "MHz",
            GlotecLayer::M3000 => "",
            GlotecLayer::TecAnomaly => "TECU",
            GlotecLayer::TecPercent => "%",
            GlotecLayer::HmF2Gradient => "km per 100 km",
            GlotecLayer::TecRate | GlotecLayer::TecAnomalyRate => "TECU/h",
            GlotecLayer::Fof2Rate | GlotecLayer::Muf3000Rate => "MHz/h",
            GlotecLayer::HmF2Rate | GlotecLayer::SlabRate => "km/h",
        }
    }

    pub fn colormap(self) -> Colormap {
        let span = |lo: f32, hi: f32| Colormap::Span {
            lo10: (lo * 10.0) as i16,
            hi10: (hi * 10.0) as i16,
        };
        match self {
            GlotecLayer::NmF2 => span(0.0, 30.0),
            GlotecLayer::HmF2 => span(200.0, 450.0),
            GlotecLayer::FxF2 => span(2.0, 16.0),
            GlotecLayer::M3000 => span(2.2, 4.0),
            GlotecLayer::Muf3000 => span(5.0, 45.0),
            GlotecLayer::Fot3000 => span(4.0, 38.0),
            GlotecLayer::Slab => span(100.0, 600.0),
            GlotecLayer::HmF2Gradient => span(0.0, 8.0),
            GlotecLayer::TecAnomaly => Colormap::Difference { full: 20 },
            GlotecLayer::TecPercent => Colormap::Difference { full: 50 },
            GlotecLayer::TecRate => Colormap::Difference { full: 10 },
            GlotecLayer::Fof2Rate => Colormap::Difference { full: 2 },
            GlotecLayer::HmF2Rate => Colormap::Difference { full: 80 },
            GlotecLayer::Muf3000Rate => Colormap::Difference { full: 6 },
            GlotecLayer::SlabRate => Colormap::Difference { full: 100 },
            GlotecLayer::TecAnomalyRate => Colormap::Difference { full: 5 },
        }
    }

    /// The colour scale in words.
    pub fn legend(self) -> String {
        let u = self.unit();
        match self.colormap() {
            Colormap::Span { lo10, hi10 } => format!(
                "{} blue to {} {u} red",
                lo10 as f32 / 10.0,
                hi10 as f32 / 10.0
            ),
            Colormap::Difference { full } => {
                format!("−{full} {u} blue, 0 clear, +{full} {u} red")
            }
            other => other.legend().to_owned(),
        }
    }

    /// The map, from `g` (and for a rate the map before it). `fh` gives
    /// the gyrofrequency, MHz, at a latitude, longitude and height in km.
    pub fn grid(self, g: &Glotec, fh: &dyn Fn(f64, f64, f64) -> f64) -> Option<LatLonGrid> {
        if self.is_rate() {
            let p = g.prev.as_deref()?;
            let hours = (g.valid? - p.valid?) as f32 / 3600.0;
            let same = p.tec.nlat == g.tec.nlat && p.tec.nlon == g.tec.nlon;
            if hours <= 0.0 || !same {
                return None;
            }
            let of = match self {
                GlotecLayer::TecRate => |g: &Glotec, i: usize| g.tec.values[i],
                GlotecLayer::Fof2Rate => |g: &Glotec, i: usize| g.fof2.values[i],
                GlotecLayer::HmF2Rate => |g: &Glotec, i: usize| g.hmf2.values[i],
                GlotecLayer::Muf3000Rate => |g: &Glotec, i: usize| g.muf3000(i),
                GlotecLayer::SlabRate => |g: &Glotec, i: usize| g.slab_km(i),
                _ => |g: &Glotec, i: usize| g.anomaly.values[i],
            };
            let values = (0..g.tec.values.len())
                .map(|i| (of(g, i) - of(p, i)) / hours)
                .collect();
            return Some(g.tec.with(values));
        }
        let t = &g.tec;
        let values: Vec<f32> = match self {
            GlotecLayer::HmF2Gradient => {
                let h = &g.hmf2;
                let at = |y: usize, x: usize| h.values[y * h.nlon + x % h.nlon];
                (0..h.nlat * h.nlon)
                    .map(|i| {
                        let (y, x) = (i / h.nlon, i % h.nlon);
                        if y == 0 || y + 1 >= h.nlat {
                            return f32::NAN;
                        }
                        let lat = h.lat0 + h.dlat * y as f64;
                        let km_lat = 111.19 * h.dlat;
                        let km_lon = 111.19 * h.dlon * lat.to_radians().cos().max(0.05);
                        let dy = (at(y + 1, x) - at(y - 1, x)) as f64 / (2.0 * km_lat);
                        let dx = (at(y, x + 1) - at(y, x + h.nlon - 1)) as f64 / (2.0 * km_lon);
                        (dx.hypot(dy) * 100.0) as f32
                    })
                    .collect()
            }
            _ => (0..t.values.len())
                .map(|i| match self {
                    GlotecLayer::NmF2 => g.nmf2.values[i] / 1e11,
                    GlotecLayer::HmF2 => g.hmf2.values[i],
                    GlotecLayer::FxF2 => {
                        let (y, x) = (i / t.nlon, i % t.nlon);
                        let (fo, h) = (g.fof2.values[i] as f64, g.hmf2.values[i] as f64);
                        if !fo.is_finite() {
                            return f32::NAN;
                        }
                        let h = if h.is_finite() { h } else { 300.0 };
                        let f = fh(t.lat0 + t.dlat * y as f64, t.lon0 + t.dlon * x as f64, h);
                        (f / 2.0 + (fo * fo + f * f / 4.0).sqrt()) as f32
                    }
                    GlotecLayer::M3000 => g.m3000(i),
                    GlotecLayer::Muf3000 => g.muf3000(i),
                    GlotecLayer::Fot3000 => 0.85 * g.muf3000(i),
                    GlotecLayer::Slab => g.slab_km(i),
                    GlotecLayer::TecAnomaly => g.anomaly.values[i],
                    _ => {
                        let (tec, a) = (g.tec.values[i], g.anomaly.values[i]);
                        if tec - a > 0.5 {
                            100.0 * a / (tec - a)
                        } else {
                            f32::NAN
                        }
                    }
                })
                .collect(),
        };
        Some(t.with(values))
    }
}

/// The E and F1 maps reduced from WAM-IPE's density profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ProfileLayer {
    FoE,
    HmE,
    FoF1,
    HmF1,
    YmF2,
}

impl ProfileLayer {
    pub const ALL: [ProfileLayer; 5] = [
        ProfileLayer::FoE,
        ProfileLayer::HmE,
        ProfileLayer::FoF1,
        ProfileLayer::HmF1,
        ProfileLayer::YmF2,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ProfileLayer::FoE => "foE from WAM-IPE profiles",
            ProfileLayer::HmE => "hmE from WAM-IPE profiles",
            ProfileLayer::FoF1 => "foF1 from WAM-IPE profiles",
            ProfileLayer::HmF1 => "hmF1 from WAM-IPE profiles",
            ProfileLayer::YmF2 => "F2 bottomside semi-thickness from WAM-IPE profiles",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ProfileLayer::FoE => "foe",
            ProfileLayer::HmE => "hme",
            ProfileLayer::FoF1 => "fof1",
            ProfileLayer::HmF1 => "hmf1",
            ProfileLayer::YmF2 => "ymf2",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            ProfileLayer::FoE => "Critical frequency of the E layer: the peak between 95 and 150 km of the electron density profile summed from WAM-IPE's ion densities.",
            ProfileLayer::HmE => "Height of the E-layer peak in WAM-IPE's density profile.",
            ProfileLayer::FoF1 => "Critical frequency of the F1 ledge in WAM-IPE's density profile; clear where the profile has no ledge (at night, mostly).",
            ProfileLayer::HmF1 => "Height of the F1 ledge in WAM-IPE's density profile; clear where there is none.",
            ProfileLayer::YmF2 => "How thick the F2 layer is below its peak: the semi-thickness of the parabola through the peak of WAM-IPE's density profile and the height below it where the density is half the peak's. Clear where the peak is above 489 km, the highest level read.",
        }
    }

    pub fn colormap(self) -> Colormap {
        let (lo10, hi10) = match self {
            ProfileLayer::FoE => (0, 50),
            ProfileLayer::HmE => (950, 1300),
            ProfileLayer::FoF1 => (20, 70),
            ProfileLayer::HmF1 => (1400, 2400),
            ProfileLayer::YmF2 => (300, 2200),
        };
        Colormap::Span { lo10, hi10 }
    }

    pub fn legend(self) -> String {
        let (lo, hi, u) = match self {
            ProfileLayer::FoE => (0, 5, "MHz"),
            ProfileLayer::HmE => (95, 130, "km"),
            ProfileLayer::FoF1 => (2, 7, "MHz"),
            ProfileLayer::HmF1 => (140, 240, "km"),
            ProfileLayer::YmF2 => (30, 220, "km"),
        };
        format!("{lo} blue to {hi} {u} red")
    }
}

impl Glotec {
    /// Maps of another model in GloTEC's form, so that the same further
    /// maps can be made from them. There is no anomaly.
    pub fn from_parts(
        tec: &LatLonGrid,
        fof2: &LatLonGrid,
        hmf2: &LatLonGrid,
        valid: Option<i64>,
        prev: Option<Arc<Glotec>>,
    ) -> Option<Glotec> {
        let n = tec.values.len();
        if fof2.values.len() != n || hmf2.values.len() != n || tec.nlon != fof2.nlon {
            return None;
        }
        Some(Glotec {
            tec: tec.with(tec.values.clone()),
            fof2: fof2.with(fof2.values.clone()),
            hmf2: hmf2.with(hmf2.values.clone()),
            nmf2: fof2.with(fof2.values.iter().map(|f| (f * 1e6 / 8.98).powi(2)).collect()),
            anomaly: tec.with(vec![f32::NAN; n]),
            time: String::new(),
            valid,
            prev,
        })
    }

    /// M(3000)F2 at a grid point, by Shimazaki's relation.
    fn m3000(&self, i: usize) -> f32 {
        1490.0 / (self.hmf2.values[i] + 176.0)
    }

    fn muf3000(&self, i: usize) -> f32 {
        self.fof2.values[i] * self.m3000(i)
    }

    /// TEC ÷ NmF2, km; NaN where there is next to no layer.
    fn slab_km(&self, i: usize) -> f32 {
        let n = self.nmf2.values[i];
        if n > 1e9 {
            self.tec.values[i] * 1e16 / n / 1000.0
        } else {
            f32::NAN
        }
    }
}


pub struct OvationGrid {
    pub grid: LatLonGrid,
    /// Forecast validity differs from the upstream solar wind observation.
    pub valid: Option<i64>,
    pub observed: String,
}

pub struct DrapGrid {
    pub grid: LatLonGrid,
    pub valid: String,
    pub xray_message: String,
}

/// Shared state of one polled product.
pub struct FeedState<T> {
    pub data: Option<Arc<T>>,
    pub fetched_at: Option<Instant>,
    pub error: Option<String>,
    pub fetching: bool,
    /// Fetches that have failed in a row.
    pub failures: u32,
}

impl<T> Default for FeedState<T> {
    fn default() -> Self {
        Self {
            data: None,
            fetched_at: None,
            error: None,
            fetching: false,
            failures: 0,
        }
    }
}

/// How soon a feed tries again after an error.
const RETRY_AFTER_ERROR: Duration = Duration::from_secs(60);

pub struct Feed<T> {
    pub name: &'static str,
    pub interval: Duration,
    state: Mutex<FeedState<T>>,
    enabled: AtomicBool,
    generation: AtomicU64,
    kick: AtomicBool,
}

impl<T: Send + Sync + 'static> Feed<T> {
    fn new(name: &'static str, interval: Duration) -> Arc<Self> {
        Arc::new(Self {
            name,
            interval,
            state: Mutex::new(FeedState::default()),
            enabled: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            kick: AtomicBool::new(false),
        })
    }

    /// Enable or disable polling. Enabling fetches promptly if the data is stale.
    pub fn set_enabled(&self, on: bool) {
        if on && !self.enabled.load(Ordering::Relaxed) {
            self.kick.store(true, Ordering::Relaxed);
        }
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// Fetch again as soon as possible when the last attempt failed or nothing
    /// has been fetched yet (a layer was just turned on).
    pub fn retry(&self) {
        let s = self.state.lock().unwrap();
        if !s.fetching && (s.error.is_some() || s.data.is_none()) {
            self.kick.store(true, Ordering::Relaxed);
        }
    }

    pub fn data(&self) -> Option<Arc<T>> {
        self.state.lock().unwrap().data.clone()
    }

    /// (age of data, last error, fetch queued or running)
    pub fn status(&self) -> (Option<Duration>, Option<String>, bool) {
        let s = self.state.lock().unwrap();
        (
            s.fetched_at.map(|t| t.elapsed()),
            s.error.clone(),
            s.fetching,
        )
    }

    fn spawn(
        self: &Arc<Self>,
        mut fetch: impl FnMut() -> Result<T, String> + Send + 'static,
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) {
        let feed = Arc::clone(self);
        std::thread::Builder::new()
            .name(format!("feed-{}", self.name))
            .spawn(move || loop {
                let due = {
                    let s = feed.state.lock().unwrap();
                    // A failed fetch is tried again after a minute, then after
                    // two, four and so on up to the feed's own interval: a
                    // source that is down is not asked every minute.
                    let wait = if s.error.is_some() {
                        feed.interval
                            .min(RETRY_AFTER_ERROR * (1 << s.failures.saturating_sub(1).min(8)))
                    } else {
                        feed.interval
                    };
                    feed.enabled.load(Ordering::Relaxed)
                        && (feed.kick.swap(false, Ordering::Relaxed)
                            || s.fetched_at.is_none_or(|t| t.elapsed() >= wait))
                };
                if due {
                    feed.state.lock().unwrap().fetching = true;
                    on_change();
                    let action = if feed.data().is_some() { "Refresh" } else { "Load" };
                    let result = crate::priority::run(format!("{action} · {}", feed.name), &mut fetch);
                    {
                        let mut s = feed.state.lock().unwrap();
                        s.fetching = false;
                        s.fetched_at = Some(Instant::now());
                        match result {
                            Ok(v) => {
                                s.data = Some(Arc::new(v));
                                s.error = None;
                                s.failures = 0;
                            }
                            Err(e) => {
                                log::warn!("feed {}: {e}", feed.name);
                                s.error = Some(e);
                                s.failures += 1;
                            }
                        }
                    }
                    feed.generation.fetch_add(1, Ordering::Relaxed);
                    on_change();
                }
                std::thread::sleep(Duration::from_millis(500));
            })
            .expect("spawn feed thread");
    }
}

/// All feeds, each on its own polling thread.
pub struct Feeds {
    pub ovation: Arc<Feed<OvationGrid>>,
    pub drap: Arc<Feed<DrapGrid>>,
    pub glotec: Arc<Feed<Glotec>>,
    pub stations: Arc<Feed<Vec<Station>>>,
    pub indices: Arc<Feed<Indices>>,
    /// IONEX global ionosphere maps (UPC rapid GIM by default).
    pub gim: Arc<Feed<crate::ionex::IonexMaps>>,
    /// One WAM-IPE poll for ipe05 grids and matching ipe10 density profiles.
    pub wamipe: Arc<Feed<crate::wamipe::WamIpe>>,
    /// SWPC's WAM-IPE TEC and MUF anomaly maps, read from its picture.
    pub wam_anomaly: Arc<Feed<crate::swpcanom::WamAnomaly>>,
    /// Top-layer soil moisture of the ECMWF deterministic forecast.
    pub soil_moisture: Arc<Feed<crate::ecmwf::SoilMoisture>>,
    /// SWPC Geospace ground magnetic disturbance, read from its picture.
    pub geospace: Arc<Feed<crate::geomag::MagMap>>,
    /// SWPC's SECS-based geoelectric field maps: layered earth, and 3-D.
    pub efield_1d: Arc<Feed<crate::geomag::MagMap>>,
    pub efield_3d: Arc<Feed<crate::geomag::MagMap>>,
}

impl Feeds {
    pub fn magnetic(&self, k: crate::geomag::MagLayer) -> &Arc<Feed<crate::geomag::MagMap>> {
        match k {
            crate::geomag::MagLayer::GeospaceDb => &self.geospace,
            crate::geomag::MagLayer::Efield1d => &self.efield_1d,
            crate::geomag::MagLayer::Efield3d => &self.efield_3d,
        }
    }
}

/// Default IONEX source: UPC-IonSAT rapid 15-minute GIM, one to two days behind real time.
pub const GIM_URL: &str = "https://chapman.upc.es/tomion/rapid/uqrg.latest.Z";

impl Feeds {
    pub fn start(on_change: impl Fn() + Send + Sync + 'static) -> Self {
        let on_change: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);
        // Each feed is asked about as often as its source has something
        // new, not more.
        // OVATION: a new nowcast about every 5 minutes.
        let ovation = Feed::new("OVATION aurora", Duration::from_secs(5 * 60));
        // D-RAP: recomputed every minute; 5 minutes follows a flare well.
        let drap = Feed::new("D-RAP", Duration::from_secs(5 * 60));
        // GloTEC: a map every 10 minutes.
        let glotec = Feed::new("GloTEC", Duration::from_secs(10 * 60));
        // KC2G gathers the ionosondes every 15 minutes.
        let stations = Feed::new("KC2G ionosondes", Duration::from_secs(15 * 60));
        // Solar wind, X-rays and Kp move within minutes.
        let indices = Feed::new("Space-weather indices", Duration::from_secs(5 * 60));
        // The rapid GIM file is a day's maps, replaced a few times a day.
        let gim = Feed::new("IONEX GIM", Duration::from_secs(3 * 60 * 60));
        // WAM-IPE: 5-minute output, published in batches.
        let wamipe = Feed::new("WAM-IPE", Duration::from_secs(10 * 60));
        gim.spawn(|| crate::ionex::fetch(GIM_URL), Arc::clone(&on_change));
        // Publish the nowcast as soon as it is ready, without waiting for
        // every hourly forecast. Only the final result resets the poll timer.
        let mut cache = crate::wamipe::Cache::default();
        let current = Arc::clone(&wamipe);
        let repaint = Arc::clone(&on_change);
        wamipe.spawn(
            move || {
                let interrupted = crate::priority::interrupted_since_now();
                cache.fetch(|snapshot| {
                    if interrupted() {
                        return;
                    }
                    {
                        let mut state = current.state.lock().unwrap();
                        state.data = Some(Arc::new(snapshot.clone()));
                        state.fetched_at = Some(Instant::now());
                        state.error = None;
                    }
                    current.generation.fetch_add(1, Ordering::Relaxed);
                    repaint();
                })
            },
            Arc::clone(&on_change),
        );
        let wam_anomaly = Feed::new("WAM-IPE anomaly", Duration::from_secs(10 * 60));
        wam_anomaly.spawn(crate::swpcanom::fetch, Arc::clone(&on_change));
        // A new ECMWF run every six hours, and soil moisture moves slowly.
        let soil_moisture = Feed::new("ECMWF soil moisture", Duration::from_secs(6 * 60 * 60));
        let sm_cache = crate::ecmwf::Cache::default();
        soil_moisture.spawn(move || crate::ecmwf::fetch(&sm_cache), Arc::clone(&on_change));
        // Both are one-minute products; five minutes follows a substorm.
        let geospace = Feed::new("Geospace ΔB", Duration::from_secs(5 * 60));
        geospace.spawn(crate::geomag::fetch_geospace, Arc::clone(&on_change));
        let efield_1d = Feed::new("SECS geoelectric 1-D", Duration::from_secs(5 * 60));
        efield_1d.spawn(
            || crate::geomag::fetch_efield(crate::geomag::Efield::OneD),
            Arc::clone(&on_change),
        );
        let efield_3d = Feed::new("SECS geoelectric 3-D", Duration::from_secs(5 * 60));
        efield_3d.spawn(
            || crate::geomag::fetch_efield(crate::geomag::Efield::ThreeD),
            Arc::clone(&on_change),
        );
        ovation.spawn(fetch_ovation, Arc::clone(&on_change));
        drap.spawn(fetch_drap, Arc::clone(&on_change));
        glotec.spawn(fetch_glotec, Arc::clone(&on_change));
        stations.spawn(fetch_stations, Arc::clone(&on_change));
        let mut history = conditions::Cache::default();
        indices.spawn(move || fetch_indices(&mut history), on_change);
        Self {
            ovation,
            drap,
            glotec,
            stations,
            indices,
            gim,
            wamipe,
            wam_anomaly,
            soil_moisture,
            geospace,
            efield_1d,
            efield_3d,
        }
    }
}

// ---------------------------------------------------------------- fetching

fn agent(timeout: Duration) -> Result<Arc<ureq::Agent>, String> {
    crate::priority::http(ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(USER_AGENT)
        .build()
        .into())
}

// Drop the response at a chunk boundary when a raytrace interrupts a
// download. The outer feed worker retries without publishing partial data.
pub(crate) fn response_bytes(resp: &mut ureq::http::Response<ureq::Body>, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let input = resp.body_mut().with_config().limit(limit).reader();
    let mut out = Vec::new();
    crate::priority::Interruptible(input).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

pub(crate) fn get_text(url: &str, limit: u64) -> Result<String, String> {
    get_text_timeout(url, limit, Duration::from_secs(60))
}

/// Text download with its own overall timeout (directory listings should fail fast).
pub(crate) fn get_text_timeout(url: &str, limit: u64, timeout: Duration) -> Result<String, String> {
    if crate::priority::active() { return Err("Download interrupted.".into()); }
    crate::job_log::download(url, || {
        let client = agent(timeout)?;
        let mut resp = client
            .get(url)
            .call()
            .map_err(|e| format!("{url}: {e}"))?;
        let bytes = response_bytes(&mut resp, limit).map_err(|e| format!("{url}: {e}"))?;
        String::from_utf8(bytes).map_err(|e| format!("{url}: {e}"))
    })
}

/// Download byte ranges of one file in a single request. One range returns
/// its bytes; several come back as `multipart/byteranges` and are split here.
/// Also returns the file's total length from `Content-Range`.
pub(crate) fn get_ranges(
    url: &str,
    ranges: &[(u64, u64)],
    limit: u64,
) -> Result<(Vec<Vec<u8>>, Option<u64>), String> {
    if ranges.is_empty() {
        return Ok((Vec::new(), None));
    }
    if crate::priority::active() { return Err("Download interrupted.".into()); }
    crate::job_log::download(url, || {
        let spec: Vec<String> = ranges.iter().map(|(a, b)| format!("{a}-{b}")).collect();
        let client = agent(Duration::from_secs(120))?;
        let mut resp = client
            .get(url)
            .header("Range", format!("bytes={}", spec.join(",")))
            .call()
            .map_err(|e| format!("{url}: {e}"))?;
        if resp.status().as_u16() != 206 {
            return Err(format!(
                "{url}: server ignored the byte range (HTTP {})",
                resp.status().as_u16()
            ));
        }
        let header = |name: &str| {
            resp.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let ctype = header("content-type").unwrap_or_default();
        let crange = header("content-range");
        let body = response_bytes(&mut resp, limit).map_err(|e| format!("{url}: {e}"))?;
        if let Some(b) = ctype.split("boundary=").nth(1) {
            let boundary = b.trim().trim_matches('"').to_owned();
            let (parts, total) = split_byteranges(&body, &boundary)?;
            if parts.len() != ranges.len() {
                return Err(format!(
                    "{url}: asked for {} byte ranges, got {}",
                    ranges.len(),
                    parts.len()
                ));
            }
            Ok((parts, total))
        } else {
            Ok((vec![body], crange.as_deref().and_then(content_range_total)))
        }
    })
}

/// Total file length from a `bytes a-b/total` header value.
fn content_range_total(v: &str) -> Option<u64> {
    v.rsplit('/').next()?.trim().parse().ok()
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Split a `multipart/byteranges` body into its parts, in order.
pub(crate) fn split_byteranges(
    body: &[u8],
    boundary: &str,
) -> Result<(Vec<Vec<u8>>, Option<u64>), String> {
    let delim = format!("--{boundary}").into_bytes();
    let mut parts = Vec::new();
    let mut total = None;
    let mut pos = 0;
    while let Some(i) = find_bytes(&body[pos..], &delim) {
        let mut p = pos + i + delim.len();
        if body[p..].starts_with(b"--") {
            break; // closing delimiter
        }
        let Some(h_end) = find_bytes(&body[p..], b"\r\n\r\n") else {
            return Err("byteranges part without headers".into());
        };
        let headers = String::from_utf8_lossy(&body[p..p + h_end]).into_owned();
        let mut len = None;
        for line in headers.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-range") {
                    let v = v.trim();
                    total = total.or_else(|| content_range_total(v));
                    let span = v.strip_prefix("bytes ").and_then(|s| s.split('/').next());
                    if let Some((a, b)) = span.and_then(|s| s.split_once('-')) {
                        if let (Ok(a), Ok(b)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
                            len = Some((b + 1 - a) as usize);
                        }
                    }
                }
            }
        }
        p += h_end + 4;
        let Some(n) = len else {
            return Err("byteranges part without Content-Range".into());
        };
        if p + n > body.len() {
            return Err("byteranges part is truncated".into());
        }
        parts.push(body[p..p + n].to_vec());
        pos = p + n;
    }
    Ok((parts, total))
}

/// Raw download with a size limit (compressed products are decoded by the caller).
pub fn get_bytes(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    if crate::priority::active() { return Err("Download interrupted.".into()); }
    crate::job_log::download(url, || {
        let client = agent(Duration::from_secs(120))?;
        let mut resp = client
            .get(url)
            .call()
            .map_err(|e| format!("{url}: {e}"))?;
        response_bytes(&mut resp, limit).map_err(|e| format!("{url}: {e}"))
    })
}

fn get_json(url: &str, limit: u64) -> Result<Value, String> {
    let text = get_text(url, limit)?;
    serde_json::from_str(&text).map_err(|e| format!("{url}: invalid JSON: {e}"))
}

fn fetch_ovation() -> Result<OvationGrid, String> {
    let v = get_json(
        "https://services.swpc.noaa.gov/json/ovation_aurora_latest.json",
        8 << 20,
    )?;
    parse_ovation(&v)
}

fn parse_ovation(v: &Value) -> Result<OvationGrid, String> {
    let coords = v["coordinates"]
        .as_array()
        .ok_or("OVATION: no coordinates")?;
    let (nlon, nlat) = (360usize, 181usize);
    let mut values = vec![f32::NAN; nlon * nlat];
    for c in coords {
        let a = c.as_array().ok_or("OVATION: bad triple")?;
        if a.len() < 3 {
            continue;
        }
        let lon = a[0].as_f64().unwrap_or(f64::NAN);
        let lat = a[1].as_f64().unwrap_or(f64::NAN);
        let p = a[2].as_f64().unwrap_or(f64::NAN);
        if !(lon.is_finite() && lat.is_finite()) {
            continue;
        }
        let x = (lon.rem_euclid(360.0).round() as usize) % nlon;
        let y = ((lat + 90.0).round() as i64).clamp(0, nlat as i64 - 1) as usize;
        values[y * nlon + x] = p as f32;
    }
    Ok(OvationGrid {
        grid: LatLonGrid {
            nlat,
            nlon,
            lat0: -90.0,
            dlat: 1.0,
            lon0: 0.0,
            dlon: 1.0,
            values,
        },
        valid: v["Forecast Time"].as_str().and_then(parse_time_tag),
        observed: v["Observation Time"].as_str().unwrap_or("").to_owned(),
    })
}

/// Parse the D-RAP tabular product.
pub fn parse_drap(text: &str) -> Result<DrapGrid, String> {
    let mut valid = String::new();
    let mut xray_message = String::new();
    let mut lons: Vec<f64> = Vec::new();
    let mut rows: Vec<(f64, Vec<f32>)> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('#') {
            let rest = rest.trim();
            if let Some(v) = rest.strip_prefix("Product Valid At :") {
                valid = v.trim().to_owned();
            } else if let Some(v) = rest.strip_prefix("X-RAY Message :") {
                xray_message = v.trim().to_owned();
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.chars().all(|c| c == '-') {
            continue;
        }
        if let Some((lat, vals)) = line.split_once('|') {
            let lat: f64 = lat.trim().parse().map_err(|_| "D-RAP: bad latitude")?;
            let vals: Vec<f32> = vals
                .split_whitespace()
                .map(|s| s.parse().unwrap_or(f32::NAN))
                .collect();
            rows.push((lat, vals));
        } else if lons.is_empty() {
            lons = line
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
        }
    }
    if lons.len() < 2 || rows.len() < 2 {
        return Err("D-RAP: grid not found".into());
    }
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let nlon = lons.len();
    let dlon = lons[1] - lons[0];
    let dlat = rows[1].0 - rows[0].0;
    let mut values = Vec::with_capacity(nlon * rows.len());
    for (_, r) in &rows {
        if r.len() != nlon {
            return Err("D-RAP: ragged row".into());
        }
        values.extend_from_slice(r);
    }
    Ok(DrapGrid {
        grid: LatLonGrid {
            nlat: rows.len(),
            nlon,
            lat0: rows[0].0,
            dlat,
            lon0: lons[0],
            dlon,
            values,
        },
        valid,
        xray_message,
    })
}

fn fetch_drap() -> Result<DrapGrid, String> {
    parse_drap(&get_text(
        "https://services.swpc.noaa.gov/text/drap_global_frequencies.txt",
        2 << 20,
    )?)
}

/// The newest GloTEC map, with the one of about an hour before it.
fn fetch_glotec() -> Result<Glotec, String> {
    // The earlier map does not change: it is fetched once.
    static EARLIER: Mutex<Option<(String, Arc<Glotec>)>> = Mutex::new(None);
    let index = get_json(
        "https://services.swpc.noaa.gov/products/glotec/geojson_2d_urt.json",
        4 << 20,
    )?;
    let entries: Vec<(&str, &str, Option<i64>)> = index
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let (url, time) = (e["url"].as_str()?, e["time_tag"].as_str()?);
                    let t = chrono::DateTime::parse_from_rfc3339(time).ok().map(|t| t.timestamp());
                    Some((url, time, t))
                })
                .collect()
        })
        .unwrap_or_default();
    let &(url, time, valid) = entries.last().ok_or("GloTEC: empty index")?;
    let mut now = fetch_glotec_file(url, time, valid)?;
    // The latest map at least an hour older, if it is within three.
    let earlier = valid.and_then(|v| {
        entries
            .iter()
            .rev()
            .find(|e| e.2.is_some_and(|t| t <= v - 3600 && t >= v - 3 * 3600))
    });
    if let Some(&(url, time, t)) = earlier {
        let mut kept = EARLIER.lock().unwrap();
        if kept.as_ref().is_none_or(|k| k.0 != time) {
            match fetch_glotec_file(url, time, t) {
                Ok(g) => *kept = Some((time.to_owned(), Arc::new(g))),
                Err(e) => {
                    log::warn!("GloTEC: the earlier map: {e}");
                    *kept = None;
                }
            }
        }
        now.prev = kept.as_ref().map(|k| Arc::clone(&k.1));
    }
    Ok(now)
}

fn fetch_glotec_file(url: &str, time: &str, valid: Option<i64>) -> Result<Glotec, String> {
    let time = time.to_owned();
    let v = get_json(&format!("https://services.swpc.noaa.gov{url}"), 16 << 20)?;
    let feats = v["features"].as_array().ok_or("GloTEC: no features")?;
    let mut pts: Vec<(f64, f64, [f32; 5])> = Vec::with_capacity(feats.len());
    for f in feats {
        let c = &f["geometry"]["coordinates"];
        let (Some(lon), Some(lat)) = (c[0].as_f64(), c[1].as_f64()) else {
            continue;
        };
        let tec = f["properties"]["tec"].as_f64().unwrap_or(f64::NAN) as f32;
        let nmf2 = f["properties"]["NmF2"].as_f64().unwrap_or(f64::NAN);
        // foF2 [MHz] = 8.98 * sqrt(Ne [m^-3]) / 1e6
        let fof2 = (8.98 * nmf2.max(0.0).sqrt() / 1e6) as f32;
        let hmf2 = f["properties"]["hmF2"].as_f64().unwrap_or(f64::NAN) as f32;
        let anomaly = f["properties"]["anomaly"].as_f64().unwrap_or(f64::NAN) as f32;
        pts.push((lon, lat, [tec, fof2, hmf2, nmf2 as f32, anomaly]));
    }
    let mut lons: Vec<f64> = pts.iter().map(|p| p.0).collect();
    let mut lats: Vec<f64> = pts.iter().map(|p| p.1).collect();
    lons.sort_by(|a, b| a.partial_cmp(b).unwrap());
    lons.dedup();
    lats.sort_by(|a, b| a.partial_cmp(b).unwrap());
    lats.dedup();
    if lons.len() < 2 || lats.len() < 2 {
        return Err("GloTEC: degenerate grid".into());
    }
    let (nlon, nlat) = (lons.len(), lats.len());
    let (dlon, dlat) = (lons[1] - lons[0], lats[1] - lats[0]);
    let mut fields: [Vec<f32>; 5] = std::array::from_fn(|_| vec![f32::NAN; nlon * nlat]);
    for (lon, lat, v) in pts {
        let x = ((lon - lons[0]) / dlon).round() as usize;
        let y = ((lat - lats[0]) / dlat).round() as usize;
        if x < nlon && y < nlat {
            for (f, v) in fields.iter_mut().zip(v) {
                f[y * nlon + x] = v;
            }
        }
    }
    let mk = |values| LatLonGrid {
        nlat,
        nlon,
        lat0: lats[0],
        dlat,
        lon0: lons[0],
        dlon,
        values,
    };
    let [tec, fof2, hmf2, nmf2, anomaly] = fields.map(mk);
    Ok(Glotec {
        tec,
        fof2,
        hmf2,
        nmf2,
        anomaly,
        time,
        valid,
        prev: None,
    })
}

fn fetch_stations() -> Result<Vec<Station>, String> {
    let v = get_json("https://prop.kc2g.com/api/stations.json", 4 << 20)?;
    let arr = v.as_array().ok_or("KC2G: not an array")?;
    let now = chrono::Utc::now().naive_utc();
    let mut out = Vec::new();
    for r in arr {
        let st = &r["station"];
        let lat: f64 = match st["latitude"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| st["latitude"].as_f64())
        {
            Some(v) => v,
            None => continue,
        };
        let lon: f64 = match st["longitude"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| st["longitude"].as_f64())
        {
            Some(v) => v,
            None => continue,
        };
        let time = r["time"].as_str().unwrap_or("").to_owned();
        let age_min = chrono::NaiveDateTime::parse_from_str(&time, "%Y-%m-%dT%H:%M:%S")
            .map(|t| (now - t).num_seconds() as f64 / 60.0)
            .unwrap_or(f64::INFINITY);
        let num = |k: &str| {
            r[k].as_f64()
                .or_else(|| r[k].as_str().and_then(|s| s.parse().ok()))
                .map(|x| x as f32)
        };
        out.push(Station {
            code: st["code"].as_str().unwrap_or("?").to_owned(),
            name: st["name"].as_str().unwrap_or("").to_owned(),
            pos: LatLon::new(lat, normalize_lon(lon)),
            fof2_mhz: num("fof2"),
            muf3000_mhz: num("mufd"),
            hmf2_km: num("hmf2"),
            confidence: num("cs").unwrap_or(-1.0),
            time,
            age_min,
            source: r["source"].as_str().unwrap_or("").to_owned(),
        });
    }
    Ok(out)
}

pub fn flare_class(flux: f64) -> String {
    let (letter, base) = if flux < 1e-7 {
        ('A', 1e-8)
    } else if flux < 1e-6 {
        ('B', 1e-7)
    } else if flux < 1e-5 {
        ('C', 1e-6)
    } else if flux < 1e-4 {
        ('M', 1e-5)
    } else {
        ('X', 1e-4)
    };
    format!("{letter}{:.1}", flux / base)
}

fn fetch_indices(history: &mut conditions::Cache) -> Result<Indices, String> {
    let mut idx = Indices::default();
    let mut errors = Vec::new();
    match get_json(
        "https://services.swpc.noaa.gov/products/noaa-planetary-k-index.json",
        1 << 20,
    ) {
        Ok(v) => {
            idx.kp = series_from_rows(&v, "time_tag", "Kp", |_| true);
            idx.ap = series_from_rows(&v, "time_tag", "a_running", |_| true);
        }
        Err(e) => errors.push(e),
    }
    match get_json(
        "https://services.swpc.noaa.gov/json/planetary_k_index_1m.json",
        2 << 20,
    ) {
        Ok(v) => idx.kp_est = series_from_rows(&v, "time_tag", "estimated_kp", |_| true),
        Err(e) => errors.push(e),
    }
    {
        let start = (chrono::Utc::now() - chrono::Duration::days(31)).format("%Y-%m-%dT%H:00:00Z");
        let end = (chrono::Utc::now() + chrono::Duration::days(1)).format("%Y-%m-%dT00:00:00Z");
        match get_json(
            &format!("https://kp.gfz.de/app/json/?start={start}&end={end}&index=Hp30"),
            2 << 20,
        ) {
            Ok(v) => idx.hp30 = parse_gfz_series(&v, "Hp30"),
            Err(e) => errors.push(e),
        }
    }
    match get_text(
        "https://services.swpc.noaa.gov/text/daily-solar-indices.txt",
        256 << 10,
    ) {
        Ok(t) => idx.ssn_swpc = parse_daily_solar_indices(&t),
        Err(e) => errors.push(e),
    }
    match get_text(
        "https://www.sidc.be/SILSO/DATA/EISN/EISN_current.csv",
        256 << 10,
    ) {
        Ok(t) => idx.ssn_silso = parse_silso_eisn(&t),
        Err(e) => errors.push(e),
    }
    match get_json(
        "https://services.swpc.noaa.gov/products/kyoto-dst.json",
        1 << 20,
    ) {
        Ok(v) => idx.dst = series_from_rows(&v, "time_tag", "dst", |_| true),
        Err(e) => errors.push(e),
    }
    {
        let month = chrono::Utc::now().format("%Y-%m").to_string();
        match get_json(
            "https://services.swpc.noaa.gov/json/solar-cycle/predicted-solar-cycle.json",
            1 << 20,
        ) {
            Ok(v) => {
                idx.r12 = r12_from_predicted(&v, &month);
                idx.r12_series = r12_daily(&v, chrono::Utc::now().timestamp());
            }
            Err(e) => errors.push(e),
        }
        match get_json(
            "https://services.swpc.noaa.gov/json/solar-cycle/swpc_observed_ssn.json",
            8 << 20,
        ) {
            Ok(v) => idx.r5 = running_mean_ssn(&v, 5, chrono::Utc::now().timestamp()),
            Err(e) => errors.push(e),
        }
        if idx.r12.is_none() {
            match get_json(
                "https://services.swpc.noaa.gov/json/solar-cycle/observed-solar-cycle-indices.json",
                2 << 20,
            ) {
                Ok(v) => idx.r12 = r12_from_observed(&v),
                Err(e) => errors.push(e),
            }
        }
    }
    match get_json(
        "https://services.swpc.noaa.gov/json/goes/primary/xrays-3-day.json",
        8 << 20,
    ) {
        Ok(v) => {
            idx.xray_long = series_from_rows(&v, "time_tag", "flux", |r| {
                r["energy"].as_str() == Some("0.1-0.8nm")
            });
            idx.xray_short = series_from_rows(&v, "time_tag", "flux", |r| {
                r["energy"].as_str() == Some("0.05-0.4nm")
            });
        }
        Err(e) => errors.push(e),
    }
    match get_json(
        "https://services.swpc.noaa.gov/json/goes/primary/integral-protons-3-day.json",
        8 << 20,
    ) {
        Ok(v) => {
            idx.protons_10 = series_from_rows(&v, "time_tag", "flux", |r| {
                r["energy"].as_str() == Some(">=10 MeV")
            });
            idx.protons_100 = series_from_rows(&v, "time_tag", "flux", |r| {
                r["energy"].as_str() == Some(">=100 MeV")
            });
        }
        Err(e) => errors.push(e),
    }
    match get_json(
        "https://services.swpc.noaa.gov/json/rtsw/rtsw_mag_1m.json",
        8 << 20,
    ) {
        Ok(v) => {
            let active = rtsw_active_filter(&v);
            idx.sw_bt = series_from_rows(&v, "time_tag", "bt", &active);
            idx.sw_by = series_from_rows(&v, "time_tag", "by_gsm", &active);
            idx.sw_bz = series_from_rows(&v, "time_tag", "bz_gsm", &active);
        }
        Err(e) => errors.push(e),
    }
    match get_json(
        "https://services.swpc.noaa.gov/json/rtsw/rtsw_wind_1m.json",
        8 << 20,
    ) {
        Ok(v) => {
            let active = rtsw_active_filter(&v);
            idx.sw_speed = series_from_rows(&v, "time_tag", "proton_speed", &active);
            idx.sw_density = series_from_rows(&v, "time_tag", "proton_density", &active);
        }
        Err(e) => errors.push(e),
    }
    match get_json(
        "https://services.swpc.noaa.gov/json/f107_cm_flux.json",
        1 << 20,
    ) {
        Ok(v) => {
            idx.f107 = series_from_rows(&v, "time_tag", "flux", |r| {
                r["reporting_schedule"].as_str() == Some("Noon")
            });
            if idx.f107.is_empty() {
                idx.f107 = series_from_rows(&v, "time_tag", "flux", |_| true);
            }
        }
        Err(e) => errors.push(e),
    }
    idx.errors = errors;
    history.update(&mut idx);
    if idx.is_empty() && !idx.has_model_history() && !idx.errors.is_empty() {
        return Err(idx.errors.join("; "));
    }
    Ok(idx)
}

/// Build a series from an array of JSON objects, keeping rows that pass
/// `keep` and have a parseable time and a numeric value.
fn series_from_rows(
    v: &Value,
    time_key: &str,
    value_key: &str,
    keep: impl Fn(&Value) -> bool,
) -> Series {
    let mut s = Series::default();
    if let Some(rows) = v.as_array() {
        for r in rows {
            if !keep(r) {
                continue;
            }
            let (Some(t), Some(x)) = (
                r[time_key].as_str().and_then(parse_time_tag),
                r[value_key].as_f64(),
            ) else {
                continue;
            };
            if x.is_finite() {
                s.push(t, x as f32);
            }
        }
    }
    s.normalize();
    s
}

/// SWPC predicted solar cycle: monthly rows with `time-tag: "YYYY-MM"` and `predicted_ssn`.
fn r12_from_predicted(v: &Value, month: &str) -> Option<(f32, String)> {
    let rows = v.as_array()?;
    let row = rows
        .iter()
        .find(|r| r["time-tag"].as_str() == Some(month))?;
    let ssn = row["predicted_ssn"].as_f64().filter(|x| *x >= 0.0)?;
    Some((
        ssn as f32,
        format!("SWPC predicted smoothed SSN for {month}"),
    ))
}

/// Days of the smoothed sunspot series kept for the charts.
const SMOOTHED_DAYS: i64 = 60;

/// SWPC predicted solar cycle as a daily series over the last 60 days:
/// each month's smoothed value belongs to the middle of the month, and the
/// days between are on the straight line from one to the next.
fn r12_daily(v: &Value, now: i64) -> Series {
    let mut months: Vec<(i64, f32)> = v
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let (y, m) = r["time-tag"].as_str()?.split_once('-')?;
                    let t = noon_utc(y.parse().ok()?, m.parse().ok()?, 15)?;
                    let ssn = r["predicted_ssn"].as_f64().filter(|x| *x >= 0.0)?;
                    Some((t, ssn as f32))
                })
                .collect()
        })
        .unwrap_or_default();
    months.sort_by_key(|m| m.0);
    let mut s = Series::default();
    let today = now.div_euclid(86_400) * 86_400 + 43_200;
    for day in (0..=SMOOTHED_DAYS).rev() {
        let t = today - day * 86_400;
        let i = months.partition_point(|m| m.0 <= t);
        if i == 0 || i == months.len() {
            continue;
        }
        let ((t0, v0), (t1, v1)) = (months[i - 1], months[i]);
        s.push(t, v0 + (v1 - v0) * ((t - t0) as f32 / (t1 - t0) as f32));
    }
    s
}

/// Running mean over `days` days of the SWPC daily sunspot numbers
/// (`Obsdate`, `swpc_ssn`), for each of the last 60 days that has all of
/// its `days` values. Stamped at 12:00 UTC of the last day of each mean.
fn running_mean_ssn(v: &Value, days: usize, now: i64) -> Series {
    let from = now - (SMOOTHED_DAYS + days as i64 + 2) * 86_400;
    let mut daily: Vec<(i64, f32)> = v
        .as_array()
        .map(|rows| {
            rows.iter()
                .rev()
                .map_while(|r| {
                    let t = parse_time_tag(r["Obsdate"].as_str()?)?;
                    (t >= from).then_some((t, r["swpc_ssn"].as_f64()))
                })
                .filter_map(|(t, x)| Some((t, x.filter(|x| *x >= 0.0)? as f32)))
                .collect()
        })
        .unwrap_or_default();
    daily.sort_by_key(|d| d.0);
    daily.dedup_by_key(|d| d.0);
    let mut s = Series::default();
    for w in daily.windows(days.max(1)) {
        let (first, last) = (w[0].0, w[w.len() - 1].0);
        // Every day of the span is there.
        if last - first == (w.len() as i64 - 1) * 86_400 {
            let mean = w.iter().map(|d| d.1).sum::<f32>() / w.len() as f32;
            s.push(last.div_euclid(86_400) * 86_400 + 43_200, mean);
        }
    }
    s
}

/// SWPC observed solar cycle indices: the latest month with a smoothed value.
fn r12_from_observed(v: &Value) -> Option<(f32, String)> {
    let rows = v.as_array()?;
    let row = rows
        .iter()
        .rev()
        .find(|r| r["smoothed_ssn"].as_f64().is_some_and(|x| x >= 0.0))?;
    let ssn = row["smoothed_ssn"].as_f64()?;
    Some((
        ssn as f32,
        format!(
            "SWPC observed smoothed SSN for {}",
            row["time-tag"].as_str().unwrap_or("?")
        ),
    ))
}

/// GFZ index service: `{"Hp30": [..], "datetime": ["2026-12-05T00:00:00Z", ..]}`.
/// Missing values are null or negative.
fn parse_gfz_series(v: &Value, key: &str) -> Series {
    let mut s = Series::default();
    if let (Some(vals), Some(times)) = (v[key].as_array(), v["datetime"].as_array()) {
        for (x, t) in vals.iter().zip(times) {
            let (Some(x), Some(t)) = (x.as_f64(), t.as_str().and_then(parse_time_tag)) else {
                continue;
            };
            if x.is_finite() && x >= 0.0 {
                s.push(t, x as f32);
            }
        }
    }
    s.normalize();
    s
}

/// UNIX time of 12:00 UTC on a calendar day.
fn noon_utc(y: i32, m: u32, d: u32) -> Option<i64> {
    Some(
        chrono::NaiveDate::from_ymd_opt(y, m, d)?
            .and_hms_opt(12, 0, 0)?
            .and_utc()
            .timestamp(),
    )
}

/// SWPC `daily-solar-indices.txt`: `YYYY MM DD  F10.7  SSN  area  new_regions ...`
/// after `:`/`#` header lines. Returns the sunspot number column.
fn parse_daily_solar_indices(text: &str) -> Series {
    let mut s = Series::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(':') || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let (Ok(y), Ok(m), Ok(d), Ok(ssn)) = (
            f[0].parse::<i32>(),
            f[1].parse::<u32>(),
            f[2].parse::<u32>(),
            f[4].parse::<f32>(),
        ) else {
            continue;
        };
        if ssn < 0.0 {
            continue; // -999 marks missing
        }
        if let Some(t) = noon_utc(y, m, d) {
            s.push(t, ssn);
        }
    }
    s.normalize();
    s
}

/// SILSO `EISN_current.csv`: `YYYY, MM, DD, decimal_year, EISN, std, nobs, nobs_total`.
fn parse_silso_eisn(text: &str) -> Series {
    let mut s = Series::default();
    for line in text.lines() {
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        if f.len() < 5 {
            continue;
        }
        let (Ok(y), Ok(m), Ok(d), Ok(v)) = (
            f[0].parse::<i32>(),
            f[1].parse::<u32>(),
            f[2].parse::<u32>(),
            f[4].parse::<f32>(),
        ) else {
            continue;
        };
        if v < 0.0 {
            continue;
        }
        if let Some(t) = noon_utc(y, m, d) {
            s.push(t, v);
        }
    }
    s.normalize();
    s
}

/// The real-time solar wind files carry every spacecraft in parallel; keep the
/// one flagged active (fall back to everything when nothing is flagged).
fn rtsw_active_filter(v: &Value) -> impl Fn(&Value) -> bool {
    let any_active = v
        .as_array()
        .is_some_and(|a| a.iter().any(|r| r["active"].as_bool() == Some(true)));
    move |r: &Value| !any_active || r["active"].as_bool() == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_sampling_respects_missing_peaks() {
        let g = LatLonGrid {
            nlat: 2,
            nlon: 2,
            lat0: 0.,
            dlat: 1.,
            lon0: 0.,
            dlon: 180.,
            values: vec![100., f32::NAN, 120., f32::NAN],
        };
        assert_eq!(g.sample_profile(0., 0.), 100.);
        assert_eq!(g.sample_profile(0.5, 45.), 110.);
        assert_eq!(g.sample_profile(0.5, -45.), 110.);
        assert!(g.sample_profile(0.5, 175.).is_nan());
        assert!(g.sample(0., 45.).is_nan());
    }

    #[test]
    fn glotec_layers_follow_their_formulas() {
        let grid = |v: f32| LatLonGrid {
            nlat: 3,
            nlon: 4,
            lat0: -10.0,
            dlat: 10.0,
            lon0: 0.0,
            dlon: 90.0,
            values: vec![v; 12],
        };
        let map = |tec: f32, fof2: f32, hmf2: f32, anomaly: f32, valid: i64| Glotec {
            tec: grid(tec),
            fof2: grid(fof2),
            hmf2: grid(hmf2),
            nmf2: grid((fof2 * 1e6 / 8.98).powi(2)),
            anomaly: grid(anomaly),
            time: String::new(),
            valid: Some(valid),
            prev: None,
        };
        let mut g = map(30.0, 10.0, 322.0, 5.0, 7200);
        let fh = |_: f64, _: f64, _: f64| 1.0;
        let at = |k: GlotecLayer, g: &Glotec| k.grid(g, &fh).map(|x| x.values[5]);
        let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 2e-3 * b.abs().max(1.0));
        // 1490 / (322 + 176) = 2.992
        assert!(near(at(GlotecLayer::M3000, &g), 2.992));
        assert!(near(at(GlotecLayer::Muf3000, &g), 29.92));
        assert!(near(at(GlotecLayer::Fot3000, &g), 25.43));
        // NmF2 = (10e6 / 8.98)² = 1.240e12; slab = 30e16 / 1.240e12 m = 241.9 km
        assert!(near(at(GlotecLayer::NmF2, &g), 12.40));
        assert!(near(at(GlotecLayer::Slab, &g), 241.9));
        // fH/2 + √(fo² + fH²/4)
        assert!(near(at(GlotecLayer::FxF2, &g), 10.5125));
        // 100 × 5 / (30 − 5)
        assert!(near(at(GlotecLayer::TecPercent, &g), 20.0));
        // A flat layer has no tilt.
        assert!(near(at(GlotecLayer::HmF2Gradient, &g), 0.0));
        // Without an earlier map there is no rate.
        assert!(at(GlotecLayer::TecRate, &g).is_none());
        g.prev = Some(Arc::new(map(26.0, 9.0, 302.0, 4.0, 0)));
        // Two hours apart.
        assert!(near(at(GlotecLayer::TecRate, &g), 2.0));
        assert!(near(at(GlotecLayer::Fof2Rate, &g), 0.5));
        assert!(near(at(GlotecLayer::HmF2Rate, &g), 10.0));
        assert!(near(at(GlotecLayer::TecAnomalyRate, &g), 0.5));
        for k in GlotecLayer::ALL {
            assert!(k.grid(&g, &fh).is_some(), "{k:?}");
        }
    }

    #[test]
    fn splits_multipart_byteranges() {
        let body = b"--XYZ\r\nContent-Type: application/x-netcdf\r\nContent-Range: bytes 0-3/1000\r\n\r\nABCD\r\n--XYZ\r\ncontent-range: bytes 10-11/1000\r\n\r\nxy\r\n--XYZ--\r\n";
        let (parts, total) = split_byteranges(body, "XYZ").unwrap();
        assert_eq!(parts, vec![b"ABCD".to_vec(), b"xy".to_vec()]);
        assert_eq!(total, Some(1000));
        assert_eq!(content_range_total("bytes 0-99/22804476"), Some(22804476));
    }

    #[test]
    fn grid_sampling_wraps_longitude() {
        // 4 columns at lon -180,-90,0,90; 2 rows at lat -45, 45.
        let g = LatLonGrid {
            nlat: 2,
            nlon: 4,
            lat0: -45.0,
            dlat: 90.0,
            lon0: -180.0,
            dlon: 90.0,
            values: vec![0.0, 1.0, 2.0, 3.0, 10.0, 11.0, 12.0, 13.0],
        };
        assert!((g.sample(-45.0, 0.0) - 2.0).abs() < 1e-6);
        assert!((g.sample(45.0, 90.0) - 13.0).abs() < 1e-6);
        // Half-way between lon 90 and -180 (wrapping) on the southern row: 3.0 -> 0.0.
        assert!((g.sample(-45.0, 135.0) - 1.5).abs() < 1e-6);
        // Between rows.
        assert!((g.sample(0.0, 0.0) - 7.0).abs() < 1e-6);
        // Beyond half a cell past the last row there is no data.
        let g2 = LatLonGrid {
            nlat: 2,
            nlon: 4,
            lat0: -45.0,
            dlat: 10.0,
            lon0: -180.0,
            dlon: 90.0,
            values: g.values.clone(),
        };
        assert!(g2.sample(89.0, 0.0).is_nan());
        assert!(g2.sample(-30.5, 0.0).is_finite());
    }

    #[test]
    fn ovation_valid_time_comes_from_the_forecast() {
        let mut data = serde_json::json!({
            "Observation Time": "2026-12-12T22:00:00Z",
            "Forecast Time": "2026-12-12T22:25:00Z",
            "coordinates": [[0, 12, 30]]
        });
        let grid = parse_ovation(&data).unwrap();
        assert_eq!(grid.valid, Some(1797114300));
        assert_eq!(grid.observed, "2026-12-12T22:00:00Z");
        data["Forecast Time"] = Value::Null;
        assert!(parse_ovation(&data).unwrap().valid.is_none());
    }

    #[test]
    fn drap_parser_reads_the_tabular_product() {
        let text = "# DRAP Tabular Values\n# Product Valid At : 2026-12-12 20:32 UTC\n#\n#  X-RAY Message : Normal X-ray Background\n\
                    \n      -178 -174 -170\n------------------\n  3 |  0.3  0.4  0.5\n  1 |  1.0  2.0  3.0\n -1 |  0.0  0.0  0.0\n";
        let d = parse_drap(text).unwrap();
        assert_eq!(d.valid, "2026-12-12 20:32 UTC");
        assert_eq!(d.xray_message, "Normal X-ray Background");
        assert_eq!((d.grid.nlat, d.grid.nlon), (3, 3));
        assert!((d.grid.lat0 + 1.0).abs() < 1e-9 && (d.grid.dlat - 2.0).abs() < 1e-9);
        assert!((d.grid.sample(1.0, -174.0) - 2.0).abs() < 1e-6);
        assert!((d.grid.sample(3.0, -170.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn time_tags_parse() {
        assert_eq!(parse_time_tag("2026-12-12T22:25:00"), Some(1797114300));
        assert_eq!(parse_time_tag("2026-12-12T22:25:00Z"), Some(1797114300));
        assert_eq!(parse_time_tag("2026-12-12 22:25:00.123"), Some(1797114300));
        assert_eq!(parse_time_tag("garbage"), None);
    }

    #[test]
    fn series_from_rows_filters_sorts_and_dedups() {
        let v: Value = serde_json::from_str(
            r#"[
            {"time_tag":"2026-12-12T22:25:00","active":true,"source":"A","bt":3.0},
            {"time_tag":"2026-12-12T22:25:00","active":false,"source":"B","bt":9.0},
            {"time_tag":"2026-12-12T22:24:00","active":true,"source":"A","bt":2.0},
            {"time_tag":"2026-12-12T22:23:00","active":true,"source":"A","bt":null},
            {"time_tag":"bad","active":true,"source":"A","bt":1.0}
            ]"#,
        )
        .unwrap();
        let f = rtsw_active_filter(&v);
        let s = series_from_rows(&v, "time_tag", "bt", &f);
        assert_eq!(s.v, vec![2.0, 3.0]);
        assert!(s.t[0] < s.t[1]);
        assert_eq!(s.at(s.t[1] + 30), Some((s.t[1], 3.0)));
        assert_eq!(s.at(s.t[0] - 1), None);
        assert_eq!(s.range(s.t[0], s.t[1]), 0..2);
        assert_eq!(s.range(s.t[1] + 1, s.t[1] + 100), 2..2);
        // Nothing flagged active: everything passes.
        let v2: Value =
            serde_json::from_str(r#"[{"time_tag":"2026-12-12T22:25:00","active":false,"bt":5.0}]"#)
                .unwrap();
        let f2 = rtsw_active_filter(&v2);
        assert_eq!(series_from_rows(&v2, "time_tag", "bt", &f2).v, vec![5.0]);
    }

    #[test]
    fn smoothed_sunspot_series() {
        let now = noon_utc(2026, 12, 17).unwrap() + 3 * 3600;
        let pred: Value = serde_json::from_str(r#"[{"time-tag":"2026-10","predicted_ssn":80.0},{"time-tag":"2026-11","predicted_ssn":70.0},{"time-tag":"2026-12","predicted_ssn":64.0},{"time-tag":"2027-01","predicted_ssn":58.0}]"#).unwrap();
        let s = r12_daily(&pred, now);
        // One point a day up to today; the monthly values on the 15th.
        assert_eq!(s.last().unwrap().0, noon_utc(2026, 12, 17).unwrap());
        assert_eq!(s.t.len(), 61);
        let at = |y, m, d| {
            s.v[s
                .t
                .iter()
                .position(|t| *t == noon_utc(y, m, d).unwrap())
                .unwrap()]
        };
        assert!((at(2026, 11, 15) - 70.0).abs() < 1e-4 && (at(2026, 12, 15) - 64.0).abs() < 1e-4);
        assert!((at(2026, 11, 30) - 67.0).abs() < 1e-3);
        assert!(at(2026, 12, 17) < 64.0 && at(2026, 12, 17) > 63.0);

        // Daily numbers 1, 2, 3 …: a 3-day mean is the middle one. A gap
        // of a day gives no mean for the spans that cross it.
        let rows: Vec<Value> = (1..=10)
            .filter(|d| *d != 6)
            .map(|d| serde_json::json!({"Obsdate": format!("2026-12-{d:02}T00:00:00"), "swpc_ssn": d}))
            .collect();
        let s = running_mean_ssn(&Value::Array(rows), 3, now);
        let days: Vec<(i64, f32)> = s.t.iter().copied().zip(s.v.iter().copied()).collect();
        let day = |d| noon_utc(2026, 12, d).unwrap();
        assert_eq!(
            days,
            vec![
                (day(3), 2.0),
                (day(4), 3.0),
                (day(5), 4.0),
                (day(9), 8.0),
                (day(10), 9.0)
            ]
        );
        assert!(running_mean_ssn(&serde_json::json!({}), 15, now).is_empty());
    }

    #[test]
    fn r12_parsers() {
        let pred: Value = serde_json::from_str(r#"[{"time-tag":"2026-11","predicted_ssn":70.1},{"time-tag":"2026-12","predicted_ssn":68.3}]"#).unwrap();
        assert_eq!(
            r12_from_predicted(&pred, "2026-12").map(|x| x.0),
            Some(68.3)
        );
        assert!(r12_from_predicted(&pred, "2027-01").is_none());
        let obs: Value = serde_json::from_str(r#"[{"time-tag":"2026-05","smoothed_ssn":84.7},{"time-tag":"2026-06","smoothed_ssn":-1.0}]"#).unwrap();
        let (v, src) = r12_from_observed(&obs).unwrap();
        assert_eq!(v, 84.7);
        assert!(src.contains("2026-05"));
    }

    #[test]
    fn sunspot_and_hp_parsers() {
        let dsd = ":Product: Daily Solar Data\n#  Date     10.7cm Number\n#----\n2026 11 12  116    115      380      1    -999      *  17  0  0 11  0  0  0\n2026 11 13  119   -999      210      2    -999      *   5  0  0  0  0  0  0\n2026 12 11  111     66      521      1    -999      *   2  0  0  0  0  0  1\n";
        let s = parse_daily_solar_indices(dsd);
        assert_eq!(s.v, vec![115.0, 66.0]);
        assert_eq!(s.t[0], noon_utc(2026, 11, 12).unwrap());

        let eisn = "2026, 12, 01, 2026.916,  53,   4.7,  17,  22\n2026, 12, 02, 2026.919,  78,   9.1,  18,  24\nbad line\n";
        let s = parse_silso_eisn(eisn);
        assert_eq!(s.v, vec![53.0, 78.0]);

        let v: Value = serde_json::from_str(r#"{"Hp30":[2.667,null,-1.0,1.0],"datetime":["2026-12-05T00:00:00Z","2026-12-05T00:30:00Z","2026-12-05T01:00:00Z","2026-12-05T01:30:00Z"],"meta":{}}"#).unwrap();
        let s = parse_gfz_series(&v, "Hp30");
        assert_eq!(s.v, vec![2.667, 1.0]);
        assert_eq!(s.t[1] - s.t[0], 5400);
    }

    #[test]
    fn flare_classes() {
        assert_eq!(flare_class(3.5e-7), "B3.5");
        assert_eq!(flare_class(2.0e-5), "M2.0");
        assert_eq!(flare_class(1.2e-4), "X1.2");
    }

    #[test]
    fn colormaps_are_transparent_where_expected() {
        assert!(Colormap::Aurora.rgba(1.0).is_none());
        assert!(Colormap::Aurora.rgba(40.0).is_some());
        assert!(Colormap::Absorption.rgba(0.0).is_none());
        assert!(Colormap::Tec.rgba(f32::NAN).is_none());
        let (_, a) = Colormap::Tec.rgba(20.0).unwrap();
        assert!(a > 0.0);
    }
}
