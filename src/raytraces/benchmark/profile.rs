//! Worker phases are contiguous wall intervals, including waits for parallel work.
//! No per-ray synchronization. Normal interactive runs have a disabled profile.
use hf_raytracers::{AccelerationStats, Backend};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(super) struct Timing {
    pub density: f64,
    pub sites: f64,
    pub trace: f64,
    pub score: f64,
    pub layers: f64,
    // Subsets of trace and layers. Older reports only have the inclusive times.
    #[serde(default)]
    pub solver: Option<f64>,
    #[serde(default)]
    pub raster: Option<f64>,
    pub draw: f64,
    pub elapsed: f64,
}

impl Timing {
    pub fn raytrace(&self) -> f64 {
        self.solver.unwrap_or(self.trace)
    }

    pub fn raster_creation(&self) -> f64 {
        self.raster.unwrap_or(self.layers)
    }

    fn add(&mut self, phase: Phase, millis: f64) {
        let value = match phase {
            Phase::Density => &mut self.density,
            Phase::Sites => &mut self.sites,
            Phase::Processing => &mut self.trace,
            Phase::Raytrace => {
                *self.solver.get_or_insert(0.) += millis;
                &mut self.trace
            }
            Phase::Score => &mut self.score,
            Phase::Layers => &mut self.layers,
            Phase::Raster => {
                *self.raster.get_or_insert(0.) += millis;
                &mut self.layers
            }
        };
        *value += millis;
    }

    pub fn worker(&self) -> f64 {
        self.density + self.sites + self.trace + self.score + self.layers
    }
}

#[derive(Clone, Copy)]
pub(in crate::raytraces) enum Phase {
    Density,
    Sites,
    Processing,
    Raytrace,
    Score,
    Layers,
    Raster,
}

impl Phase {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Density => "Preparing density and magnetic field",
            Self::Sites => "Preparing stations, antennas and noise",
            Self::Processing => "Preparing and projecting paths",
            Self::Raytrace => "Tracing propagation paths",
            Self::Score => "Scoring receiver cells",
            Self::Layers => "Building result layers",
            Self::Raster => "Creating rasters",
        }
    }
}

/// Only count work that ran, including cached device legs and CPU verification.
/// Bookkeeping, rendering and host-side setup do not count as CPU tracing.
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Devices {
    pub cpu: bool,
    pub gpu: bool,
}

impl Devices {
    pub fn label(self) -> &'static str {
        match (self.cpu, self.gpu) {
            (true, true) => "CPU + GPU",
            (true, false) => "CPU",
            (false, true) => "GPU",
            (false, false) => "—",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Usage {
    pub trace: Devices,
    pub scoring: Devices,
}

impl Usage {
    pub fn combined(self) -> Devices {
        Devices {
            cpu: self.trace.cpu || self.scoring.cpu,
            gpu: self.trace.gpu || self.scoring.gpu,
        }
    }
}

#[derive(Default)]
struct Clock {
    python: Option<super::super::python::Report>,
    usage: Usage,
    last: Option<(Instant, Phase)>,
    totals: Timing,
    active_solvers: usize,
}

impl Clock {
    fn change(&mut self, next: Option<Phase>) {
        let now = Instant::now();
        if let Some((start, previous)) = self.last {
            self.totals
                .add(previous, (now - start).as_secs_f64() * 1000.);
        }
        self.last = next.map(|phase| (now, phase));
    }
}

#[derive(Clone)]
pub(in crate::raytraces) struct Profile {
    clock: Option<Arc<Mutex<Clock>>>,
    pub backend: Backend,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            clock: None,
            backend: crate::compute::current().rays(),
        }
    }
}

impl Profile {
    pub fn for_run(&self) -> Self {
        if self.is_enabled() {
            self.clone()
        } else {
            Self::default()
        }
    }

    #[cfg(test)]
    pub(super) fn enabled() -> Self {
        Self::benchmark(crate::compute::current().rays())
    }

