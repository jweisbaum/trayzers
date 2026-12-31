//! HF prediction presentation: user settings, the live inputs bundle, the
//! map coverage overlay, the slice-view layer bands and mirror hops, and
//! the hour × frequency prediction table.

use crate::i18n::tr;
use crate::ccir::{Ccir, CoefSet, ModipGrid};
use crate::geo::LatLon;
use crate::ionomodel::{Band, Layer};
use crate::iono::{
    Clim, CorrectionGrid, IonoEnv, NoiseEnv, StationCal,
};
use crate::layers::{Labeler, MapView, Style};
use crate::predict::{self, Circuit, DayTable, EchoRisk, ModelEnv, Prediction};
use crate::raster::LandMask;
use crate::realtime::Station;
use crate::realtime::{spectral, DrapGrid, Glotec, OvationGrid};
use crate::slice::{Hover, SliceView};
use crate::terrain::TerrainResult;
use crate::voacap::Voacap;
use crate::wmm::DipoleFrame;
use chrono::{DateTime, Datelike, Timelike, Utc};
use egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use rayon::prelude::*;
use std::sync::Arc;

// ---------------------------------------------------------------- settings

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModePreset {
    Ssb,
    Cw,
    Ft8,
    Rtty,
    Custom,
}

impl ModePreset {
    pub const ALL: [ModePreset; 5] = [
        ModePreset::Ssb,
        ModePreset::Cw,
        ModePreset::Ft8,
        ModePreset::Rtty,
        ModePreset::Custom,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ModePreset::Ssb => "SSB (2.7 kHz, 6 dB)",
            ModePreset::Cw => "CW (500 Hz, 3 dB)",
            ModePreset::Ft8 => "FT8 (50 Hz, -4 dB)",
            ModePreset::Rtty => "RTTY (500 Hz, 6 dB)",
            ModePreset::Custom => "Custom",
        }
    }
    /// (bandwidth Hz, required SNR dB in that bandwidth)
    pub fn params(self) -> Option<(f64, f64)> {
        match self {
            ModePreset::Ssb => Some((2700.0, 6.0)),
            ModePreset::Cw => Some((500.0, 3.0)),
            ModePreset::Ft8 => Some((50.0, -4.0)),
            ModePreset::Rtty => Some((500.0, 6.0)),
            ModePreset::Custom => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Muf,
    Fot,
    Luf,
    Signal,
    Snr,
    Reliability,
    Hops,
    Echo,
    /// Propagation models, station A receiving: power the far station needs for the
    /// required SNR at A, dBW.
    NeededPower,
    /// Propagation models: elevation the strongest mode arrives at, at the receiving
    /// end (station A, or each point of the map).
    Arrival,
    /// Propagation models: the fewest hops of a mode that meets the required SNR;
    /// 0 where only the distant-circuit formula does (no hop count).
    Reach,
}

impl Overlay {
    pub const ALL: [Overlay; 9] = [
        Overlay::None,
        Overlay::Muf,
        Overlay::Fot,
        Overlay::Luf,
        Overlay::Signal,
        Overlay::Snr,
        Overlay::Reliability,
        Overlay::Hops,
        Overlay::Echo,
    ];
    pub const NAMES: &'static str =
        "none, muf, fot, luf, signal, snr, reliability, hops, echo, reach, power, arrival";

    pub fn label(self) -> &'static str {
        match self {
            Overlay::None => "None",
            Overlay::Muf => "MUF (MHz)",
            Overlay::Fot => "FOT / best frequency (MHz)",
            Overlay::Luf => "LUF (MHz)",
            Overlay::Signal => "Signal at receiver (dBm)",
            Overlay::Snr => "SNR (dB)",
            Overlay::Reliability => "Reliability (% of days)",
            Overlay::Hops => "Hops of the strongest mode",
            Overlay::Echo => "Echo (multipath) risk",
            Overlay::NeededPower => "Power needed to be heard at A (dBW)",
            Overlay::Arrival => "Receive angle (°)",
            Overlay::Reach => "Reachable in N hops",
        }
    }

    /// Label for the map overlay, worded for the role of the centre station:
    /// transmitting to every point of the map, or receiving from it.
    pub fn label_for(self, centre_transmits: bool) -> &'static str {
        match (self, centre_transmits) {
            (Overlay::Signal, true) => "Signal from A at each point (dBm)",
            (Overlay::Signal, false) => "Signal at A from each point (dBm)",
            (Overlay::Snr, true) => "SNR of A at each point (dB)",
            (Overlay::Snr, false) => "SNR at A of each point (dB)",
            (Overlay::Reliability, true) => "Reliability, A heard at each point (%)",
            (Overlay::Reliability, false) => "Reliability, each point heard at A (%)",
            (Overlay::Luf, true) => "LUF, A to each point (MHz)",
            (Overlay::Luf, false) => "LUF, each point to A (MHz)",
            (Overlay::Arrival, true) => "Receive angle at each point, from A (°)",
            (Overlay::Arrival, false) => "Receive angle at A, from each point (°)",
            (Overlay::Reach, true) => "Fewest hops from A that reach each point",
            (Overlay::Reach, false) => "Fewest hops from each point that reach A",
            _ => self.label(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_lowercase().as_str() {
            "none" => Overlay::None,
            "muf" => Overlay::Muf,
            "fot" => Overlay::Fot,
            "luf" => Overlay::Luf,
            "signal" => Overlay::Signal,
            "snr" => Overlay::Snr,
            "reliability" | "rel" => Overlay::Reliability,
            "hops" => Overlay::Hops,
            "echo" => Overlay::Echo,
            "reach" => Overlay::Reach,
            "power" => Overlay::NeededPower,
            "arrival" => Overlay::Arrival,
            _ => return None,
        })
    }

    /// Does this quantity depend on the operating frequency?
    pub fn needs_frequency(self) -> bool {
        matches!(
            self,
            Overlay::Signal
                | Overlay::Snr
                | Overlay::Reliability
                | Overlay::Hops
                | Overlay::Echo
                | Overlay::NeededPower
                | Overlay::Arrival
                | Overlay::Reach
        )
    }

    /// Only meaningful when the centre station receives (Propagation models).
    pub fn rx_only(self) -> bool {
        matches!(self, Overlay::NeededPower)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelSettings {
    pub f_min: f64,
    pub f_max: f64,
    /// Operating frequency for the frequency-dependent views.
    pub f_mhz: f64,
    pub eirp_dbw: f64,
    pub rx_gain_dbi: f64,
    pub preset: ModePreset,
    pub bandwidth_hz: f64,
    pub required_snr_db: f64,
    pub noise: NoiseEnv,
    /// Manual sunspot number; None uses the live value.
    pub ssn_override: Option<f64>,
    pub overlay: Overlay,
    /// foF2 coefficient set for the climatology.
    pub coef_set: CoefSet,
    /// The D, E, F1 and F2 bands of the slice: on or off, and where each
    /// comes from. A layer that is on with no source chosen is not drawn.
    pub slice_layer_on: [bool; 3],
    pub slice_layer_src: [Option<LayerSource>; 3],
    pub panel: bool,
    /// Quantity coloured in the day table.
    pub panel_quantity: Overlay,
    /// Prediction method switches.
    pub method: predict::Method,
}

/// A layer row of the slice: D, E, or F (drawn split into F1 and F2 where
/// the source gives an F1 and the sun is up, one F layer otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SliceLayer {
    D,
    E,
    F,
}

impl SliceLayer {
    pub const ALL: [SliceLayer; 3] = [SliceLayer::D, SliceLayer::E, SliceLayer::F];

    pub fn label(self) -> &'static str {
        match self {
            SliceLayer::D => "D",
            SliceLayer::E => "E",
            SliceLayer::F => "F",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The model layer a source must give, with height and thickness, to be
    /// offered for this row (F2 for the F row).
    pub fn band(self) -> Layer {
        match self {
            SliceLayer::D => Layer::D,
            SliceLayer::E => Layer::E,
            SliceLayer::F => Layer::F2,
        }
    }

    /// D, E or F; F1 and F2 also name the F row.
    pub fn from_label(s: &str) -> Option<SliceLayer> {
        match s.trim().to_ascii_uppercase().as_str() {
            "D" => Some(SliceLayer::D),
            "E" => Some(SliceLayer::E),
            "F" | "F1" | "F2" => Some(SliceLayer::F),
            _ => None,
        }
    }
}

/// Where a slice layer band comes from.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LayerSource {
    /// A saved ionosphere model config, by its id.
    /// Its layer with the model's thickness, or its peak height only.
    Config { id: String, thickness: bool },
    /// NOAA GloTEC: hmF2, with the slab thickness or as a height only.
    Glotec { thickness: bool },
    /// WAM-IPE: E and F1 from its density profiles, F2 from the nowcast,
    /// with their thicknesses or as heights only.
    Wamipe { thickness: bool },
}

impl LayerSource {
    pub fn thickness(&self) -> bool {
        match self {
            Self::Config { thickness, .. }
            | Self::Glotec { thickness }
            | Self::Wamipe { thickness } => *thickness,
        }
    }

    /// The fixed sources offered for a layer (configs are added by the
    /// app), with a label and a hover text each.
    pub fn fixed_for(layer: Layer) -> Vec<(LayerSource, &'static str, &'static str)> {
        let mut v = Vec::new();
        if layer == Layer::F2 {
            v.push((
                LayerSource::Glotec { thickness: true },
                "GloTEC",
                "NOAA GloTEC's hmF2, with its slab thickness TEC ÷ NmF2 drawn as hmF2 ± slab/2. The slab is an equivalent thickness: the depth of a uniform layer at the peak density holding all the measured electron content, topside and plasmasphere included, so it is much wider than a layer's own thickness (typically 200 to 400 km). GloTEC has no D, E or F1, so the F layer is one band by day and by night.",
            ));
            v.push((
                LayerSource::Glotec { thickness: false },
                "GloTEC",
                "NOAA GloTEC's hmF2 as a line, no thickness. GloTEC has no F1, so the F layer is one line by day and by night.",
            ));
            v.push((
                LayerSource::Wamipe { thickness: true },
                "WAM-IPE",
                "WAM-IPE's nowcast hmF2, with the semi-thickness ymF2 of the parabola fitted to the F2 bottomside of its density profiles, drawn hmF2 ± ymF2. By day, where its profiles have an F1 ledge, the F layer is split: F1 drawn from the ledge height and its edges (where the profile falls to half the ledge density below, and falls to half or reaches twice it above).",
            ));
            v.push((
                LayerSource::Wamipe { thickness: false },
                "WAM-IPE",
                "WAM-IPE's nowcast hmF2 as a line, no thickness; by day, where its profiles have an F1 ledge, a second line at the F1 height.",
            ));
        }
        if layer == Layer::E {
            v.push((
                LayerSource::Wamipe { thickness: true },
                "WAM-IPE",
                "E peak and half-density edges from the WAM-IPE profiles. The upper edge can also follow the valley floor. Only a few profile levels span the E region.",
            ));
            v.push((
                LayerSource::Wamipe { thickness: false },
                "WAM-IPE",
                "E peak height from the WAM-IPE profiles.",
            ));
        }
        v
    }
}

/// A selected band or an independent comparison line.
pub struct LayerView {
    pub row: SliceLayer,
    pub name: String,
    pub bands: Vec<Option<Band>>,
    pub comparison: Option<usize>,
    pub f1: Option<Vec<Option<Band>>>,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            f_min: 1.8,
            f_max: 30.0,
            f_mhz: 14.1,
            eirp_dbw: 22.0,
            rx_gain_dbi: 0.0,
            preset: ModePreset::Ssb,
            bandwidth_hz: 2700.0,
            required_snr_db: 6.0,
            noise: NoiseEnv::Rural,
            ssn_override: None,
            overlay: Overlay::None,
            coef_set: CoefSet::Ursi,
            slice_layer_on: [false; 3],
            slice_layer_src: [None, None, None],
            panel: false,
            panel_quantity: Overlay::Reliability,
            method: predict::Method::default(),
        }
    }
}

