//! Noise at a location: how its man-made noise profile is chosen for the
//! bands from 160 m to 6 m.
//!
//! A location's *noise mode* is one of:
//! - **Ignore**: the location has no profile; the HF model's own noise
//!   setting is used.
//! - **Defaults**: Wilderness, Rural, Suburban or Urban: the ITU-R P.372
//!   man-made noise categories quiet rural, rural, residential and city.
//! - **Specify**: the noise floor measured on each band, in dBm in a stated
//!   bandwidth. It is taken as the *total* noise at the antenna, so the
//!   model adds no atmospheric or galactic noise to it.
//! - **Dataset**: a P.372 level chosen from how built-up the place is (US
//!   Census 2020 housing density), or VOACAP's own man-made noise levels
//!   (CCIR Report 258: industrial, residential, rural, remote).
//! - **Annotate**: noise sources drawn on a map (houses, power lines, solar
//!   arrays …); each adds noise according to its kind and how far it is.
//!
//! Noise is carried as the external noise figure F_a: dB above kT₀ (−204 dBW
//! in 1 Hz), the quantity P.372 uses.
//!
//! The source model is a planning aid, not a measurement. Each kind of
//! source has a typical F_a at 10 m and 10 MHz, a slope with frequency and a
//! fall-off with distance; these are engineering estimates, and real sources
//! of one kind differ by tens of dB. A source is a broad-band noise
//! spectrum; the location's noise is the power sum of them all, continuous
//! in frequency up to 60 MHz.

use crate::geo::LatLon;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Amateur bands from 160 m to 6 m: (name, representative frequency MHz).
pub const BANDS: [(&str, f64); 11] = [
    ("160 m", 1.9),
    ("80 m", 3.6),
    ("60 m", 5.35),
    ("40 m", 7.1),
    ("30 m", 10.12),
    ("20 m", 14.15),
    ("17 m", 18.1),
    ("15 m", 21.2),
    ("12 m", 24.94),
    ("10 m", 28.5),
    ("6 m", 50.2),
];
pub const N_BANDS: usize = BANDS.len();

/// P.372 man-made noise: F_a = c − 27.7 log₁₀ f(MHz).
pub fn man_made_fa(c: f64, f_mhz: f64) -> f64 {
    c - 27.7 * f_mhz.max(0.1).log10()
}

/// F_a (dB) to power in `bw_hz`, dBm.
pub fn fa_to_dbm(fa_db: f64, bw_hz: f64) -> f64 {
    fa_db - 174.0 + 10.0 * bw_hz.max(1.0).log10()
}

/// Power in `bw_hz` (dBm) to F_a, dB.
pub fn dbm_to_fa(dbm: f64, bw_hz: f64) -> f64 {
    dbm + 174.0 - 10.0 * bw_hz.max(1.0).log10()
}

/// HF S-meter reading of a power: S9 is −73 dBm, 6 dB per S-unit.
pub fn s_units(dbm: f64) -> String {
    let s = 9.0 + (dbm + 73.0) / 6.0;
    if s > 9.0 {
        format!("S9+{:.0}", dbm + 73.0)
    } else {
        format!("S{:.0}", s.max(0.0))
    }
}

/// Top of the modelled spectrum, MHz.
pub const SPECTRUM_MAX_MHZ: f64 = 60.0;
/// Bottom of the stored spectrum, MHz (the model is not carried to 0 Hz).
pub const SPECTRUM_MIN_MHZ: f64 = 0.1;
const SPECTRUM_N: usize = 128;

/// Frequency of spectrum sample `i`: evenly spaced in log frequency.
fn spectrum_f(i: usize) -> f64 {
    SPECTRUM_MIN_MHZ
        * (SPECTRUM_MAX_MHZ / SPECTRUM_MIN_MHZ).powf(i as f64 / (SPECTRUM_N - 1) as f64)
}

/// Man-made noise F_a as a spectrum from 0.1 to 60 MHz, with its value on
/// each amateur band; `total` when it already includes the atmospheric and
/// galactic noise (a measured floor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub total: bool,
    pub fa: [f64; N_BANDS],
    spectrum: [f64; SPECTRUM_N],
}

impl Profile {
    /// A profile from F_a as a function of frequency (MHz).
    pub fn from_fn(total: bool, fa: impl Fn(f64) -> f64) -> Self {
        Self {
            total,
            fa: std::array::from_fn(|i| fa(BANDS[i].1)),
            spectrum: std::array::from_fn(|i| fa(spectrum_f(i))),
        }
    }

    /// F_a at `f_mhz`: straight lines in log frequency between the stored
    /// samples, held at the ends outside 0.1 to 60 MHz.
    pub fn fa_db(&self, f_mhz: f64) -> f64 {
        let span = (SPECTRUM_MAX_MHZ / SPECTRUM_MIN_MHZ).ln();
        let x = ((f_mhz.max(SPECTRUM_MIN_MHZ) / SPECTRUM_MIN_MHZ).ln() / span
            * (SPECTRUM_N - 1) as f64)
            .clamp(0.0, (SPECTRUM_N - 1) as f64);
        let i = (x.floor() as usize).min(SPECTRUM_N - 2);
        self.spectrum[i] + (self.spectrum[i + 1] - self.spectrum[i]) * (x - i as f64)
    }
}

/// Straight lines in log frequency through one value per band, the end
/// segments carried on outside 160 m to 6 m.
fn band_interp(fa: &[f64; N_BANDS], f_mhz: f64) -> f64 {
    let x = f_mhz.max(0.1).log10();
    let mut i = 0;
    while i + 2 < N_BANDS && x > BANDS[i + 1].1.log10() {
        i += 1;
    }
    let (x0, x1) = (BANDS[i].1.log10(), BANDS[i + 1].1.log10());
    fa[i] + (fa[i + 1] - fa[i]) * (x - x0) / (x1 - x0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ignore,
    Defaults,
    Specify,
    Dataset,
    Annotate,
}

impl Mode {
    pub const ALL: [Mode; 5] = [
        Mode::Ignore,
        Mode::Defaults,
        Mode::Specify,
        Mode::Dataset,
        Mode::Annotate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Ignore => "Ignore",
            Mode::Defaults => "Defaults",
            Mode::Specify => "Specify",
            Mode::Dataset => "Dataset",
            Mode::Annotate => "Annotate",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Mode::Ignore => "ignore",
            Mode::Defaults => "defaults",
            Mode::Specify => "specify",
            Mode::Dataset => "dataset",
            Mode::Annotate => "annotate",
        }
    }
}

