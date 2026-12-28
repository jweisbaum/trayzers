//! Propagation models: any number of named model configurations set up side by side,
//! each with its own settings, method and data sources, and run
//! together.
//!
//! None of the original programs is run. Each configuration drives this
//! app's own engine ([`crate::predict`]) set up to follow its model's method
//! as far as the engine implements it; the README says what is covered.

use crate::ccir::CoefSet;
use crate::geo::LatLon;
use crate::modelview::{CoverageGrid, MirrorHops, ModePreset, ModelSettings, Overlay};
use crate::p533::LongPath;
use crate::predict::{
    Auroral, EScreen, F2Height, F2Muf, Family, GroundLoss, LayerSet, Method, OverMuf, Prediction,
};
use chrono::{DateTime, Utc};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ioncap,
    Voacap,
    Icepac,
    Asaps,
    Rec533,
    IturHfProp,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Ioncap,
        Kind::Voacap,
        Kind::Icepac,
        Kind::Asaps,
        Kind::Rec533,
        Kind::IturHfProp,
    ];
    pub const NAMES: &'static str = "ioncap, voacap, icepac, asaps, rec533, iturhfprop";

    pub fn name(self) -> &'static str {
        match self {
            Kind::Ioncap => "IONCAP",
            Kind::Voacap => "VOACAP",
            Kind::Icepac => "ICEPAC",
            Kind::Asaps => "ASAPS",
            Kind::Rec533 => "REC533",
            Kind::IturHfProp => "ITURHFProp",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        Self::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(s))
    }

    pub fn family(self) -> Family {
        match self {
            Kind::Rec533 | Kind::IturHfProp => Family::P533,
            _ => Family::Hop,
        }
    }

    /// The foF2 coefficient set when the model leaves no choice.
    pub fn fixed_coef(self) -> Option<CoefSet> {
        match self {
            Kind::Ioncap | Kind::Rec533 | Kind::IturHfProp => Some(CoefSet::Ccir),
            _ => None,
        }
    }

    /// Name of the solar activity index the model is driven by.
    pub fn index_name(self) -> &'static str {
        match self {
            Kind::Asaps => "T index (from sunspots)",
            _ => "Sunspot number",
        }
    }

    /// The method settings the model starts with.
    pub fn method(self) -> Method {
        match self.family() {
            Family::Hop => Method {
                min_takeoff_deg: 3.0,
                ..Method::default()
            },
            Family::P533 => {
                let old = self == Kind::Rec533;
                Method {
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
                    ground_fixed_db: 2.0,
                    auroral: Auroral::P533Table,
                    excess_loss_db: if old { 9.9 } else { 8.72 },
                    rop: true,
                    power_sum: true,
                    long_path: Some(LongPath {
                        from_km: 7000.0,
                        full_km: 9000.0,
                        ly_db: if old { -3.7 } else { -0.14 },
                    }),
                    e_hop_km: 2000.0,
                    f2_hop_km: 4000.0,
                    e_path_km: 4000.0,
                    e_screen_km: 4000.0,
                    atmos_maps: true,
                    min_takeoff_deg: 3.0,
                }
            }
        }
    }
}

/// Where the height F2 modes are mirrored at comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightSource {
    /// CCIR M(3000)F2 map, secant-law (Shimazaki) virtual height.
    MapSecant,
    /// CCIR M(3000)F2 map, P.533 equation 2.
    MapP533,
    /// The secant-law height moved by live hmF2 minus the median hmF2.
    Glotec,
    Wamipe,
    Ionosondes,
}

/// Live source that corrects foF2 of the median maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F2Live {
    None,
    Glotec,
    Wamipe,
    Ionosondes,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuroraSource {
    None,
    /// 0.1 dB per degree of geomagnetic latitude above 50° at the receiver.
    Latitude,
    /// P.533 Table 2.
    P533Table,
    /// Absorption inside the live OVATION oval, scaled by Kp.
    Ovation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundSource {
    /// A fixed loss per reflection.
    Fixed,
    /// 0.5 dB on sea, 2 dB on land.
    LandSea,
    /// Fresnel loss: salt water and average ground.
    Average,
    /// Fresnel loss: salt water, and SoilGrids at land reflection points.
    SoilGrids,
    /// SoilGrids conductivity with moisture-based permittivity at sampled sites.
    SoilGridsEcmwf,
}

/// Which sunspot number drives the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexSource {
    /// The 12-month smoothed number.
    R12,
    /// The mean of the last five daily numbers.
    R5,
}

