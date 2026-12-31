//! Pre-flight workload, in launches before any adaptive refinement.
//! Keep elapsed times in memory only. A different device or model should
//! not inherit the speed of the last solver that happened to finish.
use super::{Method, Options};
use crate::i18n::{msg, tr};
use std::{sync::Mutex, time::Duration};

#[derive(Clone, PartialEq)]
struct Key {
    method: Method,
    volume: bool,
    homing: bool,
    map: bool,
    backend: crate::compute::ComputeBackend,
    model: Option<String>,
    spacing: usize,
}

struct Sample {
    key: Key,
    setup: f64,
    seconds_per_unit: f64,
}

static RECENT: Mutex<Vec<Sample>> = Mutex::new(Vec::new());

pub(super) struct Work {
    key: Key,
    pub rays: usize,
    pub passes: usize,
    pub adaptive: bool,
    units: f64,
}

// Mirror the searcher's symmetric central columns and wider guard bands.
// These are candidate launches, not the number of roots it will find.
fn search_bearings(o: &Options) -> usize {
    if !o.volume() {
        return 1;
    }
    let route = o.off_gc;
    let mut step = route.az_step_deg.clamp(0.01, 90.);
    let limit = route.max_span_deg.clamp(0., 180.);
    let mut span = route.initial_span_deg.max(step).min(limit);
    let mut start = 0.;
    let mut n = 1;
    while span > start {
        n += 2 * ((span - start) / step).ceil() as usize;
        start = span;
        span = (span * 2.).min(limit);
        step = (step * 2.).min(30.);
    }
    n
}

impl Work {
    pub fn directed(o: &Options) -> Option<Self> {
        let passes = o.plan.samples(o).ok()?.len();
        let launches = if !o.is_homing() {
            super::solve::launches(0., o).ok()?.len()
        } else if o.method == Method::F {
            // F discovers stationary families by hop count, without a seed fan.
            0
        } else {
            let (a, b, step) = (o.search_min_deg, o.search_max_deg, o.search_step_deg);
            if !(0.05..=90.).contains(&step) || !(a..=90.).contains(&b) {
                return None;
            }
            let angles = if a == b {
                1
            } else {
                2 + (1..((b - a) / step).ceil() as usize)
                    .take_while(|&i| a + i as f64 * step < b - 1e-10)
                    .count()
            };
            angles * search_bearings(o)
        };
        Some(Self::new(o, passes, launches, None, false, 5))
    }

    pub fn new(
        o: &Options,
        passes: usize,
        launches: usize,
        adaptive_extra: Option<usize>,
        refine: bool,
        spacing: usize,
    ) -> Self {
        let map = adaptive_extra.is_some();
        let homing = !map && o.is_homing();
        let key = Key {
            method: o.method,
            volume: o.volume(),
            homing,
            map,
            backend: crate::compute::current(),
            model: o.source_id.clone(),
            spacing,
        };
        let rays = passes * launches;
        // The budget includes a fixed dispatch cost and the extra work of
        // fitting homing seeds and scoring map cells. It never changes the
        // displayed launch count. Cold estimates are deliberately coarse.
        let mut per_pass = launches as f64 + 12.;
        if homing {
            per_pass += (o.max_seeds.min(launches.max(o.max_hops))) as f64 * 10.;
        }
        if map {
            per_pass += adaptive_extra.unwrap_or_default() as f64 * 0.5;
            per_pass *= if refine { 2. } else { 1.2 };
        }
        let units = per_pass
            * passes as f64
            * (o.max_hops.max(1) as f64).sqrt()
            * (20. / o.step_km.max(0.1)).sqrt();
        Self {
            key,
            rays,
            passes,
            units,
            adaptive: homing || refine || adaptive_extra.unwrap_or_default() > 0,
        }
    }

    pub fn record(&self, elapsed: Duration, preparation: Duration) {
        let seconds = elapsed.saturating_sub(preparation).as_secs_f64();
        if self.units <= 0. || seconds <= 0. {
            return;
        }
        let mut samples = RECENT.lock().unwrap();
        let mut setup = preparation.as_secs_f64();
        let mut rate = seconds / self.units;
        if let Some(index) = samples.iter().position(|s| s.key == self.key) {
            let prev = samples.remove(index);
            if setup == 0. {
                setup = prev.setup;
            }
            rate = rate * 0.7 + prev.seconds_per_unit * 0.3;
        }
        if samples.len() >= 96 {
            samples.remove(0);
        }
        samples.push(Sample {
            key: self.key.clone(),
            setup,
            seconds_per_unit: rate,
        });
    }

