//! Reduce one method's frequency passes without retaining
//! ray histories or treating different methods as independent probabilities.
use super::super::GpuBatches;
use super::engine::{Cell, Frame};
use super::failure::Reason;
use super::radio::Radio;
use super::{Metric, Raster, Settings};
use hf_raytracers::{Geometry, PathClass, PathPolicy, Reading, Service};

impl Metric {
    pub(super) fn label(self) -> &'static str {
        use Metric::*;
        match self {
            Blocked => "Blocked by TX terrain",
            Reliability => "Reliability",
            Muf => "MUF",
            Takeoff => "Takeoff angle",
            Arrival => "Receive angle",
            SUnits => "S-units",
            DBw => "Received power (dBW)",
            BestBand => "Best band by location",
            GroundBounces => "Ground bounce points",
            SkyBounces => "Ionosphere bounce points",
            Snr => "SNR",
            Rpwrg => "RPWRG · Required power gain",
            Sprob => "SPROB · Service probability",
            Mprob => "MPROB · Multipath probability",
            Mode => "Mode",
            Loss => "Loss",
            Tgain => "TGAIN · TX gain",
            Window => "Usable window width",
            Fot => "FOT",
            Bounces => "Number of bounces",
            BestAntenna => "Best TX antenna",
            MinPower => "Minimum TX power",
            Asymmetry => "Asymmetry · RX minus TX",
            Route => "Great-circle vs non-great-circle",
            ArcPreference => "Long vs short path",
            LongAdvantage => "Long minus short path",
            Failure => "Reason for lack of connection",
            TerrainPct => "Failures · Terrain %",
            IonoPct => "Failures · No path %",
            SignalPct => "Failures · Signal %",
            Frequency => "Operating frequency",
        }
    }

    pub(super) fn unit(self) -> &'static str {
        use Metric::*;
        match self {
            Reliability | Sprob | Mprob | TerrainPct | IonoPct | SignalPct => "%",
            Muf | Window | Fot | Frequency => "MHz",
            Takeoff | Arrival => "°",
            SUnits => "S",
            DBw => "dBW",
            Snr | Rpwrg | Loss | LongAdvantage => "dB",
            Tgain => "dBi",
            MinPower => "W",
            Asymmetry | ArcPreference => "pp",
            Blocked | BestBand | GroundBounces | SkyBounces | Mode | Bounces | BestAntenna
            | Failure | Route => "",
        }
    }
}

/// Invert the Gaussian link model once per run to obtain the signal
/// margin needed to reach the requested reliability.
fn target_margin(service: &Service, pct: u8) -> f64 {
    let probe = Service {
        watts: 1.,
        bandwidth_hz: 1.,
        noise_figure_db: 0.,
        required_snr_db: 0.,
        ..service.clone()
    };
    let (mut low, mut high) = (-60., 60.);
    for _ in 0..52 {
        let mid = (low + high) / 2.;
        if 100. * probe.reading(-174. + mid, 14., None).reliability < f64::from(pct) {
            low = mid;
        } else {
            high = mid;
        }
    }
    high
}

impl Settings {
    pub(super) fn service(&self) -> Service {
        let o = &self.options;
        Service {
            watts: o.power_w,
            required_snr_db: o.ranges.required_snr_db,
            bandwidth_hz: o.bandwidth_hz,
            ..Default::default()
        }
    }

    pub(super) fn goal(&self) -> f64 {
        f64::from(self.options.ranges.target_pct) / 100.
    }
}

#[derive(Default)]
struct Pixel {
    // Fixed carrier or highest SNR in the frequency sweep.
    cell: Cell,
    mhz: Option<f64>,
    reading: Option<Reading>,
    // Long minus short, in percentage points, on this cell's operating carrier.
    arc_margin: Option<f64>,
    // Only used if no operating carrier supplies an arrival.
    miss: Option<Reason>,
    mprob: f64,
    reverse: Option<f64>,
    muf: Option<f64>,
    best_band: Option<(f64, f64)>,
    start: Option<f64>,
    width: f64,
    // Mutually exclusive failures at the tested frequencies.
    failure: [u32; 3],
}