impl ModelSettings {
    pub fn active(&self) -> bool {
        self.overlay != Overlay::None || self.any_layer() || self.panel
    }

    /// Whether any slice layer band is on.
    pub fn any_layer(&self) -> bool {
        self.slice_layer_on.iter().any(|b| *b)
    }

    /// Evenly spaced frequencies across the range.
    pub fn freqs(&self, n: usize) -> Vec<f64> {
        let n = n.max(2);
        (0..n)
            .map(|i| self.f_min + (self.f_max - self.f_min) * i as f64 / (n - 1) as f64)
            .collect()
    }

    pub fn circuit(&self, tx: LatLon, az_deg: f64, dist_km: f64) -> Circuit {
        Circuit {
            tx,
            az_deg,
            dist_km,
            eirp_dbw: self.eirp_dbw,
            bandwidth_hz: self.bandwidth_hz,
            required_snr_db: self.required_snr_db,
            noise: self.noise,
            noise_profile: None,
            rx_gain_dbi: self.rx_gain_dbi,
            horizon_deg: None,
            method: self.method,
            tx_gain: None,
            rx_gain: None,
        }
    }
}

// ---------------------------------------------------------------- inputs

/// Live and static inputs the model borrows from.
pub struct ModelData {
    pub r12: f64,
    pub kp: f64,
    pub frame: DipoleFrame,
    pub now: DateTime<Utc>,
    pub subsolar_now: LatLon,
    pub ccir: Arc<Ccir>,
    pub modip: Arc<ModipGrid>,
    pub voa: Arc<Voacap>,
    pub coef_set: CoefSet,
    pub glotec: Option<Arc<Glotec>>,
    /// The WAM-IPE nowcast with foF2/hmF2 grids.
    pub model_file: Option<Arc<crate::ncload::IonoFile>>,
    /// WAM-IPE grids for the hours of the current UTC day, each with its valid time.
    pub model_hours: Vec<Arc<crate::ncload::IonoFile>>,
    pub stations: Vec<StationCal>,
    /// Live F2 correction field built from `glotec`, `model_file` and `stations`.
    pub correction: Option<CorrectionGrid>,
    /// Correction fields from `model_hours`, one per entry, built on first
    /// use and shared with later builds that carry the same files.
    pub hour_corrections: Vec<Arc<std::sync::OnceLock<Option<CorrectionGrid>>>>,
    /// WAM-IPE E/F1 profiles (nowcast and today's hours).
    pub profiles: Option<Arc<crate::wamipe::WamProfiles>>,
    pub drap: Option<Arc<DrapGrid>>,
    pub ovation: Option<Arc<OvationGrid>>,
    pub land: Arc<LandMask>,
    /// Terrain analysis for the station (only when its centre is the station).
    pub terrain: Option<Arc<TerrainResult>>,
    pub terrain_b: Option<Arc<TerrainResult>>,
    /// Ground constants looked up for reflection points (Propagation models).
    pub ground_points: Option<Arc<predict::GroundPoints>>,
    /// Live soil moisture for permittivity at SoilGrids samples.
    pub soil_moisture: Option<Arc<crate::ecmwf::SoilMoisture>>,
}

pub fn ut_hours(t: DateTime<Utc>) -> f64 {
    t.hour() as f64 + t.minute() as f64 / 60.0 + t.second() as f64 / 3600.0
}