/// Where each input of a configuration comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    pub index: IndexSource,
    pub f2_maps: CoefSet,
    pub f2_live: F2Live,
    pub f2_height: HeightSource,
    /// E and F1 layers from WAM-IPE profiles in place of the formulas.
    pub e_f1_profiles: bool,
    /// Sporadic E from the CCIR foEs maps.
    pub es_maps: bool,
    /// Flare absorption from D-RAP.
    pub flare_drap: bool,
    pub aurora: AuroraSource,
    /// Manual Kp; None uses the live value. Only OVATION uses it.
    pub kp_manual: Option<f64>,
    /// Atmospheric noise from the CCIR 322 maps.
    pub atmos_maps: bool,
    pub ground: GroundSource,
    /// Apply each available endpoint terrain profile.
    pub terrain: bool,
    /// Operational MUF ratio from P.1240 Table 1.
    pub rop: bool,
}

impl Inputs {
    /// Live sources of foF2: GloTEC, WAM-IPE, ionosondes.
    pub fn fo_sources(&self) -> [bool; 3] {
        let l = self.f2_live;
        [
            matches!(l, F2Live::Glotec | F2Live::All),
            matches!(l, F2Live::Wamipe | F2Live::All),
            matches!(l, F2Live::Ionosondes | F2Live::All),
        ]
    }
    /// Live sources of the F2 height, in the same order.
    pub fn hm_sources(&self) -> [bool; 3] {
        let h = self.f2_height;
        [
            h == HeightSource::Glotec,
            h == HeightSource::Wamipe,
            h == HeightSource::Ionosondes,
        ]
    }
    pub fn glotec(&self) -> bool {
        self.fo_sources()[0] || self.hm_sources()[0]
    }
    pub fn wamipe(&self) -> bool {
        self.fo_sources()[1] || self.hm_sources()[1]
    }
    pub fn ionosondes(&self) -> bool {
        self.fo_sources()[2] || self.hm_sources()[2]
    }
    pub fn profiles(&self) -> bool {
        self.e_f1_profiles
    }
    pub fn drap(&self) -> bool {
        self.flare_drap
    }
    pub fn ovation(&self) -> bool {
        self.aurora == AuroraSource::Ovation
    }
    pub fn soil_moisture(&self) -> bool {
        self.ground == GroundSource::SoilGridsEcmwf
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outputs {
    pub mirror_hops: bool,
}

impl Default for Outputs {
    fn default() -> Self {
        Self {
            mirror_hops: true,
        }
    }
}

/// A statistic over the configurations that produced one map quantity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Max,
    Min,
    Mean,
    Median,
    /// Standard deviation across the configurations.
    StdDev,
    /// Highest minus lowest.
    Spread,
}

impl Stat {
    pub const ALL: [Stat; 6] = [
        Stat::Mean,
        Stat::Min,
        Stat::Max,
        Stat::Median,
        Stat::StdDev,
        Stat::Spread,
    ];

    /// A measure of how far the configurations differ, not a value of the
    /// quantity itself.
    pub fn is_difference(self) -> bool {
        matches!(self, Stat::StdDev | Stat::Spread)
    }

    pub fn name(self) -> &'static str {
        match self {
            Stat::Max => "Max",
            Stat::Min => "Min",
            Stat::Mean => "Mean",
            Stat::Median => "Median",
            Stat::StdDev => "Std deviation",
            Stat::Spread => "Spread",
        }
    }

    /// The id a statistic's layer is selected by, clear of configuration ids.
    pub fn id(self) -> u64 {
        u64::MAX - self as u64
    }

    /// The statistic of sorted, non-empty values.
    fn of(self) -> fn(&mut [f32]) -> f32 {
        match self {
            Stat::Max => |v| v[v.len() - 1],
            Stat::Min => |v| v[0],
            Stat::Mean => |v| v.iter().sum::<f32>() / v.len() as f32,
            Stat::Median => |v| {
                let n = v.len();
                if n % 2 == 1 {
                    v[n / 2]
                } else {
                    (v[n / 2 - 1] + v[n / 2]) / 2.0
                }
            },
            Stat::StdDev => |v| {
                let n = v.len() as f32;
                let mean = v.iter().sum::<f32>() / n;
                (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n).sqrt()
            },
            Stat::Spread => |v| v[v.len() - 1] - v[0],
        }
    }
}

