//! HF circuit prediction: which modes (layer × hop count) can carry a signal
//! from the station along a bearing to a given distance, the MUF/FOT/HPF and
//! LUF, the median received signal, noise, SNR, the day-to-day reliability
//! and the multipath (echo) risk.
//!
//! Geometry is the classic mirror model: each hop reflects at the layer height
//! taken from the ionospheric state at its reflection point. For a hop of
//! ground range `d` reflecting at height `h` the take-off angle β comes from
//! [`crate::layers::takeoff_angle_deg`], the angle of incidence at the layer
//! from `sin φ = R cos β / (R + h)`, and the mode MUF is the smallest
//! `fo · sec φ` over the hops (secant law). E-layer screening removes F modes
//! that would already be returned by the E layer at the hop ends.
//!
//! Losses: free space over the slant path, D-region absorption per hop (the
//! George–Bradley figure covers both crossings; it is evaluated at the two
//! crossing points and averaged, [`IonoEnv::absorption_db`]), ground reflection loss at
//! intermediate ground points (sea 0.5 dB, land 2 dB from the land mask), a
//! fixed excess system loss, and a steep penalty above the mode MUF. The
//! local horizons limit the launch at TX and the arrival at RX independently.
//!
//! Reliability combines the day-to-day spread of the MUF (log-normal, upper
//! decile 1.15 × median) with an 8 dB day-to-day spread of the SNR.

use crate::geo::{destination, LatLon, EARTH_RADIUS_KM};
use crate::iono::{noise_figure_db, IonoEnv, LayerState, NoiseEnv, HM_E_KM, H_D_KM};
use crate::layers::takeoff_angle_deg;
use crate::raster::LandMask;
use crate::terrain::TerrainResult;

const SPEED_OF_LIGHT_KM_PER_MS: f64 = 299.792458;
/// VOACAP-style excess system loss, dB.
const EXCESS_LOSS_DB: f64 = 9.9;
/// Day-to-day spread of the SNR about its median, dB (one sigma).
const SNR_SIGMA_DB: f64 = 8.0;
/// Day-to-day spread of ln(MUF): upper decile at 1.15 × median.
pub(crate) const MUF_SIGMA_LN: f64 = 0.109;
/// Lowest take-off angle an antenna is credited with, degrees.
const MIN_TAKEOFF_DEG: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    E,
    Es,
    F1,
    F2,
}

impl Layer {
    pub fn name(self) -> &'static str {
        match self {
            Layer::E => "E",
            Layer::Es => "Es",
            Layer::F1 => "F1",
            Layer::F2 => "F2",
        }
    }
    fn max_hop_km(self) -> f64 {
        match self {
            Layer::E => 2_200.0,
            Layer::Es => 2_300.0,
            Layer::F1 => 3_200.0,
            Layer::F2 => 4_200.0,
        }
    }
}

/// How modes are chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// IONCAP-style: hop counts from fixed longest hops per layer.
    Hop,
    /// ITU-R P.533: up to three E modes to 4000 km (110 km mirror) and up to
    /// six F2 modes from the lowest order that fits `dmax`.
    P533,
}

/// Which layers may carry a mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSet {
    pub e: bool,
    pub es: bool,
    pub f1: bool,
    pub f2: bool,
}

impl LayerSet {
    pub const ALL: LayerSet = LayerSet {
        e: true,
        es: true,
        f1: true,
        f2: true,
    };
    fn has(self, l: Layer) -> bool {
        match l {
            Layer::E => self.e,
            Layer::Es => self.es,
            Layer::F1 => self.f1,
            Layer::F2 => self.f2,
        }
    }
}

/// Where the F2 mirror height comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F2Height {
    /// The height that makes the secant law reproduce M(3000)F2, moved by
    /// any live hmF2 correction.
    Virtual,
    /// P.533 equation (2): 1490 / M(3000)F2 - 176 km at mid-path.
    P533,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F2Muf {
    /// foF2 times the secant of the angle of incidence.
    Secant,
    /// P.533 equations (3) to (6).
    P533,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EScreen {
    Off,
    /// foE · sec i at the ends of every hop.
    HopEnds,
    /// P.533 equation (11): 1.05 · foE · sec i, paths up to 4000 km.
    P533,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverMuf {
    None,
    /// No signal at all above the mode MUF.
    Closed,
    /// 1 dB per percent above the mode MUF, at most 80 dB.
    Linear,
    /// P.533 equations (25) and (26).
    P533,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundLoss {
    /// The same loss at every intermediate reflection.
    Fixed,
    /// 0.5 dB on sea, 2 dB on land.
    LandSea,
    /// Fresnel reflection from the ground constants at each reflection
    /// point, at the mode's angle and the operating frequency.
    Fresnel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auroral {
    None,
    /// 0.1 dB per degree of geomagnetic latitude of the receiver above 50°.
    Excess,
    /// P.533 Table 2 (Lh).
    P533Table,
}

/// Method switches. The default is the engine's original behaviour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Method {
    pub family: Family,
    pub layers: LayerSet,
    pub f2_height: F2Height,
    pub f2_muf: F2Muf,
    pub e_screen: EScreen,
    pub over_muf: OverMuf,
    pub ground: GroundLoss,
    /// Loss per reflection for [`GroundLoss::Fixed`], dB.
    pub ground_fixed_db: f64,
    pub auroral: Auroral,
    /// Fixed excess loss, dB: IONCAP's excess system loss, or P.533's Lz.
    pub excess_loss_db: f64,
    /// Report the operational MUF (basic MUF × Rop of P.1240) for F2 modes.
    pub rop: bool,
    /// Add the powers of the open modes instead of taking the strongest.
    pub power_sum: bool,
    /// P.533 § 5.3 for long paths, when set.
    pub long_path: Option<crate::p533::LongPath>,
    /// Use the CCIR 322 atmospheric noise maps.
    pub atmos_maps: bool,
    /// Lowest take-off angle the antennas are credited with, degrees.
    pub min_takeoff_deg: f64,
    /// Longest E hop, km.
    pub e_hop_km: f64,
    /// Longest F2 hop, km; for the P.533 rule the cap on its own dmax.
    pub f2_hop_km: f64,
    /// P.533 rule: E modes are considered on paths up to this length, km.
    pub e_path_km: f64,
    /// P.533 screening applies on paths up to this length, km.
    pub e_screen_km: f64,
}

impl Method {
    /// The hop and path lengths `family` starts with.
    pub fn family_lengths(&mut self, family: Family) {
        (self.e_hop_km, self.f2_hop_km) = match family {
            Family::Hop => (2200.0, 4200.0),
            Family::P533 => (2000.0, 4000.0),
        };
        self.e_path_km = 4000.0;
        self.e_screen_km = 4000.0;
    }
}

impl Default for Method {
    fn default() -> Self {
        Self {
            family: Family::Hop,
            layers: LayerSet::ALL,
            f2_height: F2Height::Virtual,
            f2_muf: F2Muf::Secant,
            e_screen: EScreen::HopEnds,
            over_muf: OverMuf::Linear,
            ground: GroundLoss::LandSea,
            ground_fixed_db: 2.0,
            auroral: Auroral::Excess,
            excess_loss_db: EXCESS_LOSS_DB,
            rop: false,
            power_sum: false,
            long_path: None,
            atmos_maps: true,
            min_takeoff_deg: MIN_TAKEOFF_DEG,
            e_hop_km: 2200.0,
            f2_hop_km: 4200.0,
            e_path_km: 4000.0,
            e_screen_km: 4000.0,
        }
    }
}

/// Antenna gain against elevation angle (0..=90°, one value per degree) in
/// the direction of the path, dBi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevGain(pub [f32; 91]);

impl ElevGain {
    pub fn at(&self, elev_deg: f64) -> f64 {
        let e = elev_deg.clamp(0.0, 90.0);
        let i = (e.floor() as usize).min(89);
        let t = (e - i as f64) as f32;
        (self.0[i] * (1.0 - t) + self.0[i + 1] * t) as f64
    }
    /// Largest gain between 0° and 8° (P.533 § 5.3.3).
    pub fn max_low(&self) -> f64 {
        self.0[..=8]
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max) as f64
    }
}

/// Ground constants looked up for particular points (SoilGrids), used by
/// [`GroundLoss::Fresnel`]: (point, relative permittivity, conductivity S/m).
#[derive(Clone, Debug, Default)]
pub struct GroundPoints(pub Vec<(LatLon, f64, f64)>);

impl GroundPoints {
    /// Sea water and average ground, (εr, σ).
    pub const SEA: (f64, f64) = (80.0, 5.0);
    pub const LAND: (f64, f64) = (13.0, 0.005);

    /// The looked-up ground within about 30 km of `p`, if any.
    pub fn near(&self, p: LatLon) -> Option<(f64, f64)> {
        self.0
            .iter()
            .filter(|(_, e, s)| e.is_finite() && *e >= 1. && s.is_finite() && *s >= 0.)
            .map(|(q, e, s)| (crate::geo::angular_distance(p, *q), *e, *s))
            .filter(|(d, _, _)| *d * EARTH_RADIUS_KM < 30.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e, s)| (e, s))
    }
}

/// The ground a reflection meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub land: bool,
    pub eps_r: f64,
    /// Conductivity, S/m.
    pub sigma: f64,
    /// Conductivity comes from a nearby SoilGrids estimate.
    pub looked_up: bool,
    /// Live volumetric water content (m³/m³) used for permittivity only.
    pub moisture: Option<f64>,
}

