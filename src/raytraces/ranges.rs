//! Compare verified homing solutions on a single frozen section. Power
//! changes the link budget, so each method solves once per frequency.
use super::{Options, Output};
use hf_raytracers::Service;

// Retained solutions include annotations, link data and path samples.
fn sample_budget() -> usize {
    hf_raytracers::BatchResources::current().rows(64 * 1024)
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Settings {
    pub start_mhz: f64,
    pub stop_mhz: f64,
    pub step_mhz: f64,
    pub max_w: f64,
    pub target_pct: u8,
    pub required_snr_db: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start_mhz: 3.,
            stop_mhz: 30.,
            step_mhz: 1.,
            max_w: 100.,
            target_pct: 90,
            required_snr_db: Service::default().required_snr_db,
        }
    }
}

impl Settings {
    pub fn frequencies(&self) -> Result<Vec<f64>, &'static str> {
        if !(0.000001..=1500.).contains(&self.max_w)
            || !(1..=99).contains(&self.target_pct)
            || !self.required_snr_db.is_finite()
        {
            return Err("Choose a positive limit up to 1,500 W and a target from 1 to 99%.");
        }
        Ok(self.sweep()?.collect())
    }

    /// Both views use the same evenly spaced samples and inclusive endpoint.
    /// The map evaluates them at TX power, independently of the slice power limit.
    pub fn sweep(&self) -> Result<impl Iterator<Item = f64>, &'static str> {
        if !(0.01..=70.).contains(&self.start_mhz) || !(0.01..=70.).contains(&self.stop_mhz) {
            return Err("Choose frequencies from 0.01 to 70 MHz.");
        }
        if !(0.000001..=70.).contains(&self.step_mhz) {
            return Err("Use a frequency step of at least 1 Hz.");
        }
        // Work in whole Hz to avoid duplicate endpoints or accumulated drift.
        let hz = |mhz: f64| (mhz * 1e6).round() as usize;
        let (start, stop, step) = (hz(self.start_mhz), hz(self.stop_mhz), hz(self.step_mhz));
        if start >= stop {
            return Err("End frequency must be above the start frequency.");
        }
        if (stop - start).div_ceil(step) + 1 > sample_budget() {
            return Err("This sweep exceeds the available memory budget. Increase the step or narrow the range.");
        }
        Ok((start..stop)
            .step_by(step)
            .chain([stop])
            .map(|hz| hz as f64 / 1e6))
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Report {
    pub samples: Vec<Sample>,
    pub best_index: usize,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Sample {
    pub mhz: f64,
    pub link: Result<Link, String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Link {
    pub snr_db: f64,
    pub reliability: f64,
    // Lowest power meeting the target within the operator's limit.
    pub min_w: Option<f64>,
}

impl Report {
    pub fn best(&self) -> &Sample {
        &self.samples[self.best_index]
    }

    /// Only group adjacent passing samples. A missing return, failed
    /// solve or below-target sample always splits the displayed spans.
    pub fn spans(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.samples
            .split(|s| !s.link.as_ref().is_ok_and(|l| l.min_w.is_some()))
            .filter_map(|run| Some((run.first()?.mhz, run.last()?.mhz)))
    }
}

fn evaluate(o: &Options, dbm1: f64, noise_db: f64) -> Result<Link, String> {
    let settings = &o.ranges;
    let mut service = Service {
        bandwidth_hz: o.bandwidth_hz,
        watts: settings.max_w,
        required_snr_db: settings.required_snr_db,
        noise_figure_db: noise_db,
        ..Service::default()
    };
    let at_limit = service.reading(dbm1, o.mhz, None);
    if !at_limit.snr_db.is_finite() || !at_limit.reliability.is_finite() {
        return Err("Signal or receiver noise unavailable.".into());
    }
    let target = f64::from(settings.target_pct) / 100.;
    // Invert the library's monotone reliability function. Keep the upper
    // (passing) bound and round up, so the displayed wattage is usable.
    let min_w = (at_limit.reliability >= target).then(|| {
        let (mut lo, mut hi) = (0., settings.max_w);
        for _ in 0..52 {
            service.watts = (lo + hi) / 2.;
            if service.reading(dbm1, o.mhz, None).reliability >= target {
                hi = service.watts;
            } else {
                lo = service.watts;
            }
        }
        let scale = 10f64.powi((2 - hi.log10().floor() as i32).clamp(0, 6));
        ((hi * scale).ceil() / scale).min(settings.max_w)
    });
    Ok(Link {
        snr_db: at_limit.snr_db,
        reliability: at_limit.reliability,
        min_w,
    })
}

/// One method's results, accumulated as the worker visits each frequency.
/// Preserve the other solutions for individually selectable carrier layers.
#[derive(Default)]
pub(super) struct Sweep {
    samples: Vec<Sample>,
    winner: Option<Winner>,
    pub(super) retained: Vec<(f64, Result<(Output, String), String>)>,
}

struct Winner {
    index: usize,
    snr_db: f64,
    output: Output,
    antennas: String,
}

impl Sweep {
    pub(super) fn push(
        &mut self,
        o: &Options,
        result: Result<(Output, String), String>,
        noise_db: f64,
    ) {
        let link = result.and_then(|(output, antennas)| {
            // The net loss of each homed leg already includes both patterns
            // and the whole path. J's paired rays share the pair mean.
            let loss = output
                .rays
                .iter()
                .filter_map(|r| r.metrics.loss_db)
                .min_by(f64::total_cmp)
                .ok_or("No usable signal level for the verified path.")?;
            let link = evaluate(o, 30. - loss, noise_db)?;
            // Same threshold and sigma throughout. SNR ranks likelihood
            // even where probabilities round to 0% or 100%.
            if self
                .winner
                .as_ref()
                .is_none_or(|best| link.snr_db > best.snr_db)
            {
                if o.plan.multiple() {
                    if let Some(old) = self.winner.take() {
                        self.retained.push((self.samples[old.index].mhz, Ok((old.output, old.antennas))));
                    }
                }
                self.winner = Some(Winner {
                    index: self.samples.len(),
                    snr_db: link.snr_db,
                    output,
                    antennas,
                });
            } else if o.plan.multiple() {
                self.retained.push((o.mhz, Ok((output, antennas))));
            }
            Ok(link)
        });
        self.samples.push(Sample { mhz: o.mhz, link });
    }

    pub(super) fn finish(self) -> Result<(Output, String, Report), String> {
        let Some(winner) = self.winner else {
            let Some(Sample {
                mhz,
                link: Err(reason),
            }) = self.samples.first()
            else {
                return Err("No frequencies were tested.".into());
            };
            return Err(format!(
                "No usable link in {} samples. At {mhz} MHz, {reason}",
                self.samples.len(),
            ));
        };
        Ok((
            winner.output,
            winner.antennas,
            Report {
                samples: self.samples,
                best_index: winner.index,
            },
        ))
    }
}

#[cfg(test)]
mod solver_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raytraces::{Ray, RayMetrics, RayPoint};
    use hf_raytracers::Mode;

    fn output(mhz: f64, loss_db: f64) -> (Output, String) {
        (
            Output {
                rays: vec![Ray {
                    ionosphere: None,
                    points: vec![
                        RayPoint::default(),
                        RayPoint {
                            distance_km: 1.,
                            ..Default::default()
                        },
                    ],
                    label: String::new(),
                    mode: Mode::Scalar,
                    metrics: RayMetrics {
                        loss_db: Some(loss_db),
                        ..Default::default()
                    },
                }],
                summary: mhz.to_string(),
            },
            String::new(),
        )
    }

    #[test]
    fn includes_both_endpoints_once_and_bounds_work() {
        let mut s = Settings {
            start_mhz: 7.1,
            stop_mhz: 7.4,
            step_mhz: 0.1,
            ..Default::default()
        };
        assert_eq!(s.frequencies().unwrap(), [7.1, 7.2, 7.3, 7.4]);
        s.stop_mhz = 7.31;
        assert_eq!(s.frequencies().unwrap(), [7.1, 7.2, 7.3, 7.31]);
        s.step_mhz = 0.001;
        if sample_budget() >= 211 {
            assert_eq!(s.frequencies().unwrap().len(), 211);
        }
        s.stop_mhz = 70.;
        for step in [0., f64::NAN, 0.000001] {
            s.step_mhz = step;
            assert!(s.frequencies().is_err());
        }
        s.step_mhz = 1.;
        s.stop_mhz = 7.;
        assert!(s.frequencies().is_err());
    }

    #[test]
    fn minimum_watts_meet_the_requested_probability_and_respect_the_limit() {
        let mut o = Options::default();
        let noise = crate::noise::dbm_to_fa(-110., o.bandwidth_hz);
        // 1 W gives -120 dBm and exactly the required -10 dB SNR.
        // A 90% target requires another 1.28155 standard deviations.
        let link = evaluate(&o, -120., noise).unwrap();
        let expected = 10f64.powf(1.281551566 * 8. / 10.);
        let min = link.min_w.unwrap();
        assert!(min >= expected && min - expected < 0.1);
        o.ranges.max_w = min;
        assert!(evaluate(&o, -120., noise).unwrap().reliability >= 0.9);
        o.ranges.max_w = min - 0.1;
        assert!(evaluate(&o, -120., noise).unwrap().min_w.is_none());
        o.ranges.target_pct = 50;
        o.ranges.max_w = 1.;
        assert_eq!(evaluate(&o, -120., noise).unwrap().min_w, Some(1.));
        o.bandwidth_hz *= 2.;
        assert!(evaluate(&o, -120., noise).unwrap().min_w.is_none());
    }

    #[test]
    fn separates_missing_and_below_target_samples_and_ranks_by_snr() {
        let mut o = Options::default();
        o.ranges.stop_mhz = 9.;
        let mut sweep = Sweep::default();
        for mhz in o.ranges.frequencies().unwrap() {
            o.mhz = mhz;
            let result = match mhz as usize {
                5 => Err("No path".to_owned()),
                7 => Ok(output(mhz, 250.)),
                8 => Ok(output(mhz, 90.)),
                _ => Ok(output(mhz, 95.)),
            };
            sweep.push(&o, result, if mhz == 9. { 10. } else { 30. });
        }
        let (winner, _, report) = sweep.finish().unwrap();
        assert_eq!(report.samples.len(), 7);
        assert_eq!(
            report.spans().collect::<Vec<_>>(),
            [(3., 4.), (6., 6.), (8., 9.)]
        );
        assert_eq!(winner.summary, "9");
        assert_eq!(report.best().mhz, 9.);
        assert_eq!(report.samples[4].link.as_ref().unwrap().min_w, None);
    }

    #[test]
    fn empty_and_all_miss_sweeps_produce_no_winning_layer() {
        assert!(Sweep::default().finish().is_err());
        let o = Options::default();
        let mut sweep = Sweep::default();
        sweep.push(&o, Err("Blocked by terrain.".into()), 30.);
        let failure = sweep.finish();
        assert!(failure.err().unwrap().contains("Blocked by terrain"));
    }
}