/// One model configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Stable identity: several configurations may share a model and a name.
    pub id: u64,
    /// The user's name for the configuration.
    pub name: String,
    pub kind: Kind,
    pub f_mhz: f64,
    pub power_w: f64,
    pub preset: ModePreset,
    pub bandwidth_hz: f64,
    pub required_snr_db: f64,
    /// Method choices. The fields the data sources decide (sporadic E,
    /// auroral loss, ground loss, operational MUF, noise maps) are filled in
    /// by [`Row::method`].
    pub method: Method,
    /// Settings of the method for very long distances, kept while it is off.
    pub far: LongPath,
    pub inputs: Inputs,
}

impl Row {
    pub fn new(kind: Kind, id: u64, name: String) -> Self {
        let method = kind.method();
        Self {
            id,
            name,
            kind,
            f_mhz: 14.1,
            power_w: 100.0,
            preset: ModePreset::Ssb,
            bandwidth_hz: 2700.0,
            required_snr_db: 6.0,
            method,
            far: method.long_path.unwrap_or(LongPath {
                from_km: 7000.0,
                full_km: 9000.0,
                ly_db: -0.14,
            }),
            inputs: Inputs {
                index: IndexSource::R12,
                f2_maps: kind.fixed_coef().unwrap_or(CoefSet::Ursi),
                f2_live: F2Live::None,
                f2_height: match method.f2_height {
                    F2Height::Virtual => HeightSource::MapSecant,
                    F2Height::P533 => HeightSource::MapP533,
                },
                e_f1_profiles: false,
                es_maps: method.layers.es,
                flare_drap: false,
                aurora: match (kind, method.auroral) {
                    (Kind::Icepac, _) => AuroraSource::Ovation,
                    (_, Auroral::P533Table) => AuroraSource::P533Table,
                    (_, Auroral::Excess) => AuroraSource::Latitude,
                    (_, Auroral::None) => AuroraSource::None,
                },
                kp_manual: None,
                atmos_maps: true,
                ground: match method.ground {
                    GroundLoss::Fixed => GroundSource::Fixed,
                    GroundLoss::LandSea => GroundSource::LandSea,
                    GroundLoss::Fresnel => GroundSource::Average,
                },
                terrain: true,
                rop: method.rop,
            },
        }
    }

    /// Transmitter power, dBW. Antenna gains come from the stations.
    pub fn power_dbw(&self) -> f64 {
        10.0 * self.power_w.max(1e-6).log10()
    }

    /// The method with the data-source choices applied.
    pub fn method(&self) -> Method {
        let i = &self.inputs;
        let mut m = self.method;
        m.f2_height = match i.f2_height {
            HeightSource::MapP533 => F2Height::P533,
            _ => F2Height::Virtual,
        };
        m.layers.es = i.es_maps;
        m.auroral = match i.aurora {
            AuroraSource::None | AuroraSource::Ovation => Auroral::None,
            AuroraSource::Latitude => Auroral::Excess,
            AuroraSource::P533Table => Auroral::P533Table,
        };
        m.ground = match i.ground {
            GroundSource::Fixed => GroundLoss::Fixed,
            GroundSource::LandSea => GroundLoss::LandSea,
            GroundSource::Average | GroundSource::SoilGrids | GroundSource::SoilGridsEcmwf => {
                GroundLoss::Fresnel
            }
        };
        m.rop = i.rop;
        m.atmos_maps = i.atmos_maps;
        m
    }

    /// The engine settings this row stands for. Noise and antennas are
    /// applied per circuit from the stations.
    pub fn settings(&self) -> ModelSettings {
        ModelSettings {
            f_mhz: self.f_mhz,
            eirp_dbw: self.power_dbw(),
            rx_gain_dbi: 0.0,
            preset: self.preset,
            bandwidth_hz: self.bandwidth_hz,
            required_snr_db: self.required_snr_db,
            ssn_override: None,
            overlay: Overlay::None,
            coef_set: self.inputs.f2_maps,
            slice_layer_on: [false; 3],
            slice_layer_src: [None, None, None],
            panel: false,
            method: self.method(),
            ..ModelSettings::default()
        }
    }

    /// Does this row look ground constants up in SoilGrids?
    pub fn wants_soilgrids(&self) -> bool {
        matches!(self.inputs.ground, GroundSource::SoilGrids | GroundSource::SoilGridsEcmwf)
    }
}