impl ModelData {
    fn clim(&self) -> Clim<'_> {
        Clim {
            ccir: &self.ccir,
            modip: &self.modip,
            set: self.coef_set,
            month: self.now.month(),
            day: self.now.day(),
        }
    }

    /// Ionospheric environment for `when`, corrected by `correction`, which
    /// was measured when the sub-solar point was at `subsolar_now`.
    fn iono_env<'a>(
        &'a self,
        when: DateTime<Utc>,
        correction: Option<&'a CorrectionGrid>,
        subsolar_now: LatLon,
        ut_hours_now: f64,
    ) -> IonoEnv<'a> {
        IonoEnv {
            r12: self.r12,
            kp: self.kp,
            subsolar: crate::sun::subsolar_point(when),
            ut_hours: ut_hours(when),
            subsolar_now,
            ut_hours_now,
            frame: &self.frame,
            clim: Some(self.clim()),
            correction,
            voa: Some(&self.voa),
            month: self.now.month(),
            drap: self.drap.as_deref(),
            ovation: self.ovation.as_deref(),
            profile: self.profile_for(when),
        }
    }

    /// The WAM-IPE profile set nearest to `when`, within an hour and a half.
    fn profile_for(&self, when: DateTime<Utc>) -> Option<crate::iono::ProfileRef<'_>> {
        let ps = self.profiles.as_deref()?;
        let best = ps
            .now
            .iter()
            .chain(ps.hours.iter())
            .map(|p| (p, (p.valid - when).num_minutes().abs()))
            .filter(|(_, dm)| *dm <= 95)
            .min_by_key(|(_, dm)| *dm)?;
        Some(crate::iono::ProfileRef {
            data: best.0,
            subsolar: crate::sun::subsolar_point(best.0.valid),
        })
    }

    /// Model environment for the time `when` (same calendar day as `now`):
    /// the live correction within half an hour of now, otherwise the
    /// correction from the WAM-IPE grid nearest to `when`.
    pub fn env(&self, when: DateTime<Utc>) -> ModelEnv<'_> {
        let (correction, subsolar_now, ut_hours_now) = self.correction_for(when);
        ModelEnv {
            iono: self.iono_env(when, correction, subsolar_now, ut_hours_now),
            land: &self.land,
            terrain: self.terrain.as_deref(),
            terrain_b: self.terrain_b.as_deref(),
            ground: self.ground_points.as_deref(),
            moisture: self.soil_moisture.as_deref(),
        }
    }

    /// The correction field to use at `when`, with the sub-solar point and UT
    /// of its measurement.
    fn correction_for(&self, when: DateTime<Utc>) -> (Option<&CorrectionGrid>, LatLon, f64) {
        let live = (
            self.correction.as_ref(),
            self.subsolar_now,
            ut_hours(self.now),
        );
        if (when - self.now).num_minutes().abs() <= 30 || self.model_hours.is_empty() {
            return live;
        }
        let nearest = self
            .model_hours
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.valid.map(|v| (i, v, (v - when).num_minutes().abs())))
            .min_by_key(|x| x.2);
        match nearest {
            Some((i, valid, dm)) if dm <= 35 => match self.hour_correction(i) {
                Some(g) => (Some(g), crate::sun::subsolar_point(valid), ut_hours(valid)),
                None => live,
            },
            _ => live,
        }
    }

    /// The correction field of hourly grid `i`, built on first use and kept
    /// for later model-data builds that carry the same file.
    fn hour_correction(&self, i: usize) -> Option<&CorrectionGrid> {
        let lock = self.hour_corrections.get(i)?;
        lock.get_or_init(|| self.build_hour_correction(i)).as_ref()
    }

    fn build_hour_correction(&self, i: usize) -> Option<CorrectionGrid> {
        let f = self.model_hours.get(i)?;
        let (fo, valid) = (f.fof2.as_ref()?, f.valid?);
        let env = self.iono_env(
            valid,
            None,
            crate::sun::subsolar_point(valid),
            ut_hours(valid),
        );
        Some(CorrectionGrid::build(&env, &[(fo, f.hmf2.as_ref())], &[]))
    }

    /// Build the live correction field from GloTEC and the station calibrations.
    pub fn build_correction(&mut self) {
        let file_f2 = self.model_file.clone().filter(|f| f.fof2.is_some());
        if self.glotec.is_none() && file_f2.is_none() && self.stations.is_empty() {
            self.correction = None;
            return;
        }
        let stations = std::mem::take(&mut self.stations);
        let grid = {
            let env = self.env(self.now);
            let mut sources: Vec<(
                &crate::realtime::LatLonGrid,
                Option<&crate::realtime::LatLonGrid>,
            )> = Vec::new();
            if let Some(g) = self.glotec.as_deref() {
                sources.push((&g.fof2, Some(&g.hmf2)));
            }
            if let Some(f) = file_f2.as_deref() {
                if let Some(fo) = &f.fof2 {
                    sources.push((fo, f.hmf2.as_ref()));
                }
            }
            CorrectionGrid::build(&env.iono, &sources, &stations)
        };
        self.stations = stations;
        self.correction = Some(grid);
    }

    /// Turn fresh ionosonde reports into calibration points against the
    /// climatological median at the time they were taken.
    pub fn station_calibration(&self, stations: &[Station]) -> Vec<StationCal> {
        let env = self.env(self.now);
        stations
            .iter()
            .filter(|s| s.age_min <= 90.0)
            .filter_map(|s| {
                let fo = s.fof2_mhz? as f64;
                if !(1.0..=20.0).contains(&fo) {
                    return None;
                }
                let (fo_m, hm_m) = env
                    .iono
                    .f2_median(s.pos, self.subsolar_now, ut_hours(self.now));
                let freshness = (1.0 - s.age_min / 90.0).clamp(0.2, 1.0);
                let weight = (s.confidence as f64 / 100.0).clamp(0.2, 1.0) * freshness;
                Some(StationCal {
                    pos: s.pos,
                    fo_ratio: (fo / fo_m).clamp(0.5, 2.0),
                    hm_offset: s.hmf2_km.map(|h| (h as f64 - hm_m).clamp(-120.0, 120.0)),
                    weight,
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------- colours

fn reliability_color(pct: f32) -> [f32; 3] {
    let t = (pct / 100.0).clamp(0.0, 1.0);
    if t < 0.5 {
        let u = t / 0.5;
        [
            200.0 * (1.0 - u) + 240.0 * u,
            40.0 * (1.0 - u) + 200.0 * u,
            40.0,
        ]
    } else {
        let u = (t - 0.5) / 0.5;
        [
            240.0 * (1.0 - u) + 60.0 * u,
            200.0 * (1.0 - u) + 200.0 * u,
            40.0 * (1.0 - u) + 80.0 * u,
        ]
    }
}

fn rgb(c: [f32; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, a)
}

/// Colour for a value of `overlay` over `[vmin, vmax]`.
pub fn overlay_color(overlay: Overlay, v: f32, vmin: f32, vmax: f32, alpha: u8) -> Color32 {
    if !v.is_finite() {
        return Color32::TRANSPARENT;
    }
    match overlay {
        Overlay::Reliability => rgb(reliability_color(v), alpha),
        Overlay::Hops => {
            let palette = [
                [80.0, 200.0, 120.0],
                [80.0, 160.0, 240.0],
                [230.0, 200.0, 60.0],
                [240.0, 140.0, 60.0],
                [220.0, 60.0, 80.0],
            ];
            rgb(palette[((v.round() as usize).max(1) - 1).min(4)], alpha)
        }
        Overlay::Reach => rgb(
            match v.round() as i32 {
                // No hop count: the distant-circuit formula. Kept apart
                // from the hop colours on purpose.
                i32::MIN..=0 => [170.0, 120.0, 220.0],
                1 => [80.0, 200.0, 120.0],
                2 => [80.0, 160.0, 240.0],
                3 => [230.0, 200.0, 60.0],
                _ => [240.0, 120.0, 60.0],
            },
            alpha,
        ),
        Overlay::Echo => rgb(
            [
                [80.0, 200.0, 120.0],
                [240.0, 200.0, 60.0],
                [220.0, 60.0, 60.0],
            ][(v.round() as usize).min(2)],
            alpha,
        ),
        _ => rgb(
            spectral(((v - vmin) / (vmax - vmin).max(1e-6)).clamp(0.0, 1.0)),
            alpha,
        ),
    }
}

/// Value range used to colour `overlay`.
pub fn overlay_range(overlay: Overlay, s: &ModelSettings) -> (f32, f32) {
    match overlay {
        Overlay::Muf | Overlay::Fot | Overlay::Luf => (s.f_min as f32, s.f_max as f32),
        Overlay::Signal => (-130.0, -60.0),
        Overlay::Snr => (-10.0, 40.0),
        Overlay::Reliability => (0.0, 100.0),
        Overlay::Hops => (1.0, 5.0),
        Overlay::Echo => (0.0, 2.0),
        Overlay::NeededPower => (-10.0, 40.0),
        Overlay::Arrival => (0.0, 40.0),
        Overlay::Reach => (0.0, 4.0),
        Overlay::None => (0.0, 1.0),
    }
}

/// The scalar a prediction contributes to `overlay`.
pub fn overlay_value(overlay: Overlay, p: &Prediction) -> f32 {
    match overlay {
        Overlay::Muf => p.muf_mhz as f32,
        Overlay::Fot => p.fot_mhz as f32,
        Overlay::Signal => p.p_rx_dbm().map(|v| v as f32).unwrap_or(f32::NAN),
        Overlay::Snr if p.open() => p.snr_db as f32,
        Overlay::Reliability if p.open() => p.reliability_pct as f32,
        Overlay::Snr | Overlay::Reliability => f32::NAN,
        Overlay::Hops => p.best_mode().map(|m| m.hops as f32).unwrap_or(f32::NAN),
        Overlay::Echo => p
            .best
            .map(|_| match p.echo {
                EchoRisk::Low => 0.0,
                EchoRisk::Moderate => 1.0,
                EchoRisk::High => 2.0,
            })
            .unwrap_or(f32::NAN),
        Overlay::Arrival => p
            .best_mode()
            .map(|m| m.takeoff_deg as f32)
            .unwrap_or(f32::NAN),
        // Need the transmitter power or the required SNR: worked out by the grid.
        Overlay::NeededPower | Overlay::Reach | Overlay::Luf | Overlay::None => f32::NAN,
    }
}

/// [`Overlay::Reach`]: the fewest hops among the modes that are open at the
/// frequency and meet `required_snr_db` on their own. 0 when no single mode
/// does but the circuit as a whole meets it through the distant-circuit
/// formula, which has no hops to count. NaN when the point is not reached.
///
/// Only sky-wave hops are counted: the engine has no ground wave and no
/// ducted or chordal modes, so neither can make a point reachable here.
pub fn reach_value(p: &Prediction, required_snr_db: f64) -> f32 {
    let fewest = p
        .modes
        .iter()
        .filter(|m| m.blocked.is_none() && !m.screened && m.snr_db >= required_snr_db)
        .map(|m| m.hops)
        .min();
    match fewest {
        Some(n) => n as f32,
        None if p.composite.is_some() && p.open() && p.snr_db >= required_snr_db => 0.0,
        None => f32::NAN,
    }
}

pub fn format_value(overlay: Overlay, v: f32) -> String {
    if !v.is_finite() {
        return "no mode".into();
    }
    match overlay {
        Overlay::Muf | Overlay::Fot | Overlay::Luf => format!("{v:.1} MHz"),
        Overlay::Signal => format!("{v:.0} dBm"),
        Overlay::Snr => format!("{v:.0} dB"),
        Overlay::Reliability => format!("{v:.0} %"),
        Overlay::Hops => format!("{v:.0} hop{}", if v.round() as i32 == 1 { "" } else { "s" }),
        Overlay::Echo => ["low", "moderate", "high"][(v.round() as usize).min(2)].to_owned(),
        Overlay::NeededPower => format!("{v:.0} dBW ({})", {
            let w = 10f32.powf(v / 10.0);
            if w >= 1000.0 {
                format!("{:.1} kW", w / 1000.0)
            } else if w >= 1.0 {
                format!("{w:.0} W")
            } else {
                format!("{:.0} mW", w * 1000.0)
            }
        }),
        Overlay::Arrival => format!("{v:.0}°"),
        Overlay::Reach => match v.round() as i32 {
            i32::MIN..=0 => "reached, no hop count (distant-circuit formula)".to_owned(),
            1 => "1 hop".to_owned(),
            n => format!("{n} hops"),
        },
        Overlay::None => String::new(),
    }
}

// ---------------------------------------------------------------- coverage grid

/// Predicted quantity on a polar grid around the station. `circuit_of`
/// gives the circuit between the centre and the point at a bearing (degrees)
/// and distance (km) from it, in whichever direction the roles say.
pub struct CoverageGrid {
    pub n_az: usize,
    pub n_r: usize,
    pub overlay: Overlay,
    pub values: Vec<f32>,
    pub vmin: f32,
    pub vmax: f32,
    pub caption: String,
    /// Set for a layer of differences between configurations (standard
    /// deviation, spread): its unit. Such a layer is coloured on a plain
    /// scale from zero, whatever the quantity.
    pub difference: Option<&'static str>,
}

/// The unit a difference between two values of `overlay` is in.
pub fn difference_unit(overlay: Overlay) -> &'static str {
    match overlay {
        Overlay::Muf | Overlay::Fot | Overlay::Luf => "MHz",
        Overlay::Signal | Overlay::Snr | Overlay::NeededPower => "dB",
        Overlay::Reliability => "%",
        Overlay::Hops | Overlay::Reach => "hops",
        Overlay::Arrival => "°",
        Overlay::Echo => "levels",
        Overlay::None => "",
    }
}

impl CoverageGrid {
    /// The colour of value `v` in this layer.
    fn color(&self, v: f32, alpha: u8) -> Color32 {
        if self.difference.is_some() {
            if !v.is_finite() {
                return Color32::TRANSPARENT;
            }
            let t = ((v - self.vmin) / (self.vmax - self.vmin).max(1e-6)).clamp(0.0, 1.0);
            rgb(spectral(t), alpha)
        } else {
            overlay_color(self.overlay, v, self.vmin, self.vmax, alpha)
        }
    }

    pub const N_AZ: usize = 360;
    pub const N_R: usize = 200;

    /// Prepare each cell's modes once for all requested quantities.
    /// LUF samples the same geometry at several operating frequencies.
    pub fn compute_set(
        s: &ModelSettings,
        data: &ModelData,
        when: DateTime<Utc>,
        circuit_of: &(dyn Fn(f64, f64) -> predict::Circuit + Sync),
        edge_km: f64,
        wanted: &[(Overlay, String)],
        interrupted: &(dyn Fn() -> bool + Sync),
    ) -> Vec<Self> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let env = data.env(when);
        let (n_az, n_r) = (Self::N_AZ, Self::N_R);
        let luf_freqs = s.freqs(12);
        let cells: Option<Vec<Vec<f32>>> = (0..n_az * n_r)
            .into_par_iter()
            .map(|k| {
                if interrupted() { return None; }
                let (i, j) = (k / n_r, k % n_r);
                let az = (i as f64 + 0.5) * 360.0 / n_az as f64;
                let d = (j as f64 + 0.5) / n_r as f64 * edge_km;
                let c = circuit_of(az, d);
                let prep = predict::prepare(&c, &env);
                let p = wanted
                    .iter()
                    .any(|(o, _)| *o != Overlay::Luf)
                    .then(|| predict::evaluate(&c, &env, &prep, s.f_mhz));
                Some(wanted
                    .iter()
                    .map(|(o, _)| match (o, &p) {
                        (Overlay::Luf, _) => predict::luf_mhz(&c, &env, &prep, &luf_freqs)
                            .map(|v| v as f32)
                            .unwrap_or(f32::NAN),
                        (Overlay::NeededPower, Some(p)) if p.open() => {
                            (s.eirp_dbw + s.required_snr_db - p.snr_db) as f32
                        }
                        (Overlay::NeededPower, _) => f32::NAN,
                        (Overlay::Reach, Some(p)) => reach_value(p, s.required_snr_db),
                        (o, Some(p)) => overlay_value(*o, p),
                        _ => f32::NAN,
                    })
                    .collect())
            })
            .collect();
        let Some(cells) = cells else { return Vec::new() };
        wanted
            .iter()
            .enumerate()
            .map(|(w, (o, caption))| {
                let (vmin, vmax) = overlay_range(*o, s);
                Self {
                    n_az,
                    n_r,
                    overlay: *o,
                    values: cells.iter().map(|c| c[w]).collect(),
                    vmin,
                    vmax,
                    caption: caption.clone(),
                    difference: None,
                }
            })
            .collect()
    }

    /// Cell-by-cell statistic over grids of one quantity; cells without a
    /// value in a grid are left out of that cell's statistic.
    pub fn statistic(
        grids: &[&CoverageGrid],
        stat: fn(&mut [f32]) -> f32,
        caption: String,
        difference: bool,
    ) -> Option<Self> {
        let first = grids.first()?;
        let values = (0..first.values.len())
            .map(|k| {
                let mut v: Vec<f32> = grids
                    .iter()
                    .filter_map(|g| g.values.get(k).copied())
                    .filter(|v| v.is_finite())
                    .collect();
                if v.is_empty() {
                    f32::NAN
                } else {
                    v.sort_by(f32::total_cmp);
                    stat(&mut v)
                }
            })
            .collect();
        Some(Self {
            n_az: first.n_az,
            n_r: first.n_r,
            overlay: first.overlay,
            values,
            // Differences run from none to half the quantity's range.
            vmin: if difference { 0.0 } else { first.vmin },
            vmax: if difference {
                (first.vmax - first.vmin) / 2.0
            } else {
                first.vmax
            },
            caption,
            difference: difference.then(|| difference_unit(first.overlay)),
        })
    }

    /// The grid as a picture, one texel per cell: range steps across, bearings
    /// down. Drawn stretched over the map, it costs the same however fine
    /// the grid is.
    pub fn image(&self) -> egui::ColorImage {
        let mut rgba = Vec::with_capacity(self.values.len() * 4);
        for v in &self.values {
            rgba.extend_from_slice(&self.color(*v, 115).to_array());
        }
        egui::ColorImage::from_rgba_premultiplied([self.n_r, self.n_az], &rgba)
    }

    /// Bearings and range bands of the mesh the picture is stretched over.
    const MESH_AZ: usize = 360;
    const MESH_R: usize = 40;

    /// Draw the grid's picture (`texture`, from [`Self::image`]) inside the
    /// map disc. `radius_deg` is the range the grid was calculated for: the
    /// map may by now show less (the grid is cut at the rim) or more.
    pub fn draw(
        &self,
        painter: &Painter,
        view: &MapView,
        radius_deg: f64,
        texture: egui::TextureId,
    ) {
        let rim = view.radius_px;
        let full = (rim as f64 * radius_deg / view.max_c.to_degrees()) as f32;
        if full <= 0.0 {
            return;
        }
        let shown = full.min(rim);
        let mut mesh = Mesh::with_texture(texture);
        for i in 0..=Self::MESH_AZ {
            let frac = i as f32 / Self::MESH_AZ as f32;
            let dir = view.dir(frac as f64 * 360.0);
            for j in 0..=Self::MESH_R {
                let r = shown * j as f32 / Self::MESH_R as f32;
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: view.center_px + dir * r,
                    uv: Pos2::new(r / full, frac),
                    color: Color32::WHITE,
                });
            }
        }
        let n = (Self::MESH_R + 1) as u32;
        for i in 0..Self::MESH_AZ as u32 {
            for j in 0..Self::MESH_R as u32 {
                let k = i * n + j;
                mesh.add_triangle(k, k + n, k + 1);
                mesh.add_triangle(k + n, k + n + 1, k + 1);
            }
        }
        painter.add(Shape::mesh(mesh));
    }

    /// Draw the grid's picture on the Mercator map or the globe, stretched
    /// over the same bearings and ranges around `center`, out to `radius_deg`.
    pub fn draw_alt(
        &self,
        painter: &Painter,
        view: &MapView,
        center: LatLon,
        radius_deg: f64,
        texture: egui::TextureId,
    ) {
        // Bearings every 2°: the texture keeps the cells sharp between them.
        let (na, nr) = (Self::MESH_AZ / 2, Self::MESH_R);
        let corners: Vec<((Pos2, bool), Pos2)> = (0..=na)
            .flat_map(|i| (0..=nr).map(move |j| (i, j)))
            .map(|(i, j)| {
                let (fa, fr) = (i as f64 / na as f64, j as f64 / nr as f64);
                let p = crate::geo::destination(center, fa * 360.0, (radius_deg * fr).to_radians());
                let (pos, c) = view.project(p);
                ((pos, c <= view.max_c), Pos2::new(fr as f32, fa as f32))
            })
            .collect();
        let at = |i: usize, j: usize| corners[i * (nr + 1) + j];
        let mut mesh = Mesh::with_texture(texture);
        for i in 0..na {
            for j in 0..nr {
                let q = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
                crate::layers::fill_quad_alt(
                    view,
                    &mut mesh,
                    q.map(|c| c.0),
                    Color32::WHITE,
                    Some(q.map(|c| c.1)),
                );
            }
        }
        painter.add(Shape::mesh(mesh));
    }

    /// Colour bar with labels, anchored at the bottom-right corner of `area`.
    pub fn draw_legend(&self, painter: &Painter, area: Rect, style: &Style) {
        let w = 180.0;
        let h = 10.0;
        let x1 = area.right() - 12.0;
        let x0 = x1 - w;
        let y = area.bottom() - 30.0;
        let bar = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + h));
        painter.rect_filled(
            bar.expand2(Vec2::new(6.0, 24.0))
                .translate(Vec2::new(0.0, -8.0)),
            3.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        );
        match self.overlay {
            Overlay::Hops | Overlay::Echo | Overlay::Reach if self.difference.is_none() => {
                let labels: Vec<(&str, f32)> = if self.overlay == Overlay::Hops {
                    vec![("1", 1.0), ("2", 2.0), ("3", 3.0), ("4", 4.0), ("5+", 5.0)]
                } else if self.overlay == Overlay::Reach {
                    vec![("1", 1.0), ("2", 2.0), ("3", 3.0), ("4+", 4.0), ("no count", 0.0)]
                } else {
                    vec![("low", 0.0), ("moderate", 1.0), ("high", 2.0)]
                };
                let cw = w / labels.len() as f32;
                for (i, (name, v)) in labels.iter().enumerate() {
                    let r = Rect::from_min_size(
                        Pos2::new(x0 + i as f32 * cw, y),
                        Vec2::new(cw - 1.0, h),
                    );
                    painter.rect_filled(
                        r,
                        0.0,
                        overlay_color(self.overlay, *v, self.vmin, self.vmax, 220),
                    );
                    painter.text(
                        r.center_bottom() + Vec2::new(0.0, 2.0),
                        Align2::CENTER_TOP,
                        *name,
                        style.small_font.clone(),
                        Color32::from_gray(220),
                    );
                }
            }
            _ => {
                let n = 48;
                for i in 0..n {
                    let t = i as f32 / (n - 1) as f32;
                    let v = self.vmin + t * (self.vmax - self.vmin);
                    let r = Rect::from_min_size(
                        Pos2::new(x0 + t * (w - w / n as f32), y),
                        Vec2::new(w / n as f32 + 0.5, h),
                    );
                    painter.rect_filled(r, 0.0, self.color(v, 220));
                }
                let end = |v: f32| match self.difference {
                    Some(unit) => format!("{v:.0} {unit}"),
                    None => format_value(self.overlay, v),
                };
                painter.text(
                    Pos2::new(x0, y + h + 2.0),
                    Align2::LEFT_TOP,
                    end(self.vmin),
                    style.small_font.clone(),
                    Color32::from_gray(220),
                );
                painter.text(
                    Pos2::new(x1, y + h + 2.0),
                    Align2::RIGHT_TOP,
                    end(self.vmax),
                    style.small_font.clone(),
                    Color32::from_gray(220),
                );
            }
        }
        layers_label(
            painter,
            Pos2::new(x1, y - 3.0),
            Align2::RIGHT_BOTTOM,
            &self.caption,
            style,
            Color32::WHITE,
        );
    }
}

