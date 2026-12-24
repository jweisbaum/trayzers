//! Reduced-resolution SAMI2 meridian: 101 points by 16 field lines.
//! Independent SAMI2 planes are not a substitute for coupled SAMI3.
use crate::{
    chemistry::InvalidState,
    inputs::{Drivers, Epoch, Position},
    neutral,
    photo_kernel::EUVAC,
    sami2_kernel as k,
};
use rayon::prelude::*;
#[allow(clippy::approx_constant)] // Preserve the reference terminator.
const REFERENCE_PI: f64 = 3.1415927;
const CELLS: usize = k::NZ * k::NF;
#[derive(Clone, Copy, Debug)]
pub struct Configuration {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub apex_min_km: f64,
    pub apex_max_km: f64,
    pub maximum_step_seconds: f64,
}
impl Configuration {
    fn validate(&self) -> Result<(), InvalidState> {
        if ![
            self.latitude_deg,
            self.longitude_deg,
            self.apex_min_km,
            self.apex_max_km,
            self.maximum_step_seconds,
        ]
        .iter()
        .all(|x| x.is_finite())
            || self.latitude_deg.abs() > 60.
            || self.apex_min_km < 100.
            || self.apex_min_km >= self.apex_max_km
            || self.apex_max_km > 20000.
            || !(0.01..=30.).contains(&self.maximum_step_seconds)
        {
            return Err(InvalidState(
                "invalid SAMI2 grid or time-step configuration",
            ));
        }
        Ok(())
    }
}
/// Caller-provided IRI plasma in reference species order. Velocities initialize
/// to zero, as in SAMI2. Densities are cm^-3 and temperatures kelvin.
#[derive(Clone, Copy, Debug)]
pub struct InitialPlasma {
    pub ions_cm3: [f64; 7],
    pub ion_temperature_k: [f64; 7],
    pub electron_temperature_k: f64,
}
impl InitialPlasma {
    pub(crate) fn validate(&self) -> Result<(), InvalidState> {
        if self.ions_cm3.iter().any(|v| !v.is_finite() || *v < 0.)
            || self
                .ion_temperature_k
                .iter()
                .chain(std::iter::once(&self.electron_temperature_k))
                .any(|v| !v.is_finite() || *v <= 0. || *v > 10000.)
        {
            return Err(InvalidState("invalid IRI initial plasma"));
        }
        Ok(())
    }
}
pub struct Sami2 {
    kernel: k::Sami2Kernel,
    points: Vec<Position>,
    epoch: Epoch,
    elapsed_seconds: f64,
    last_neutral_seconds: f64,
    valid: bool,
}
impl Sami2 {
    pub fn new<F>(
        config: Configuration,
        epoch: Epoch,
        drivers: Drivers,
        pool: &rayon::ThreadPool,
        initial: F,
    ) -> Result<Self, InvalidState>
    where
        F: Fn(Position) -> Result<InitialPlasma, InvalidState> + Sync,
    {
        config.validate()?;
        epoch.validate()?;
        drivers.validate(false)?;
        let mut kernel = k::Sami2Kernel::new();
        for (key, v) in [
            (k::GLAT_IN, config.latitude_deg),
            (k::GLON_IN, config.longitude_deg.rem_euclid(360.)),
            (k::GRAD_IN, 300.),
            (k::RMIN, config.apex_min_km),
            (k::RMAX, config.apex_max_km),
            (k::ALTMIN, 85.),
            (k::GAMS, 3.),
            (k::GAMP, 3.),
            (k::DT0, config.maximum_step_seconds),
            (k::DT, config.maximum_step_seconds.min(0.5)),
            (k::DENMIN, 1e-6),
            (k::CQE, 6e-14),
            (k::TVN0, 1.),
            (k::TVEXB0, 1.),
            (k::ALT_CRIT, 150.),
            (k::FEJER, 1.),
        ] {
            kernel.m[key] = v;
        }
        kernel.grid();
        let points: Vec<_> = (0..CELLS)
            .map(|i| Position {
                latitude_deg: kernel.m[k::GLATS + i],
                longitude_deg: kernel.m[k::GLONS + i],
                altitude_km: kernel.m[k::ALTS + i].max(85.),
            })
            .collect();
        for point in &points {
            point.validate()?;
        }
        let plasma: Vec<InitialPlasma> = pool.install(|| {
            points
                .par_iter()
                .map(|&point| {
                    let p = initial(point)?;
                    p.validate()?;
                    Ok(p)
                })
                .collect::<Result<_, InvalidState>>()
        })?;
        for (i, p) in plasma.iter().enumerate() {
            kernel.m[k::TE + i] = p.electron_temperature_k;
            kernel.m[k::COSCHICRIT + i] =
                (REFERENCE_PI - (1. / (1. + kernel.m[k::ALTS + i] / 6370.)).asin()).cos();
            for s in 0..7 {
                kernel.m[k::DENI + i + CELLS * s] = p.ions_cm3[s].max(1e-6);
                kernel.m[k::TI + i + CELLS * s] = p.ion_temperature_k[s];
            }
        }
        let b = k::SCRATCH;
        for field in 0..k::NF {
            kernel.m[b + 1] = (field + 1) as f64;
            kernel.m[b] = 1.;
            kernel.sf1026(k::FLUXNT, b, b + 1);
            kernel.m[b] = 2.;
            kernel.sf584(k::FLUXNT + CELLS * 91, b, b + 1);
            kernel.m[b] = 3.;
            kernel.sf304(k::FLUXNT + 2 * CELLS * 91, b, b + 1);
            kernel.m[b] = 4.;
            kernel.sf1216(k::FLUXNT + 3 * CELLS * 91, b, b + 1);
        }
        let mut model = Self {
            kernel,
            points,
            epoch,
            elapsed_seconds: 0.,
            last_neutral_seconds: 0.,
            valid: true,
        };
        model.refresh_neutrals(pool, epoch, drivers)?;
        model.set_drivers(epoch, drivers);
        Ok(model)
    }
    fn set_drivers(&mut self, epoch: Epoch, drivers: Drivers) {
        self.kernel.m[k::DAY] = epoch.day as f64;
        self.kernel.m[k::F10P7] = drivers.f107_previous_day;
        let p = 0.5 * (drivers.f107_previous_day + drivers.f107_mean);
        for (i, row) in EUVAC.iter().enumerate() {
            self.kernel.m[k::FLUX + i] = row[0] * (1. + row[1] * (p - 80.)).max(0.8) * 1e9;
        }
    }
    fn refresh_neutrals(
        &mut self,
        pool: &rayon::ThreadPool,
        epoch: Epoch,
        drivers: Drivers,
    ) -> Result<(), InvalidState> {
        let background = neutral::evaluate_parallel(pool, epoch, drivers, &self.points)?;
        for (i, n) in background.iter().enumerate() {
            self.kernel.m[k::TN + i] = n.temperature_k;
            self.kernel.m[k::U + i] = n.east_cm_s;
            self.kernel.m[k::V + i] = n.north_cm_s;
            for s in 0..7 {
                self.kernel.m[k::DENN + i + CELLS * s] = n.density_cm3[s];
            }
        }
        self.last_neutral_seconds = self.elapsed_seconds;
        Ok(())
    }
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }
    pub fn elapsed_seconds(&self) -> f64 {
        self.elapsed_seconds
    }
    pub fn positions(&self) -> &[Position] {
        &self.points
    }
    pub fn electron_density_cm3(&self) -> Result<Vec<f64>, InvalidState> {
        if !self.valid {
            return Err(InvalidState("model is invalid after a failed step"));
        }
        Ok((0..CELLS)
            .map(|i| (0..7).map(|s| self.kernel.m[k::DENI + i + s * CELLS]).sum())
            .collect())
    }
    /// Drivers must correspond to the current epoch. No history is invented.
    /// Remaining seconds caps the step at an output or driver boundary.
    pub fn step(
        &mut self,
        pool: &rayon::ThreadPool,
        drivers: Drivers,
        remaining_seconds: f64,
    ) -> Result<f64, InvalidState> {
        if !self.valid {
            return Err(InvalidState("model is invalid after a failed step"));
        }
        drivers.validate(false)?;
        if !remaining_seconds.is_finite() || remaining_seconds <= 0. {
            return Err(InvalidState("invalid remaining integration interval"));
        }
        if self.elapsed_seconds - self.last_neutral_seconds >= 900. {
            self.refresh_neutrals(pool, self.epoch, drivers)?;
        }
        self.set_drivers(self.epoch, drivers);
        let dt = self.kernel.m[k::DT]
            .min(remaining_seconds)
            .min(900. - (self.elapsed_seconds - self.last_neutral_seconds));
        if !dt.is_finite() || dt <= 0. {
            return Err(InvalidState("invalid integration time step"));
        }
        self.kernel.m[k::DT] = dt;
        self.valid = false;
        let b = k::SCRATCH;
        self.kernel.m[b + 2] = self.epoch.utc_seconds / 3600.;
        for field in (0..k::NF).rev() {
            self.kernel.m[b + 1] = (field + 1) as f64;
            self.kernel.zenith(b + 2, b + 1);
            self.kernel.transprt(b + 1);
        }
        self.kernel.exb(b + 2);
        for (base, len, positive) in [
            (k::DENI, k::DENI_LEN, true),
            (k::TI, k::TI_LEN, true),
            (k::TE, k::TE_LEN, true),
            (k::VSI, k::VSI_LEN, false),
        ] {
            if self.kernel.m[base..base + len]
                .iter()
                .any(|v| !v.is_finite() || (positive && *v <= 0.))
            {
                return Err(InvalidState("nonphysical state after SAMI2 step"));
            }
        }
        self.epoch = self.epoch.advance(dt)?;
        self.elapsed_seconds += dt;
        let m = &self.kernel.m;
        let mut limit = 1e6_f64;
        for s in 0..7 {
            for i in 0..CELLS {
                limit = limit.min(m[k::DELS + i] / m[k::VSI + i + CELLS * s].abs().max(1.));
            }
        }
        for j in 0..k::NF {
            for i in 0..k::NZ {
                let ij = i + k::NZ * j;
                let staggered = i + (k::NZ + 1) * j;
                limit = limit.min(m[k::XDELS + ij] / m[k::VEXBS + staggered].abs().max(1.));
                limit = limit.min(m[k::XDELP + staggered] / m[k::VEXBP + ij].abs().max(1.));
            }
        }
        if !limit.is_finite() || limit <= 0.01 || limit >= 5e4 {
            return Err(InvalidState("SAMI2 CFL limit outside reference bounds"));
        }
        let local = (self.epoch.utc_seconds / 3600. + m[k::GLON_IN] / 15.).rem_euclid(24.);
        let maximum = m[k::DT0]
            * if local > 18. || (local > 0. && local <= 6.) {
                0.4
            } else {
                1.
            };
        self.kernel.m[k::DT] = (0.3 * limit).min(maximum);
        self.valid = true;
        Ok(dt)
    }
}