/// Everything one configuration produced.
pub struct Run {
    pub id: u64,
    pub name: String,
    pub f_mhz: f64,
    pub grids: Vec<CoverageGrid>,
    pub mirror_hops: Option<MirrorHops>,
    /// Hour × frequency predictions for the slice path over the UTC day,
    /// with the settings they were made with.
    pub table: Option<(crate::predict::DayTable, ModelSettings)>,
    /// Prediction for the slice path (to station B, or to the map edge).
    pub path: Option<Arc<Prediction>>,
    /// The map quantities and the table this run was asked for: what a
    /// later selection can be served from without calculating again.
    pub asked_maps: Vec<Overlay>,
    pub asked_table: bool,
    /// What the run actually used.
    pub notes: Vec<String>,
    pub took_ms: f64,
}

/// One calculation of every configuration.
pub struct Results {
    pub when: DateTime<Utc>,
    pub center: LatLon,
    pub radius_deg: f64,
    pub tx_is_a: bool,
    /// Short or long way round, as chosen under Slice.
    pub long_path: bool,
    /// Bearing, length and target distance of the modelled slice path.
    pub az_deg: f64,
    pub max_km: f64,
    pub target_km: Option<f64>,
    pub runs: Vec<Run>,
    /// Max, min, mean and median of every map quantity that two or more
    /// configurations produced.
    pub stats: Vec<(Stat, CoverageGrid)>,
    /// H3 histograms of every map quantity, all configurations together.
    pub hists: Vec<crate::modelview::HexHist>,
    /// Only some configurations were run, to add what a new selection
    /// needs: the runs replace their namesakes in the results already held.
    pub partial: bool,
    pub part: Part,
}

/// Which part of a calculation a set of results carries. A calculation of
/// the whole selection sends the slice path first and the maps after.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    All,
    /// Mirror hops, path prediction and table of every configuration.
    Path,
    /// The maps; the path parts were sent before.
    Maps,
}

/// Model and SAMI3 work share a pool sized to all available logical processors.
pub fn pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        rayon::ThreadPoolBuilder::new()
            .num_threads(cores)
            .thread_name(|i| format!("models-{i}"))
            .build()
            .expect("thread pool for the propagation models")
    })
}

/// The id the H3 histogram layers are selected by, clear of the
/// configurations' and the statistics' ids.
pub const HIST_ID: u64 = u64::MAX - 100;

impl Results {
    /// Fill in the statistics layers from the runs.
    pub fn with_stats(mut self) -> Self {
        self.stats.clear();
        self.hists.clear();
        let mut done: Vec<Overlay> = Vec::new();
        for o in self
            .runs
            .iter()
            .flat_map(|r| r.grids.iter().map(|g| g.overlay))
        {
            if done.contains(&o) {
                continue;
            }
            done.push(o);
            let grids: Vec<&CoverageGrid> = self
                .runs
                .iter()
                .flat_map(|r| r.grids.iter().filter(|g| g.overlay == o))
                .collect();
            let n = grids.len();
            let caption = |res: u8| {
                format!(
                    "H3 histograms (resolution {res}) of {n} configuration{}: {}, {}{} UTC",
                    if n == 1 { "" } else { "s" },
                    o.label_for(self.tx_is_a),
                    if self.long_path { "long path, " } else { "" },
                    self.when.format("%H:%M"),
                )
            };
            let hist =
                crate::modelview::HexHist::build(&grids, self.center, self.radius_deg, caption);
            if grids.len() < 2 {
                self.hists.extend(hist);
                continue;
            }
            let mut made = Vec::new();
            for stat in Stat::ALL {
                let caption = format!(
                    "{} of {} configurations: {}, {}{} UTC",
                    stat.name(),
                    grids.len(),
                    o.label_for(self.tx_is_a),
                    if self.long_path { "long path, " } else { "" },
                    self.when.format("%H:%M"),
                );
                if let Some(g) =
                    CoverageGrid::statistic(&grids, stat.of(), caption, stat.is_difference())
                {
                    made.push((stat, g));
                }
            }
            self.stats.extend(made);
            self.hists.extend(hist);
        }
        self
    }

