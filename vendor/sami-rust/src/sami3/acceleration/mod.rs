//! Explicit mixed-precision field-line solves and snapshot products.
//! Ordinary Sami3::step remains the double-precision reference. Use
//! Accelerator::step to opt in to validated, replayable device steps.
//!
//! Use one [Accelerator] for the run and one [Batch] per snapshot. Each
//! batch uploads electron density at most once per device. Failed work
//! is discarded and replayed from the original model.
use super::*;
use std::str::FromStr;

#[cfg(feature = "wgpu")]
mod automatic;
#[cfg(feature = "gpu")]
mod cube;
#[cfg(feature = "wgpu")]
mod device;
#[cfg(feature = "wgpu")]
mod direct;
#[cfg(feature = "wgpu")]
mod dispatch;
#[cfg(feature = "wgpu")]
mod fields;
#[cfg(feature = "gpu")]
mod kernels;
#[cfg(feature = "wgpu")]
mod packing;
#[cfg(feature = "wgpu")]
pub(super) use dispatch::Tables;

/// Preferred compute backend. See Accelerator::gpu_only for strict GPU execution.
/// Select Cpu to require f64, including all maps and profiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    Cpu,
    /// Time repeated large products and keep the faster path.
    Auto,
    CubeCl,
    Wgpu,
}
impl FromStr for Backend {
    type Err = InvalidState;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "cpu" => Ok(Self::Cpu),
            "auto" => Ok(Self::Auto),
            "cubecl" => Ok(Self::CubeCl),
            "wgpu" => Ok(Self::Wgpu),
            _ => Err(InvalidState("expected cpu, auto, cubecl or wgpu")),
        }
    }
}
impl std::fmt::Display for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cpu => "cpu",
            Self::Auto => "auto",
            Self::CubeCl => "cubecl",
            Self::Wgpu => "wgpu",
        })
    }
}

/// Reusable compute device. Startup runs a known-answer check on a hardware
/// adapter. Unavailable or failed backends stay disabled for this instance.
pub struct Accelerator {
    require_gpu: bool,
    preference: Backend,
    #[cfg(feature = "wgpu")]
    columns: Vec<column::Column>,
    active: Backend,
    last: Backend,
    notes: Vec<String>,
    #[cfg(feature = "wgpu")]
    worker: Option<dispatch::Worker>,
    #[cfg(feature = "wgpu")]
    auto: automatic::Selector,
}
impl Default for Accelerator {
    fn default() -> Self {
        Self::new(Backend::Cpu)
    }
}
impl Accelerator {
    /// Try both GPU implementations. Never replay a rejected operation on CPU.
    pub fn gpu_only() -> Self {
        let mut engine = Self::new(Backend::CubeCl);
        engine.require_gpu = true;
        engine
    }

    fn allow_cpu(&self) -> Result<()> {
        if self.require_gpu {
            return Err(InvalidState(
                "Force GPU requires a supported SAMI3 GPU operation. CPU fallback is disabled.",
            ));
        }
        Ok(())
    }

    pub fn new(preference: Backend) -> Self {
        let mut engine = Self {
            require_gpu: false,
            preference,
            #[cfg(feature = "wgpu")]
            columns: Vec::new(),
            active: Backend::Cpu,
            last: Backend::Cpu,
            notes: Vec::new(),
            #[cfg(feature = "wgpu")]
            worker: None,
            #[cfg(feature = "wgpu")]
            auto: automatic::Selector::default(),
        };
        if preference != Backend::Cpu {
            #[cfg(feature = "wgpu")]
            if preference != Backend::Auto {
                engine.connect(preference != Backend::Wgpu);
            }
            #[cfg(not(feature = "wgpu"))]
            engine.notes.push("GPU support was not compiled in".into());
        }
        engine
    }

