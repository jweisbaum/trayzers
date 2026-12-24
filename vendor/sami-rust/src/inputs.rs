//! Explicit environmental inputs. Missing or non-finite drivers are errors.
use crate::chemistry::InvalidState;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Epoch {
    pub year: i32,
    pub day: u32,
    pub utc_seconds: f64,
}
impl Epoch {
    /// Midnight UTC on a Gregorian calendar date.
    pub fn from_calendar(year: i32, month: u32, day: u32) -> Result<Self, InvalidState> {
        let mut t = Self {
            year,
            day,
            utc_seconds: 0.,
        };
        let months = [
            31,
            28 + u32::from(t.days_in_year() == 366),
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        if !(1..=12).contains(&month) || day == 0 || day > months[(month - 1) as usize] {
            return Err(InvalidState("invalid UTC calendar date"));
        }
        t.day += months[..(month - 1) as usize].iter().sum::<u32>();
        t.validate()?;
        Ok(t)
    }

    pub(crate) fn days_in_year(self) -> u32 {
        if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) {
            366
        } else {
            365
        }
    }
    pub fn validate(&self) -> Result<(), InvalidState> {
        if !(1..=9999).contains(&self.year)
            || self.day == 0
            || self.day > self.days_in_year()
            || !self.utc_seconds.is_finite()
            || !(0.0..86400.0).contains(&self.utc_seconds)
        {
            return Err(InvalidState("invalid UTC year/day-of-year/seconds"));
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolarWind {
    pub by_gsm_nt: f64,
    pub bz_gsm_nt: f64,
    pub speed_km_s: f64,
    pub proton_density_cm3: f64,
}
impl SolarWind {
    pub fn validate(&self) -> Result<(), InvalidState> {
        if ![
            self.by_gsm_nt,
            self.bz_gsm_nt,
            self.speed_km_s,
            self.proton_density_cm3,
        ]
        .iter()
        .all(|x| x.is_finite())
            || self.speed_km_s <= 0.
            || self.proton_density_cm3 < 0.
        {
            return Err(InvalidState("invalid solar-wind/IMF driver"));
        }
        Ok(())
    }
}
/// Daily values must correspond to the requested epoch. F10.7 mean is the
/// model's 81-day/three-month proxy, not an R12 sunspot conversion.
/// No default implementation is supplied: callers must supply actual drivers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drivers {
    pub f107_previous_day: f64,
    pub f107_mean: f64,
    pub ap_daily: f64,
    pub kp: f64,
    pub solar_wind: Option<SolarWind>,
}
impl Drivers {
    pub fn validate(&self, global: bool) -> Result<(), InvalidState> {
        if ![
            self.f107_previous_day,
            self.f107_mean,
            self.ap_daily,
            self.kp,
        ]
        .iter()
        .all(|x| x.is_finite())
            || self.f107_previous_day <= 0.
            || self.f107_mean <= 0.
            || !(0.0..=400.0).contains(&self.ap_daily)
            || !(0.0..=9.0).contains(&self.kp)
        {
            return Err(InvalidState("invalid F10.7, mean F10.7, Ap, or Kp"));
        }
        match self.solar_wind {
            Some(w) => w.validate()?,
            None if global => {
                return Err(InvalidState(
                    "global SAMI3 requires GSM By, Bz, solar-wind speed and density",
                ))
            }
            None => (),
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_km: f64,
}
impl Position {
    pub fn validate(&self) -> Result<(), InvalidState> {
        if ![self.latitude_deg, self.longitude_deg, self.altitude_km]
            .iter()
            .all(|v| v.is_finite())
            || !(-90.0..=90.0).contains(&self.latitude_deg)
            || !(85.0..=20000.0).contains(&self.altitude_km)
        {
            return Err(InvalidState(
                "invalid position or altitude outside SAMI's 85–20000 km domain",
            ));
        }
        Ok(())
    }
}

impl Epoch {
    /// Advance UTC without a platform time API.
    pub fn advance(self, seconds: f64) -> Result<Self, InvalidState> {
        self.validate()?;
        if !seconds.is_finite() || !(0. ..=366. * 86400.).contains(&seconds) {
            return Err(InvalidState("invalid UTC increment"));
        }
        let mut out = self;
        out.utc_seconds += seconds;
        while out.utc_seconds >= 86400. {
            out.utc_seconds -= 86400.;
            out.day += 1;
            if out.day > out.days_in_year() {
                out.day = 1;
                out.year += 1;
            }
        }
        out.validate()?;
        Ok(out)
    }
}