    /// The runs with an hour × frequency table laid out as the first one's.
    pub fn tables(&self) -> Vec<(&Run, &crate::predict::DayTable, &ModelSettings)> {
        let all = self
            .runs
            .iter()
            .filter_map(|r| r.table.as_ref().map(|(t, s)| (r, t, s)));
        let mut out: Vec<(&Run, &crate::predict::DayTable, &ModelSettings)> = Vec::new();
        for x in all {
            if out
                .first()
                .is_none_or(|f| f.1.freqs == x.1.freqs && f.1.grid.len() == x.1.grid.len())
            {
                out.push(x);
            }
        }
        out
    }

    /// A statistic of `quantity` across the tables, cell by cell, with the
    /// same statistic of the MUF, FOT and LUF of each hour.
    pub fn table_stat(&self, stat: Stat, quantity: Overlay) -> Option<crate::modelview::TableStat> {
        let tables = self.tables();
        if tables.len() < 2 {
            return None;
        }
        let of = stat.of();
        let pick = |mut v: Vec<f32>| -> Option<f32> {
            v.retain(|x| x.is_finite());
            v.sort_by(f32::total_cmp);
            (!v.is_empty()).then(|| of(&mut v))
        };
        let first = tables[0].1;
        let hours = 0..first.grid.len();
        let values = hours
            .clone()
            .map(|h| {
                (0..first.freqs.len())
                    .map(|k| {
                        pick(
                            tables
                                .iter()
                                .map(|t| crate::modelview::overlay_value(quantity, &t.1.grid[h][k]))
                                .collect(),
                        )
                        .unwrap_or(f32::NAN)
                    })
                    .collect()
            })
            .collect();
        let hourly = |f: &dyn Fn(&crate::predict::DayTable, usize) -> Option<f64>| -> Vec<Option<f64>> {
            hours
                .clone()
                .map(|h| {
                    pick(tables.iter().filter_map(|t| f(t.1, h)).map(|v| v as f32).collect())
                        .map(f64::from)
                })
                .collect()
        };
        let plain = |v: Vec<Option<f64>>| v.into_iter().map(|x| x.unwrap_or(0.0)).collect();
        // A difference between frequencies is not a frequency to draw.
        if stat.is_difference() {
            return Some(crate::modelview::TableStat {
                values,
                muf: vec![0.0; first.grid.len()],
                fot: vec![0.0; first.grid.len()],
                luf: vec![None; first.grid.len()],
                difference: Some(crate::modelview::difference_unit(quantity)),
            });
        }
        Some(crate::modelview::TableStat {
            values,
            muf: plain(hourly(&|t, h| t.muf.get(h).copied().filter(|v| *v > 0.0))),
            fot: plain(hourly(&|t, h| t.fot.get(h).copied().filter(|v| *v > 0.0))),
            luf: hourly(&|t, h| t.luf.get(h).copied().flatten()),
            difference: None,
        })
    }

    /// Take in the slice-path parts sent ahead of the maps, keeping the maps
    /// held until the new ones arrive.
    pub fn with_path(mut self, new: Results) -> Self {
        self.az_deg = new.az_deg;
        self.max_km = new.max_km;
        self.target_km = new.target_km;
        self.runs.retain(|r| new.runs.iter().any(|n| n.id == r.id));
        for run in new.runs {
            match self.runs.iter_mut().find(|r| r.id == run.id) {
                Some(old) => {
                    old.name = run.name;
                    old.f_mhz = run.f_mhz;
                    old.mirror_hops = run.mirror_hops;
                    old.path = run.path;
                    old.table = run.table;
                    old.asked_table = run.asked_table;
                    old.notes = run.notes;
                }
                None => self.runs.push(run),
            }
        }
        self
    }

    /// Give these results, which carry the maps, the slice-path parts that
    /// were sent ahead and are held in `old`.
    pub fn with_path_of(mut self, mut old: Results) -> Self {
        for run in &mut self.runs {
            if let Some(o) = old.runs.iter_mut().find(|o| o.id == run.id) {
                run.mirror_hops = o.mirror_hops.take();
                run.path = o.path.take();
                run.table = o.table.take();
                run.notes = std::mem::take(&mut o.notes);
                run.took_ms += o.took_ms;
            }
        }
        self
    }

    /// Take in the runs of a partial calculation: each replaces the run of
    /// the same configuration, and the statistics are made again.
    pub fn merged(mut self, new: Results) -> Self {
        self.when = new.when;
        for run in new.runs {
            match self.runs.iter_mut().find(|r| r.id == run.id) {
                Some(old) => *old = run,
                None => self.runs.push(run),
            }
        }
        self.with_stats()
    }

