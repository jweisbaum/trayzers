//! The coupled, periodic SAMI3 model.
#[rustfmt::skip]
mod mesh;
#[rustfmt::skip]
mod magnetic;
#[rustfmt::skip]
mod column;
pub mod acceleration;
mod diagnostics;
pub use diagnostics::{
    CellDiagnostics, Conductance, Conductivity, CourantLimiter, Current, Diagnostics,
    LineDiagnostics, Motion,
};
mod field;
mod grid;
mod hardy;
mod history;
mod hwm14;
mod msis;
mod namelist;
pub mod omni;
mod physics;
mod sweeps;
pub use namelist::Namelist;
mod potential;
mod products;
pub use products::{GeographicGrid, GeographicPlan, Peak, Profile, Quadrature};
mod restart;
pub use restart::RestartCache;
mod sample;
mod sector;
pub use sector::{SectorGrid, SectorPlan, SectorPoint};
#[cfg(test)]
mod line_reference;
#[cfg(test)]
mod tests;
mod transport;
mod weimer;

use crate::{
    chemistry::InvalidState,
    igrf14::ModelTime,
    inputs::{Drivers, Epoch, Position},
    neutral::Neutral,
};
pub use crate::{sami2::InitialPlasma, sami3_photo::SolarEuv};
use grid::Grid;
pub use history::{History, Window};
use rayon::{prelude::*, ThreadPool};
pub use sample::{Interpolation, Sampler};
use std::sync::Arc;
const RE: f64 = 6371.2;
#[allow(clippy::approx_constant)] // parameter_mod.f90 uses this exact value.
const PIE: f64 = 3.1415927;

type Result<T> = std::result::Result<T, InvalidState>;

mod config;
pub use config::{Configuration, Convection, WindModel};

/// When to enforce a newly computed Courant limit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Courant {
    /// Re-solve the field equations at a shortened step before advancing.
    #[default]
    Recompute,
    /// Apply the limit to the following step as in the SAMI3 3.22 driver.
    /// A sudden change in velocity may exceed the limit for one step.
    NextStep,
}

/// Accepted timestep and work performed. The Courant limit includes the
/// factor of 1.5 in the reference routine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepInfo {
    pub seconds: f64,
    pub courant_seconds: f64,
    pub field_solves: u8,
    pub updated_potential: bool,
    pub updated_atmosphere: bool,
}

// The UTC clock and ages are accumulated from different origins. Snap near
// coincidences to the external event to avoid a spurious implicit solve and
// velocity smoothing at a timestep of only a few ulps.
const CLOCK_TOLERANCE: f64 = 1e-9;
fn bounded_step(proposed: f64, external: f64, internal: f64) -> f64 {
    let hard = if external - proposed <= CLOCK_TOLERANCE {
        external
    } else {
        proposed
    };
    if hard - internal <= CLOCK_TOLERANCE {
        hard
    } else {
        internal
    }
}

impl Courant {
    fn proposal(self, previous: f64, bound: f64, maximum: f64) -> f64 {
        // In the source COURANT leaves dt unchanged in the 0..20% growth
        // band. Preserve the nominal step across output/event clipping.
        let next = if self == Self::NextStep && bound > previous && bound <= previous * 1.2 {
            previous
        } else {
            bound.min(previous * 1.2)
        };
        next.min(maximum)
    }
}