/// Noise environments, the P.372 man-made categories under everyday names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Wilderness,
    Rural,
    Suburban,
    Urban,
}

impl Class {
    pub const ALL: [Class; 4] = [
        Class::Wilderness,
        Class::Rural,
        Class::Suburban,
        Class::Urban,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Class::Wilderness => "Wilderness",
            Class::Rural => "Rural",
            Class::Suburban => "Suburban",
            Class::Urban => "Urban",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Class::Wilderness => "P.372 quiet rural: no dwellings or power lines for kilometres",
            Class::Rural => "P.372 rural: no more than one dwelling per two hectares",
            Class::Suburban => "P.372 residential: five or more dwellings per hectare",
            Class::Urban => "P.372 city: commercial and industrial areas",
        }
    }

    /// The category's constant in F_a = c − 27.7 log₁₀ f.
    pub fn c(self) -> f64 {
        match self {
            Class::Wilderness => 53.6,
            Class::Rural => 67.2,
            Class::Suburban => 72.5,
            Class::Urban => 76.8,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Class::Wilderness => "wilderness",
            Class::Rural => "rural",
            Class::Suburban => "suburban",
            Class::Urban => "urban",
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == k)
    }
}

/// P.372 constant for a dwelling density (per hectare): the categories'
/// own definitions (rural at one per two hectares, residential at five per
/// hectare) joined by straight lines in log density.
pub fn density_c(dwellings_per_ha: f64) -> f64 {
    const PTS: [(f64, f64); 4] = [(0.02, 53.6), (0.5, 67.2), (5.0, 72.5), (25.0, 76.8)];
    let d = dwellings_per_ha.clamp(PTS[0].0, PTS[3].0);
    for w in PTS.windows(2) {
        let ((d0, c0), (d1, c1)) = (w[0], w[1]);
        if d <= d1 {
            return c0 + (c1 - c0) * (d / d0).log10() / (d1 / d0).log10();
        }
    }
    PTS[3].1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dataset {
    /// US Census 2020: housing units per hectare of the census tract.
    Census,
    /// The man-made noise levels VOACAP uses (CCIR Report 258), by kind of
    /// area. A table, not a lookup: nothing is fetched.
    Voacap,
}

impl Dataset {
    pub const ALL: [Dataset; 2] = [Dataset::Census, Dataset::Voacap];

    pub fn label(self) -> &'static str {
        match self {
            Dataset::Census => "US Census 2020 housing density",
            Dataset::Voacap => "VOACAP man-made noise (CCIR 258)",
        }
    }

    /// The server asked, or None when the dataset is a built-in table.
    pub fn host(self) -> Option<&'static str> {
        match self {
            Dataset::Census => Some("geocoding.geo.census.gov"),
            Dataset::Voacap => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Dataset::Census => "census",
            Dataset::Voacap => "voacap",
        }
    }
}

/// VOACAP's man-made noise areas: the noise power at 3 MHz in a 1 Hz
/// bandwidth, which it carries to other frequencies along the CCIR
/// Report 258 slopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoacapArea {
    Industrial,
    Residential,
    Rural,
    Remote,
}

impl VoacapArea {
    pub const ALL: [VoacapArea; 4] = [
        VoacapArea::Industrial,
        VoacapArea::Residential,
        VoacapArea::Rural,
        VoacapArea::Remote,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VoacapArea::Industrial => "Industrial",
            VoacapArea::Residential => "Residential",
            VoacapArea::Rural => "Rural",
            VoacapArea::Remote => "Remote",
        }
    }

    /// Noise power at 3 MHz, dBW in 1 Hz (VOACAP's input value).
    pub fn dbw_3mhz(self) -> f64 {
        match self {
            VoacapArea::Industrial => -140.4,
            VoacapArea::Residential => -144.7,
            VoacapArea::Rural => -150.0,
            VoacapArea::Remote => -163.6,
        }
    }

    /// F_a at `f_mhz`, dB above kT₀ (−204 dBW in 1 Hz).
    pub fn fa_db(self, f_mhz: f64) -> f64 {
        let slope = if self == VoacapArea::Remote { 28.6 } else { 27.7 };
        204.0 + self.dbw_3mhz() - slope * (f_mhz.max(0.1) / 3.0).log10()
    }

    fn key(self) -> &'static str {
        match self {
            VoacapArea::Industrial => "industrial",
            VoacapArea::Residential => "residential",
            VoacapArea::Rural => "rural",
            VoacapArea::Remote => "remote",
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == k)
    }
}

/// What a dataset said about a point and the noise level taken from it.
#[derive(Clone, Debug, PartialEq)]
pub struct DensityEstimate {
    pub at: LatLon,
    pub dataset: Dataset,
    pub per_ha: f64,
    /// P.372 constant from [`density_c`].
    pub c: f64,
    pub detail: String,
    pub fetched_at: String,
}

/// Kinds of noise source that can be drawn on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    House,
    LargeBuilding,
    HomeSolar,
    SolarFarm,
    Transformer,
    Substation,
    OverheadLine,
    HighVoltageLine,
    BuriedLine,
    StreetLight,
    GrowLights,
    BroadbandCabinet,
    PhoneLine,
    EvCharger,
    MotorDrive,
    Industrial,
    ElectricFence,
    Railway,
    Road,
    WindTurbine,
    CellSite,
    DataCentre,
    Other,
}

/// How a kind of source is modelled.
pub struct Spec {
    /// F_a at 10 m and 10 MHz, dB.
    pub fa10: f64,
    /// Fall per decade of frequency, dB.
    pub f_slope: f64,
    /// Fall per decade of distance, dB.
    pub d_slope: f64,
    /// Highest frequency the source reaches, MHz; 30 dB down an octave above.
    pub f_max: Option<f64>,
}

impl Spec {
    /// F_a at `d` metres from the source on `f_mhz`, dB.
    pub fn fa_db(&self, d: f64, f_mhz: f64) -> f64 {
        let mut fa = self.fa10
            - self.f_slope * (f_mhz.max(0.1) / 10.0).log10()
            - self.d_slope * (d / 10.0).log10();
        if let Some(f_max) = self.f_max {
            if f_mhz > f_max {
                fa -= 30.0 * (f_mhz / f_max).log2();
            }
        }
        fa
    }
}