    /// The H3 histogram layer a selection names.
    pub fn hist(&self, show: (u64, Overlay)) -> Option<&crate::modelview::HexHist> {
        (show.0 == HIST_ID)
            .then(|| self.hists.iter().find(|h| h.overlay == show.1))
            .flatten()
    }

    pub fn grid(&self, show: (u64, Overlay)) -> Option<&CoverageGrid> {
        if let Some(stat) = Stat::ALL.into_iter().find(|s| s.id() == show.0) {
            return self
                .stats
                .iter()
                .find(|(s, g)| *s == stat && g.overlay == show.1)
                .map(|(_, g)| g);
        }
        self.runs
            .iter()
            .find(|r| r.id == show.0)?
            .grids
            .iter()
            .find(|g| g.overlay == show.1)
    }

    /// The map layers hold for any zoom of the map: they keep the range they
    /// were calculated for.
    pub fn map_matches(&self, center: LatLon, tx_is_a: bool, long_path: bool) -> bool {
        self.center == center
            && self.tx_is_a == tx_is_a
            && self.long_path == long_path
    }

    pub fn path_matches(
        &self,
        center: LatLon,
        az_deg: f64,
        max_km: f64,
        target_km: Option<f64>,
    ) -> bool {
        self.center == center
            && self.az_deg == az_deg
            // Without a station B the path runs to the edge of the map, and
            // zooming alone keeps the hop diagram current.
            && (self.max_km == max_km || target_km.is_none())
            && self.target_km == target_km
    }
}

pub type SoilCache =
    std::sync::Arc<std::sync::Mutex<std::collections::HashMap<(i32, i32), Option<(f64, f64)>>>>;

/// Cache key of a point: 0.05° cells, far finer than the 30 km match radius.
pub fn soil_key(p: LatLon) -> (i32, i32) {
    ((p.lat * 20.0).round() as i32, (p.lon * 20.0).round() as i32)
}

#[derive(Default)]
pub struct State {
    pub rows: Vec<Row>,
    /// What every configuration produces.
    pub outputs: Outputs,
    next_id: u64,
    pub results: Option<Results>,
    /// Map layer chosen: configuration id (or a statistic's) and quantity.
    pub show: Option<(u64, Overlay)>,
    /// The chosen map layer is hidden.
    pub hide_layer: bool,
    /// The prediction panel on show: a configuration's id (or a
    /// statistic's) and the quantity it is coloured by.
    pub panel: Option<(u64, Overlay)>,
    /// The table last on show, offered again when the panel is reopened.
    pub panel_last: Option<(u64, Overlay)>,
    pub running: Option<std::sync::mpsc::Receiver<Results>>,
    /// A calculation is owed: something it depends on has changed.
    pub pending: bool,
    /// SoilGrids ground (εr, σ) by rounded position; None where the lookup
    /// failed. Kept between calculations.
    pub soil_cache: SoilCache,
    /// Frames left in which the side panel scrolls to the section.
    pub scroll_frames: u32,
}

impl State {
    pub fn wants(&self, f: impl Fn(&Inputs) -> bool) -> bool {
        self.rows.iter().any(|r| f(&r.inputs))
    }

    /// Add a configuration of `kind`, named after the model and numbered
    /// when the name is taken.
    pub fn add(&mut self, kind: Kind) -> &mut Row {
        let mut name = kind.name().to_owned();
        let mut n = 1;
        while self.rows.iter().any(|r| r.name == name) {
            n += 1;
            name = format!("{} {n}", kind.name());
        }
        self.next_id += 1;
        self.rows.push(Row::new(kind, self.next_id, name));
        self.rows.last_mut().expect("just pushed")
    }