impl Ground {
    pub const SOILGRIDS: &'static str = "SoilGrids 250 m (nearby sample)";
    pub const COMBINED: &'static str = "SoilGrids 250 m + ECMWF (permittivity)";

    /// One ground model for propagation, raytracing and the slice strip.
    /// Only a valid SoilGrids sample can opt into a live permittivity update.
    pub fn sample(
        p: LatLon,
        mask: &LandMask,
        points: Option<&GroundPoints>,
        water: Option<&crate::ecmwf::SoilMoisture>,
    ) -> Self {
        let land = mask.is_land(p.lat as f32, p.lon as f32);
        let sample = points.filter(|_| land).and_then(|points| points.near(p));
        let default = if land { GroundPoints::LAND } else { GroundPoints::SEA };
        let (eps_r, sigma) = sample.unwrap_or(default);
        let moisture = sample.and_then(|_| water?.at(p.lat, p.lon));
        Self {
            land,
            eps_r: moisture.map_or(eps_r, crate::soil::topp_permittivity),
            sigma,
            looked_up: sample.is_some(),
            moisture,
        }
    }

    pub fn source(&self) -> &'static str {
        if !self.land {
            "Sea water"
        } else if !self.looked_up {
            "Average land"
        } else if self.moisture.is_some() {
            Self::COMBINED
        } else {
            Self::SOILGRIDS
        }
    }
}

/// Ground constants at a reflection point.
pub fn ground_at(env: &ModelEnv, p: LatLon) -> Ground {
    Ground::sample(p, env.land, env.ground, env.moisture)
}

/// Loss at one ground reflection, dB: Fresnel coefficients for ground of
/// relative permittivity `eps_r` and conductivity `sigma` (S/m) at grazing
/// angle `elev_deg`, averaged over the two polarisations.
pub fn fresnel_loss_db(eps_r: f64, sigma: f64, f_mhz: f64, elev_deg: f64) -> f64 {
    use num_complex::Complex64;
    let psi = elev_deg.clamp(0.1, 90.0).to_radians();
    let (sin, cos2) = (psi.sin(), psi.cos().powi(2));
    let e = Complex64::new(eps_r, -18_000.0 * sigma / f_mhz.max(0.01));
    let root = (e - cos2).sqrt();
    let rh = (Complex64::from(sin) - root) / (Complex64::from(sin) + root);
    let rv = (e * sin - root) / (e * sin + root);
    (-10.0 * (0.5 * (rh.norm_sqr() + rv.norm_sqr())).max(1e-12).log10()).max(0.0)
}

/// P.533 equations (4) to (6): the F2 MUF factor for a hop of `d_km`.
/// Returns (factor on foF2, gyro term weight `1 - d/dmax`, dmax km).
pub fn p533_f2_factor(
    m3000: f64,
    fo_f2: f64,
    fo_e: f64,
    d_km: f64,
    cap_km: Option<f64>,
) -> (f64, f64, f64) {
    let x = (fo_f2 / fo_e.max(0.01)).max(2.0);
    let b = m3000 - 0.124 + (m3000 * m3000 - 4.0) * (0.0215 + 0.005 * (7.854 / x - 1.9635).sin());
    let mut dmax = 4780.0
        + (12610.0 + 2140.0 / x.powi(2) - 49720.0 / x.powi(4) + 688900.0 / x.powi(6))
            * (1.0 / b - 0.303);
    if let Some(cap) = cap_km {
        dmax = dmax.min(cap);
    }
    let dmax = dmax.max(500.0);
    let cd = |d: f64| {
        let z = 1.0 - 2.0 * d / dmax;
        0.74 - 0.591 * z - 0.424 * z.powi(2) - 0.090 * z.powi(3)
            + 0.088 * z.powi(4)
            + 0.181 * z.powi(5)
            + 0.096 * z.powi(6)
    };
    let d = d_km.min(dmax);
    (1.0 + cd(d) / cd(3000.0) * (b - 1.0), 1.0 - d / dmax, dmax)
}

/// P.533 equation (2): F2 mirror-reflection height, km.
pub fn p533_mirror_height_km(m3000: f64) -> f64 {
    (1490.0 / m3000.max(1.5) - 176.0).clamp(150.0, 500.0)
}

/// Everything about the circuit that does not change with the hour.
#[derive(Clone, Copy)]
pub struct Circuit {
    pub tx: LatLon,
    /// Initial bearing of the path from the station.
    pub az_deg: f64,
    /// Ground distance along the path (may exceed half the circumference for a long path).
    pub dist_km: f64,
    pub eirp_dbw: f64,
    pub bandwidth_hz: f64,
    pub required_snr_db: f64,
    pub noise: NoiseEnv,
    /// Noise profile of the receiving location, when it has one; it takes
    /// the place of `noise`.
    pub noise_profile: Option<crate::noise::Profile>,
    /// Receive antenna gain, dBi.
    pub rx_gain_dbi: f64,
    /// Terrain horizon at the station in the path direction, degrees, if known.
    pub horizon_deg: Option<f64>,
    pub method: Method,
    /// Antenna patterns towards the path; they add to `eirp_dbw` and
    /// `rx_gain_dbi` at each mode's angle.
    pub tx_gain: Option<ElevGain>,
    pub rx_gain: Option<ElevGain>,
}

impl Circuit {
    pub fn point_at(&self, d_km: f64) -> LatLon {
        destination(self.tx, self.az_deg, d_km / EARTH_RADIUS_KM)
    }
    pub fn rx(&self) -> LatLon {
        self.point_at(self.dist_km)
    }
}