/// One H3 cell of a [`HexHist`].
pub struct HexCell {
    pub center: LatLon,
    /// Closed outline.
    pub outline: Vec<LatLon>,
    /// Map cells per value bin, all configurations together.
    pub counts: Vec<u32>,
    /// Map cells with no value (no mode).
    pub none: u32,
}

/// Histograms of one map quantity over H3 cells: in each H3 cell, how the
/// values of every configuration's map cells inside it are spread.
pub struct HexHist {
    pub overlay: Overlay,
    pub resolution: u8,
    /// Configurations counted.
    pub models: usize,
    /// Value bins: low and high edge, equal for a bin of one value.
    pub bins: Vec<(f32, f32)>,
    pub cells: Vec<HexCell>,
    index: std::collections::HashMap<h3o::CellIndex, usize>,
    vmin: f32,
    vmax: f32,
    pub caption: String,
}

impl HexHist {
    /// Average H3 edge lengths, km, resolutions 0 to 6.
    const EDGE_KM: [f64; 7] = [1107.7, 418.7, 158.2, 59.8, 22.6, 8.5, 3.2];

    /// The finest resolution whose cells stay large enough on the map to
    /// hold a histogram.
    pub fn resolution_for(radius_deg: f64) -> u8 {
        let radius_km = radius_deg.to_radians() * crate::geo::EARTH_RADIUS_KM;
        Self::EDGE_KM
            .iter()
            .rposition(|e| 2.0 * e >= 0.16 * radius_km)
            .unwrap_or(0) as u8
    }