impl Pixel {
    fn reliability(&self) -> f64 {
        self.reading.map_or(0., |r| r.reliability)
    }

    /// Sample frequencies arrive in ascending order. A fixed carrier outside
    /// the requested sweep must neither extend nor split a usable window.
    fn sample(
        &mut self,
        mhz: f64,
        reading: Option<Reading>,
        blocked: bool,
        in_band: bool,
        goal: f64,
    ) {
        if reading.is_some() || blocked {
            self.muf = Some(mhz);
        }
        if let Some(r) = reading {
            // Prefer an amateur band when the sweep finds one. A custom
            // sweep may be entirely outside the amateur bands.
            if self.best_band.is_none_or(|(f, snr)| {
                let previous_in_band = crate::spots::band_of(f * 1000.).is_some();
                if in_band == previous_in_band {
                    r.snr_db > snr
                } else {
                    in_band
                }
            }) {
                self.best_band = Some((mhz, r.snr_db));
            }
        }
        if reading.is_some_and(|r| r.reliability >= goal) {
            let start = self.start.get_or_insert(mhz);
            self.width = self.width.max(mhz - *start);
        } else {
            self.start = None;
            let cause = if blocked {
                0
            } else if reading.is_none() {
                1
            } else {
                2
            };
            self.failure[cause] += 1;
        }
    }
}

// Evaluate both arcs with the same receiver noise and precision. Mixing a
// GPU reading with a CPU reading could break a tie between identical links.
fn arc_margin(
    cell: &Cell,
    long_path: bool,
    service: &Service,
    mhz: f64,
    noise: f64,
) -> Option<f64> {
    let selected = cell.best.as_ref().map(|p| p.dbm1);
    let opposite = cell.opposite_dbm1;
    if selected.is_none() && opposite.is_none() {
        return None;
    }
    let reliability = |power: Option<f64>| {
        power.map_or(0., |dbm| service.reading(dbm, mhz, Some(noise)).reliability)
    };
    let diff = 100. * (reliability(selected) - reliability(opposite));
    Some(if long_path { diff } else { -diff })
}

pub(super) struct Accum {
    pub carriers: Vec<Raster>,
    pixels: Vec<Pixel>,
    ground: Vec<f32>,
    sky: Vec<f32>,
    pub incomplete: bool,
    pub extra_launches: usize,
    pub gpu_fan: GpuBatches,
    pub gpu_homing: GpuBatches,
    pub gpu_connections: usize,
    pub gpu_retries: usize,
    pub gpu_unresolved: usize,
    pub gpu_radio: GpuBatches,
    pub failed: Option<String>,
}

impl Accum {
    pub fn new(n: usize) -> Self {
        Self {
            carriers: Vec::new(),
            pixels: (0..n).map(|_| Pixel::default()).collect(),
            ground: vec![0.; n],
            sky: vec![0.; n],
            incomplete: false,
            extra_launches: 0,
            gpu_fan: GpuBatches::default(),
            gpu_homing: GpuBatches::default(),
            gpu_connections: 0,
            gpu_retries: 0,
            gpu_unresolved: 0,
            gpu_radio: GpuBatches::default(),
            failed: None,
        }
    }