/// Shared model inputs for one hour.
#[derive(Clone, Copy)]
pub struct ModelEnv<'a> {
    pub iono: IonoEnv<'a>,
    pub land: &'a LandMask,
    pub terrain: Option<&'a TerrainResult>,
    pub terrain_b: Option<&'a TerrainResult>,
    /// Looked-up ground constants for Fresnel ground loss.
    pub ground: Option<&'a GroundPoints>,
    /// Optional ECMWF moisture for permittivity at SoilGrids samples.
    pub moisture: Option<&'a crate::ecmwf::SoilMoisture>,
}

#[derive(Clone, Debug)]
pub struct Mode {
    pub layer: Layer,
    pub hops: u32,
    pub takeoff_deg: f64,
    /// Angle of incidence at the layer, degrees.
    pub incidence_deg: f64,
    /// Mean reflection height over the hops, km.
    pub height_km: f64,
    pub muf_mhz: f64,
    pub path_km: f64,
    pub delay_ms: f64,
    pub loss_fs_db: f64,
    pub loss_abs_db: f64,
    pub loss_ground_db: f64,
    pub loss_over_muf_db: f64,
    /// Sporadic-E reflection loss (Es modes) or Es obscuration loss (F modes), dB.
    pub loss_es_db: f64,
    /// Auroral loss (P.533 Lh), dB.
    pub loss_auroral_db: f64,
    /// Transmit plus receive antenna pattern gain at the mode's angle, dB.
    pub antenna_db: f64,
    /// Es modes: probability that the day's Es MUF exceeds the frequency.
    pub es_prob: Option<f64>,
    /// Median received power, dBW (isotropic receive antenna).
    pub p_rx_dbw: f64,
    pub snr_db: f64,
    /// Why the mode cannot exist geometrically (hop too long, terrain), if it cannot.
    pub blocked: Option<&'static str>,
    /// E screening, the Es minimum frequency or the MUF rule excludes this mode.
    pub screened: bool,
    /// The reason the MUF rule excludes this mode at the operating frequency.
    pub closed: Option<&'static str>,
}