/// A supplied IRI evaluation tagged with the UTC epoch it represents.
#[derive(Clone, Copy, Debug)]
pub struct IriSample {
    pub epoch: Epoch,
    pub plasma: InitialPlasma,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Plasma {
    pub ions_cm3: [f64; 7],
    pub ion_temperature_k: [f64; 7],
    pub electron_temperature_k: f64,
    pub parallel_velocity_cm_s: [f64; 7],
}
impl Plasma {
    fn valid(&self, c: &Configuration) -> bool {
        self.ions_cm3
            .iter()
            .zip(c.active_ions)
            .enumerate()
            .all(|(i, (&x, on))| {
                if on {
                    x.is_finite() && x > 0.
                } else {
                    x == 0. && self.parallel_velocity_cm_s[i] == 0.
                }
            })
            && self
                .ion_temperature_k
                .iter()
                .chain([&self.electron_temperature_k])
                .all(|x| x.is_finite() && *x > 0.)
            && self.parallel_velocity_cm_s.iter().all(|x| x.is_finite())
    }
}
#[derive(Clone, Copy, Default, Debug)]
struct Drift {
    p: f64,
    s: f64,
    h: f64,
    outer: f64,
}

// Reuse the two large staging buffers, keeping the incoming plasma intact
// until a whole step succeeds. Scratch storage never enters a checkpoint.
#[derive(Default)]
struct Scratch {
    field: Vec<Plasma>,
    transported: Vec<Plasma>,
}
impl Clone for Scratch {
    fn clone(&self) -> Self {
        Self::default()
    }
}
/// State at a timestep boundary. Clone for an independent in-memory restart.
/// Geometry and immutable background samples are shared across snapshots.
#[derive(Clone)]
pub struct Sami3 {
    grid: Arc<Grid>,
    epoch: Epoch,
    days_elapsed: u32,
    rotated: Vec<Position>,
    plasma: Vec<Plasma>,
    scratch: Scratch,
    drift: Arc<Vec<Drift>>,
    drift_limit: f64,
    pole: Vec<Plasma>,
    phi: Vec<f64>,
    dynamo: Vec<f64>,
    before: Arc<Vec<Neutral>>,
    after: Arc<Vec<Neutral>>,
    precipitation: Arc<Vec<f64>>,
    background_age: f64,
    potential_age: f64,
    drivers: Drivers,
    next_step: f64,
}
impl Sami3 {
    /// Initialize from a caller-supplied plasma at each geographic cell.
    pub fn new<F>(
        c: Configuration,
        epoch: Epoch,
        drivers: Drivers,
        pool: &ThreadPool,
        initial: F,
    ) -> Result<Self>
    where
        F: Fn(Position) -> Result<InitialPlasma> + Sync,
    {
        Self::initialize(c, epoch, drivers, pool, |p, _| initial(p))
    }

    /// Initialize from a timestamped IRI provider. The callback must
    /// report missing coverage and return the actual evaluation epoch.
    pub fn from_iri<F>(
        c: Configuration,
        epoch: Epoch,
        drivers: Drivers,
        pool: &ThreadPool,
        iri: F,
    ) -> Result<Self>
    where
        F: Fn(Epoch, Position) -> Result<IriSample> + Sync,
    {
        Self::new(c, epoch, drivers, pool, |position| {
            let sample = iri(epoch, position)?;
            if sample.epoch != epoch {
                return Err(InvalidState(
                    "IRI plasma epoch does not match SAMI3 initialization",
                ));
            }
            Ok(sample.plasma)
        })
    }

    /// Original deni-init.inp profile, with temperatures set by the atmosphere.
    pub fn from_reference(
        c: Configuration,
        epoch: Epoch,
        drivers: Drivers,
        pool: &ThreadPool,
    ) -> Result<Self> {
        Self::from_reference_with_density(c, epoch, drivers, pool, |_, n| n)
    }