    /// Bin the grids, all of one quantity and one map, into H3 cells.
    pub fn build(
        grids: &[&CoverageGrid],
        center: LatLon,
        radius_deg: f64,
        caption: impl Fn(u8) -> String,
    ) -> Option<Self> {
        let first = grids.first()?;
        let overlay = first.overlay;
        let resolution = Self::resolution_for(radius_deg);
        let res = h3o::Resolution::try_from(resolution).ok()?;
        let bins: Vec<(f32, f32)> = match overlay {
            Overlay::Hops => (1..=5).map(|v| (v as f32, v as f32)).collect(),
            Overlay::Reach => (0..=4).map(|v| (v as f32, v as f32)).collect(),
            Overlay::Echo => (0..=2).map(|v| (v as f32, v as f32)).collect(),
            _ => {
                let n = 6;
                let step = (first.vmax - first.vmin) / n as f32;
                (0..n)
                    .map(|k| (first.vmin + k as f32 * step, first.vmin + (k + 1) as f32 * step))
                    .collect()
            }
        };
        let bin_of = |v: f32| -> usize {
            let (lo, hi) = (bins[0], bins[bins.len() - 1]);
            if lo.0 == lo.1 {
                (v.round().clamp(lo.0, hi.0) - lo.0) as usize
            } else {
                (((v - lo.0) / (lo.1 - lo.0)).floor().max(0.0) as usize).min(bins.len() - 1)
            }
        };
        let mut index = std::collections::HashMap::new();
        let mut cells: Vec<HexCell> = Vec::new();
        for i in 0..first.n_az {
            for j in 0..first.n_r {
                // The middle of the map cell decides its H3 cell.
                let p = crate::geo::destination(
                    center,
                    (i as f64 + 0.5) * 360.0 / first.n_az as f64,
                    (radius_deg * (j as f64 + 0.5) / first.n_r as f64).to_radians(),
                );
                let Ok(ll) = h3o::LatLng::new(p.lat, p.lon) else {
                    continue;
                };
                let cell = ll.to_cell(res);
                let k = *index.entry(cell).or_insert_with(|| {
                    let c = h3o::LatLng::from(cell);
                    let mut outline: Vec<LatLon> = cell
                        .boundary()
                        .iter()
                        .map(|v| LatLon::new(v.lat(), v.lng()))
                        .collect();
                    outline.extend(outline.first().copied());
                    cells.push(HexCell {
                        center: LatLon::new(c.lat(), c.lng()),
                        outline,
                        counts: vec![0; bins.len()],
                        none: 0,
                    });
                    cells.len() - 1
                });
                for g in grids {
                    match g.values.get(i * first.n_r + j) {
                        Some(v) if v.is_finite() => cells[k].counts[bin_of(*v)] += 1,
                        _ => cells[k].none += 1,
                    }
                }
            }
        }
        Some(Self {
            overlay,
            resolution,
            models: grids.len(),
            bins,
            cells,
            index,
            vmin: first.vmin,
            vmax: first.vmax,
            caption: caption(resolution),
        })
    }

    fn bin_color(&self, k: usize, alpha: u8) -> Color32 {
        let (lo, hi) = self.bins[k];
        overlay_color(self.overlay, (lo + hi) / 2.0, self.vmin, self.vmax, alpha)
    }

    /// What a bin holds, with its unit.
    pub fn bin_label(&self, k: usize) -> String {
        let (lo, hi) = self.bins[k];
        if lo != hi {
            return format!(
                "{} to {}",
                format_value(self.overlay, lo),
                format_value(self.overlay, hi)
            );
        }
        let last = k + 1 == self.bins.len();
        match self.overlay {
            Overlay::Hops if last => "5 or more hops".to_owned(),
            Overlay::Reach if last => "4 or more hops".to_owned(),
            Overlay::Reach if k == 0 => "open, hops not counted".to_owned(),
            Overlay::Reach => format!("{} hop{}", lo as i32, if lo == 1.0 { "" } else { "s" }),
            Overlay::Echo => format!("{} echo risk", format_value(self.overlay, lo)),
            _ => format_value(self.overlay, lo),
        }
    }

    /// Outlines of the H3 cells, each with its histogram inside where the
    /// cell is large enough on screen.
    pub fn draw(&self, painter: &Painter, view: &MapView, style: &Style) {
        let outline = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 150));
        for cell in &self.cells {
            crate::layers::draw_path(painter, view, &cell.outline, outline, 2.0);
            let Some(c) = view.to_screen(cell.center) else {
                continue;
            };
            // The largest circle about the centre that stays inside the cell.
            let mut r = f32::MAX;
            for v in &cell.outline {
                match view.to_screen(*v) {
                    Some(p) => r = r.min((p - c).length()),
                    None => r = 0.0,
                }
            }
            let r = r * 0.62;
            let most = cell.counts.iter().copied().max().unwrap_or(0);
            if !(9.0..2000.0).contains(&r) || most == 0 {
                continue;
            }
            let (w, h) = (2.0 * r, 1.3 * r);
            let base = c + Vec2::new(-r, h / 2.0);
            painter.rect_filled(
                Rect::from_min_size(base - Vec2::new(1.0, h + 1.0), Vec2::new(w + 2.0, h + 2.0)),
                1.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 110),
            );
            let bw = w / self.bins.len() as f32;
            for (k, n) in cell.counts.iter().enumerate() {
                if *n == 0 {
                    continue;
                }
                let bh = (h * *n as f32 / most as f32).max(1.5);
                let bar = Rect::from_min_max(
                    base + Vec2::new(k as f32 * bw + 0.5, -bh),
                    base + Vec2::new((k + 1) as f32 * bw - 0.5, 0.0),
                );
                painter.rect_filled(bar, 0.0, self.bin_color(k, 240));
            }
            painter.line_segment(
                [base, base + Vec2::new(w, 0.0)],
                Stroke::new(1.0, Color32::from_gray(230)),
            );
            if r > 34.0 {
                painter.text(
                    base + Vec2::new(1.0, -h),
                    Align2::LEFT_TOP,
                    crate::i18n::msg("max {0}", &[&most]),
                    style.small_font.clone(),
                    Color32::from_gray(235),
                );
            }
        }
    }

    /// The caption, and the bins with their colours, at the bottom-right
    /// corner of `area`.
    pub fn draw_legend(&self, painter: &Painter, area: Rect, style: &Style) {
        let x1 = area.right() - 12.0;
        let mut y = area.bottom() - 30.0;
        let rows: Vec<String> = (0..self.bins.len()).map(|k| self.bin_label(k)).collect();
        let h = 15.0 * rows.len() as f32 + 22.0;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x1 - 186.0, y - h), Pos2::new(x1 + 6.0, y + 6.0)),
            3.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        );
        for (k, text) in rows.iter().enumerate().rev() {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x1 - 12.0, y - 12.0), Vec2::splat(11.0)),
                0.0,
                self.bin_color(k, 240),
            );
            painter.text(
                Pos2::new(x1 - 18.0, y - 6.0),
                Align2::RIGHT_CENTER,
                text,
                style.small_font.clone(),
                Color32::from_gray(225),
            );
            y -= 15.0;
        }
        layers_label(
            painter,
            Pos2::new(x1, y - 3.0),
            Align2::RIGHT_BOTTOM,
            &self.caption,
            style,
            Color32::WHITE,
        );
    }

    /// The histogram of the H3 cell at `p`, as lines of text: every bin with
    /// its count.
    pub fn hover_lines(&self, p: LatLon) -> Option<Vec<String>> {
        let res = h3o::Resolution::try_from(self.resolution).ok()?;
        let id = h3o::LatLng::new(p.lat, p.lon).ok()?.to_cell(res);
        let cell = &self.cells[*self.index.get(&id)?];
        let cells = |n: u32| format!("{n} map cell{}", if n == 1 { "" } else { "s" });
        let total: u32 = cell.counts.iter().sum::<u32>() + cell.none;
        let mut out = vec![
            format!("H3 cell {id} (resolution {})", self.resolution),
            format!(
                "{} from {} configuration{}",
                cells(total),
                self.models,
                if self.models == 1 { "" } else { "s" }
            ),
        ];
        for (k, n) in cell.counts.iter().enumerate() {
            out.push(format!("{}: {}", self.bin_label(k), cells(*n)));
        }
        if cell.none > 0 {
            out.push(format!("no value: {}", cells(cell.none)));
        }
        Some(out)
    }
}

fn layers_label(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    style: &Style,
    color: Color32,
) {
    crate::layers::label(painter, pos, anchor, text, &style.small_font, color);
}

// ---------------------------------------------------------------- slice

/// A reflection point between two mirror hops.
pub struct SliceBounce {
    pub d_km: f64,
    pub text: String,
    pub tag: String,
    /// The loss the model takes instead, when it does not use the ground
    /// constants.
    pub unused: Option<String>,
}

/// Mark the ground reflection points and say what the ground is at each.
/// Points that several models share are described once per distinct ground.
/// Returns a note naming the models whose ground loss ignores the constants.
pub fn draw_bounces(
    painter: &Painter,
    view: &SliceView,
    bounces: &[SliceBounce],
    style: &Style,
    labels: &mut Labeler,
) -> Option<String> {
    let color = Color32::from_rgb(225, 190, 130);
    // Per point: each distinct ground text and the models that gave it.
    type Texts<'a> = Vec<(String, Vec<&'a str>)>;
    let mut points: Vec<(f64, Texts)> = Vec::new();
    for b in bounces {
        let k = match points.iter().position(|(d, _)| (d - b.d_km).abs() < 1.0) {
            Some(k) => k,
            None => {
                points.push((b.d_km, Vec::new()));
                points.len() - 1
            }
        };
        let texts = &mut points[k].1;
        let j = match texts.iter().position(|(t, _)| *t == b.text) {
            Some(j) => j,
            None => {
                texts.push((b.text.clone(), Vec::new()));
                texts.len() - 1
            }
        };
        let tag = b.tag.as_str();
        if !texts[j].1.contains(&tag) {
            texts[j].1.push(tag);
        }
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, texts) in &points {
        // Mirror hops meet the ground at zero height.
        let gp = view.to_screen(*d, 0.0);
        let up = view.up(*d);
        let side = Vec2::new(-up.y, up.x);
        painter.add(Shape::convex_polygon(
            vec![gp, gp - up * 9.0 + side * 5.0, gp - up * 9.0 - side * 5.0],
            color,
            Stroke::new(1.0, Color32::BLACK),
        ));
        for (text, tags) in texts {
            // The models are named only where they disagree about the ground.
            let text = if texts.len() > 1 && !tags.is_empty() {
                format!("{}: {text}", tags.join(", "))
            } else {
                text.clone()
            };
            for step in 0..10 {
                let pos = gp + up * (6.0 + 13.0 * step as f32);
                if labels.place(
                    painter,
                    pos,
                    Align2::CENTER_BOTTOM,
                    &text,
                    &style.small_font,
                    color,
                ) {
                    if step > 0 {
                        // A leader back to the point the label belongs to.
                        painter.line_segment(
                            [gp, pos],
                            Stroke::new(1.0, color),
                        );
                    }
                    break;
                }
            }
        }
    }
    let mut unused: Vec<String> = Vec::new();
    for b in bounces {
        if let Some(loss) = &b.unused {
            let who = format!("{} ({loss})", b.tag);
            if !unused.contains(&who) {
                unused.push(who);
            }
        }
    }
    if bounces.is_empty() {
        None
    } else if unused.is_empty() {
        Some("triangles: ground at the reflection points, as used for the reflection loss".to_owned())
    } else {
        Some(format!(
            "triangles: ground at the reflection points; not used for the loss by {}",
            unused.join(", ")
        ))
    }
}

/// The distances along the slice path the layers are taken at, km.
pub fn slice_distances(max_km: f64) -> Vec<f64> {
    let n = 96;
    (0..n).map(|i| max_km * i as f64 / (n - 1) as f64).collect()
}