    #[cfg(feature = "wgpu")]
    fn connect(&mut self, try_cube: bool) {
        self.auto.started = true;
        self.worker = None;
        self.active = Backend::Cpu;
        for candidate in [Backend::CubeCl, Backend::Wgpu] {
            if candidate == Backend::CubeCl && !try_cube {
                continue;
            }
            if candidate == Backend::CubeCl && !cfg!(feature = "gpu") {
                if self.preference == Backend::CubeCl {
                    self.notes.push("CubeCL support was not compiled in".into());
                }
                continue;
            }
            match dispatch::Worker::start(candidate) {
                Ok(worker) => {
                    self.worker = Some(worker);
                    self.active = candidate;
                    return;
                }
                Err(reason) => self
                    .notes
                    .push(format!("{candidate} unavailable ({reason})")),
            }
        }
    }

    /// Advance the seven-ion model with mixed-precision field kernels.
    /// Recompute on a shortened Courant step. A failed candidate is
    /// discarded in full. Explicit CubeCl tries direct wgpu before CPU.
    /// Auto remains the output timing policy and uses CPU for physics.
    pub fn step(
        &mut self,
        model: &mut Sami3,
        drivers: Drivers,
        source: SolarEuv<'_>,
        remaining_seconds: f64,
        pool: &ThreadPool,
    ) -> Result<StepInfo> {
        self.last = Backend::Cpu;
        #[cfg(feature = "wgpu")]
        if matches!(self.preference, Backend::CubeCl | Backend::Wgpu)
            && model.configuration().active_ions == [true; 7]
            && model.configuration().velocity_smoothing_passes <= 8
        {
            while self.worker.is_some() {
                match model.step_inner(
                    drivers,
                    source,
                    remaining_seconds,
                    Courant::Recompute,
                    pool,
                    Some(self),
                ) {
                    Ok(info) => {
                        self.worker.as_mut().unwrap().accept();
                        self.last = self.active;
                        return Ok(info);
                    }
                    Err(reason) => {
                        self.notes
                            .push(format!("{} field step rejected ({reason})", self.active));
                        if self.active == Backend::CubeCl {
                            self.connect(false);
                        } else {
                            self.worker = None;
                            self.active = Backend::Cpu;
                        }
                    }
                }
            }
        }
        self.allow_cpu()?;
        model.step_with_courant(drivers, source, remaining_seconds, Courant::Recompute, pool)
    }

    /// Hardware selection after probing and any permanent fallback. Auto
    /// defers probing until a large eligible request repeats. Use
    /// [Self::last_backend] for the path taken by a specific request.
    pub fn backend(&self) -> Backend {
        self.active
    }
    pub fn preference(&self) -> Backend {
        self.preference
    }
    /// The backend that completed the last accepted step or product.
    pub fn last_backend(&self) -> Backend {
        self.last
    }
    pub fn adapter(&self) -> Option<&str> {
        #[cfg(feature = "wgpu")]
        if let Some(worker) = &self.worker {
            return Some(&worker.name);
        }
        None
    }
    /// Failures and fallback decisions, in order.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Drop model-dependent workspaces but keep the device, its compiled
    /// pipelines and readback staging warm. Does not undo a backend failure.
    pub fn release_workspace(&mut self) {
        #[cfg(feature = "wgpu")]
        {
            self.columns = Vec::new();
            if let Some(worker) = &self.worker {
                worker.clear();
            }
        }
    }

    pub fn batch<'a>(&'a mut self, model: &'a Sami3, pool: &'a ThreadPool) -> Batch<'a> {
        Batch {
            accelerator: self,
            model,
            pool,
            densities: products::Densities::default(),
            #[cfg(feature = "wgpu")]
            plasma: None,
        }
    }

    #[cfg(feature = "wgpu")]
    fn run<T>(&mut self, job: &dispatch::Job, finish: impl Fn(&[f32]) -> Option<T>) -> Option<T> {
        while let Some(worker) = &mut self.worker {
            let reason = match worker.run(job) {
                Ok(output) => {
                    if let Some(values) = finish(&output) {
                        worker.accept();
                        self.last = self.active;
                        return Some(values);
                    }
                    "invalid values or coverage in GPU output".to_owned()
                }
                Err(e) => e,
            };
            self.notes
                .push(format!("{} failed ({reason})", self.active));
            if self.active == Backend::CubeCl {
                self.connect(false);
            } else {
                self.worker = None;
                self.active = Backend::Cpu;
            }
        }
        None
    }
}