impl Kind {
    pub const ALL: [Kind; 23] = [
        Kind::House,
        Kind::LargeBuilding,
        Kind::HomeSolar,
        Kind::SolarFarm,
        Kind::Transformer,
        Kind::Substation,
        Kind::OverheadLine,
        Kind::HighVoltageLine,
        Kind::BuriedLine,
        Kind::StreetLight,
        Kind::GrowLights,
        Kind::BroadbandCabinet,
        Kind::PhoneLine,
        Kind::EvCharger,
        Kind::MotorDrive,
        Kind::Industrial,
        Kind::ElectricFence,
        Kind::Railway,
        Kind::Road,
        Kind::WindTurbine,
        Kind::CellSite,
        Kind::DataCentre,
        Kind::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::House => "House",
            Kind::LargeBuilding => "Apartment or commercial building",
            Kind::HomeSolar => "Rooftop solar (inverter, optimisers)",
            Kind::SolarFarm => "Solar farm",
            Kind::Transformer => "Transformer",
            Kind::Substation => "Substation",
            Kind::OverheadLine => "Above-ground power line",
            Kind::HighVoltageLine => "High-voltage power line",
            Kind::BuriedLine => "Buried power line",
            Kind::StreetLight => "LED street light",
            Kind::GrowLights => "Grow lights",
            Kind::BroadbandCabinet => "Broadband (VDSL) cabinet",
            Kind::PhoneLine => "Overhead phone line carrying VDSL",
            Kind::EvCharger => "EV or wireless charger",
            Kind::MotorDrive => "Pump or HVAC with variable-speed drive",
            Kind::Industrial => "Industrial site (welders, motor drives)",
            Kind::ElectricFence => "Electric fence",
            Kind::Railway => "Electrified railway",
            Kind::Road => "Busy road (ignition noise)",
            Kind::WindTurbine => "Wind turbine",
            Kind::CellSite => "Cell or telecom site",
            Kind::DataCentre => "Data centre",
            Kind::Other => "Other source",
        }
    }

    /// One or two letters drawn on the map marker.
    pub fn glyph(self) -> &'static str {
        match self {
            Kind::House => "H",
            Kind::LargeBuilding => "B",
            Kind::HomeSolar => "PV",
            Kind::SolarFarm => "SF",
            Kind::Transformer => "T",
            Kind::Substation => "SS",
            Kind::OverheadLine => "P",
            Kind::HighVoltageLine => "HV",
            Kind::BuriedLine => "U",
            Kind::StreetLight => "L",
            Kind::GrowLights => "G",
            Kind::BroadbandCabinet => "DS",
            Kind::PhoneLine => "Ph",
            Kind::EvCharger => "EV",
            Kind::MotorDrive => "M",
            Kind::Industrial => "I",
            Kind::ElectricFence => "F",
            Kind::Railway => "R",
            Kind::Road => "Rd",
            Kind::WindTurbine => "W",
            Kind::CellSite => "C",
            Kind::DataCentre => "DC",
            Kind::Other => "?",
        }
    }

    /// Marker colour, RGB.
    pub fn color(self) -> [u8; 3] {
        match self {
            Kind::House | Kind::LargeBuilding => [240, 170, 70],
            Kind::HomeSolar | Kind::SolarFarm => [250, 220, 60],
            Kind::Transformer | Kind::Substation => [240, 90, 90],
            Kind::OverheadLine => [255, 120, 60],
            Kind::HighVoltageLine => [255, 60, 160],
            Kind::BuriedLine => [170, 130, 100],
            Kind::Railway => [150, 150, 255],
            Kind::Road => [200, 200, 200],
            Kind::ElectricFence | Kind::PhoneLine => [120, 220, 160],
            _ => [120, 200, 255],
        }
    }

    /// Drawn as a line of points, not a single point.
    pub fn is_line(self) -> bool {
        matches!(
            self,
            Kind::OverheadLine
                | Kind::HighVoltageLine
                | Kind::BuriedLine
                | Kind::PhoneLine
                | Kind::ElectricFence
                | Kind::Railway
                | Kind::Road
        )
    }

    pub fn spec(self) -> Spec {
        let s = |fa10: f64, f_slope: f64, d_slope: f64, f_max: Option<f64>| Spec {
            fa10,
            f_slope,
            d_slope,
            f_max,
        };
        match self {
            // A dwelling's switching supplies, lighting and networking: about
            // the P.372 residential level when it is next door.
            Kind::House => s(45.0, 28.0, 30.0, None),
            Kind::LargeBuilding => s(52.0, 28.0, 30.0, None),
            // Optimisers and inverters radiate from the array wiring, with
            // little fall across HF.
            Kind::HomeSolar => s(55.0, 15.0, 30.0, None),
            Kind::SolarFarm => s(60.0, 15.0, 20.0, None),
            Kind::Transformer => s(45.0, 30.0, 30.0, None),
            Kind::Substation => s(55.0, 30.0, 25.0, None),
            // Gap and hardware noise carried along the conductors.
            Kind::OverheadLine => s(48.0, 30.0, 20.0, None),
            // Corona: strong at the low end, falling fast with frequency.
            Kind::HighVoltageLine => s(55.0, 38.0, 20.0, None),
            Kind::BuriedLine => s(30.0, 30.0, 30.0, None),
            Kind::StreetLight => s(40.0, 20.0, 30.0, None),
            Kind::GrowLights => s(70.0, 20.0, 30.0, None),
            // VDSL2 carriers stop at 17.7 MHz (35 MHz on some profiles).
            Kind::BroadbandCabinet => s(45.0, 10.0, 30.0, Some(17.7)),
            Kind::PhoneLine => s(42.0, 10.0, 25.0, Some(17.7)),
            Kind::EvCharger => s(50.0, 25.0, 30.0, None),
            Kind::MotorDrive => s(55.0, 25.0, 30.0, None),
            Kind::Industrial => s(60.0, 25.0, 25.0, None),
            Kind::ElectricFence => s(50.0, 25.0, 25.0, None),
            Kind::Railway => s(55.0, 25.0, 20.0, None),
            // Ignition noise is nearly flat across HF and matters most on 6 m.
            Kind::Road => s(35.0, 5.0, 20.0, None),
            Kind::WindTurbine => s(50.0, 25.0, 25.0, None),
            Kind::CellSite => s(45.0, 25.0, 30.0, None),
            Kind::DataCentre => s(55.0, 25.0, 25.0, None),
            Kind::Other => s(50.0, 25.0, 30.0, None),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Kind::House => "house",
            Kind::LargeBuilding => "large_building",
            Kind::HomeSolar => "home_solar",
            Kind::SolarFarm => "solar_farm",
            Kind::Transformer => "transformer",
            Kind::Substation => "substation",
            Kind::OverheadLine => "overhead_line",
            Kind::HighVoltageLine => "hv_line",
            Kind::BuriedLine => "buried_line",
            Kind::StreetLight => "street_light",
            Kind::GrowLights => "grow_lights",
            Kind::BroadbandCabinet => "broadband_cabinet",
            Kind::PhoneLine => "phone_line",
            Kind::EvCharger => "ev_charger",
            Kind::MotorDrive => "motor_drive",
            Kind::Industrial => "industrial",
            Kind::ElectricFence => "electric_fence",
            Kind::Railway => "railway",
            Kind::Road => "road",
            Kind::WindTurbine => "wind_turbine",
            Kind::CellSite => "cell_site",
            Kind::DataCentre => "data_centre",
            Kind::Other => "other",
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == k)
    }
}