impl Mode {
    pub fn name(&self) -> String {
        format!("{}{}", self.hops, self.layer.name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EchoRisk {
    Low,
    Moderate,
    High,
}

impl EchoRisk {
    pub fn label(self) -> &'static str {
        match self {
            EchoRisk::Low => "low",
            EchoRisk::Moderate => "moderate",
            EchoRisk::High => "high",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Prediction {
    pub f_mhz: f64,
    /// Highest mode MUF among geometrically possible modes (0 when none).
    pub muf_mhz: f64,
    pub fot_mhz: f64,
    pub hpf_mhz: f64,
    pub modes: Vec<Mode>,
    /// Index of the strongest open mode.
    pub best: Option<usize>,
    /// Median received power of everything that arrives, dBW: the strongest
    /// mode, the sum of the open modes, or the long-path composite signal.
    pub signal_dbw: Option<f64>,
    /// The long-path method's part in the answer, when it was used.
    pub composite: Option<Composite>,
    pub noise_dbw: f64,
    /// Atmospheric-noise upper and lower decile spreads from the CCIR 322 maps, dB.
    pub noise_deciles_db: Option<(f64, f64)>,
    pub snr_db: f64,
    pub reliability_pct: f64,
    /// Open modes within 10 dB of the strongest.
    pub strong_modes: usize,
    pub delay_spread_ms: f64,
    pub echo: EchoRisk,
    /// Layer states at the path's control points (reflection points of the best mode, or path quarter points).
    pub rx_state: LayerState,
}

/// Result of the P.533 long-path method for one frequency.
#[derive(Clone, Copy, Debug)]
pub struct Composite {
    pub prep: crate::p533::LongPrep,
    /// Power from the long-path method alone, dBW.
    pub p_dbw: f64,
}

impl Prediction {
    pub fn best_mode(&self) -> Option<&Mode> {
        self.best.map(|i| &self.modes[i])
    }
    pub fn p_rx_dbm(&self) -> Option<f64> {
        self.signal_dbw.map(|p| p + 30.0)
    }
    /// Does any signal arrive (an open mode, or the long-path composite)?
    pub fn open(&self) -> bool {
        self.signal_dbw.is_some()
    }
}

/// Standard normal CDF.
pub fn phi(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

/// Probability that a day's MUF, distributed with the given lower decile,
/// median and upper decile, exceeds `f` (VOACAP's `PRBMUF` with a normal tail
/// on each side of the median).
pub fn prob_muf_above(f: f64, lower: f64, median: f64, upper: f64) -> f64 {
    let sigma = if f <= median {
        (median - lower) / 1.2816
    } else {
        (upper - median) / 1.2816
    };
    let sigma = sigma.max(0.05);
    phi((median - f) / sigma)
}

fn erf(x: f64) -> f64 {
    // Abramowitz & Stegun 7.1.26, |error| < 1.5e-7.
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-x * x).exp();
    if x >= 0.0 {
        y
    } else {
        -y
    }
}

fn sec_phi(takeoff_deg: f64, h_km: f64) -> (f64, f64) {
    let sin_phi = (EARTH_RADIUS_KM * takeoff_deg.to_radians().cos() / (EARTH_RADIUS_KM + h_km))
        .clamp(0.0, 1.0);
    let phi = sin_phi.asin();
    (phi.to_degrees(), 1.0 / phi.cos().max(1e-3))
}

/// Slant length of one hop (ground to reflection height and back), km.
fn hop_slant_km(takeoff_deg: f64, h_km: f64) -> f64 {
    let b = takeoff_deg.to_radians();
    let r = EARTH_RADIUS_KM;
    let s = (r * r * b.sin().powi(2) + 2.0 * r * h_km + h_km * h_km).sqrt() - r * b.sin();
    2.0 * s
}

/// Frequency-independent part of a mode: geometry, control-point states and
/// the losses that do not depend on the operating frequency.
pub struct ModePrep {
    layer: Layer,
    hops: u32,
    height_km: f64,
    takeoff_deg: f64,
    incidence_deg: f64,
    muf_mhz: f64,
    path_km: f64,
    ground_db: f64,
    /// Intermediate ground reflection points, and their (εr, σ) when the
    /// ground loss is worked out from them.
    bounce: Vec<LatLon>,
    bounce_ground: Vec<(f64, f64)>,
    lh_db: f64,
    blocked: Option<&'static str>,
    sec_d: f64,
    /// Highest `foE · sec φ_E` over the hop ends: the mode is E-screened below it.
    e_cutoff_mhz: f64,
    /// Es modes: (lower decile, median, upper decile) MUF over the hops.
    es_muf: Option<(f64, f64, f64)>,
    /// F modes: highest sporadic-E MUF (deciles) at the hop ends, for obscuration.
    es_obscuring: Option<(f64, f64, f64)>,
    /// Layer states at the D-region crossings (two per hop).
    crossings: Vec<LayerState>,
}

/// A circuit's modes prepared for evaluation at any frequency.
pub struct Prepared {
    pub modes: Vec<ModePrep>,
    pub rx: LatLon,
    pub rx_state: LayerState,
    pub long: Option<crate::p533::LongPrep>,
    /// Operational over basic MUF for F2 modes (1 unless the method asks).
    rop: f64,
}

impl Prepared {
    /// Intermediate ground reflection points of every possible mode.
    pub fn bounce_points(&self) -> Vec<LatLon> {
        self.modes
            .iter()
            .filter(|m| m.blocked.is_none())
            .flat_map(|m| m.bounce.iter().copied())
            .collect()
    }
}

/// Match profiles to physical sites regardless of which end transmits.
/// Allow a metre for rounding when reconstructing a path endpoint.
fn endpoint_profiles<'a>(
    tx: LatLon,
    rx: LatLon,
    env: &ModelEnv<'a>,
) -> (Option<&'a TerrainResult>, Option<&'a TerrainResult>) {
    let at = |p| {
        [env.terrain, env.terrain_b]
            .into_iter()
            .flatten()
            .find(|t| crate::geo::angular_distance(t.center, p) * EARTH_RADIUS_KM < 0.001)
    };
    (at(tx), at(rx))
}

/// Build the modes of a circuit for the hour described by `env`.
pub fn prepare(c: &Circuit, env: &ModelEnv) -> Prepared {
    let d = c.dist_km.max(1.0);
    let rx = c.rx();
    let rx_state = env.iono.state(rx);
    let (tx_profile, rx_profile) = endpoint_profiles(c.tx, rx, env);
    let tx_floor = c
        .horizon_deg
        .filter(|v| v.is_finite())
        .into_iter()
        .chain(tx_profile.and_then(|t| t.horizon_at(c.az_deg)))
        .reduce(f64::max);
    // Looking backwards along the last kilometre handles long arcs as well
    // as short ones. TX azimuth + 180° is generally wrong at the receiver.
    let rx_floor = rx_profile.and_then(|t| {
        let back = crate::geo::bearing(rx, c.point_at((c.dist_km - 1.).max(0.)));
        t.horizon_at(back)
    });
    let method = c.method;
    let p533 = method.family == Family::P533;
    // P.533 works from M(3000)F2 at the path mid-point.
    let mid = c.point_at(d / 2.0);
    let wants_m3 = p533 || method.f2_height == F2Height::P533;
    let mid_m3 = if wants_m3 { env.iono.m3000(mid) } else { None };
    let mid_state = env.iono.state(mid);
    let p533_f2 = mid_m3.map(|m3| {
        let (_, _, dmax) = p533_f2_factor(
            m3,
            mid_state.fo_f2,
            mid_state.fo_e,
            3000.0,
            Some(method.f2_hop_km),
        );
        (p533_mirror_height_km(m3), dmax)
    });
    let max_hop = |layer: Layer| match layer {
        Layer::E => method.e_hop_km.max(100.0),
        Layer::F2 => method.f2_hop_km.max(100.0),
        _ => layer.max_hop_km(),
    };
    let mut modes = Vec::new();
    for layer in [Layer::E, Layer::Es, Layer::F1, Layer::F2] {
        if !method.layers.has(layer) {
            continue;
        }
        let (n_min, n_max) = if p533 {
            match layer {
                // E modes on paths up to a set length (4000 km): the lowest
                // order with hops up to a set length (2000 km) and the next two.
                Layer::E if d > method.e_path_km => continue,
                Layer::E => {
                    let n0 = (d / max_hop(layer)).ceil().max(1.0) as u32;
                    (n0, n0 + 2)
                }
                // F2: the lowest order with hops up to dmax and the next five.
                Layer::F2 => {
                    let dmax = p533_f2.map(|x| x.1).unwrap_or(max_hop(layer));
                    let n0 = (d / dmax).ceil().max(1.0) as u32;
                    (n0, n0 + 5)
                }
                // Not P.533 modes; when asked for, chosen the IONCAP way.
                Layer::Es => ((d / max_hop(layer)).ceil().max(1.0) as u32, 2),
                Layer::F1 => {
                    let n0 = (d / max_hop(layer)).ceil().max(1.0) as u32;
                    (n0, (n0 + 1).min(3))
                }
            }
        } else {
            let n_min = (d / max_hop(layer)).ceil().max(1.0) as u32;
            let n_max = match layer {
                Layer::E => (n_min + 1).min(4),
                Layer::Es => 2, // VOACAP considers one- and two-hop Es only
                Layer::F1 => (n_min + 1).min(3),
                Layer::F2 => n_min + 2,
            };
            (n_min, n_max)
        };
        if n_min > n_max {
            continue;
        }
        for n in n_min..=n_max {
            let hop = d / n as f64;
            let refl_pts: Vec<LatLon> =
                (0..n).map(|i| c.point_at(hop * (i as f64 + 0.5))).collect();
            let refl: Vec<LayerState> = refl_pts.iter().map(|p| env.iono.state(*p)).collect();
            let fo_and_h: Vec<(f64, f64)> = refl
                .iter()
                .map(|s| match layer {
                    Layer::E if p533 => (s.fo_e, HM_E_KM),
                    Layer::E => (s.fo_e, s.hm_e),
                    Layer::Es => (s.fo_es.map(|e| e.1).unwrap_or(0.0), HM_E_KM),
                    Layer::F1 => (s.fo_f1.unwrap_or(0.0), s.hm_f1),
                    Layer::F2 => (s.fo_f2, s.hv_f2),
                })
                .collect();
            if layer == Layer::F1 && fo_and_h.iter().any(|(fo, _)| *fo <= 0.0) {
                continue; // F1 only exists in daylight along the whole path
            }
            if layer == Layer::Es && refl.iter().any(|s| s.fo_es.is_none()) {
                continue; // no Es maps loaded
            }
            let h = match (method.f2_height, layer, p533_f2) {
                (F2Height::P533, Layer::F2, Some((hr, _))) => hr,
                _ => fo_and_h.iter().map(|x| x.1).sum::<f64>() / n as f64,
            };
            // Symmetric hops have equal launch and arrival elevations, but
            // each endpoint has its own horizon and antenna pattern.
            let takeoff = takeoff_angle_deg(d, n, h);
            let blocked = if takeoff < MIN_TAKEOFF_DEG {
                Some("hop too long for this layer")
            } else if takeoff < method.min_takeoff_deg {
                Some("below the minimum take-off angle")
            } else if tx_floor.is_some_and(|floor| takeoff < floor) {
                Some("below the transmit terrain horizon")
            } else if rx_floor.is_some_and(|floor| takeoff < floor) {
                Some("below the receive terrain horizon")
            } else {
                None
            };
            let beta = takeoff.max(MIN_TAKEOFF_DEG);
            let (phi_deg, sec) = sec_phi(beta, h);
            let mut muf = fo_and_h
                .iter()
                .map(|(fo, _)| fo * sec)
                .fold(f64::INFINITY, f64::min);
            if method.f2_muf == F2Muf::P533 && layer == Layer::F2 {
                // Equation (3) at each reflection point; the weakest decides.
                // The gyrofrequency is wanted at 300 km, the state has 100 km.
                let fh_scale = ((EARTH_RADIUS_KM + 100.0) / (EARTH_RADIUS_KM + 300.0)).powi(3);
                let by_formula = refl_pts
                    .iter()
                    .zip(&refl)
                    .filter_map(|(p, s)| {
                        let m3 = env.iono.m3000(*p)?;
                        let (k, gyro, _) =
                            p533_f2_factor(m3, s.fo_f2, s.fo_e, hop, Some(method.f2_hop_km));
                        Some(k * s.fo_f2 + 0.5 * s.fh_mhz * fh_scale * gyro)
                    })
                    .fold(f64::INFINITY, f64::min);
                if by_formula.is_finite() {
                    muf = by_formula;
                }
            }
            let (_, sec_e) = sec_phi(beta, HM_E_KM);
            let (_, sec_d) = sec_phi(beta, H_D_KM);
            // Es MUF deciles at the reflection points (the weakest hop decides).
            let es_muf = (layer == Layer::Es).then(|| {
                refl.iter()
                    .filter_map(|s| s.fo_es)
                    .map(|(lo, med, hi)| (lo * sec, med * sec, hi * sec))
                    .fold((f64::INFINITY, f64::INFINITY, f64::INFINITY), |a, b| {
                        if b.1 < a.1 {
                            b
                        } else {
                            a
                        }
                    })
            });
            let mut crossings = Vec::with_capacity(2 * n as usize);
            let mut e_cutoff: f64 = 0.0;
            let mut es_obscuring: Option<(f64, f64, f64)> = None;
            for i in 0..n {
                for frac in [0.12, 0.88] {
                    let st = env.iono.state(c.point_at(hop * (i as f64 + frac)));
                    if matches!(layer, Layer::F1 | Layer::F2) {
                        if method.e_screen == EScreen::HopEnds {
                            e_cutoff = e_cutoff.max(st.fo_e * sec_e);
                        }
                        if let Some((lo, med, hi)) = st.fo_es.filter(|_| method.layers.es) {
                            let cand = (lo * sec_e, med * sec_e, hi * sec_e);
                            if es_obscuring.is_none_or(|o| cand.1 > o.1) {
                                es_obscuring = Some(cand);
                            }
                        }
                    }
                    crossings.push(st);
                }
            }
            let mut ground = 0.0;
            let mut bounce = Vec::with_capacity(n as usize - 1);
            let mut bounce_ground = Vec::new();
            for i in 1..n {
                let p = c.point_at(hop * i as f64);
                let g = ground_at(env, p);
                let land = g.land;
                bounce.push(p);
                match method.ground {
                    // P.533 equation (27) is 2 dB per intermediate reflection.
                    GroundLoss::Fixed => ground += method.ground_fixed_db,
                    GroundLoss::LandSea => ground += if land { 2.0 } else { 0.5 },
                    GroundLoss::Fresnel => bounce_ground.push((g.eps_r, g.sigma)),
                }
            }
            let lh_db = if method.auroral == Auroral::P533Table {
                refl_pts
                    .iter()
                    .map(|p| crate::p533::lh_db(*p, env.iono.ut_hours, env.iono.month, d))
                    .sum::<f64>()
                    / n as f64
            } else {
                0.0
            };
            if method.e_screen == EScreen::P533 && layer == Layer::F2 && d <= method.e_screen_km {
                // Equation (11): fs = 1.05 foE sec i, foE at the mid-point, or
                // the higher of the points 1000 km from each end.
                let fo_e = if d <= 2000.0 {
                    mid_state.fo_e
                } else {
                    env.iono
                        .state(c.point_at(1000.0))
                        .fo_e
                        .max(env.iono.state(c.point_at(d - 1000.0)).fo_e)
                };
                e_cutoff = 1.05 * fo_e * sec_e;
            }
            modes.push(ModePrep {
                layer,
                hops: n,
                height_km: h,
                takeoff_deg: takeoff,
                incidence_deg: phi_deg,
                muf_mhz: muf,
                path_km: n as f64 * hop_slant_km(beta, h),
                ground_db: ground,
                bounce,
                bounce_ground,
                lh_db,
                blocked,
                sec_d,
                e_cutoff_mhz: e_cutoff,
                es_muf,
                es_obscuring,
                crossings,
            });
        }
    }
    let long = method
        .long_path
        .and_then(|lp| crate::p533::long_prepare(c, env, &lp))
        .filter(|lp| {
            // P.533's composite uses a 300 km mirror for its representative hop.
            let el = takeoff_angle_deg(d, lp.hops, 300.);
            tx_floor.is_none_or(|floor| el >= floor) && rx_floor.is_none_or(|floor| el >= floor)
        });
    let rop = if method.rop {
        crate::p533::rop(c.eirp_dbw, env.iono.month, mid, mid_state.chi_deg)
    } else {
        1.0
    };
    Prepared {
        modes,
        rx,
        rx_state,
        long,
        rop,
    }
}

/// Evaluate prepared modes at `f_mhz`.
pub fn evaluate(c: &Circuit, env: &ModelEnv, prep: &Prepared, f_mhz: f64) -> Prediction {
    let rx_state = prep.rx_state;
    let mut modes: Vec<Mode> = prep
        .modes
        .iter()
        .map(|m| {
            // One George–Bradley figure per hop, averaged over its two D-region crossings.
            let absorption: f64 = m
                .crossings
                .iter()
                .map(|s| 0.5 * env.iono.absorption_db(s, f_mhz, m.sec_d))
                .sum();
            let loss_fs = 32.45 + 20.0 * f_mhz.max(0.1).log10() + 20.0 * m.path_km.log10();
            // Sporadic E: the layer is partially reflecting; VOACAP charges
            // 8.9136 · P^-0.7 dB per hop, P being the chance the day's Es MUF
            // exceeds the frequency. Above the median MUF no extra over-MUF
            // penalty is applied, the probability already carries it.
            let closed =
                (m.layer != Layer::Es && c.method.over_muf == OverMuf::Closed && f_mhz > m.muf_mhz)
                    .then_some("above its MUF");
            let (over, loss_es, es_prob) = match (m.layer, m.es_muf) {
                (Layer::Es, Some((lo, med, hi))) => {
                    let p = prob_muf_above(f_mhz, lo, med, hi);
                    let per_hop = 8.9136 * p.clamp(0.001, 0.9).powf(-0.7);
                    (0.0, per_hop * m.hops as f64, Some(p.powi(m.hops as i32)))
                }
                _ => {
                    let ratio = f_mhz / m.muf_mhz.max(0.01) - 1.0;
                    let over = if ratio <= 0.0 {
                        0.0
                    } else {
                        match (c.method.over_muf, m.layer) {
                            (OverMuf::None | OverMuf::Closed, _) => 0.0,
                            (OverMuf::Linear, _) => (100.0 * ratio).min(80.0),
                            // Equations (25) and (26).
                            (OverMuf::P533, Layer::E) => (130.0 * ratio * ratio).min(81.0),
                            (OverMuf::P533, _) => (36.0 * ratio.sqrt()).min(62.0),
                        }
                    };
                    // F modes lose part of their energy to an Es layer that would
                    // reflect the frequency: up to 3 dB per hop, scaled by the
                    // probability that the Es MUF at the hop ends exceeds it.
                    let obsc = m
                        .es_obscuring
                        .map(|(lo, med, hi)| {
                            3.0 * m.hops as f64 * prob_muf_above(f_mhz, lo, med, hi)
                        })
                        .unwrap_or(0.0);
                    (over, obsc, None)
                }
            };
            let auroral = match c.method.auroral {
                Auroral::None => 0.0,
                Auroral::Excess => (rx_state.mlat_deg.abs() - 50.0).max(0.0) * 0.1,
                Auroral::P533Table => m.lh_db,
            };
            let excess = c.method.excess_loss_db + auroral;
            let ground_db = m.ground_db
                + m.bounce_ground
                    .iter()
                    .map(|(e, s)| fresnel_loss_db(*e, *s, f_mhz, m.takeoff_deg))
                    .sum::<f64>();
            let antenna_db = c.tx_gain.map(|g| g.at(m.takeoff_deg)).unwrap_or(0.0)
                + c.rx_gain.map(|g| g.at(m.takeoff_deg)).unwrap_or(0.0);
            Mode {
                layer: m.layer,
                hops: m.hops,
                takeoff_deg: m.takeoff_deg,
                incidence_deg: m.incidence_deg,
                height_km: m.height_km,
                muf_mhz: m.muf_mhz,
                path_km: m.path_km,
                delay_ms: m.path_km / SPEED_OF_LIGHT_KM_PER_MS,
                loss_fs_db: loss_fs,
                loss_abs_db: absorption,
                loss_ground_db: ground_db,
                loss_over_muf_db: over,
                loss_es_db: loss_es,
                loss_auroral_db: auroral,
                antenna_db,
                es_prob,
                p_rx_dbw: c.eirp_dbw + c.rx_gain_dbi + antenna_db
                    - loss_fs
                    - absorption
                    - ground_db
                    - over
                    - loss_es
                    - excess,
                snr_db: 0.0,
                blocked: m.blocked,
                screened: closed.is_some()
                    || (matches!(m.layer, Layer::F1 | Layer::F2) && m.e_cutoff_mhz >= f_mhz)
                    || (m.layer == Layer::Es && f_mhz <= 3.0),
                closed,
            }
        })
        .collect();

    // Noise at the receiver and SNR per mode.
    let atmos = if c.method.atmos_maps {
        env.iono.atmospheric_noise(prep.rx, f_mhz)
    } else {
        None
    };
    let fa = noise_figure_db(
        c.noise,
        c.noise_profile.as_ref(),
        f_mhz,
        prep.rx,
        rx_state.chi_deg,
        atmos.map(|a| a.fa_db),
    );
    // Day-to-day spread of the noise: the atmospheric component's upper decile
    // (CCIR 322), weighted by its share of the total noise power.
    let noise_sigma_db = atmos
        .map(|a| {
            let share = 10f64.powf((a.fa_db - fa) / 10.0).clamp(0.0, 1.0);
            a.du_db.max(0.0) / 1.2816 * share
        })
        .unwrap_or(0.0);
    let snr_sigma_db = (SNR_SIGMA_DB * SNR_SIGMA_DB + noise_sigma_db * noise_sigma_db).sqrt();
    let noise_dbw = -204.0 + fa + 10.0 * c.bandwidth_hz.max(1.0).log10();
    for m in &mut modes {
        m.snr_db = m.p_rx_dbw - noise_dbw;
    }

    // The MUF is a property of the path geometry; screening depends on the
    // operating frequency and only decides which modes are open at it. With
    // Rop the F2 modes report their operational MUF.
    let mut muf = modes
        .iter()
        .filter(|m| m.blocked.is_none())
        .map(|m| {
            if m.layer == Layer::F2 {
                m.muf_mhz * prep.rop
            } else {
                m.muf_mhz
            }
        })
        .fold(0.0, f64::max);
    let open: Vec<usize> = (0..modes.len())
        .filter(|&i| modes[i].blocked.is_none() && !modes[i].screened)
        .collect();
    let best = open
        .iter()
        .copied()
        .max_by(|&a, &b| modes[a].p_rx_dbw.total_cmp(&modes[b].p_rx_dbw));

    // P.533 equation (28): the powers of the open modes add.
    let mut signal_dbw = best.map(|i| {
        if c.method.power_sum {
            10.0 * open
                .iter()
                .map(|&i| 10f64.powf(modes[i].p_rx_dbw / 10.0))
                .sum::<f64>()
                .log10()
        } else {
            modes[i].p_rx_dbw
        }
    });
    // P.533 §§ 5.3 and 5.4: the composite signal on long paths, alone beyond
    // the upper limit and interpolated with the hop prediction below it.
    let composite = match (&prep.long, c.method.long_path) {
        (Some(lp), Some(settings)) => {
            let p_dbw = crate::p533::long_power_dbw(
                lp,
                &settings,
                f_mhz,
                c.eirp_dbw,
                c.tx_gain.map(|g| g.max_low()).unwrap_or(0.0),
                c.rx_gain_dbi + c.rx_gain.map(|g| g.max_low()).unwrap_or(0.0),
            );
            signal_dbw = Some(if lp.weight >= 1.0 {
                p_dbw
            } else {
                crate::p533::interpolate_db(
                    signal_dbw.unwrap_or(f64::NEG_INFINITY),
                    p_dbw,
                    lp.weight,
                )
            });
            if lp.weight >= 1.0 {
                muf = lp.f_m;
            }
            Some(Composite { prep: *lp, p_dbw })
        }
        _ => None,
    };
    let (snr, reliability) = match signal_dbw {
        Some(p) => {
            let snr_db = p - noise_dbw;
            let by_mode = best.filter(|_| composite.is_none_or(|c| c.prep.weight < 1.0));
            let p_muf = match by_mode {
                Some(i) => modes[i].es_prob.unwrap_or_else(|| {
                    phi((modes[i].muf_mhz.max(0.01) / f_mhz).ln() / MUF_SIGMA_LN)
                }),
                None => phi((muf.max(0.01) / f_mhz).ln() / MUF_SIGMA_LN),
            };
            let p_snr = phi((snr_db - c.required_snr_db) / snr_sigma_db);
            (snr_db, 100.0 * p_muf * p_snr)
        }
        None => (f64::NEG_INFINITY, 0.0),
    };

    // Multipath: open modes within 10 dB of the strongest, and their delay spread.
    let mut strong = 0;
    let mut spread = 0.0;
    if let Some(b) = best {
        let p_best = modes[b].p_rx_dbw;
        let strong_modes: Vec<&Mode> = open
            .iter()
            .map(|&i| &modes[i])
            .filter(|m| m.p_rx_dbw >= p_best - 10.0 && m.snr_db >= c.required_snr_db - 10.0)
            .collect();
        strong = strong_modes.len();
        let dmin = strong_modes
            .iter()
            .map(|m| m.delay_ms)
            .fold(f64::INFINITY, f64::min);
        let dmax = strong_modes
            .iter()
            .map(|m| m.delay_ms)
            .fold(f64::NEG_INFINITY, f64::max);
        if strong >= 2 {
            spread = dmax - dmin;
        }
    }
    let echo = if strong >= 2 && spread >= 0.85 {
        EchoRisk::High
    } else if strong >= 2 && spread >= 0.3 {
        EchoRisk::Moderate
    } else {
        EchoRisk::Low
    };

    Prediction {
        f_mhz,
        muf_mhz: muf,
        fot_mhz: 0.85 * muf,
        hpf_mhz: 1.15 * muf,
        modes,
        best,
        signal_dbw,
        composite,
        noise_dbw,
        noise_deciles_db: atmos.map(|a| (a.du_db, a.dl_db)),
        snr_db: snr,
        reliability_pct: reliability,
        strong_modes: strong,
        delay_spread_ms: spread,
        echo,
        rx_state,
    }
}

/// Predict the circuit at `f_mhz` (prepare + evaluate).
pub fn predict(c: &Circuit, env: &ModelEnv, f_mhz: f64) -> Prediction {
    evaluate(c, env, &prepare(c, env), f_mhz)
}

/// Lowest frequency in `freqs` (ascending) whose median SNR meets the
/// requirement with the mode MUF above it, i.e. the LUF.
pub fn luf_mhz(c: &Circuit, env: &ModelEnv, prep: &Prepared, freqs: &[f64]) -> Option<f64> {
    freqs.iter().copied().find(|&f| {
        let p = evaluate(c, env, prep, f);
        p.open() && p.snr_db >= c.required_snr_db && f <= p.muf_mhz
    })
}

/// A full day's table: `grid[hour][freq]` plus MUF/FOT/LUF per hour.
pub struct DayTable {
    pub freqs: Vec<f64>,
    pub grid: Vec<Vec<Prediction>>,
    pub muf: Vec<f64>,
    pub fot: Vec<f64>,
    pub luf: Vec<Option<f64>>,
}

/// Build the day table from per-hour environments (`envs[h]` for UTC hour `h`).
pub fn day_table<'a>(c: &Circuit, envs: &[ModelEnv<'a>], freqs: &[f64]) -> DayTable {
    let mut grid = Vec::with_capacity(envs.len());
    let mut muf = Vec::new();
    let mut fot = Vec::new();
    let mut luf = Vec::new();
    for env in envs {
        let prep = prepare(c, env);
        let row: Vec<Prediction> = freqs.iter().map(|&f| evaluate(c, env, &prep, f)).collect();
        let m = row.iter().map(|p| p.muf_mhz).fold(0.0, f64::max);
        muf.push(m);
        fot.push(0.85 * m);
        luf.push(
            row.iter()
                .find(|p| p.open() && p.snr_db >= c.required_snr_db && p.f_mhz <= p.muf_mhz)
                .map(|p| p.f_mhz),
        );
        grid.push(row);
    }
    DayTable {
        freqs: freqs.to_vec(),
        grid,
        muf,
        fot,
        luf,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wmm::DipoleFrame;

    fn env<'a>(frame: &'a DipoleFrame, land: &'a LandMask, subsolar: LatLon) -> ModelEnv<'a> {
        ModelEnv {
            iono: IonoEnv {
                r12: 100.0,
                kp: 2.0,
                subsolar,
                ut_hours: 12.0,
                subsolar_now: subsolar,
                ut_hours_now: 12.0,
                frame,
                clim: None,
                correction: None,
                voa: None,
                month: 12,
                drap: None,
                ovation: None,
                profile: None,
            },
            land,
            terrain: None,
            terrain_b: None,
            ground: None,
            moisture: None,
        }
    }

    fn circuit(dist_km: f64) -> Circuit {
        Circuit {
            tx: LatLon::new(39.4, -76.7),
            az_deg: 60.0,
            dist_km,
            eirp_dbw: 20.0,
            bandwidth_hz: 2700.0,
            required_snr_db: 10.0,
            noise: NoiseEnv::Rural,
            noise_profile: None,
            rx_gain_dbi: 0.0,
            horizon_deg: None,
            method: Method::default(),
            tx_gain: None,
            rx_gain: None,
        }
    }

    #[test]
    fn reach_counts_the_fewest_hops_that_meet_the_snr() {
        use crate::modelview::{format_value, reach_value, Overlay};
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let env = env(&frame, &land, LatLon::new(-23.0, -20.0));
        let c = circuit(3000.0);
        let mut seen = std::collections::BTreeSet::new();
        for f in [3.5, 7.0, 10.1, 14.1, 21.2, 28.3] {
            let p = predict(&c, &env, f);
            for need in [-200.0, 0.0, 10.0, 500.0] {
                let v = reach_value(&p, need);
                let usable = |m: &&Mode| m.blocked.is_none() && !m.screened && m.snr_db >= need;
                match p.modes.iter().filter(usable).map(|m| m.hops).min() {
                    Some(n) => {
                        assert_eq!(v, n as f32);
                        seen.insert(n);
                    }
                    None => assert!(v.is_nan() || (v == 0.0 && p.composite.is_some())),
                }
            }
            // Nothing meets an impossible SNR.
            assert!(reach_value(&p, 500.0).is_nan());
        }
        assert!(!seen.is_empty(), "no open mode at any test frequency");
        assert_eq!(format_value(Overlay::Reach, 1.0), "1 hop");
        assert_eq!(format_value(Overlay::Reach, 3.0), "3 hops");
        assert!(format_value(Overlay::Reach, 0.0).contains("no hop count"));
    }

    #[test]
    fn normal_cdf() {
        assert!((phi(0.0) - 0.5).abs() < 1e-6);
        assert!((phi(1.2816) - 0.9).abs() < 1e-3);
        assert!((phi(-2.0) - 0.02275).abs() < 1e-3);
    }

    #[test]
    fn daytime_path_has_f2_modes_and_sensible_muf() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        // Sun over the Atlantic: the whole 3000 km path is in daylight.
        let e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let p = predict(&circuit(3000.0), &e, 14.0);
        assert!(p.modes.iter().any(|m| m.layer == Layer::F2 && m.hops == 1));
        assert!((8.0..45.0).contains(&p.muf_mhz), "MUF {}", p.muf_mhz);
        assert!(p.fot_mhz < p.muf_mhz);
        let best = p.best_mode().expect("an open mode");
        assert!(best.takeoff_deg > 0.5 && best.delay_ms > 9.0);
        assert!(p.snr_db.is_finite());
    }

    #[test]
    fn muf_grows_with_distance_up_to_one_hop() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let m1 = predict(&circuit(500.0), &e, 7.0).muf_mhz;
        let m2 = predict(&circuit(2000.0), &e, 7.0).muf_mhz;
        let m3 = predict(&circuit(3500.0), &e, 7.0).muf_mhz;
        assert!(m1 < m2 && m2 < m3, "{m1} {m2} {m3}");
    }

    #[test]
    fn above_muf_the_signal_collapses_and_terrain_blocks_low_angles() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let c = circuit(3000.0);
        let ok = predict(&c, &e, 21.0);
        let high = predict(&c, &e, 2.0 * ok.muf_mhz);
        assert!(
            ok.best_mode().is_some_and(|m| m.layer == Layer::F2),
            "{:?}",
            ok.best_mode()
        );
        assert!(high.snr_db < ok.snr_db - 30.0);
        assert!(high.reliability_pct < 5.0);
        let mut walled = c;
        walled.horizon_deg = Some(45.0);
        let w = predict(&walled, &e, 21.0);
        assert!(w.modes.iter().all(|m| m.blocked.is_some()));
        assert!(w.best.is_none());
    }