/// A read-only snapshot shared by multiple output requests.
pub struct Batch<'a> {
    accelerator: &'a mut Accelerator,
    model: &'a Sami3,
    pool: &'a ThreadPool,
    densities: products::Densities,
    #[cfg(feature = "wgpu")]
    plasma: Option<Arc<Vec<f32>>>,
}

/// Vertical content in TECU and the resolved F2 peak. Gaps stay missing.
#[derive(Clone, Debug, PartialEq)]
pub struct VerticalProducts<const N: usize> {
    pub tec: [Option<f64>; N],
    pub peak: Option<Peak>,
}

impl Batch<'_> {
    /// Status and fallback diagnostics for this snapshot.
    pub fn accelerator(&self) -> &Accelerator {
        self.accelerator
    }
    pub fn last_backend(&self) -> Backend {
        self.accelerator.last_backend()
    }

    /// Full density profiles in the plan's original order.
    pub fn profiles(&mut self, plan: &GeographicPlan) -> Result<Vec<Profile>> {
        if !plan.matches(self.model) {
            return Err(InvalidState(
                "geographic plan does not match this grid or rotation",
            ));
        }
        self.accelerator.last = Backend::Cpu;
        let cpu = |b: &mut Self| {
            plan.map_profiles(b.model, b.pool, &mut b.densities, std::convert::identity)
        };
        #[cfg(feature = "wgpu")]
        return self.output(
            automatic::Work::Profiles(plan.heights.len()),
            plan.samples.len(),
            cpu,
            |b| b.gpu_profiles(plan),
        );
        #[cfg(not(feature = "wgpu"))]
        {
            self.accelerator.allow_cpu()?;
            cpu(self)
        }
    }

    /// Gather sector densities and run three directional filters per pass.
    pub fn sector(&mut self, plan: &SectorPlan, passes: usize) -> Result<SectorGrid> {
        sector::check_smoothing(passes)?;
        if !plan.matches(self.model) {
            return Err(InvalidState(
                "sector plan does not match this grid or rotation",
            ));
        }
        self.accelerator.last = Backend::Cpu;
        let cpu = |b: &mut Self| {
            Ok(plan
                .map
                .evaluate(b.model.plasma(), passes, b.pool, &mut b.densities))
        };
        #[cfg(feature = "wgpu")]
        return self.output(
            automatic::Work::Sector(passes),
            plan.map.nodes.len(),
            cpu,
            |b| b.gpu_sector(plan, passes),
        );
        #[cfg(not(feature = "wgpu"))]
        {
            self.accelerator.allow_cpu()?;
            cpu(self)
        }
    }

    /// Read back only the requested TEC tops and F2 candidates. The semantics
    /// match [Profile::tec_at] and [Profile::f2_peak], including ties and gaps.
    pub fn products<const N: usize>(
        &mut self,
        plan: &GeographicPlan,
        tops: [usize; N],
        method: Quadrature,
        f2_range_km: (f64, f64),
    ) -> Result<Vec<VerticalProducts<N>>> {
        if !plan.matches(self.model) {
            return Err(InvalidState(
                "geographic plan does not match this grid or rotation",
            ));
        }
        self.accelerator.last = Backend::Cpu;
        let (low, high) = f2_range_km;
        let cpu = |b: &mut Self| {
            plan.map_profiles(b.model, b.pool, &mut b.densities, |p| VerticalProducts {
                tec: p.tec_at(tops, method),
                peak: p.f2_peak(low, high),
            })
        };
        #[cfg(feature = "wgpu")]
        return self.output(
            automatic::Work::Vertical(plan.heights.len(), N),
            plan.samples.len(),
            cpu,
            |b| b.gpu_products(plan, tops, method, f2_range_km),
        );
        #[cfg(not(feature = "wgpu"))]
        {
            self.accelerator.allow_cpu()?;
            cpu(self)
        }
    }
}