    /// Keep the reference ion fractions and atmosphere temperatures while
    /// supplying a geographic initial electron density. Both the reference
    /// total passed to the callback and its return value are in cm⁻³.
    pub fn from_reference_with_density(
        c: Configuration,
        epoch: Epoch,
        drivers: Drivers,
        pool: &ThreadPool,
        density: impl Fn(Position, f64) -> f64 + Sync,
    ) -> Result<Self> {
        let rows: Vec<[f64; 8]> = include_str!("../../reference/sami3-3.22/deni-init.inp")
            .lines()
            .take(29)
            .map(|s| {
                s.split_whitespace()
                    .map(|x| x.parse().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap()
            })
            .collect();
        Self::initialize(c, epoch, drivers, pool, |p, tn| {
            let h = p.altitude_km;
            let j = rows.partition_point(|r| r[0] <= h).clamp(1, 28);
            let (a, b) = (rows[j - 1], rows[j]);
            let mut ions_cm3 = [1, 4, 6, 7, 2, 5, 3].map(|s| {
                if h > rows[28][0] {
                    if s == 1 {
                        (rows[28][1] * rows[28][0] / h).max(c.density_floor_cm3)
                    } else {
                        c.density_floor_cm3
                    }
                } else {
                    (3. * (a[s] + (h - a[0]) * ((b[s] - a[s]) / (b[0] - a[0]))))
                        .max(c.density_floor_cm3)
                }
            });
            ions_cm3[4] = 0.1 * ions_cm3[0];
            let total = ions_cm3.iter().sum::<f64>();
            let scale = density(p, total) / total;
            for ion in &mut ions_cm3 {
                *ion *= scale;
            }
            Ok(InitialPlasma {
                ions_cm3,
                ion_temperature_k: [tn; 7],
                electron_temperature_k: tn,
            })
        })
    }
    fn initialize<F>(
        c: Configuration,
        epoch: Epoch,
        drivers: Drivers,
        pool: &ThreadPool,
        initial: F,
    ) -> Result<Self>
    where
        F: Fn(Position, f64) -> Result<InitialPlasma> + Sync,
    {
        let time = ModelTime::utc(epoch)?;
        drivers.validate(c.requires_solar_wind())?;
        let grid = Arc::new(Grid::new(c, time, pool)?);
        let rotated = grid.rotated_positions(epoch);
        let locations = if c.corotation {
            &rotated
        } else {
            &grid.positions
        };
        let before = Arc::new(grid.neutrals(pool, epoch, drivers)?);
        let plasma = pool.install(|| {
            locations
                .par_iter()
                .zip(before.par_iter())
                .map(|(&p, n)| {
                    let init = initial(p, n.temperature_k)?;
                    init.validate()?;
                    Ok(Plasma {
                        ions_cm3: std::array::from_fn(|i| {
                            if c.active_ions[i] {
                                init.ions_cm3[i].max(c.density_floor_cm3)
                            } else {
                                0.
                            }
                        }),
                        ion_temperature_k: init.ion_temperature_k,
                        electron_temperature_k: init.electron_temperature_k,
                        parallel_velocity_cm_s: [0.; 7],
                    })
                })
                .collect::<Result<Vec<_>>>()
        })?;
        let after = Arc::new(grid.neutrals(pool, epoch.advance(900.)?, drivers)?);
        let pole = pole_mean(&grid, &plasma, true);
        Ok(Self {
            grid,
            epoch,
            days_elapsed: 0,
            rotated,
            plasma,
            scratch: Scratch::default(),
            drift: Arc::new(vec![Drift::default(); c.len()]),
            drift_limit: 1e6, // the empty potential forces a refresh before use
            pole,
            phi: Vec::new(),
            dynamo: Vec::new(),
            before,
            after,
            precipitation: Arc::new(vec![0.; c.len()]),
            background_age: 0.,
            potential_age: 0.,
            drivers,
            next_step: c.maximum_step_seconds,
        })
    }
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }
    /// Decimal UTC year used for the fixed IGRF-14 grid and its Apex mapping.
    pub fn magnetic_epoch(&self) -> f64 {
        self.grid.magnetic_epoch
    }
    pub fn configuration(&self) -> Configuration {
        self.grid.config
    }
    /// Along-field index varies fastest, followed by field line, then longitude.
    pub fn positions(&self) -> &[Position] {
        if self.grid.config.corotation {
            &self.rotated
        } else {
            &self.grid.positions
        }
    }
    pub fn plasma(&self) -> &[Plasma] {
        &self.plasma
    }
    pub fn electron_density_cm3(&self) -> Vec<f64> {
        self.plasma
            .iter()
            .map(|p| p.ions_cm3.iter().sum())
            .collect()
    }
    /// Seconds since the last applied potential solve. Empty at initialization.
    pub fn potential_age_seconds(&self) -> Option<f64> {
        (!self.phi.is_empty()).then_some(self.potential_age)
    }
    /// Statvolts, longitude fastest. Empty before the first step.
    pub fn potential(&self) -> &[f64] {
        &self.phi
    }
}

fn pole_mean(g: &Grid, plasma: &[Plasma], initial: bool) -> Vec<Plasma> {
    let c = g.config;
    let mut out = vec![Plasma::default(); c.points_per_line()];
    for col in plasma.chunks_exact(c.plane()) {
        for (i, v) in out.iter_mut().enumerate() {
            let q = (c.field_lines - 1) * c.points_per_line() + i;
            if !initial && g.mesh.at(mesh::ALTS, q) >= c.polar_average_limit_km {
                continue;
            }
            let p = &col[q];
            for s in 0..7 {
                v.ions_cm3[s] += p.ions_cm3[s] / c.longitudes as f64;
                v.ion_temperature_k[s] += p.ion_temperature_k[s] / c.longitudes as f64;
            }
            v.electron_temperature_k += p.electron_temperature_k / c.longitudes as f64;
        }
    }
    out
}

impl Sami3 {
    /// Advance toward the next driver or output boundary. Inputs apply to
    /// the current epoch. Return the duration actually integrated, in seconds.
    /// Failed steps leave the previous solution available for retry.
    pub fn step(
        &mut self,
        drivers: Drivers,
        source: SolarEuv<'_>,
        remaining_seconds: f64,
        pool: &ThreadPool,
    ) -> Result<f64> {
        Ok(self
            .step_with_courant(drivers, source, remaining_seconds, Courant::Recompute, pool)?
            .seconds)
    }