    #[test]
    fn p533_formulas() {
        // Equation (2).
        assert!((p533_mirror_height_km(3.0) - (1490.0 / 3.0 - 176.0)).abs() < 1e-9);
        assert_eq!(p533_mirror_height_km(2.0), 500.0);
        // At 3000 km Cd/C3000 = 1, so the factor is B itself; at zero
        // distance the factor is below it and the gyro term is whole.
        let (k3000, _, dmax) = p533_f2_factor(3.0, 8.0, 3.0, 3000.0, None);
        let x: f64 = 8.0 / 3.0;
        let b = 3.0 - 0.124 + 5.0 * (0.0215 + 0.005 * (7.854 / x - 1.9635).sin());
        assert!((k3000 - b).abs() < 1e-9, "{k3000} {b}");
        assert!((3000.0..6000.0).contains(&dmax), "dmax {dmax}");
        let (k0, gyro0, _) = p533_f2_factor(3.0, 8.0, 3.0, 0.0, None);
        assert!(k0 < 1.2 && k0 > 0.8, "vertical factor {k0}");
        assert!((gyro0 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn p533_method_uses_e_and_f2_modes_with_its_own_losses() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let mut c = circuit(3000.0);
        c.method = Method {
            family: Family::P533,
            layers: LayerSet {
                e: true,
                es: false,
                f1: false,
                f2: true,
            },
            f2_height: F2Height::P533,
            f2_muf: F2Muf::P533,
            e_screen: EScreen::P533,
            over_muf: OverMuf::P533,
            ground: GroundLoss::Fixed,
            auroral: Auroral::None,
            power_sum: true,
            excess_loss_db: 8.72,
            min_takeoff_deg: 3.0,
            ..Method::default()
        };
        let p = predict(&c, &e, 14.0);
        assert!(p
            .modes
            .iter()
            .all(|m| matches!(m.layer, Layer::E | Layer::F2)));
        for m in &p.modes {
            assert_eq!(m.loss_ground_db, 2.0 * (m.hops - 1) as f64);
            assert!(m.takeoff_deg >= 3.0 || m.blocked.is_some());
        }
        // The summed power is at least the strongest mode's.
        let best = p.best_mode().expect("an open mode");
        assert!(p.signal_dbw.unwrap() >= best.p_rx_dbw - 1e-9);
        // Above the MUF the F2 loss is capped at 62 dB, the E loss at 81 dB.
        let high = predict(&c, &e, 20.0 * p.muf_mhz.max(1.0));
        for m in &high.modes {
            let cap = if m.layer == Layer::E { 81.0 } else { 62.0 };
            assert!(
                (m.loss_over_muf_db - cap).abs() < 1e-9,
                "{}",
                m.loss_over_muf_db
            );
        }
    }

    #[test]
    fn fresnel_ground_loss_is_small_on_sea_and_larger_on_land() {
        let sea = fresnel_loss_db(80.0, 5.0, 14.0, 10.0);
        let land = fresnel_loss_db(13.0, 0.005, 14.0, 10.0);
        let poor = fresnel_loss_db(5.0, 0.001, 14.0, 10.0);
        assert!((0.0..1.0).contains(&sea), "sea {sea}");
        assert!((2.0..6.0).contains(&land), "land {land}");
        assert!(poor > land, "poor {poor} land {land}");
        // A perfect conductor reflects everything.
        assert!(fresnel_loss_db(1.0, 1e9, 14.0, 10.0) < 0.01);
        // Looked-up ground is only used near its point.
        let g = GroundPoints(vec![(LatLon::new(10.0, 10.0), 20.0, 0.03)]);
        assert_eq!(g.near(LatLon::new(10.05, 10.0)), Some((20.0, 0.03)));
        assert_eq!(g.near(LatLon::new(12.0, 10.0)), None);
    }

    #[test]
    fn terrain_follows_the_site_when_tx_and_rx_swap() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let mut e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let c = circuit(3000.0);
        let mut reverse = c;
        reverse.tx = c.rx();
        reverse.az_deg = crate::geo::bearing(c.rx(), c.tx);
        let ridge = |at, az| {
            let mut t = TerrainResult::synthetic(at, 10.);
            t.horizon_angle_deg.fill(f32::NAN);
            t.horizon_angle_deg[TerrainResult::az_index(az)] = 90.;
            t
        };
        let a = ridge(c.tx, c.az_deg);
        let b = ridge(reverse.tx, reverse.az_deg);
        let away = ridge(reverse.tx, reverse.az_deg + 180.);
        let nearby = ridge(c.point_at(2999.), reverse.az_deg);
        for path in [&c, &reverse] {
            for (ta, tb, open) in [
                (None, None, true),
                (None, Some(&away), true),
                (None, Some(&nearby), true),
                (Some(&a), None, false),
                (None, Some(&b), false),
                (Some(&a), Some(&b), false),
            ] {
                e.terrain = ta;
                e.terrain_b = tb;
                assert_eq!(predict(path, &e, 14.).best_mode().is_some(), open);
            }
        }

        let mut long = c;
        long.az_deg += 180.;
        long.dist_km = std::f64::consts::TAU * EARTH_RADIUS_KM - c.dist_km;
        // Use short enough hops for the mirror to clear the Earth's curvature.
        // Check the geometric modes before frequency-dependent E screening.
        long.method.f2_hop_km = 2500.;
        e.terrain = None;
        e.terrain_b = Some(&b);
        assert!(prepare(&long, &e).modes.iter().any(|m| m.blocked.is_none()));
        e.terrain_b = Some(&away);
        assert!(prepare(&long, &e).modes.iter().all(|m| m.blocked.is_some()));
    }

    #[test]
    fn prepared_hops_keep_their_geometry_when_the_muf_rule_closes_them() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let mut c = circuit(3000.0);
        c.method.over_muf = OverMuf::Closed;
        c.method.layers.es = false;
        let prep = prepare(&c, &e);
        let low = evaluate(&c, &e, &prep, 14.0);
        let high = evaluate(&c, &e, &prep, 1.3 * low.muf_mhz);
        assert!(low.open());
        assert!(!high.open());
        assert_eq!(low.muf_mhz, high.muf_mhz);
        assert_eq!(low.modes.len(), high.modes.len());
        for (a, b) in low.modes.iter().zip(&high.modes) {
            assert_eq!(a.height_km, b.height_km);
            assert_eq!(a.takeoff_deg, b.takeoff_deg);
            if b.blocked.is_none() {
                assert_eq!(b.closed, Some("above its MUF"));
            }
        }
    }