    pub fn add(
        &mut self,
        cfg: &Settings,
        radio: &Radio<'_>,
        frame: Frame,
        noises: &[f64],
        home_noise: f64,
    ) -> Result<Option<Self>, String> {
        let mhz = radio.mhz();
        // Reuse this pass's scored cells before reducing them into the sweep.
        let mut carrier = cfg.options.plan.multiple().then(|| Self::new(self.pixels.len()));
        self.incomplete |= frame.incomplete;
        self.extra_launches += frame.extra_launches;
        self.gpu_fan += frame.gpu_fan;
        self.gpu_homing += frame.gpu_homing;
        self.gpu_connections += frame.gpu_connections;
        self.gpu_retries += frame.gpu_retries;
        self.gpu_unresolved += frame.gpu_unresolved;
        let best = cfg.best_frequency();
        let service = cfg.service();
        let operating = best || mhz == cfg.options.mhz;
        let sample = cfg.scanned() && cfg.is_sample(mhz);
        let goal = cfg.goal();
        let in_band = crate::spots::band_of(mhz * 1000.).is_some();
        self.gpu_radio += radio.score(
            cfg,
            frame.cells,
            noises,
            operating.then_some(home_noise),
            |i, cell, scores| {
                let p = &mut self.pixels[i];
                let reading = scores.primary;
                if let Some(one) = &mut carrier {
                    one.ground[i] = frame.ground[i];
                    one.sky[i] = frame.sky[i];
                    let pixel = &mut one.pixels[i];
                    pixel.mhz = reading.map(|_| mhz);
                    pixel.arc_margin = arc_margin(&cell, cfg.long_path, &service, mhz, noises[i]);
                    pixel.reverse = scores.reverse;
                    pixel.mprob = scores.multipath;
                    pixel.reading = reading;
                    pixel.miss = reading.is_none().then(|| cell.no_path_reason());
                    pixel.cell = cell.clone();
                }
                if sample {
                    p.sample(mhz, reading, cell.blocked, in_band, goal);
                }
                if !operating {
                    return;
                }
                self.ground[i] += frame.ground[i];
                self.sky[i] += frame.sky[i];
                if reading.is_none() && p.reading.is_none() {
                    let reason = cell.no_path_reason();
                    p.miss = Some(match p.miss {
                        Some(prior) if prior != reason => Reason::Mixed,
                        _ => reason,
                    });
                }
                if best {
                    if let Some(old) = p.reading {
                        if reading.is_none_or(|new| new.snr_db <= old.snr_db) {
                            return;
                        }
                    } else if reading.is_none() && p.cell.blocked && !cell.blocked {
                        return;
                    }
                }
                p.mhz = reading.map(|_| mhz);
                // Without a winning carrier there is no common frequency
                // for a best-frequency comparison.
                p.arc_margin = if best && reading.is_none() {
                    None
                } else {
                    arc_margin(&cell, cfg.long_path, &service, mhz, noises[i])
                };
                p.reverse = scores.reverse;
                p.mprob = scores.multipath;
                p.reading = reading;
                p.cell = cell;
            },
        )?;
        Ok(carrier)
    }