/// One noise source on the map: a point, or a line of two or more points.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub kind: Kind,
    pub points: Vec<LatLon>,
    /// Brought in from OpenStreetMap; a new import replaces these.
    pub from_osm: bool,
}

/// Metres east and north of `p` from `origin` (flat-earth, fine for km).
fn local_m(origin: LatLon, p: LatLon) -> (f64, f64) {
    const M_PER_DEG: f64 = 111_320.0;
    let dlon = crate::geo::normalize_lon(p.lon - origin.lon);
    (
        dlon * M_PER_DEG * origin.lat.to_radians().cos(),
        (p.lat - origin.lat) * M_PER_DEG,
    )
}

impl Source {
    /// Distance from `center` to the source (its nearest point), metres.
    pub fn distance_m(&self, center: LatLon) -> f64 {
        let pts: Vec<(f64, f64)> = self.points.iter().map(|p| local_m(center, *p)).collect();
        match pts.len() {
            0 => f64::INFINITY,
            1 => pts[0].0.hypot(pts[0].1),
            _ => pts
                .windows(2)
                .map(|w| {
                    let ((ax, ay), (bx, by)) = (w[0], w[1]);
                    let (dx, dy) = (bx - ax, by - ay);
                    let len2 = dx * dx + dy * dy;
                    let t = if len2 > 0.0 {
                        (-(ax * dx + ay * dy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (ax + t * dx).hypot(ay + t * dy)
                })
                .fold(f64::INFINITY, f64::min),
        }
    }

    /// F_a this source adds at `center` on `f_mhz`, dB.
    pub fn fa_db(&self, center: LatLon, f_mhz: f64) -> f64 {
        // Nearer than 3 m is inside the antenna's own near field.
        self.kind.spec().fa_db(self.distance_m(center).max(3.0), f_mhz)
    }

    fn to_json(&self) -> Value {
        json!({
            "kind": self.kind.key(),
            "points": self.points.iter().map(|p| json!([p.lat, p.lon])).collect::<Vec<_>>(),
            "from_osm": self.from_osm,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let points: Vec<LatLon> = v
            .get("points")?
            .as_array()?
            .iter()
            .filter_map(|p| Some(LatLon::new(p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))
            .collect();
        if points.is_empty() {
            return None;
        }
        Some(Self {
            kind: Kind::from_key(v.get("kind")?.as_str()?)?,
            points,
            from_osm: v.get("from_osm").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

fn power_sum_db(parts: impl IntoIterator<Item = f64>) -> f64 {
    10.0 * parts
        .into_iter()
        .map(|v| 10f64.powf(v / 10.0))
        .sum::<f64>()
        .max(1e-30)
        .log10()
}

/// A location's noise setting. The choices of every mode are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    pub mode: Mode,
    pub class: Class,
    /// Specify: noise floor on each band, dBm in `floor_bw_hz`.
    pub floor_dbm: [f64; N_BANDS],
    pub floor_bw_hz: f64,
    pub dataset: Dataset,
    pub estimate: Option<DensityEstimate>,
    /// Dataset VOACAP: the kind of area.
    pub voacap: VoacapArea,
    /// Annotate: the surroundings before any drawn source is added.
    pub background: Class,
    pub sources: Vec<Source>,
}

impl Default for Noise {
    fn default() -> Self {
        let bw = 2400.0;
        Self {
            mode: Mode::Ignore,
            class: Class::Rural,
            // A rural site's man-made noise, as a starting point to edit.
            floor_dbm: std::array::from_fn(|i| {
                fa_to_dbm(man_made_fa(Class::Rural.c(), BANDS[i].1), bw).round()
            }),
            floor_bw_hz: bw,
            dataset: Dataset::Census,
            estimate: None,
            voacap: VoacapArea::Residential,
            background: Class::Wilderness,
            sources: Vec::new(),
        }
    }
}

impl Noise {
    /// The dataset estimate, if it was fetched for `center` from the chosen
    /// dataset.
    pub fn estimate_for(&self, center: LatLon) -> Option<&DensityEstimate> {
        self.estimate.as_ref().filter(|e| {
            e.dataset == self.dataset
                && (e.at.lat - center.lat).abs() < 2e-3
                && (e.at.lon - center.lon).abs() < 2e-3
        })
    }

    /// F_a of the location at `center` on `f_mhz`, continuous in
    /// frequency; None when the mode is Ignore or the dataset has not been
    /// fetched.
    pub fn fa_at(&self, center: LatLon, f_mhz: f64) -> Option<f64> {
        Some(match self.mode {
            Mode::Ignore => return None,
            Mode::Defaults => man_made_fa(self.class.c(), f_mhz),
            Mode::Specify => {
                let fa: [f64; N_BANDS] =
                    std::array::from_fn(|i| dbm_to_fa(self.floor_dbm[i], self.floor_bw_hz));
                band_interp(&fa, f_mhz)
            }
            Mode::Dataset => match self.dataset {
                Dataset::Census => man_made_fa(self.estimate_for(center)?.c, f_mhz),
                Dataset::Voacap => self.voacap.fa_db(f_mhz),
            },
            Mode::Annotate => power_sum_db(
                std::iter::once(man_made_fa(self.background.c(), f_mhz))
                    .chain(self.sources.iter().map(|s| s.fa_db(center, f_mhz))),
            ),
        })
    }

    /// Noise profile of a location at `center`: [`Self::fa_at`] as a
    /// spectrum. None when the mode is Ignore or the dataset has not been
    /// fetched.
    pub fn profile(&self, center: LatLon) -> Option<Profile> {
        self.fa_at(center, 1.0)?;
        // The sources' distances do not change with frequency.
        let annotated: Vec<(Spec, f64)> = match self.mode {
            Mode::Annotate => self
                .sources
                .iter()
                .map(|s| (s.kind.spec(), s.distance_m(center).max(3.0)))
                .collect(),
            _ => Vec::new(),
        };
        Some(Profile::from_fn(self.mode == Mode::Specify, |f| {
            if self.mode == Mode::Annotate {
                power_sum_db(
                    std::iter::once(man_made_fa(self.background.c(), f))
                        .chain(annotated.iter().map(|(spec, d)| spec.fa_db(*d, f))),
                )
            } else {
                self.fa_at(center, f).unwrap_or(0.0)
            }
        }))
    }

    pub fn to_json(&self) -> Value {
        json!({
            "mode": self.mode.key(),
            "class": self.class.key(),
            "floor_dbm": self.floor_dbm.to_vec(),
            "floor_bw_hz": self.floor_bw_hz,
            "dataset": self.dataset.key(),
            "estimate": self.estimate.as_ref().map(|e| json!({
                "lat": e.at.lat,
                "lon": e.at.lon,
                "dataset": e.dataset.key(),
                "per_ha": e.per_ha,
                "c": e.c,
                "detail": e.detail,
                "fetched_at": e.fetched_at,
            })),
            "voacap": self.voacap.key(),
            "background": self.background.key(),
            "sources": self.sources.iter().map(Source::to_json).collect::<Vec<_>>(),
        })
    }

    /// Missing or unknown fields fall back to the defaults (mode Ignore).
    pub fn from_json(v: Option<&Value>) -> Self {
        let mut n = Self::default();
        let Some(v) = v else {
            return n;
        };
        let text = |k: &str| v.get(k).and_then(Value::as_str);
        let dataset = |k: Option<&str>| Dataset::ALL.into_iter().find(|d| Some(d.key()) == k);
        if let Some(m) = Mode::ALL
            .into_iter()
            .find(|m| Some(m.key()) == text("mode"))
        {
            n.mode = m;
        }
        if let Some(c) = text("class").and_then(Class::from_key) {
            n.class = c;
        }
        if let Some(a) = v.get("floor_dbm").and_then(Value::as_array) {
            for (slot, x) in n.floor_dbm.iter_mut().zip(a) {
                if let Some(x) = x.as_f64().filter(|x| x.is_finite()) {
                    *slot = x;
                }
            }
        }
        if let Some(b) = v
            .get("floor_bw_hz")
            .and_then(Value::as_f64)
            .filter(|b| *b >= 1.0)
        {
            n.floor_bw_hz = b;
        }
        if let Some(d) = dataset(text("dataset")) {
            n.dataset = d;
        }
        n.estimate = v.get("estimate").and_then(|e| {
            let num = |k: &str| e.get(k).and_then(Value::as_f64);
            Some(DensityEstimate {
                at: LatLon::new(num("lat")?, num("lon")?),
                dataset: dataset(e.get("dataset").and_then(Value::as_str))?,
                per_ha: num("per_ha")?,
                c: num("c")?,
                detail: e
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                fetched_at: e
                    .get("fetched_at")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        });
        if let Some(a) = text("voacap").and_then(VoacapArea::from_key) {
            n.voacap = a;
        }
        if let Some(c) = text("background").and_then(Class::from_key) {
            n.background = c;
        }
        n.sources = v
            .get("sources")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Source::from_json).collect())
            .unwrap_or_default();
        n
    }
}

// ------------------------------------------------------------------ datasets

/// Public Overpass (OpenStreetMap query) servers, tried in turn: the main
/// one is often at capacity.
const OVERPASS: [&str; 2] = [
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
];

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn overpass(query: &str) -> Result<Value, String> {
    let mut last = String::new();
    for server in OVERPASS {
        let url = format!("{server}?data={}", percent_encode(query));
        match crate::realtime::get_text_timeout(&url, 16 * 1024 * 1024, Duration::from_secs(90)) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(v) => return Ok(v),
                Err(_) => last = "the server answered with an error page".into(),
            },
            Err(e) => last = e,
        }
    }
    Err(format!("OpenStreetMap (Overpass) request failed: {last}"))
}

/// Rounded to 0.001° (about 100 m) before it is sent anywhere.
fn rounded(p: LatLon) -> (f64, f64) {
    (
        (p.lat * 1000.0).round() / 1000.0,
        (p.lon * 1000.0).round() / 1000.0,
    )
}

fn estimate(at: LatLon, dataset: Dataset, per_ha: f64, detail: String) -> DensityEstimate {
    DensityEstimate {
        at,
        dataset,
        per_ha,
        c: (density_c(per_ha) * 10.0).round() / 10.0,
        detail,
        fetched_at: crate::antenna::store::now_rfc3339(),
    }
}

/// Housing density of the census tract in a Census geocoder reply.
pub fn census_estimate(text: &str, at: LatLon) -> Result<DensityEstimate, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("Census reply is not JSON: {e}"))?;
    let tract = v
        .pointer("/result/geographies/Census Tracts/0")
        .ok_or("The US Census has no tract at this point (it covers the United States only).")?;
    let num = |k: &str| tract.get(k).and_then(Value::as_f64);
    let (units, land_m2) = (
        num("HU100").ok_or("The census tract has no housing count.")?,
        num("AREALAND")
            .filter(|a| *a > 0.0)
            .ok_or("The census tract has no land area.")?,
    );
    let per_ha = units / (land_m2 / 10_000.0);
    Ok(estimate(
        at,
        Dataset::Census,
        per_ha,
        format!(
            "{} ({units:.0} housing units on {:.1} km²)",
            tract
                .get("NAME")
                .and_then(Value::as_str)
                .unwrap_or("census tract"),
            land_m2 / 1e6
        ),
    ))
}

/// How built-up `at` is: from the cache when the cell it is in was asked
/// before and `cached` is set, else from the dataset's server.
fn fetch_density(dataset: Dataset, at: LatLon, cached: bool) -> Result<DensityEstimate, String> {
    const FILE: &str = "noise_census.json";
    if dataset != Dataset::Census {
        return fetch_density_fresh(dataset, at);
    }
    let kept = cached
        .then(|| crate::cache::place_json(at, FILE))
        .flatten()
        .and_then(|v| {
            Some(DensityEstimate {
                at,
                dataset,
                per_ha: v.get("per_ha")?.as_f64()?,
                c: v.get("c")?.as_f64()?,
                detail: v.get("detail")?.as_str()?.to_owned(),
                fetched_at: v.get("fetched_at")?.as_str()?.to_owned(),
            })
        });
    if let Some(e) = kept {
        return Ok(e);
    }
    let e = fetch_density_fresh(dataset, at)?;
    crate::cache::put_place_json(
        at,
        FILE,
        &json!({"per_ha": e.per_ha, "c": e.c, "detail": e.detail, "fetched_at": e.fetched_at}),
    );
    Ok(e)
}

fn fetch_density_fresh(dataset: Dataset, at: LatLon) -> Result<DensityEstimate, String> {
    let (lat, lon) = rounded(at);
    match dataset {
        Dataset::Census => {
            let url = format!(
                "https://geocoding.geo.census.gov/geocoder/geographies/coordinates?x={lon}&y={lat}&benchmark=Public_AR_Current&vintage=Census2020_Current&layers=Census%20Tracts&format=json"
            );
            let text =
                crate::realtime::get_text_timeout(&url, 1024 * 1024, Duration::from_secs(60))
                    .map_err(|e| format!("US Census request failed: {e}"))?;
            census_estimate(&text, at)
        }
        Dataset::Voacap => Err("VOACAP's noise levels are a table; there is nothing to fetch.".into()),
    }
}

/// Buildings nearer than this are brought in as houses, metres.
const OSM_HOUSE_M: f64 = 150.0;
/// Power infrastructure is looked for out to this distance, metres.
const OSM_POWER_M: f64 = 1500.0;
/// Most houses and most points on one line that an import keeps.
const OSM_MAX_HOUSES: usize = 60;
const OSM_MAX_LINE_POINTS: usize = 80;

/// Noise sources in an Overpass reply (elements with geometry) around `at`.
pub fn osm_sources(v: &Value, at: LatLon) -> Vec<Source> {
    let mut out = Vec::new();
    let mut houses: Vec<(f64, LatLon)> = Vec::new();
    let Some(elements) = v.get("elements").and_then(Value::as_array) else {
        return out;
    };
    for e in elements {
        let tag = |k: &str| e.pointer(&format!("/tags/{k}")).and_then(Value::as_str);
        let geometry: Vec<LatLon> = match e.get("geometry").and_then(Value::as_array) {
            Some(g) => g
                .iter()
                .filter_map(|p| {
                    Some(LatLon::new(
                        p.get("lat")?.as_f64()?,
                        p.get("lon")?.as_f64()?,
                    ))
                })
                .collect(),
            None => match (
                e.get("lat").and_then(Value::as_f64),
                e.get("lon").and_then(Value::as_f64),
            ) {
                (Some(lat), Some(lon)) => vec![LatLon::new(lat, lon)],
                _ => Vec::new(),
            },
        };
        if geometry.is_empty() {
            continue;
        }
        let centroid = || {
            let n = geometry.len() as f64;
            LatLon::new(
                geometry.iter().map(|p| p.lat).sum::<f64>() / n,
                geometry.iter().map(|p| p.lon).sum::<f64>() / n,
            )
        };
        let mut push = |kind: Kind, points: Vec<LatLon>| {
            out.push(Source {
                kind,
                points,
                from_osm: true,
            })
        };
        let line = |pts: &[LatLon]| -> Vec<LatLon> {
            let step = pts.len().div_ceil(OSM_MAX_LINE_POINTS).max(1);
            let mut v: Vec<LatLon> = pts.iter().step_by(step).copied().collect();
            if v.last() != pts.last() {
                v.extend(pts.last());
            }
            v
        };
        // Highest voltage on a line, volts ("138000;69000" lists circuits).
        let volts = tag("voltage")
            .map(|t| {
                t.split(';')
                    .filter_map(|x| x.trim().parse::<f64>().ok())
                    .fold(0.0, f64::max)
            })
            .unwrap_or(0.0);
        let solar =
            tag("generator:source") == Some("solar") || tag("plant:source") == Some("solar");
        match tag("power") {
            Some("line") if geometry.len() >= 2 => {
                // `power=line` is the tag for lines on towers; one tagged
                // under 50 kV is a distribution line.
                let kind = if volts > 0.0 && volts < 50_000.0 {
                    Kind::OverheadLine
                } else {
                    Kind::HighVoltageLine
                };
                push(kind, line(&geometry));
            }
            Some("minor_line") if geometry.len() >= 2 => push(Kind::OverheadLine, line(&geometry)),
            Some("cable") if geometry.len() >= 2 => push(Kind::BuriedLine, line(&geometry)),
            Some("substation") => push(Kind::Substation, vec![centroid()]),
            Some("transformer") => push(Kind::Transformer, vec![centroid()]),
            Some("plant") if solar => push(Kind::SolarFarm, vec![centroid()]),
            Some("generator") if solar => push(Kind::HomeSolar, vec![centroid()]),
            _ => {
                if tag("railway").is_some() && geometry.len() >= 2 {
                    push(Kind::Railway, line(&geometry));
                } else if tag("building").is_some() {
                    let c = centroid();
                    let (x, y) = local_m(at, c);
                    let d = x.hypot(y);
                    // The location's own building is not a neighbour.
                    if d > 8.0 && d <= OSM_HOUSE_M {
                        houses.push((d, c));
                    }
                }
            }
        }
    }
    houses.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, c) in houses.into_iter().take(OSM_MAX_HOUSES) {
        out.push(Source {
            kind: Kind::House,
            points: vec![c],
            from_osm: true,
        });
    }
    out
}

fn fetch_sources(at: LatLon) -> Result<Vec<Source>, String> {
    let (lat, lon) = rounded(at);
    let (h, p) = (OSM_HOUSE_M + 50.0, OSM_POWER_M);
    let q = format!(
        "[out:json][timeout:60];(\
         way[\"building\"](around:{h},{lat},{lon});\
         node[\"power\"~\"^(transformer|substation)$\"](around:{p},{lat},{lon});\
         way[\"power\"~\"^(line|minor_line|cable|substation|plant)$\"](around:{p},{lat},{lon});\
         nw[\"power\"=\"generator\"][\"generator:source\"=\"solar\"](around:300,{lat},{lon});\
         way[\"railway\"=\"rail\"][\"electrified\"~\"contact_line|rail\"](around:{p},{lat},{lon});\
         );out geom qt 1500;"
    );
    Ok(osm_sources(&overpass(&q)?, at))
}

/// What a background lookup brings back.
#[derive(Clone)]
pub enum Fetched {
    Density(DensityEstimate),
    Sources(Vec<Source>),
}

#[derive(Clone)]
enum FetchState {
    Running,
    Done(Result<Fetched, String>),
}

/// Background dataset lookups, one per location id; the app drains the
/// finished ones each frame.
#[derive(Clone, Default)]
pub struct NoiseFetch {
    jobs: Arc<Mutex<HashMap<String, FetchState>>>,
}

impl NoiseFetch {
    fn start(
        &self,
        id: &str,
        label: String,
        job: impl FnOnce() -> Result<Fetched, String> + Send + 'static,
        on_done: impl Fn() + Send + 'static,
    ) {
        {
            let mut jobs = self.jobs.lock().unwrap();
            if matches!(jobs.get(id), Some(FetchState::Running)) {
                return;
            }
            jobs.insert(id.to_string(), FetchState::Running);
        }
        let jobs = Arc::clone(&self.jobs);
        let id = id.to_string();
        std::thread::Builder::new()
            .name("noise lookup".into())
            .spawn(move || {
                let result = crate::job_log::run(label, job);
                if let Err(e) = &result {
                    log::warn!("noise: {e}");
                }
                jobs.lock().unwrap().insert(id, FetchState::Done(result));
                on_done();
            })
            .expect("spawn noise lookup thread");
    }

    /// Ask `dataset` how built-up `at` is, for location `id`.
    pub fn start_density(
        &self,
        id: &str,
        dataset: Dataset,
        at: LatLon,
        on_done: impl Fn() + Send + 'static,
    ) {
        self.start_density_with(id, dataset, at, true, on_done);
    }

    /// As [`Self::start_density`]; `cached` false asks the server even
    /// when the answer for this place is in the cache.
    pub fn start_density_with(
        &self,
        id: &str,
        dataset: Dataset,
        at: LatLon,
        cached: bool,
        on_done: impl Fn() + Send + 'static,
    ) {
        self.start(
            id,
            format!("{} · {:.4}, {:.4}", dataset.label(), at.lat, at.lon),
            move || fetch_density(dataset, at, cached).map(Fetched::Density),
            on_done,
        );
    }

    /// Ask OpenStreetMap for the noise sources around `at`, for location `id`.
    pub fn start_sources(&self, id: &str, at: LatLon, on_done: impl Fn() + Send + 'static) {
        self.start(
            id,
            format!("OpenStreetMap noise sources · {:.4}, {:.4}", at.lat, at.lon),
            move || fetch_sources(at).map(Fetched::Sources),
            on_done,
        );
    }

    pub fn is_running(&self, id: &str) -> bool {
        matches!(self.jobs.lock().unwrap().get(id), Some(FetchState::Running))
    }

    pub fn running_count(&self) -> usize {
        self.jobs
            .lock()
            .unwrap()
            .values()
            .filter(|s| matches!(s, FetchState::Running))
            .count()
    }

    /// Remove and return every finished lookup as (location id, result).
    pub fn take_finished(&self) -> Vec<(String, Result<Fetched, String>)> {
        let mut jobs = self.jobs.lock().unwrap();
        let done: Vec<String> = jobs
            .iter()
            .filter(|(_, s)| matches!(s, FetchState::Done(_)))
            .map(|(id, _)| id.clone())
            .collect();
        done.into_iter()
            .filter_map(|id| match jobs.remove(&id) {
                Some(FetchState::Done(r)) => Some((id, r)),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: LatLon = LatLon {
        lat: 40.0,
        lon: -95.0,
    };

    /// A point `east` and `north` metres from HERE.
    fn offset(east: f64, north: f64) -> LatLon {
        LatLon::new(
            HERE.lat + north / 111_320.0,
            HERE.lon + east / (111_320.0 * HERE.lat.to_radians().cos()),
        )
    }

    fn source(kind: Kind, points: Vec<LatLon>) -> Source {
        Source {
            kind,
            points,
            from_osm: false,
        }
    }

    #[test]
    fn modes_give_the_expected_profiles() {
        let mut n = Noise::default();
        assert_eq!(n.profile(HERE), None);
        n.mode = Mode::Defaults;
        n.class = Class::Suburban;
        let p = n.profile(HERE).unwrap();
        assert!(!p.total);
        // P.372 residential at 14.15 MHz, read at a band and between bands.
        assert!((p.fa_db(14.15) - (72.5 - 27.7 * 14.15f64.log10())).abs() < 1e-9);
        assert!((p.fa_db(12.0) - (72.5 - 27.7 * 12f64.log10())).abs() < 1e-6);
        assert!((p.fa_db(1.0) - 72.5).abs() < 1e-6);
        // A measured floor is the total noise, converted from dBm.
        n.mode = Mode::Specify;
        n.floor_bw_hz = 2400.0;
        n.floor_dbm = [-100.0; N_BANDS];
        let p = n.profile(HERE).unwrap();
        assert!(p.total);
        assert!((p.fa_db(7.1) - (-100.0 + 174.0 - 2400f64.log10() * 10.0)).abs() < 1e-9);
        assert!((fa_to_dbm(dbm_to_fa(-97.0, 500.0), 500.0) + 97.0).abs() < 1e-9);
        // A dataset has nothing until fetched, for this point and dataset.
        n.mode = Mode::Dataset;
        assert_eq!(n.profile(HERE), None);
        n.estimate = Some(estimate(HERE, Dataset::Census, 5.0, "t".into()));
        assert!((n.profile(HERE).unwrap().fa_db(1.0) - 72.5).abs() < 1e-6);
        assert_eq!(n.profile(offset(0.0, 5000.0)), None);
        // VOACAP's residential area: -144.7 dBW/Hz at 3 MHz, nothing to fetch.
        n.dataset = Dataset::Voacap;
        n.voacap = VoacapArea::Residential;
        let p = n.profile(HERE).unwrap();
        assert!((p.fa_db(3.0) - 59.3).abs() < 0.05, "{}", p.fa_db(3.0));
        assert!((n.fa_at(HERE, 30.0).unwrap() - (59.3 - 27.7)).abs() < 1e-9);
        // The spectrum is continuous: it follows the formula between bands
        // and up to 60 MHz.
        n.mode = Mode::Defaults;
        let p = n.profile(HERE).unwrap();
        for f in [0.5, 2.7, 9.0, 33.0, 60.0] {
            assert!((p.fa_db(f) - man_made_fa(72.5, f)).abs() < 1e-6, "{f}");
        }
    }

    #[test]
    fn density_maps_onto_the_p372_categories() {
        assert_eq!(density_c(0.0), 53.6);
        assert!((density_c(0.5) - 67.2).abs() < 1e-9);
        assert!((density_c(5.0) - 72.5).abs() < 1e-9);
        assert_eq!(density_c(400.0), 76.8);
        let mut last = 0.0;
        for k in 0..40 {
            let c = density_c(0.01 * 1.3f64.powi(k));
            assert!(c >= last);
            last = c;
        }
    }

    #[test]
    fn sources_add_noise_by_proximity() {
        let mut n = Noise {
            mode: Mode::Annotate,
            ..Noise::default()
        };
        let quiet = n.profile(HERE).unwrap();
        assert!((quiet.fa_db(14.15) - man_made_fa(53.6, 14.15)).abs() < 1e-9);
        // A house next door raises the floor; the same house far away does not.
        n.sources = vec![source(Kind::House, vec![offset(10.0, 0.0)])];
        assert!((n.sources[0].distance_m(HERE) - 10.0).abs() < 0.05);
        let near = n.profile(HERE).unwrap();
        assert!(near.fa_db(14.15) > quiet.fa_db(14.15) + 10.0);
        n.sources = vec![source(Kind::House, vec![offset(1000.0, 0.0)])];
        let far = n.profile(HERE).unwrap();
        assert!(far.fa_db(14.15) < quiet.fa_db(14.15) + 0.1);
        // Each decade of distance costs the kind's fall-off.
        let h = |d: f64| source(Kind::House, vec![offset(d, 0.0)]).fa_db(HERE, 10.0);
        assert!((h(10.0) - 45.0).abs() < 0.05);
        assert!((h(10.0) - h(100.0) - 30.0).abs() < 0.05);
        // A line counts from its nearest point, not its ends.
        let line = source(
            Kind::OverheadLine,
            vec![offset(-500.0, 30.0), offset(500.0, 30.0)],
        );
        assert!((line.distance_m(HERE) - 30.0).abs() < 0.1);
        let end_on = source(
            Kind::OverheadLine,
            vec![offset(200.0, 0.0), offset(500.0, 0.0)],
        );
        assert!((end_on.distance_m(HERE) - 200.0).abs() < 0.5);
        // VDSL stops at 17.7 MHz.
        let cab = source(Kind::BroadbandCabinet, vec![offset(20.0, 0.0)]);
        assert!(cab.fa_db(HERE, 28.5) < cab.fa_db(HERE, 14.15) - 15.0);
        // The location's spectrum is the power sum of the sources at every
        // frequency, not only on the bands.
        n.sources = vec![cab.clone(), source(Kind::House, vec![offset(15.0, 0.0)])];
        let p = n.profile(HERE).unwrap();
        for f in [0.3, 5.0, 16.0, 22.0, 45.0] {
            let want = n.fa_at(HERE, f).unwrap();
            assert!((p.fa_db(f) - want).abs() < 0.6, "{f}: {} vs {want}", p.fa_db(f));
        }
        // Every kind has a sane model and a distinct key.
        for k in Kind::ALL {
            let s = k.spec();
            assert!(
                (20.0..=80.0).contains(&s.fa10) && s.d_slope >= 20.0,
                "{k:?}"
            );
            assert_eq!(Kind::from_key(k.key()), Some(k));
            assert!(!k.label().is_empty() && !k.glyph().is_empty());
        }
    }

    #[test]
    fn settings_survive_a_save_and_load() {
        let mut n = Noise {
            mode: Mode::Annotate,
            class: Class::Urban,
            background: Class::Rural,
            floor_bw_hz: 500.0,
            dataset: Dataset::Voacap,
            voacap: VoacapArea::Rural,
            ..Noise::default()
        };
        n.floor_dbm[3] = -112.5;
        n.estimate = Some(estimate(HERE, Dataset::Census, 3.2, "x".into()));
        n.sources = vec![
            source(Kind::House, vec![offset(20.0, 5.0)]),
            Source {
                kind: Kind::HighVoltageLine,
                points: vec![offset(-300.0, 80.0), offset(300.0, 90.0)],
                from_osm: true,
            },
        ];
        assert_eq!(Noise::from_json(Some(&n.to_json())), n);
        assert_eq!(Noise::from_json(None), Noise::default());
    }

    #[test]
    fn dataset_replies_are_read() {
        let census = json!({"result": {"geographies": {"Census Tracts": [
            {"NAME": "Census Tract 2409", "HU100": 622, "AREALAND": 958058}
        ]}}});
        let e = census_estimate(&census.to_string(), HERE).unwrap();
        assert!((e.per_ha - 6.49).abs() < 0.01);
        assert!(e.c > 72.5 && e.c < 76.8);
        let abroad = json!({"result": {"geographies": {}}});
        assert!(census_estimate(&abroad.to_string(), HERE).is_err());

        let pt = |p: LatLon| json!({"lat": p.lat, "lon": p.lon});
        let reply = json!({"elements": [
            {"type": "way", "tags": {"power": "line", "voltage": "138000;69000"},
             "geometry": [pt(offset(-400.0, 200.0)), pt(offset(400.0, 200.0))]},
            {"type": "way", "tags": {"power": "minor_line"},
             "geometry": [pt(offset(-400.0, 50.0)), pt(offset(400.0, 50.0))]},
            {"type": "node", "tags": {"power": "transformer"},
             "lat": offset(60.0, 0.0).lat, "lon": offset(60.0, 0.0).lon},
            {"type": "way", "tags": {"building": "yes"},
             "geometry": [pt(offset(40.0, 0.0)), pt(offset(50.0, 0.0)), pt(offset(45.0, 10.0))]},
            {"type": "way", "tags": {"building": "house"},
             "geometry": [pt(offset(0.0, 0.0)), pt(offset(4.0, 0.0))]},
            {"type": "way", "tags": {"building": "yes"},
             "geometry": [pt(offset(900.0, 0.0)), pt(offset(910.0, 0.0))]},
        ]});
        let s = osm_sources(&reply, HERE);
        let kinds: Vec<Kind> = s.iter().map(|x| x.kind).collect();
        // The building on the spot and the one 900 m away are left out.
        assert_eq!(
            kinds,
            vec![
                Kind::HighVoltageLine,
                Kind::OverheadLine,
                Kind::Transformer,
                Kind::House
            ]
        );
        assert!(s.iter().all(|x| x.from_osm));
        assert!((s[1].distance_m(HERE) - 50.0).abs() < 0.5);
    }

    #[test]
    fn readings_convert_to_s_units() {
        assert_eq!(s_units(-73.0), "S9");
        assert_eq!(s_units(-103.0), "S4");
        assert_eq!(s_units(-53.0), "S9+20");
        assert_eq!(percent_encode("a[b]=\"c\";"), "a%5Bb%5D%3D%22c%22%3B");
    }

    /// Asks the live services; run with `--ignored`.
    #[test]
    #[ignore]
    fn live_lookups() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let city = LatLon::new(41.9, -87.7);
        let e = fetch_density(Dataset::Census, city, false).unwrap();
        println!("{e:?}");
        assert!(e.per_ha > 1.0);
        let s = fetch_sources(city).unwrap();
        println!("{} sources", s.len());
        assert!(!s.is_empty());
    }
}