/// One layer's bands (or height line) along the slice, with up to three
/// labels; the first label placed carries the source's name.
#[allow(clippy::too_many_arguments)]
fn draw_track(
    painter: &Painter,
    view: &SliceView,
    h_max_km: f64,
    d_km: &[f64],
    labels: &mut Labeler,
    small: &egui::FontId,
    layer: Layer,
    bands: &[Option<Band>],
    line: bool,
    name: &str,
    label_at: &dyn Fn(usize) -> &'static str,
    hover: &mut Hover,
    line_color: Option<Color32>,
) {
    let n = d_km.len();
    let (r, g, b, fo_full, alpha) = match layer {
        Layer::D => (230, 140, 60, 0.5, 150.0),
        Layer::E => (120, 230, 140, 4.5, 150.0),
        Layer::F1 => (140, 200, 255, 6.0, 130.0),
        Layer::F2 => (150, 120, 255, 14.0, 170.0),
    };
    let shade = |fo: f64| {
        Color32::from_rgba_unmultiplied(r, g, b, ((fo / fo_full).clamp(0.0, 1.0) * alpha) as u8)
    };
    let text_color = Color32::from_rgb(
        r.saturating_add(40),
        g.saturating_add(30),
        b.saturating_add(20),
    );
    let text_color = line_color.unwrap_or(text_color);
    if let Some((d, h)) = hover.pos.and_then(|pos| view.unproject(pos)) {
        let i = d_km.partition_point(|&x| x < d).clamp(1, n - 1);
        if let (Some(a), Some(b)) = (bands[i - 1], bands[i]) {
            let t = (d - d_km[i - 1]) / (d_km[i] - d_km[i - 1]);
            let lerp = |x: f64, y: f64| x + (y - x) * t;
            let (hm, lo, hi, fo) = (
                lerp(a.hm, b.hm),
                lerp(a.lo, b.lo),
                lerp(a.hi, b.hi),
                lerp(a.fo, b.fo),
            );
            let visible = if line {
                a.hm.max(b.hm) <= h_max_km
                    && hover
                        .segment(
                            view.to_screen(d_km[i - 1], a.hm),
                            view.to_screen(d_km[i], b.hm),
                            5.,
                        )
                        .is_some()
            } else {
                lo <= h_max_km
                    && hover
                        .segment(
                            view.to_screen(d, lo.max(0.)),
                            view.to_screen(d, hi.min(h_max_km)),
                            2.,
                        )
                        .is_some()
            };
            if visible && h.is_finite() {
                let extent = if line {
                    String::new()
                } else {
                    format!(" · {lo:.1}–{hi:.1} km")
                };
                let what = label_at(if t < 0.5 { i - 1 } else { i });
                hover.details.push(format!(
                    "{name} · {what} peak {hm:.1} km · {fo:.3} MHz{extent}"
                ));
            }
        }
    }
    if line {
        let stroke = Stroke::new(2.0, text_color);
        for (w, d) in bands.windows(2).zip(d_km.windows(2)) {
            let (Some(p0), Some(p1)) = (w[0], w[1]) else { continue };
            if p0.hm > h_max_km || p1.hm > h_max_km {
                continue;
            }
            painter.line_segment([view.to_screen(d[0], p0.hm), view.to_screen(d[1], p1.hm)], stroke);
        }
    } else {
        let spans: Vec<Option<(f64, f64, Color32)>> = bands
            .iter()
            .map(|b| b.map(|b| (b.lo, b.hi, shade(b.fo))))
            .collect();
        painter.add(Shape::mesh(band_mesh(view, h_max_km, d_km, &spans)));
        // Thin F1 bands can sit directly against F2. Mark the actual F1 peak.
        if layer == Layer::F1 {
            for (w, d) in bands.windows(2).zip(d_km.windows(2)) {
                let (Some(a), Some(b)) = (w[0], w[1]) else {
                    continue;
                };
                if a.hm.max(b.hm) <= h_max_km {
                    painter.line_segment(
                        [view.to_screen(d[0], a.hm), view.to_screen(d[1], b.hm)],
                        Stroke::new(1.3, text_color),
                    );
                }
            }
        }
    }
    // Tried at many places along the path so that they find room among the
    // distance labels.
    let mut placed = 0;
    let mut last_k: Option<usize> = None;
    for step in 1..24 {
        if placed == 3 {
            break;
        }
        let k = (n * step / 24).min(n - 1);
        if last_k.is_some_and(|l| k < l + n / 6) {
            continue;
        }
        let Some(bd) = bands.get(k).copied().flatten() else { continue };
        let fo = if layer == Layer::D { format!("{:.2}", bd.fo) } else { format!("{:.1}", bd.fo) };
        let what = label_at(k);
        let text = if placed == 0 {
            format!("{name}: {what} {fo} MHz @ {:.0} km", bd.hm)
        } else {
            format!("{what} {fo} MHz @ {:.0} km", bd.hm)
        };
        let (at, align) = if layer == Layer::F2 {
            ((bd.hi + 15.0).min(h_max_km), Align2::CENTER_BOTTOM)
        } else {
            (bd.hm.min(h_max_km), Align2::CENTER_CENTER)
        };
        if labels.place(painter, view.to_screen(d_km[k], at), align, &text, small, text_color) {
            placed += 1;
            last_k = Some(k);
        }
    }
}

