//! Native NRLMSISE-00 + HWM93 neutral background, with SAMI's NO closure.
//! Densities are cm^-3; winds are cm/s; temperatures are kelvin.
use crate::{
    chemistry::{InvalidState, NO, O, O2},
    hwm93::Hwm93,
    inputs::{Drivers, Epoch, Position},
};
use nrlmsise00::{Input, MagneticActivity, Model, Switches, Units};
use rayon::prelude::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neutral {
    pub density_cm3: [f64; 7],
    pub temperature_k: f64,
    pub north_cm_s: f64,
    pub east_cm_s: f64,
}
pub struct NeutralModel {
    atmosphere: Model,
    winds: Hwm93,
}
impl Default for NeutralModel {
    fn default() -> Self {
        Self::new()
    }
}
impl NeutralModel {
    pub fn new() -> Self {
        Self {
            atmosphere: Model::with_switches(Switches {
                units: Units::Native,
                ..Switches::default()
            }),
            winds: Hwm93::new(),
        }
    }
    pub fn evaluate(
        &mut self,
        epoch: Epoch,
        drivers: Drivers,
        position: Position,
    ) -> Result<Neutral, InvalidState> {
        epoch.validate()?;
        drivers.validate(false)?;
        position.validate()?;
        let lon = (position.longitude_deg + 180.).rem_euclid(360.) - 180.;
        let input = Input::consistent(
            epoch.day as i32,
            epoch.utc_seconds,
            position.altitude_km,
            position.latitude_deg,
            lon,
            drivers.f107_mean,
            drivers.f107_previous_day,
            MagneticActivity::Daily {
                ap: drivers.ap_daily,
            },
        );
        let a = self.atmosphere.gtd7(&input);
        let mut n = [
            a.hydrogen,
            a.atomic_oxygen,
            0.,
            a.molecular_oxygen + 1e-30,
            a.helium,
            a.molecular_nitrogen + 1e-30,
            a.atomic_nitrogen,
        ];
        n[NO] = 0.4 * (-3700. / a.temperature).exp() * n[O2] + 5e-7 * n[O];
        let wind = self.winds.evaluate(
            epoch.year,
            epoch.day,
            epoch.utc_seconds,
            position.altitude_km,
            position.latitude_deg,
            lon,
            drivers.f107_mean,
            drivers.f107_previous_day,
            drivers.ap_daily,
        );
        if !n.iter().all(|v| v.is_finite() && *v >= 0.)
            || !a.temperature.is_finite()
            || a.temperature <= 0.
            || !wind.iter().all(|v| v.is_finite())
        {
            return Err(InvalidState(
                "non-finite or nonphysical neutral model output",
            ));
        }
        Ok(Neutral {
            density_cm3: n,
            temperature_k: a.temperature,
            north_cm_s: 100. * wind[0],
            east_cm_s: 100. * wind[1],
        })
    }
}
/// Each Rayon worker job owns its HWM saved state. Results retain input order.
/// The caller owns the thread pool and controls its CPU budget.
pub fn evaluate_parallel(
    pool: &rayon::ThreadPool,
    epoch: Epoch,
    drivers: Drivers,
    points: &[Position],
) -> Result<Vec<Neutral>, InvalidState> {
    epoch.validate()?;
    drivers.validate(false)?;
    // Fail before allocating worker states when any coordinate is invalid.
    for point in points {
        point.validate()?;
    }
    pool.install(|| {
        points
            .par_iter()
            .map_init(NeutralModel::new, |model, &p| {
                model.evaluate(epoch, drivers, p)
            })
            .collect()
    })
}
