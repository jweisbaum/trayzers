use super::*;

/// Wind models selected by lhwm93 / lhwm14. Calm supplies zero horizontal wind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindModel {
    Hwm93,
    Hwm14,
    Calm,
}

/// External electrostatic potential. The dynamo and corotation terms are
/// independent and may be added to any one of these choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convection {
    Weimer,
    VollandStern,
    None,
}

/// SAMI3 3.22 physical and numerical controls. The longitude count excludes
/// periodic halos. Along-field size is NZ0, before optional refinement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Configuration {
    pub along_field: usize,
    pub field_lines: usize,
    pub longitudes: usize,
    /// Even number of central intervals to subdivide (NSEG).
    pub segments: usize,
    /// Additional points per selected interval (NEXTRA).
    pub extra_points: usize,
    pub maximum_step_seconds: f64,
    pub hall: bool,
    pub dynamo: bool,
    pub corotation: bool,
    pub convection: Convection,
    pub wind: WindModel,
    /// H+, O+, NO+, O2+, He+, N2+, N+. Disabled species have zero density.
    pub active_ions: [bool; 7],
    pub minimum_altitude_km: f64,
    pub minimum_latitude_deg: f64,
    pub maximum_latitude_deg: f64,
    pub rmin: f64,
    pub gams: f64,
    pub gamp: f64,
    pub polar_average_limit_km: f64,
    pub wind_scale: f64,
    pub vertical_wind_cm_s: f64,
    pub drift_scale: f64,
    /// In neutral species order H, O, NO, O2, He, N2, N.
    pub neutral_density_scale: [f64; 7],
    pub neutral_temperature_scale: f64,
    pub density_floor_cm3: f64,
    pub drift_cutoff_km: f64,
    pub maximum_drift_cm_s: f64,
    pub electron_heating: f64,
    pub velocity_smoothing_passes: usize,
    /// Volland–Stern ramp in continuous UT hours from midnight on the start date.
    pub storm_start_hour: f64,
    pub storm_end_hour: f64,
    pub decay_seconds: f64,
    pub critical_radius_re: f64,
    pub ion_drag: f64,
    pub hardy_scale: f64,
    pub potential_interval_seconds: f64,
    pub euvac_scale: f64,
    pub maximum_temperature_k: f64,
}

impl Configuration {
    pub const REFERENCE: Self = Self {
        along_field: 304,
        field_lines: 124,
        longitudes: 96,
        segments: 2,
        extra_points: 0,
        maximum_step_seconds: 8.,
        hall: true,
        dynamo: true,
        corotation: false,
        convection: Convection::Weimer,
        wind: WindModel::Hwm93,
        active_ions: [true; 7],
        minimum_altitude_km: 85.,
        minimum_latitude_deg: 6.85,
        maximum_latitude_deg: 89.,
        rmin: 90.,
        gams: 0.1,
        gamp: 2.5,
        polar_average_limit_km: 6370.,
        wind_scale: 1.,
        vertical_wind_cm_s: 0.,
        drift_scale: 1.,
        neutral_density_scale: [1.; 7],
        neutral_temperature_scale: 1.,
        density_floor_cm3: 1e-6,
        drift_cutoff_km: 150.,
        maximum_drift_cm_s: 4e6,
        electron_heating: 6e-14,
        velocity_smoothing_passes: 1,
        storm_start_hour: 52.,
        storm_end_hour: 60.,
        decay_seconds: 1.,
        critical_radius_re: 8.,
        ion_drag: 4e3,
        hardy_scale: 1.,
        potential_interval_seconds: 60.,
        euvac_scale: 1.,
        maximum_temperature_k: 1e4,
    };
    pub const REDUCED: Self = Self {
        along_field: 64,
        field_lines: 24,
        longitudes: 72,
        ..Self::REFERENCE
    };

    /// Select the inclusive, one-based NION1..NION2 range of the Fortran input.
    pub fn set_ion_range(&mut self, first: usize, last: usize) -> Result<()> {
        if first == 0 || first > last || last > 7 {
            return Err(InvalidState("invalid SAMI3 ion range"));
        }
        self.active_ions = std::array::from_fn(|i| (first..=last).contains(&(i + 1)));
        Ok(())
    }
    pub fn points_per_line(self) -> usize {
        self.along_field
            .saturating_add(self.segments.saturating_mul(self.extra_points))
    }
    pub fn requires_solar_wind(self) -> bool {
        self.convection == Convection::Weimer
    }
    pub fn validate(&self) -> Result<()> {
        if !(32..=304).contains(&self.along_field)
            || !self.along_field.is_multiple_of(2)
            || !(16..=124).contains(&self.field_lines)
            || !(64..=96).contains(&self.longitudes)
            || !(2..=self.along_field).contains(&self.segments)
            || !self.segments.is_multiple_of(2)
            || self.points_per_line() > 1024
            || !(0.01..=30.).contains(&self.maximum_step_seconds)
            || self.velocity_smoothing_passes > 100
            || !self.active_ions.contains(&true)
        {
            return Err(InvalidState(
                "invalid SAMI3 dimensions, ion selection or time controls",
            ));
        }
        // The innermost shell must rise above the lower boundary. Otherwise
        // the original field-line root search has no solution.
        if !(57. ..=500.).contains(&self.minimum_altitude_km)
            || !(0. ..89.9).contains(&self.maximum_latitude_deg)
            || !(0. ..self.maximum_latitude_deg).contains(&self.minimum_latitude_deg)
            || RE * self.minimum_latitude_deg.to_radians().tan().powi(2) <= self.minimum_altitude_km
            || !(0.01..=1.).contains(&self.gams)
            || !(0.01..=10.).contains(&self.gamp)
            || !(1. ..=1e6).contains(&self.rmin)
        {
            return Err(InvalidState("invalid SAMI3 field-line geometry"));
        }
        if [
            self.polar_average_limit_km,
            self.drift_cutoff_km,
            self.hardy_scale,
            self.euvac_scale,
            self.electron_heating,
            self.ion_drag,
            self.maximum_drift_cm_s,
        ]
        .iter()
        .chain(&self.neutral_density_scale)
        .any(|x| !x.is_finite() || *x < 0.)
            || [
                self.decay_seconds,
                self.critical_radius_re,
                self.neutral_temperature_scale,
                self.density_floor_cm3,
            ]
            .iter()
            .any(|x| !x.is_finite() || *x <= 0.)
            || [
                self.wind_scale,
                self.vertical_wind_cm_s,
                self.drift_scale,
                self.storm_start_hour,
                self.storm_end_hour,
            ]
            .iter()
            .any(|x| !x.is_finite())
            || self.storm_end_hour <= self.storm_start_hour
            || !(0.01..=86400.).contains(&self.potential_interval_seconds)
            || !(200. ..=1e7).contains(&self.maximum_temperature_k)
        {
            return Err(InvalidState(
                "invalid SAMI3 forcing, scaling or solver parameters",
            ));
        }
        Ok(())
    }
    pub(super) fn plane(self) -> usize {
        self.points_per_line() * self.field_lines
    }
    pub(super) fn len(self) -> usize {
        self.plane() * self.longitudes
    }
}
