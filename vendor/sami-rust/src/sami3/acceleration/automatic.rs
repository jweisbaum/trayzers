//! Learn the crossover from complete product times on this host. Each
//! request is evaluated once. Single uses and small products stay on CPU.
use super::{Backend, Batch, Result};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Work {
    Profiles(usize),
    Vertical(usize, usize),
    Sector(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    work: Work,
    cells: usize,
    points: usize,
    workers: usize,
}
impl Shape {
    fn candidate(&self) -> bool {
        if self.points < 262_144
            || self.points > super::dispatch::WORDS
            || self.cells > super::dispatch::WORDS
        {
            return false;
        }
        // A sparse gather seldom recovers the cost of a full plasma pack.
        // Treat smoothing as extra work without additional transfers.
        match self.work {
            Work::Sector(0 | 1) | Work::Vertical(257.., _) => false,
            Work::Sector(2) => self.points >= 1_048_576 && self.points / 2 >= self.cells,
            Work::Sector(passes) => self.points.saturating_mul(passes) >= self.cells,
            _ => super::products::dense_geographic(self.points, self.cells),
        }
    }
}

#[derive(Default)]
pub(super) struct Selector {
    pub started: bool,
    trials: Vec<(Shape, Trial)>,
}

#[derive(Default)]
struct Trial {
    samples: usize,
    cpu: [Duration; 3],
    gpu: [Duration; 3],
}
impl Trial {
    // Interleave the measurements. The first GPU call warms the plan
    // and device. After three timed calls per side use the medians.
    fn choose_gpu(&self) -> bool {
        match self.samples {
            0 | 2 | 4 => false,
            1 | 3 | 5 | 6 => true,
            _ => {
                let median = |mut d: [Duration; 3]| {
                    d.sort_unstable();
                    d[1].as_nanos()
                };
                median(self.gpu) * 100 < median(self.cpu) * 95
            }
        }
    }

    fn add(&mut self, elapsed: Duration) {
        match self.samples {
            0 | 2 | 4 => self.cpu[self.samples / 2] = elapsed,
            1 => (),
            3 => self.gpu[0] = elapsed,
            5 => self.gpu[1] = elapsed,
            6 => self.gpu[2] = elapsed,
            _ => return,
        }
        self.samples += 1;
    }
}

impl Selector {
    fn entry(&mut self, shape: Shape) -> &mut Trial {
        if let Some(i) = self.trials.iter().position(|(s, _)| *s == shape) {
            return &mut self.trials[i].1;
        }
        if self.trials.len() == 8 {
            self.trials.remove(0);
        }
        self.trials.push((shape, Trial::default()));
        &mut self.trials.last_mut().unwrap().1
    }
}

impl Batch<'_> {
    pub(super) fn output<T>(
        &mut self,
        work: Work,
        points: usize,
        cpu: impl FnOnce(&mut Self) -> Result<T>,
        gpu: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Result<T> {
        if self.accelerator.preference != Backend::Auto {
            if self.accelerator.worker.is_some() {
                if let Some(value) = gpu(self) {
                    return Ok(value);
                }
            }
            self.accelerator.allow_cpu()?;
            return cpu(self);
        }
        let shape = Shape {
            work,
            cells: self.model.plasma().len(),
            points,
            workers: self.pool.current_num_threads(),
        };
        if !shape.candidate()
            || (self.accelerator.auto.started && self.accelerator.worker.is_none())
        {
            return cpu(self);
        }
        let try_gpu = self.accelerator.auto.entry(shape).choose_gpu();
        if try_gpu && !self.accelerator.auto.started {
            self.accelerator.connect(true);
        }
        let now = Instant::now();
        let result = if try_gpu {
            let Some(value) = gpu(self) else {
                return cpu(self);
            };
            value
        } else {
            cpu(self)?
        };
        self.accelerator.auto.entry(shape).add(now.elapsed());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_only_repeated_large_products_with_a_measured_win() {
        let mut case = Shape {
            work: Work::Sector(8),
            cells: 3_618_816,
            points: 3_145_728,
            workers: 4,
        };
        assert!(case.candidate());
        case.work = Work::Sector(2);
        assert!(!case.candidate());
        case.cells = 110_592;
        assert!(case.candidate());
        case.work = Work::Sector(1);
        assert!(!case.candidate());
        case.cells = 3_618_816;
        case.points = 1_647_540;
        case.work = Work::Vertical(113, 6);
        assert!(case.candidate());
        case.work = Work::Vertical(257, 6);
        assert!(!case.candidate());
        case.work = Work::Profiles(113);
        case.points = 33_554_433;
        assert!(!case.candidate());
        case.points = 134_244;
        assert!(!case.candidate());
        for (gpu, expected) in [(94, true), (95, false), (101, false)] {
            let mut trial = Trial::default();
            for (choose, time) in [
                (false, 100),
                (true, 1000),
                (false, 300),
                (true, gpu),
                (false, 100),
                (true, 350),
                (true, gpu),
            ] {
                assert_eq!(trial.choose_gpu(), choose);
                trial.add(Duration::from_millis(time));
            }
            assert_eq!(trial.choose_gpu(), expected);
        }
    }
}