/// A band along the slice: one quad strip, broken where a span is missing.
fn band_mesh(view: &SliceView, h_max_km: f64, d_km: &[f64], spans: &[Option<(f64, f64, Color32)>]) -> Mesh {
    let mut mesh = Mesh::default();
    let mut joined = false;
    for (d, span) in d_km.iter().zip(spans) {
        let Some((lo, hi, c)) = *span else {
            joined = false;
            continue;
        };
        let (l, h) = (lo.max(0.0).min(h_max_km), hi.min(h_max_km));
        if h <= l {
            joined = false;
            continue;
        }
        let k = mesh.vertices.len() as u32;
        mesh.colored_vertex(view.to_screen(*d, l), c);
        mesh.colored_vertex(view.to_screen(*d, h), c);
        if joined {
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
        joined = true;
    }
    mesh
}

/// The picker and the plot share the order of selected comparison lines.
pub fn comparison_color(index: usize) -> Color32 {
    let colors = [
        Color32::LIGHT_BLUE,
        Color32::GOLD,
        Color32::LIGHT_RED,
        Color32::LIGHT_GREEN,
        Color32::from_rgb(227, 151, 255),
    ];
    colors[index % colors.len()]
}

pub fn draw_layers(
    layers: &[LayerView],
    painter: &Painter,
    view: &SliceView,
    max_km: f64,
    h_max_km: f64,
    style: &Style,
    labels: &mut Labeler,
    hover: &mut Hover,
) {
    if layers.is_empty() {
        return;
    }
    let d_km = slice_distances(max_km);
    let small = &style.small_font;
    for layer in layers {
        let LayerView {
            row,
            name,
            bands,
            comparison,
            f1,
        } = layer;
        let line = comparison.is_some();
        let color = comparison.map(comparison_color);
        let row = *row;
        let split = |k: usize| {
            f1.as_ref()
                .is_some_and(|f| f.get(k).copied().flatten().is_some())
        };
        let main = row.band();
        // The F2 part is called F where the layer is not split there.
        let main_label = |k: usize| {
            if row == SliceLayer::F && !split(k) {
                "F"
            } else {
                main.label()
            }
        };
        // Where the F layer is split, F1 takes the part below a boundary
        // and F2 the part above it, so the two never overlap: the
        // boundary is the top of the F1 band, kept between hmF1 and
        // halfway from hmF1 to hmF2.
        let (bands, f1): (Vec<Option<Band>>, Option<Vec<Option<Band>>>) = match f1 {
            Some(f1) if !line => {
                let mut f2 = bands.clone();
                let mut f1 = f1.clone();
                for (a, b) in f2.iter_mut().zip(f1.iter_mut()) {
                    let (Some(top), Some(low)) = (a.as_mut(), b.as_mut()) else {
                        continue;
                    };
                    if low.hm >= top.hm {
                        *b = None;
                        continue;
                    }
                    let cut = low.hi.clamp(low.hm, 0.5 * (low.hm + top.hm));
                    low.hi = cut;
                    top.lo = top.lo.max(cut);
                    if low.lo >= low.hi {
                        low.lo = low.hm - (low.hi - low.hm).max(5.0);
                    }
                }
                (f2, Some(f1))
            }
            other => (bands.clone(), other.clone()),
        };
        draw_track(
            painter,
            view,
            h_max_km,
            &d_km,
            labels,
            small,
            main,
            &bands,
            line,
            name,
            &main_label,
            hover,
            color,
        );
        if let Some(f1) = &f1 {
            draw_track(
                painter,
                view,
                h_max_km,
                &d_km,
                labels,
                small,
                Layer::F1,
                f1,
                line,
                name,
                &|_| "F1",
                hover,
                color,
            );
        }
    }
}

/// Schematic reflections at the layer heights from a propagation prediction.
/// Share the exact prediction used in the results panel.
pub struct MirrorHops {
    prediction: Arc<Prediction>,
    target_km: f64,
    required_snr_db: f64,
    tag: String,
    /// Ground at each reflection, keyed by hop count.
    grounds: Vec<(u32, Vec<predict::Ground>)>,
    ground_loss: predict::GroundLoss,
    ground_fixed_db: f64,
}

/// Conductivity as text: mS/m below 1 S/m.
pub fn format_sigma(sigma: f64) -> String {
    let (v, unit) = if sigma >= 1.0 {
        (sigma, "S/m")
    } else {
        (sigma * 1000.0, "mS/m")
    };
    if v >= 10.0 || (v - v.round()).abs() < 0.05 {
        format!("{v:.0} {unit}")
    } else {
        format!("{v:.1} {unit}")
    }
}

impl MirrorHops {
    pub fn new(
        tag: String,
        c: &Circuit,
        env: &ModelEnv<'_>,
        prediction: Arc<Prediction>,
    ) -> Self {
        let mut grounds: Vec<(u32, Vec<predict::Ground>)> = Vec::new();
        for m in prediction.modes.iter().filter(|m| m.blocked.is_none()) {
            if m.hops > 1 && !grounds.iter().any(|(n, _)| *n == m.hops) {
                let at = (1..m.hops)
                    .map(|i| {
                        predict::ground_at(env, c.point_at(c.dist_km * i as f64 / m.hops as f64))
                    })
                    .collect();
                grounds.push((m.hops, at));
            }
        }
        Self {
            grounds,
            ground_loss: c.method.ground,
            ground_fixed_db: c.method.ground_fixed_db,
            prediction,
            target_km: c.dist_km,
            required_snr_db: c.required_snr_db,
            tag,
        }
    }

    /// What the ground is at a reflection point, and whether the method's
    /// ground loss uses it.
    fn ground_text(&self, g: &predict::Ground) -> String {
        let source = g.source();
        format!("σ {} εr {:.0} {source}", format_sigma(g.sigma), g.eps_r)
    }

    /// What the method's ground loss is when it does not come from the
    /// ground constants; None when it does.
    fn ground_unused(&self) -> Option<String> {
        match self.ground_loss {
            predict::GroundLoss::Fresnel => None,
            predict::GroundLoss::Fixed => {
                Some(format!("{:.1} dB per reflection", self.ground_fixed_db))
            }
            predict::GroundLoss::LandSea => Some("2 dB on land, 0.5 dB on sea".to_owned()),
        }
    }

    /// Draw each mode and collect its ground reflections for the slice labels.
    pub fn draw(
        &self,
        painter: &Painter,
        view: &SliceView,
        h_max_km: f64,
        style: &Style,
        labels: &mut Labeler,
        bounces: &mut Vec<SliceBounce>,
        hover: &mut Hover,
    ) {
        let small = &style.small_font;
        let p = &self.prediction;
        // Only modes within 25 dB of the strongest are worth drawing.
        let floor = p
            .best_mode()
            .map(|b| b.p_rx_dbw - 25.0)
            .unwrap_or(f64::NEG_INFINITY);
        let mut order: Vec<usize> = (0..p.modes.len())
            .filter(|&i| p.modes[i].blocked.is_none() && p.modes[i].p_rx_dbw >= floor)
            .collect();
        // Draw weak modes first so the best one ends on top.
        order.sort_by(|&a, &b| p.modes[a].p_rx_dbw.total_cmp(&p.modes[b].p_rx_dbw));
        // Strongest first, so a shared reflection point is described once.
        for &i in order.iter().rev() {
            let m = &p.modes[i];
            let Some((_, at)) = self.grounds.iter().find(|(n, _)| *n == m.hops) else {
                continue;
            };
            for (k, g) in at.iter().enumerate() {
                let d = self.target_km * (k + 1) as f64 / m.hops as f64;
                if bounces
                    .iter()
                    .any(|b| b.tag == self.tag && (b.d_km - d).abs() < 1.0)
                {
                    continue;
                }
                bounces.push(SliceBounce {
                    d_km: d,
                    text: self.ground_text(g),
                    tag: self.tag.clone(),
                    unused: self.ground_unused(),
                });
            }
        }
        for i in order {
            let m = &p.modes[i];
            let hop = self.target_km / m.hops as f64;
            let margin = m.snr_db - self.required_snr_db;
            let (color, width) = if m.screened {
                (Color32::from_rgba_unmultiplied(160, 160, 160, 110), 1.0)
            } else if margin >= 10.0 {
                (Color32::from_rgb(90, 230, 120), 2.0)
            } else if margin >= 0.0 {
                (Color32::from_rgb(240, 210, 70), 1.8)
            } else {
                (Color32::from_rgba_unmultiplied(240, 90, 90, 200), 1.4)
            };
            let is_best = p.best == Some(i);
            let width = if is_best { width + 1.2 } else { width };
            let mut pts = Vec::new();
            let per_leg = 12;
            for hop_i in 0..m.hops {
                let d0 = hop * hop_i as f64;
                for k in 0..=2 * per_leg {
                    let t = k as f64 / (2 * per_leg) as f64; // 0..1 along the hop
                    let h = m.height_km.min(h_max_km) * (1.0 - (2.0 * t - 1.0).abs());
                    pts.push(view.to_screen(d0 + hop * t, h));
                }
            }
            if hover.pos.is_some()
                && pts
                    .windows(2)
                    .any(|w| hover.segment(w[0], w[1], 4.0).is_some())
            {
                hover.details.push(format!(
                    "{} {} · {:.2} MHz · {:.1}° · {:.1} km · SNR {:+.1} dB{}",
                    self.tag,
                    m.name(),
                    p.f_mhz,
                    m.takeoff_deg,
                    m.height_km,
                    m.snr_db,
                    if m.screened { " · screened" } else { "" }
                ));
            }
            if m.screened {
                painter.add(Shape::dashed_line(
                    &pts,
                    Stroke::new(width, color),
                    5.0,
                    4.0,
                ));
            } else {
                painter.add(Shape::line(pts, Stroke::new(width, color)));
            }
            let name = format!("{} {}", self.tag, m.name());
            let txt = if m.screened {
                format!("{name} {}", m.closed.unwrap_or("E-screened"))
            } else {
                format!(
                    "{} {:.0}° SNR {:+.0} dB{}",
                    name,
                    m.takeoff_deg,
                    m.snr_db,
                    if is_best { " (strongest)" } else { "" }
                )
            };
            // The first free spot among the hop apexes, above or below the hop.
            'place: for hop_i in 0..m.hops {
                let apex =
                    view.to_screen(hop * (hop_i as f64 + 0.5), m.height_km.min(h_max_km));
                for (offset, anchor) in [
                    (Vec2::new(8.0, -4.0), Align2::LEFT_BOTTOM),
                    (Vec2::new(8.0, 16.0), Align2::LEFT_TOP),
                    (Vec2::new(-8.0, -4.0), Align2::RIGHT_BOTTOM),
                ] {
                    if labels.place(painter, apex + offset, anchor, &txt, small, color) {
                        break 'place;
                    }
                }
            }
        }
        if let Some(c) = &p.composite {
            // The long-path formula predicts signal strength for the whole path.
            let txt = format!(
                "{} · P.533 § 5.3 formula {:.0} % · fM {:.1}  fL {:.1} MHz, SNR {:+.0} dB (mirror hops shown)",
                self.tag,
                c.prep.weight * 100.0,
                c.prep.f_m,
                c.prep.f_l,
                p.snr_db,
            );
            for frac in [0.5, 0.3, 0.7, 0.15, 0.85] {
                for h in [0.95, 0.6, 0.3] {
                    if labels.place(
                        painter,
                        view.to_screen(self.target_km * frac, h_max_km * h),
                        Align2::CENTER_CENTER,
                        &txt,
                        small,
                        Color32::from_rgb(230, 230, 160),
                    ) {
                        return;
                    }
                }
            }
        } else if p.best.is_none() {
            labels.place(
                painter,
                view.to_screen(self.target_km / 2.0, (h_max_km * 0.5).min(200.0)),
                Align2::CENTER_CENTER,
                &format!(
                    "{} · no open mode at {:.1} MHz",
                    self.tag,
                    p.f_mhz
                ),
                small,
                Color32::from_rgb(240, 120, 120),
            );
        }
    }
}

// ---------------------------------------------------------------- day table

pub const TABLE_LEFT: f32 = 46.0;
pub const TABLE_BOTTOM: f32 = 16.0;
pub const TABLE_TOP: f32 = 6.0;

/// Draw the hour × frequency table; returns the hovered (hour, frequency index).
#[allow(clippy::too_many_arguments)]
pub fn draw_day_table(
    painter: &Painter,
    rect: Rect,
    t: &DayTable,
    quantity: Overlay,
    s: &ModelSettings,
    now_hour: f64,
    selected: (u32, f64),
    hover: Option<Pos2>,
    style: &Style,
    stat: Option<&TableStat>,
) -> Option<(usize, usize)> {
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + TABLE_LEFT, rect.top() + TABLE_TOP),
        Pos2::new(rect.right() - 8.0, rect.bottom() - TABLE_BOTTOM),
    );
    if plot.width() < 40.0 || plot.height() < 30.0 {
        return None;
    }
    painter.rect_filled(plot, 0.0, Color32::from_rgb(16, 18, 24));
    let nh = t.grid.len();
    let nf = t.freqs.len();
    let (f0, f1) = (s.f_min, s.f_max);
    let x_of = |h: f64| plot.left() + (h / nh as f64) as f32 * plot.width();
    let y_of = |f: f64| plot.bottom() - ((f - f0) / (f1 - f0)) as f32 * plot.height();
    let (vmin, vmax) = overlay_range(quantity, s);
    let df = if nf > 1 {
        (f1 - f0) / (nf - 1) as f64
    } else {
        f1 - f0
    };
    for (h, row) in t.grid.iter().enumerate() {
        for (k, p) in row.iter().enumerate() {
            let v = match stat {
                Some(s) => s.values[h][k],
                None => overlay_value(quantity, p),
            };
            if !v.is_finite() {
                continue;
            }
            let r = Rect::from_min_max(
                Pos2::new(x_of(h as f64), y_of(p.f_mhz + df / 2.0)),
                Pos2::new(x_of(h as f64 + 1.0), y_of(p.f_mhz - df / 2.0)),
            );
            let r = r.intersect(plot);
            let color = if stat.is_some_and(|s| s.difference.is_some()) {
                let t = (v / ((vmax - vmin) / 2.0).max(1e-6)).clamp(0.0, 1.0);
                rgb(spectral(t), 230)
            } else {
                overlay_color(quantity, v, vmin, vmax, 230)
            };
            painter.rect_filled(r, 0.0, color);
        }
    }
    // Frequency grid and labels.
    let fstep = if f1 - f0 > 20.0 {
        5.0
    } else if f1 - f0 > 8.0 {
        2.0
    } else {
        1.0
    };
    let mut f = (f0 / fstep).ceil() * fstep;
    let grid = Stroke::new(0.5, Color32::from_rgba_unmultiplied(255, 255, 255, 40));
    while f <= f1 + 1e-9 {
        let y = y_of(f);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            grid,
        );
        painter.text(
            Pos2::new(plot.left() - 4.0, y),
            Align2::RIGHT_CENTER,
            format!("{f:.0}"),
            style.small_font.clone(),
            Color32::from_gray(170),
        );
        f += fstep;
    }
    painter.text(
        Pos2::new(rect.left() + 2.0, plot.top()),
        Align2::LEFT_TOP,
        "MHz",
        style.small_font.clone(),
        Color32::from_gray(170),
    );
    for h in (0..=nh).step_by(3) {
        let x = x_of(h as f64);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            grid,
        );
        if h < nh {
            painter.text(
                Pos2::new(x + 2.0, plot.bottom() + 2.0),
                Align2::LEFT_TOP,
                format!("{h:02}Z"),
                style.small_font.clone(),
                Color32::from_gray(170),
            );
        }
    }
    // MUF / FOT / LUF curves at hour centres.
    // Curves break where a value is missing (e.g. no LUF when nothing is usable).
    let curve = |vals: Vec<Option<f64>>, color: Color32, label: &str, label_at_start: bool| {
        let mut run: Vec<Pos2> = Vec::new();
        let mut first: Option<Pos2> = None;
        let mut last: Option<Pos2> = None;
        let flush = |run: &mut Vec<Pos2>| {
            if run.len() >= 2 {
                painter.add(Shape::line(run.clone(), Stroke::new(1.8, color)));
            } else if let Some(p) = run.first() {
                painter.circle_filled(*p, 2.0, color);
            }
            run.clear();
        };
        for (h, v) in vals.iter().enumerate() {
            match v {
                Some(v) => {
                    let p = Pos2::new(x_of(h as f64 + 0.5), y_of(v.clamp(f0, f1)));
                    first.get_or_insert(p);
                    last = Some(p);
                    run.push(p);
                }
                None => flush(&mut run),
            }
        }
        flush(&mut run);
        let (anchor_pt, align, dx) = if label_at_start {
            (first, Align2::RIGHT_CENTER, -4.0)
        } else {
            (last, Align2::LEFT_CENTER, 4.0)
        };
        if let Some(p) = anchor_pt {
            painter.text(
                p + Vec2::new(dx, 0.0),
                align,
                label,
                style.small_font.clone(),
                color,
            );
        }
    };
    let (muf, fot, luf) = match stat {
        Some(s) => (&s.muf, &s.fot, &s.luf),
        None => (&t.muf, &t.fot, &t.luf),
    };
    curve(
        muf.iter().map(|v| (*v > 0.0).then_some(*v)).collect(),
        Color32::from_rgb(255, 90, 90),
        "MUF",
        false,
    );
    curve(
        fot.iter().map(|v| (*v > 0.0).then_some(*v)).collect(),
        Color32::from_rgb(120, 255, 140),
        "FOT",
        false,
    );
    curve(luf.clone(), Color32::from_rgb(120, 170, 255), "LUF", true);
    // Now and the selected hour/frequency.
    let xn = x_of(now_hour);
    painter.line_segment(
        [Pos2::new(xn, plot.top()), Pos2::new(xn, plot.bottom())],
        Stroke::new(1.0, Color32::WHITE),
    );
    painter.text(
        Pos2::new(xn + 3.0, plot.top() + 2.0),
        Align2::LEFT_TOP,
        tr("now"),
        style.small_font.clone(),
        Color32::WHITE,
    );
    let sel = Pos2::new(
        x_of(selected.0 as f64 + 0.5),
        y_of(selected.1.clamp(f0, f1)),
    );
    painter.circle_stroke(sel, 5.0, Stroke::new(1.5, Color32::from_rgb(80, 220, 255)));
    painter.rect_stroke(
        plot,
        0.0,
        Stroke::new(0.6, Color32::from_gray(80)),
        egui::StrokeKind::Outside,
    );

    hover.filter(|p| plot.contains(*p)).map(|p| {
        let h = (((p.x - plot.left()) / plot.width()) * nh as f32)
            .floor()
            .clamp(0.0, nh as f32 - 1.0) as usize;
        let f = f0 + ((plot.bottom() - p.y) / plot.height()) as f64 * (f1 - f0);
        let k = (((f - f0) / df).round().max(0.0) as usize).min(nf - 1);
        painter.circle_filled(
            Pos2::new(x_of(h as f64 + 0.5), y_of(t.freqs[k])),
            3.0,
            Color32::WHITE,
        );
        (h, k)
    })
}