    /// Parse a `--models2` list; a model may be named more than once.
    pub fn from_list(s: &str) -> Option<Self> {
        let mut state = State::default();
        for part in s.split(',').filter(|p| !p.trim().is_empty()) {
            state.add(Kind::parse(part)?);
        }
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_allows_a_model_twice_and_rejects_unknown_names() {
        let state = State::from_list("voacap, REC533,voacap").unwrap();
        assert_eq!(
            state.rows.iter().map(|r| r.kind).collect::<Vec<_>>(),
            vec![Kind::Voacap, Kind::Rec533, Kind::Voacap]
        );
        assert_eq!(
            state
                .rows
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            vec!["VOACAP", "REC533", "VOACAP 2"]
        );
        // Every configuration has its own identity.
        assert!(state.rows[0].id != state.rows[2].id);
        assert!(State::from_list("voacap,hfta").is_none());
        let all = State::from_list(Kind::NAMES).unwrap();
        assert_eq!(
            all.rows.iter().map(|r| r.kind).collect::<Vec<_>>(),
            Kind::ALL
        );
        // Statistics layers have ids clear of the configurations'.
        assert!(Stat::ALL.iter().all(|s| s.id() > 1 << 60));
        let mut v = [1.0, 2.0, 4.0, 9.0];
        // Mean, min, max, median, standard deviation, spread.
        let got = Stat::ALL.map(|s| s.of()(&mut v));
        assert_eq!(got[..4], [4.0, 1.0, 9.0, 3.0]);
        assert!((got[4] - 3.082).abs() < 0.001, "{}", got[4]);
        assert_eq!(got[5], 8.0);
        assert_eq!(
            Stat::ALL.map(Stat::is_difference),
            [false, false, false, false, true, true]
        );
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.name()), Some(k));
        }
    }

    #[test]
    fn rows_follow_their_models() {
        let r = Row::new(Kind::IturHfProp, 1, "a".into());
        let m = r.method();
        assert_eq!(m.family, Family::P533);
        assert_eq!(m.excess_loss_db, 8.72);
        assert!(!m.layers.es && !m.layers.f1);
        assert_eq!(m.auroral, Auroral::P533Table);
        assert!(m.rop);
        assert_eq!(
            m.long_path.map(|l| (l.from_km, l.full_km, l.ly_db)),
            Some((7000.0, 9000.0, -0.14))
        );
        assert_eq!(r.inputs.f2_maps, CoefSet::Ccir);
        let old = Row::new(Kind::Rec533, 2, "b".into());
        assert_eq!(old.method().excess_loss_db, 9.9);
        assert_eq!(old.method().long_path.map(|l| l.ly_db), Some(-3.7));
        let v = Row::new(Kind::Voacap, 3, "c".into());
        assert_eq!(v.method().family, Family::Hop);
        assert!(v.method().layers.es && v.method().long_path.is_none());
        assert_eq!(v.method().auroral, Auroral::Excess);
        // Power only: the antennas are the stations'.
        assert!((v.power_dbw() - 20.0).abs() < 1e-9);
        assert_eq!(v.settings().eirp_dbw, v.power_dbw());
        assert!(!v.wants_soilgrids());
        assert!(Row::new(Kind::Icepac, 4, "d".into()).inputs.ovation());
        assert!(!v.inputs.glotec() && !v.inputs.ovation());
    }

    #[test]
    fn data_sources_decide_their_part_of_the_method() {
        let mut v = Row::new(Kind::Voacap, 1, "v".into());
        v.inputs.es_maps = false;
        v.inputs.aurora = AuroraSource::P533Table;
        v.inputs.ground = GroundSource::SoilGrids;
        v.inputs.rop = true;
        v.inputs.atmos_maps = false;
        v.inputs.f2_live = F2Live::All;
        let m = v.method();
        assert!(!m.layers.es && m.rop && !m.atmos_maps);
        assert_eq!(m.auroral, Auroral::P533Table);
        assert_eq!(m.ground, GroundLoss::Fresnel);
        assert!(v.wants_soilgrids());
        assert!(!v.inputs.soil_moisture());
        v.inputs.ground = GroundSource::SoilGridsEcmwf;
        assert!(v.wants_soilgrids() && v.inputs.soil_moisture());
        assert_eq!(v.method().ground, GroundLoss::Fresnel);
        assert!(v.inputs.glotec() && v.inputs.wamipe() && v.inputs.ionosondes());
        // OVATION is an absorption source, not an excess-loss term.
        v.inputs.aurora = AuroraSource::Ovation;
        assert_eq!(v.method().auroral, Auroral::None);
        // The height source is separate from the foF2 source.
        v.inputs.f2_live = F2Live::None;
        assert!(!v.inputs.glotec());
        v.inputs.f2_height = HeightSource::Wamipe;
        assert!(v.inputs.wamipe() && !v.inputs.glotec());
        assert_eq!(v.inputs.fo_sources(), [false; 3]);
        assert_eq!(v.method().f2_height, F2Height::Virtual);
        v.inputs.f2_height = HeightSource::MapP533;
        assert_eq!(v.method().f2_height, F2Height::P533);
        assert!(v.inputs.ovation());
    }
}