    #[test]
    fn antenna_patterns_and_options_change_the_modes() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let e = env(&frame, &land, LatLon::new(-5.0, -50.0));
        let base = predict(&circuit(3000.0), &e, 14.0);
        // A pattern that is 6 dB at every angle adds 6 dB to every mode.
        let mut c = circuit(3000.0);
        c.tx_gain = Some(ElevGain([6.0; 91]));
        let p = predict(&c, &e, 14.0);
        for (a, b) in base.modes.iter().zip(&p.modes) {
            assert!((b.p_rx_dbw - a.p_rx_dbw - 6.0).abs() < 1e-6);
        }
        // A receive pattern sloped by 0.1 dB per degree samples the same
        // elevation as the transmit pattern on each symmetric hop.
        c.rx_gain = Some(ElevGain(std::array::from_fn(|i| i as f32 / 10.0)));
        let rx = predict(&c, &e, 14.0);
        for m in &rx.modes {
            let arrival = m.takeoff_deg.clamp(0.0, 90.0);
            assert!((m.antenna_db - (6.0 + arrival / 10.0)).abs() < 1e-6);
        }
        // Only F2 asked for: only F2 modes.
        let mut c = circuit(3000.0);
        c.method.layers = LayerSet {
            e: false,
            es: false,
            f1: false,
            f2: true,
        };
        assert!(predict(&c, &e, 14.0)
            .modes
            .iter()
            .all(|m| m.layer == Layer::F2));
        // No screening: nothing is marked screened; no over-MUF loss: none charged.
        let mut c = circuit(3000.0);
        c.method.e_screen = EScreen::Off;
        c.method.over_muf = OverMuf::None;
        let p = predict(&c, &e, 60.0);
        assert!(p
            .modes
            .iter()
            .filter(|m| m.layer != Layer::Es)
            .all(|m| !m.screened && m.loss_over_muf_db == 0.0));
        // Fresnel ground loss on a two-hop mode is charged at its angle.
        let mut c = circuit(6000.0);
        c.method.ground = GroundLoss::Fresnel;
        let p = predict(&c, &e, 14.0);
        let two = p
            .modes
            .iter()
            .find(|m| m.layer == Layer::F2 && m.hops == 2)
            .expect("2F2");
        assert!(two.loss_ground_db > 0.0 && two.loss_ground_db < 8.0);
    }

    #[test]
    fn day_table_has_24_rows_and_a_luf_below_the_muf() {
        let frame = DipoleFrame::new(LatLon::new(80.7, -72.7));
        let land = LandMask::embedded();
        let envs: Vec<ModelEnv> = (0..24)
            .map(|h| env(&frame, &land, LatLon::new(-10.0, 180.0 - 15.0 * h as f64)))
            .collect();
        let freqs: Vec<f64> = (0..20).map(|i| 2.0 + i as f64 * 1.5).collect();
        let t = day_table(&circuit(2500.0), &envs, &freqs);
        assert_eq!(t.grid.len(), 24);
        assert!(t.muf.iter().any(|m| *m > 5.0));
        for h in 0..24 {
            if let Some(l) = t.luf[h] {
                assert!(l <= t.muf[h] + 1e-9, "hour {h}: LUF {l} > MUF {}", t.muf[h]);
            }
        }
    }
}