    fn seconds(&self, samples: &[Sample]) -> (f64, f64) {
        let cached = samples.iter().find(|s| s.key == self.key);
        let setup = samples
            .iter()
            .rev()
            .find(|s| {
                s.setup > 0.
                    && s.key.model == self.key.model
                    && s.key.volume == self.key.volume
                    && s.key.map == self.key.map
                    && s.key.spacing == self.key.spacing
            })
            .map_or_else(
                || {
                    if self.key.model.is_none() {
                        0.2
                    } else if self.key.volume {
                        4. * (5. / self.key.spacing.max(1) as f64).powi(2)
                    } else {
                        0.5
                    }
                },
                |s| s.setup,
            );
        let rate = cached.map_or_else(
            || {
                let base = match self.key.method {
                    Method::G => 0.0001,
                    Method::C | Method::K => 0.0006,
                    Method::F => 0.003,
                    _ => 0.0015,
                };
                if self.key.volume {
                    base * 2.
                } else {
                    base
                }
            },
            |s| s.seconds_per_unit,
        );
        (setup, self.units * rate)
    }
}

pub(super) struct Preview {
    pub rays: usize,
    pub passes: usize,
    pub adaptive: bool,
    pub seconds: f64,
    volume: bool,
}

impl Preview {
    pub fn new(work: &[Work], both: bool) -> Self {
        let arcs = if both { 2 } else { 1 };
        let samples = RECENT.lock().unwrap();
        let mut setup = 0.0_f64;
        let mut processing = 0.;
        for w in work {
            let (prepare, trace) = w.seconds(&samples);
            setup = setup.max(prepare);
            processing += trace;
        }
        // All selected raytracers share the same path restriction. An
        // entire-map sweep of great-circle sections still uses a 2D solver.
        let volume = work.first().is_some_and(|w| w.key.volume);
        let fields = if volume || work.first().is_some_and(|w| w.key.map) {
            1
        } else {
            arcs
        };
        Self {
            volume,
            rays: arcs * work.iter().map(|w| w.rays).sum::<usize>(),
            passes: arcs * work.iter().map(|w| w.passes).sum::<usize>(),
            adaptive: work.iter().any(|w| w.adaptive),
            seconds: setup * fields as f64 + processing * arcs as f64,
        }
    }

    pub fn show(&self, ui: &mut egui::Ui) {
        let count = if self.rays == 0 {
            tr("Adaptive ray count").to_owned()
        } else if self.adaptive {
            msg("Initial rays · {0} + refinement", &[&self.rays])
        } else {
            msg("Configured rays · {0}", &[&self.rays])
        };
        let duration = if self.seconds < 1. {
            "< 1 s".to_string()
        } else if self.seconds < 60. {
            format!("{:.0} s", self.seconds)
        } else if self.seconds < 3600. {
            format!("{:.0} min", self.seconds / 60.)
        } else {
            format!("{:.1} h", self.seconds / 3600.)
        };
        ui.separator();
        ui.strong(count);
        let dimension = if self.volume { "3D" } else { "2D" };
        ui.label(format!("{} · {dimension}", tr("Method")));
        ui.small(msg(
            "Passes · {0}    Estimated time · {1}",
            &[&self.passes, &duration],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn estimates_reuse_measured_rates_and_only_count_shared_preparation_once() {
        let mut o = Options::default();
        o.source_id = Some("timing-test-only".to_owned());
        let first = Work::new(&o, 1, 100, Some(0), false, 5);
        let other = Work::new(&o.for_method(Method::C), 1, 100, Some(0), false, 5);
        first.record(Duration::from_secs(12), Duration::from_secs(2));
        other.record(Duration::from_secs(5), Duration::ZERO);
        let combined = Preview::new(&[first, other], true);
        assert!((combined.seconds - 32.).abs() < 1e-6);
        let sweep = Work::new(&o, 3, 100, Some(0), false, 5);
        assert!((Preview::new(&[sweep], false).seconds - 32.).abs() < 1e-6);
    }
}