    /// Advance using an explicit Courant policy and report the accepted
    /// integration time and work. Supply the same policy after a restart.
    /// Event boundaries and the simulation clock apply to both policies.
    pub fn step_with_courant(
        &mut self,
        drivers: Drivers,
        source: SolarEuv<'_>,
        remaining_seconds: f64,
        control: Courant,
        pool: &ThreadPool,
    ) -> Result<StepInfo> {
        self.step_inner(drivers, source, remaining_seconds, control, pool, None)
    }

    // All fallible calculations precede the state swap. A device failure
    // leaves only scratch data, so the original timestep can be replayed.
    fn step_inner(
        &mut self,
        drivers: Drivers,
        source: SolarEuv<'_>,
        remaining_seconds: f64,
        control: Courant,
        pool: &ThreadPool,
        mut accelerator: Option<&mut acceleration::Accelerator>,
    ) -> Result<StepInfo> {
        let c = self.grid.config;
        drivers.validate(c.requires_solar_wind())?;
        if let SolarEuv::Fism(s) = source {
            crate::fism::Spectrum::new(s)?;
        }
        if !remaining_seconds.is_finite() || remaining_seconds <= 0. {
            return Err(InvalidState("invalid SAMI3 step boundary"));
        }
        let t = self.epoch;
        let new_atmosphere = drivers.ap_daily != self.drivers.ap_daily
            || drivers.f107_mean != self.drivers.f107_mean
            || drivers.f107_previous_day != self.drivers.f107_previous_day;
        let refresh = self.background_age >= 900. - CLOCK_TOLERANCE
            || new_atmosphere
            || t.utc_seconds == 0. && self.background_age > 0.;
        let age = if refresh { 0. } else { self.background_age };
        let solve = self.phi.is_empty()
            || self.potential_age >= c.potential_interval_seconds - CLOCK_TOLERANCE
            || c.requires_solar_wind()
                && (t.utc_seconds % 900. == 0. || self.drivers.solar_wind != drivers.solar_wind);
        let pa = if solve { 0. } else { self.potential_age };
        let utc_limit = if c.requires_solar_wind() {
            900. - t.utc_seconds % 900.
        } else {
            86400. - t.utc_seconds
        };
        let external = remaining_seconds.min(utc_limit);
        let internal = (900. - age).min(c.potential_interval_seconds - pa);
        let mut dt = bounded_step(self.next_step, external, internal);
        if t.utc_seconds + dt == t.utc_seconds {
            return Err(InvalidState("SAMI3 step below UTC precision"));
        }
        let (before, after) = if refresh {
            let a = if self.background_age >= 900. - CLOCK_TOLERANCE && !new_atmosphere {
                self.after.clone()
            } else {
                Arc::new(self.grid.neutrals(pool, t, drivers)?)
            };
            (
                a,
                Arc::new(self.grid.neutrals(pool, t.advance(900.)?, drivers)?),
            )
        } else {
            (self.before.clone(), self.after.clone())
        };
        let precip = if c.hardy_scale > 0. && (refresh || drivers.kp != self.drivers.kp) {
            Arc::new(hardy::production(&self.grid, t, drivers.kp, pool)?)
        } else {
            self.precipitation.clone()
        };
        let mut pass = field::Step {
            grid: &self.grid,
            epoch: t,
            dt,
            drivers,
            source,
            drift: &self.drift,
            before: &before,
            after: &after,
            fraction: age / 900.,
            precipitation: &precip,
        };
        let mode = if control == Courant::Recompute {
            field::RateMode::Record
        } else {
            field::RateMode::Direct
        };
        let (integrals, parallel) = pass.solve(
            pool,
            &self.plasma,
            &mut self.scratch,
            solve,
            mode,
            accelerator.as_deref_mut(),
        )?;
        let update = if solve {
            let dyn_phi = potential::dynamo(&self.grid, &integrals, &self.dynamo)?;
            let phi = potential::combined(&self.grid, t, drivers, &dyn_phi, self.days_elapsed)?;
            let (v, limit) = transport::velocities(&self.grid, &phi, pool)?;
            Some((dyn_phi, phi, Arc::new(v), limit))
        } else {
            None
        };
        let (drift, drift_limit) = match &update {
            Some((_, _, v, limit)) => (v, *limit),
            None => (&self.drift, self.drift_limit),
        };
        // Conductances depend on the incoming plasma. A new potential can
        // shorten this step. Recompute the implicit field solve at that dt.
        let mut bound = transport::bound(parallel.min(drift_limit))?;
        let mut field_solves = 1;
        if control == Courant::Recompute {
            while dt - bound > CLOCK_TOLERANCE {
                if field_solves == 9 {
                    return Err(InvalidState("SAMI3 timestep did not converge"));
                }
                dt = bound;
                pass.dt = dt;
                let (_, parallel) = pass.solve(
                    pool,
                    &self.plasma,
                    &mut self.scratch,
                    false,
                    field::RateMode::Reuse,
                    accelerator.as_deref_mut(),
                )?;
                field_solves += 1;
                bound = transport::bound(parallel.min(drift_limit))?;
            }
        }
        let Scratch { field, transported } = &mut self.scratch;
        transport::advect(&self.grid, pool, field, drift, &self.pole, dt, transported)?;
        let end = t.advance(dt)?;
        ModelTime::utc(end)?;
        self.pole = pole_mean(&self.grid, transported, false);
        std::mem::swap(&mut self.plasma, transported);
        self.before = before;
        self.after = after;
        self.precipitation = precip;
        self.background_age = (age + dt).min(900.);
        self.potential_age = (pa + dt).min(c.potential_interval_seconds);
        if let Some((dynamo, phi, drift, limit)) = update {
            self.dynamo = dynamo;
            self.phi = phi;
            self.drift = drift;
            self.drift_limit = limit;
        }
        self.drivers = drivers;
        if end.day != t.day {
            self.days_elapsed += 1;
        }
        if c.corotation {
            self.rotated = self.grid.rotated_positions(end);
        }
        self.epoch = end;
        self.next_step = control.proposal(self.next_step, bound, c.maximum_step_seconds);
        Ok(StepInfo {
            seconds: dt,
            courant_seconds: bound,
            field_solves,
            updated_potential: solve,
            updated_atmosphere: refresh,
        })
    }
}