    pub(super) fn benchmark(backend: Backend) -> Self {
        Self {
            backend,
            clock: Some(Arc::new(Mutex::new(Clock {
                totals: Timing {
                    solver: Some(0.),
                    raster: Some(0.),
                    ..Default::default()
                },
                ..Default::default()
            }))),
        }
    }

    pub fn python_setup(&self) {
        self.phase(Phase::Processing);
    }
    pub fn python_start(&self, report: super::super::python::Report) {
        if let Some(clock) = &self.clock {
            clock.lock().unwrap().python = Some(report)
        }
    }
    pub fn python_batch(&self, gpu: bool, timing: &super::super::python::Performance) {
        if let Some(clock) = &self.clock {
            let mut c = clock.lock().unwrap();
            c.usage.trace.cpu |= !gpu;
            c.usage.trace.gpu |= gpu;
            if let Some(report) = &mut c.python {
                report.compute_ms += timing.compute_ms;
                report.calls += timing.batches;
                report.legs += timing.legs;
                report.performance.add(timing);
            }
        }
    }
    pub(super) fn python(&self) -> Option<super::super::python::Report> {
        self.clock.as_ref()?.lock().unwrap().python.clone()
    }
    pub fn traced(&self, stats: &AccelerationStats) {
        if let Some(clock) = &self.clock {
            let mut clock = clock.lock().unwrap();
            let trace = &mut clock.usage.trace;
            trace.cpu |= stats.cpu_legs > 0;
            trace.gpu |= stats.cubecl_batches + stats.wgpu_batches + stats.gpu_legs > 0;
        }
    }

    pub fn scored(&self, cpu: bool, gpu: bool) {
        if let Some(clock) = &self.clock {
            let mut clock = clock.lock().unwrap();
            clock.usage.scoring.cpu |= cpu;
            clock.usage.scoring.gpu |= gpu;
        }
    }

    pub(super) fn usage(&self) -> Usage {
        self.clock
            .as_ref()
            .map(|c| c.lock().unwrap().usage)
            .unwrap_or_default()
    }

    pub fn is_enabled(&self) -> bool {
        self.clock.is_some()
    }

    pub fn worker(&self) -> Worker<'_> {
        self.phase(Phase::Density);
        Worker(self)
    }

    pub fn phase(&self, phase: Phase) {
        self.change(Some(phase));
    }

    fn change(&self, next: Option<Phase>) {
        if let Some(clock) = &self.clock {
            clock.lock().unwrap().change(next);
        }
    }

    /// Count overlapping carrier searches once in wall time. Only the first
    /// solver to start and the last to finish change the shared worker phase.
    pub fn raytrace(&self) -> Solver<'_> {
        let shared = self.clock.as_deref();
        if let Some(clock) = shared {
            let mut clock = clock.lock().unwrap();
            if clock.active_solvers == 0 {
                clock.change(Some(Phase::Raytrace));
            }
            clock.active_solvers += 1;
        }
        Solver(shared)
    }

    pub(super) fn status(&self) -> Option<Phase> {
        self.clock.as_ref()?.lock().unwrap().last.map(|(_, p)| p)
    }

    pub(super) fn timing(&self) -> Timing {
        self.clock
            .as_ref()
            .map(|c| {
                let clock = c.lock().unwrap();
                let mut t = clock.totals;
                if let Some((start, phase)) = clock.last {
                    t.add(phase, start.elapsed().as_secs_f64() * 1000.);
                }
                t
            })
            .unwrap_or_default()
    }
}

#[must_use]
pub(in crate::raytraces) struct Solver<'a>(Option<&'a Mutex<Clock>>);

impl Drop for Solver<'_> {
    fn drop(&mut self) {
        if let Some(clock) = self.0 {
            let mut clock = clock.lock().unwrap();
            clock.active_solvers -= 1;
            if clock.active_solvers == 0 {
                clock.change(Some(Phase::Processing));
            }
        }
    }
}

// Include the last phase even on an early error or an unwinding backend.
pub(in crate::raytraces) struct Worker<'a>(&'a Profile);

impl Drop for Worker<'_> {
    fn drop(&mut self) {
        self.0.change(None);
    }
}