/// A statistic across several configurations' hour × frequency tables:
/// drawn in place of one table's own values and curves.
pub struct TableStat {
    /// `values[hour][freq]`; NaN where no configuration has a value.
    pub values: Vec<Vec<f32>>,
    pub muf: Vec<f64>,
    pub fot: Vec<f64>,
    pub luf: Vec<Option<f64>>,
    /// Set for a statistic that measures how far the configurations differ
    /// (standard deviation, spread): its unit. Such a table is coloured on a
    /// plain scale from zero to half the quantity's range and has no curves.
    pub difference: Option<&'static str>,
}

/// Human-readable lines describing a prediction.
pub fn summary_lines(p: &Prediction) -> Vec<String> {
    let mut v = Vec::new();
    v.push(format!(
        "{:.1} MHz   MUF {:.1}  FOT {:.1}  HPF {:.1} MHz",
        p.f_mhz, p.muf_mhz, p.fot_mhz, p.hpf_mhz
    ));
    match p.best_mode() {
        Some(m) => {
            v.push(format!(
                "signal {:.0} dBm   noise {:.0} dBm{}   SNR {:+.0} dB   reliability {:.0} %",
                p.signal_dbw.unwrap_or(m.p_rx_dbw) + 30.0,
                p.noise_dbw + 30.0,
                p.noise_deciles_db
                    .map(|(du, dl)| format!(" (atm. +{du:.0}/−{dl:.0} dB deciles)"))
                    .unwrap_or_default(),
                p.snr_db,
                p.reliability_pct
            ));
            v.push(format!(
                "mode {}: take-off and arrival {:.1}°, incidence {:.0}°, reflection {:.0} km, path {:.0} km, delay {:.1} ms",
                m.name(),
                m.takeoff_deg,
                m.incidence_deg,
                m.height_km,
                m.path_km,
                m.delay_ms
            ));
            v.push(format!(
                "losses: free space {:.0}, absorption {:.0}, ground {:.1}, over-MUF {:.0}, Es {:.1} dB{}",
                m.loss_fs_db,
                m.loss_abs_db,
                m.loss_ground_db,
                m.loss_over_muf_db,
                m.loss_es_db,
                m.es_prob.map(|p| format!(" (Es MUF above f on {:.0} % of days)", 100.0 * p)).unwrap_or_default()
            ));
            v.push(format!(
                "echo risk {} ({} strong modes, delay spread {:.2} ms)",
                p.echo.label(),
                p.strong_modes,
                p.delay_spread_ms
            ));
        }
        None => v.push("no open mode at this frequency".into()),
    }
    let r = &p.rx_state;
    v.push(format!(
        "at receiver: χ {:.0}°, foE {:.1}, foEs {}, foF2 {:.1} MHz @ {:.0} km{}{}",
        r.chi_deg,
        r.fo_e,
        r.fo_es.map(|e| format!("{:.1}", e.1)).unwrap_or("—".into()),
        r.fo_f2,
        r.hm_f2,
        match (r.calibrated, r.profiled) {
            (true, true) => " (F2 live-corrected; E/F1 from WAM-IPE profile)",
            (true, false) => " (F2 live-corrected)",
            (false, true) => " (E/F1 from WAM-IPE profile)",
            (false, false) => " (median)",
        },
        if r.haf_mhz > 0.0 {
            format!(", flare HAF {:.1} MHz", r.haf_mhz)
        } else {
            String::new()
        }
    ));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h3_histograms_count_every_map_cell_of_every_configuration() {
        let grid = |v: f32, overlay: Overlay, vmin: f32, vmax: f32| CoverageGrid {
            n_az: CoverageGrid::N_AZ,
            n_r: CoverageGrid::N_R,
            overlay,
            values: (0..CoverageGrid::N_AZ * CoverageGrid::N_R)
                .map(|k| if k % 10 == 0 { f32::NAN } else { v })
                .collect(),
            vmin,
            vmax,
            caption: String::new(),
            difference: None,
        };
        let center = LatLon::new(40.0, -75.0);
        let (a, b) = (
            grid(-5.0, Overlay::Snr, -10.0, 40.0),
            grid(35.0, Overlay::Snr, -10.0, 40.0),
        );
        let h = HexHist::build(&[&a, &b], center, 30.0, |r| format!("res {r}")).unwrap();
        // 30° is 3336 km: resolution 1 cells (838 km across) are the finest
        // that are at least 16 % of that.
        assert_eq!((h.resolution, h.caption.as_str(), h.models), (1, "res 1", 2));
        assert_eq!(h.bins.len(), 6);
        let cells = (CoverageGrid::N_AZ * CoverageGrid::N_R) as u32;
        let sum = |k: usize| h.cells.iter().map(|c| c.counts[k]).sum::<u32>();
        // One configuration is all in the first bin, the other all in the last.
        assert_eq!(sum(0), cells * 9 / 10);
        assert_eq!(sum(5), cells * 9 / 10);
        assert_eq!((1..5).map(sum).sum::<u32>(), 0);
        assert_eq!(h.cells.iter().map(|c| c.none).sum::<u32>(), 2 * cells / 10);
        assert_eq!(h.bin_label(0), "-10 dB to -2 dB");
        let lines = h.hover_lines(center).unwrap();
        assert!(lines[0].starts_with("H3 cell 81") && lines[0].ends_with("(resolution 1)"));
        assert!(lines[1].ends_with("from 2 configurations"), "{}", lines[1]);
        assert!(lines[2].starts_with("-10 dB to -2 dB: ") && lines[2].ends_with("map cells"));
        // Off the map: no cell.
        assert!(h.hover_lines(LatLon::new(-40.0, 105.0)).is_none());
        // Whole values get a bin each.
        let hops = grid(7.0, Overlay::Hops, 1.0, 5.0);
        let h = HexHist::build(&[&hops], center, 180.0, |_| String::new()).unwrap();
        assert_eq!((h.resolution, h.bins.len()), (0, 5));
        assert_eq!(h.cells.iter().map(|c| c.counts[4]).sum::<u32>(), cells * 9 / 10);
        assert_eq!(h.bin_label(4), "5 or more hops");
        assert_eq!(HexHist::resolution_for(2.0), 4);
    }

    #[test]
    fn conductivity_reads_in_sensible_units() {
        assert_eq!(format_sigma(5.0), "5 S/m");
        assert_eq!(format_sigma(0.005), "5 mS/m");
        assert_eq!(format_sigma(0.0123), "12 mS/m");
        assert_eq!(format_sigma(0.0015), "1.5 mS/m");
    }

    #[test]
    fn overlay_names_round_trip() {
        for o in Overlay::ALL {
            let name = o.label().split(' ').next().unwrap().to_lowercase();
            let name = name.trim_end_matches('/');
            assert_eq!(Overlay::parse(name), Some(o), "{name}");
        }
        assert_eq!(Overlay::parse("rel"), Some(Overlay::Reliability));
    }

    #[test]
    fn colours_handle_nan_and_range() {
        assert_eq!(
            overlay_color(Overlay::Snr, f32::NAN, -10.0, 40.0, 200),
            Color32::TRANSPARENT
        );
        let lo = overlay_color(Overlay::Reliability, 0.0, 0.0, 100.0, 255);
        let hi = overlay_color(Overlay::Reliability, 100.0, 0.0, 100.0, 255);
        assert!(lo.r() > lo.g() && hi.g() > hi.r());
        assert_eq!(format_value(Overlay::Hops, 1.0), "1 hop");
        assert_eq!(format_value(Overlay::Echo, 2.0), "high");
    }

    #[test]
    fn settings_frequencies_span_range() {
        let s = ModelSettings::default();
        let f = s.freqs(5);
        assert_eq!(f.len(), 5);
        assert!((f[0] - s.f_min).abs() < 1e-9 && (f[4] - s.f_max).abs() < 1e-9);
    }
}