    pub fn finish(self, cfg: &Settings, terrain: bool, names: &[String]) -> Vec<Raster> {
        use Metric::*;
        let service = cfg.service();
        let target = cfg.options.ranges.target_pct;
        let margin = target_margin(&service, target);
        let scanned = cfg.scanned();
        let mut layers = Vec::new();
        let numeric = |metric: Metric, note: &str, f: &dyn Fn(&Pixel) -> Option<f64>| {
            let values = self
                .pixels
                .iter()
                .map(|p| f(p).map_or(f32::NAN, |value| value as f32))
                .collect();
            Raster {
                carrier_hz: None,
                metric,
                values,
                note: note.into(),
                categories: vec![],
            }
        };
        let category = |metric: Metric, note: &str, f: &dyn Fn(&Pixel) -> Option<String>| {
            let mut categories = Vec::new();
            let values = self
                .pixels
                .iter()
                .map(|p| {
                    let Some(name) = f(p) else { return f32::NAN };
                    let idx = categories
                        .iter()
                        .position(|n| *n == name)
                        .unwrap_or_else(|| {
                            categories.push(name);
                            categories.len() - 1
                        });
                    idx as f32
                })
                .collect();
            Raster {
                carrier_hz: None,
                metric,
                values,
                note: note.into(),
                categories,
            }
        };
        layers.push(numeric(
            Reliability,
            "Chance of meeting the required SNR on the strongest path with 8 dB signal variability. No return scores zero.",
            &|p| Some(p.reliability() * 100.),
        ));
        layers.push(numeric(
            Frequency,
            if cfg.best_frequency() {
                "Frequency with the highest SNR at the selected TX power in each cell with a return. Check Reliability for the chance of meeting the SNR target."
            } else {
                "Fixed TX frequency, shown only where a ray returns past terrain."
            },
            &|p| p.mhz,
        ));
        layers.push(category(
            Blocked,
            if terrain {
                if self.pixels.iter().any(|p| p.cell.blocked) {
                    "Only locations where A’s horizon excludes every modeled arrival are marked."
                } else {
                    "No modeled arrivals were completely blocked by station A’s horizon."
                }
            } else {
                "Enable terrain and download a horizon for station A to test blockage."
            },
            &|p| (terrain && p.cell.blocked).then(|| "Blocked".into()),
        ));
        if scanned {
            layers.push(numeric(
                Muf,
                "Highest frequency in the sweep with an ionospheric return before terrain screening. Bounded by the tested frequencies.",
                &|p| p.muf,
            ));
        }
        layers.push(numeric(
            Takeoff,
            "Elevation of the strongest path leaving A.",
            &|p| Some(p.cell.best.as_ref()?.takeoff),
        ));
        layers.push(numeric(
            Arrival,
            "Elevation of the strongest path at the receiver.",
            &|p| Some(p.cell.best.as_ref()?.arrival),
        ));
        layers.push(numeric(
            SUnits,
            "Received S-meter level, capped at S9. Use dBW to compare stronger signals.",
            &|p| Some(p.reading?.s_units),
        ));
        layers.push(numeric(
            DBw,
            "Power delivered to an isotropic receiver on the strongest path.",
            &|p| Some(p.reading?.dbm - 30.),
        ));
        if scanned {
            layers.push(category(
                BestBand,
                "Highest SNR among sampled amateur bands. Where only off-band samples return, the best frequency is shown in MHz.",
                &|p| {
                    let (f, _) = p.best_band?;
                    Some(crate::spots::band_of(f * 1000.).map_or_else(
                        || format!("{} MHz", crate::layers::fmt_deg(f)),
                        |(band, _)| band.to_owned(),
                    ))
                },
            ));
        }
        for (metric, counts, note) in [
            (
                GroundBounces,
                self.ground,
                "Intermediate ground reflections, excluding the final receiver.",
            ),
            (
                SkyBounces,
                self.sky,
                "Ionospheric turning points projected onto Earth.",
            ),
        ] {
            let scope = if cfg.best_frequency() {
                "all tested frequencies"
            } else {
                "the operating frequency"
            };
            layers.push(Raster {
                carrier_hz: None,
                metric,
                values: counts
                    .into_iter()
                    .map(|v| if v > 0. { v } else { f32::NAN })
                    .collect(),
                categories: vec![],
                note: format!("{note} Counts for {scope}."),
            });
        }
        layers.push(numeric(
            Snr,
            &format!(
                "Signal-to-noise ratio in {} Hz with rural, galactic and atmospheric noise.",
                cfg.options.bandwidth_hz
            ),
            &|p| Some(p.reading?.snr_db),
        ));
        layers.push(numeric(
            Rpwrg,
            &format!("Power gain needed for {target}% reliability. Negative values indicate excess power."),
            &|p| Some(margin - p.reading?.margin_db),
        ));
        if scanned {
            layers.push(numeric(
                Sprob,
                "Service estimate combining SNR reliability at the operating frequency with log-normal availability from the sweep MUF. Blank where no MUF was found.",
                &|p| {
                    let prob = crate::predict::phi(
                        (p.muf? / p.mhz?).ln() / crate::predict::MUF_SIGMA_LN,
                    );
                    Some(100. * prob * p.reading?.reliability)
                },
            ));
        }
        layers.push(numeric(
            Mprob,
            "Estimated reliability of a second path within 10 dB of the strongest and separated by at least 0.3 ms.",
            &|p| p.reading.map(|_| 100. * p.mprob),
        ));
        layers.push(category(
            Mode,
            "Hop count and estimated region. Apexes below 150 km count as E, higher ones as F2. Mixed paths visit both.",
            &|p| Some(p.cell.best.as_ref()?.mode.clone()),
        ));
        layers.push(numeric(
            Loss,
            "Net loss on the strongest path, including the antenna gain.",
            &|p| Some(30. - p.cell.best.as_ref()?.dbm1),
        ));
        layers.push(numeric(
            Tgain,
            "Station A gain in the actual launch direction. An unassigned antenna is isotropic at 0 dBi.",
            &|p| Some(p.cell.best.as_ref()?.gain),
        ));
        if scanned {
            layers.push(numeric(
                Window,
                &format!("Widest span of consecutive samples reaching {target}%. Zero means no adjacent pair qualified. Blank cells had no returns."),
                &|p| p.best_band.map(|_| p.width),
            ));
            layers.push(numeric(
                Fot,
                "Estimated optimum traffic frequency at 85% of the sampled MUF.",
                &|p| Some(0.85 * p.muf?),
            ));
        }
        layers.push(numeric(
            Bounces,
            "Ionospheric turns on the strongest path. There is one fewer intermediate ground reflection.",
            &|p| Some(p.cell.best.as_ref()?.hops as f64),
        ));
        layers.push(category(
            BestAntenna,
            if names.len() == 1 {
                "Only the active transmitter is available. Save other antenna placements at A to compare them."
            } else {
                "Highest received power across real antenna placements at A, at the operating frequency."
            },
            &|p| names.get(p.cell.antenna?).cloned(),
        ));
        layers.push(numeric(
            MinPower,
            &format!("Watts for {target}% conditional reliability. Values may exceed the selected TX power."),
            &|p| Some(p.reading?.required_w * 10f64.powf(margin / 10.)),
        ));
        layers.push(numeric(
            Asymmetry,
            &format!("Reverse minus forward reliability in percentage points, assuming reciprocal propagation, A’s noise and {} W remote power. Positive favors hearing them.", cfg.reverse_w),
            &|p| Some(100. * (p.reverse? - p.reliability())),
        ));
        if cfg.geometry == Geometry::Volume && cfg.off_gc.policy == PathPolicy::Automatic {
            layers.push(Raster {
                carrier_hz: None,
                metric: Route,
                values: self.pixels.iter().map(|p| match p.cell.best.as_ref().map(|path| path.class) {
                    Some(PathClass::GreatCircle) => 0.,
                    Some(PathClass::OffGreatCircle) => 1.,
                    Some(PathClass::Indeterminate) => 2.,
                    None => f32::NAN,
                }).collect(),
                categories: vec!["Great-circle".into(), "Non-great-circle".into(), "Undetermined".into()],
                note: format!(
                    "Strongest unblocked arrival on the selected arc. Non-great-circle paths deviate by at least {} km. Tied routes or an undefined reference plane are undetermined.",
                    cfg.off_gc.threshold_km
                ),
            });
        }
        layers.push(numeric(
            ArcPreference,
            "Blue favors short path and orange favors long path. Deeper colors mean a larger difference in the chance of meeting the required SNR, in percentage points. A missing arc scores 0%. Blank where neither returns.",
            &|p| p.arc_margin,
        ));
        layers.push(numeric(
            LongAdvantage,
            "Long minus short received power. Both arcs must return at the same frequency. Increase Max hops for long paths.",
            &|p| {
                let diff = p.cell.best.as_ref()?.dbm1 - p.cell.opposite_dbm1?;
                Some(if cfg.long_path { diff } else { -diff })
            },
        ));
        layers.push(Reason::raster(self.pixels.iter().map(|p| {
            if p.reliability() >= cfg.goal() {
                None
            } else if p.reading.is_some() {
                Some(Reason::Signal)
            } else {
                p.miss
            }
        })));
        if scanned {
            for (i, metric) in [TerrainPct, IonoPct, SignalPct].into_iter().enumerate() {
                let missing_terrain = metric == TerrainPct && !terrain;
                let note = if missing_terrain {
                    "The run had no terrain horizon at A. Terrain failures were not evaluated."
                } else {
                    "Share of failed sweep samples due to this cause. No-path failures include search limits and path filters."
                };
                layers.push(numeric(metric, note, &|p| {
                    let total = p.failure.iter().sum::<u32>();
                    (!missing_terrain && total > 0)
                        .then(|| 100. * p.failure[i] as f64 / total as f64)
                }));
            }
        }
        layers.extend(self.carriers);
        layers
    }
}
