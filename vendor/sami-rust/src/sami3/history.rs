//! Explicit UTC validity windows for supplied SAMI3 drivers. Changes to the
//! solar wind do not force the expensive atmosphere to be recomputed.
use super::*;
use crate::{fism::DailyHistory, inputs::SolarWind};

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub start: Epoch,
    pub end: Epoch,
    pub drivers: Drivers,
}
pub struct History {
    pub(super) windows: Vec<Window>,
    fism: Option<DailyHistory>,
}
pub(super) fn compare(a: Epoch, b: Epoch) -> std::cmp::Ordering {
    (a.year, a.day)
        .cmp(&(b.year, b.day))
        .then_with(|| a.utc_seconds.partial_cmp(&b.utc_seconds).unwrap())
}
pub(super) fn until(t: Epoch, end: Epoch) -> f64 {
    if (t.year, t.day) == (end.year, end.day) {
        end.utc_seconds - t.utc_seconds
    } else {
        86400. - t.utc_seconds
    }
}
impl History {
    /// The supplied windows must be contiguous and ordered, with exclusive ends.
    /// Each FISM date reached by an integration must exist in the daily series.
    pub fn new(windows: Vec<Window>, fism: Option<DailyHistory>) -> Result<Self> {
        if windows.is_empty() {
            return Err(InvalidState("missing SAMI3 driver history"));
        }
        for (i, w) in windows.iter().enumerate() {
            w.start.validate()?;
            w.end.validate()?;
            w.drivers.validate(false)?;
            if !compare(w.start, w.end).is_lt() || i > 0 && windows[i - 1].end != w.start {
                return Err(InvalidState(
                    "gap, overlap or unordered SAMI3 driver history",
                ));
            }
        }
        Ok(Self { windows, fism })
    }
    /// Build quarter-hour windows from one-minute OMNI samples. The first
    /// sample must be on a UTC quarter hour. Supply positive speed (-Vx GSE),
    /// GSM components and proton density in the units of SolarWind.
    ///
    /// WEIMER_OMNI includes both endpoints of its centered 30-minute
    /// average. Each mean takes effect at its center, with the non-wind
    /// drivers from that minute. Only complete windows are emitted, so
    /// include 15 minutes of leading data and the final right endpoint.
    pub fn from_omni_minutes(
        samples: &[(Epoch, Drivers)],
        fism: Option<DailyHistory>,
    ) -> Result<Self> {
        if samples.len() < 31 || samples[0].0.utc_seconds % 900. != 0. {
            return Err(InvalidState("insufficient or misaligned OMNI samples"));
        }
        let mut wind = Vec::with_capacity(samples.len());
        for (i, &(time, d)) in samples.iter().enumerate() {
            time.validate()?;
            if i > 0 && samples[i - 1].0.advance(60.)? != time {
                return Err(InvalidState("gap or duplicate in one-minute OMNI history"));
            }
            d.validate(true)?;
            let w = d
                .solar_wind
                .ok_or(InvalidState("missing OMNI solar wind"))?;
            if w.by_gsm_nt.abs() >= 9999.
                || w.bz_gsm_nt.abs() >= 9999.
                || w.speed_km_s >= 99999.
                || w.proton_density_cm3 >= 999.
            {
                return Err(InvalidState("missing OMNI observation"));
            }
            wind.push(w);
        }
        let mut windows = Vec::new();
        for i in (15..samples.len() - 15).step_by(15) {
            let (start, mut drivers) = samples[i];
            let span = &wind[i - 15..=i + 15];
            let mean = |f: fn(&SolarWind) -> f64| span.iter().map(f).sum::<f64>() / 31.;
            drivers.solar_wind = Some(SolarWind {
                by_gsm_nt: mean(|w| w.by_gsm_nt),
                bz_gsm_nt: mean(|w| w.bz_gsm_nt),
                speed_km_s: mean(|w| w.speed_km_s),
                proton_density_cm3: mean(|w| w.proton_density_cm3),
            });
            windows.push(Window {
                start,
                end: samples[i + 15].0,
                drivers,
            });
        }
        Self::new(windows, fism)
    }
    pub fn at(&self, t: Epoch) -> Result<(Drivers, SolarEuv<'_>, f64)> {
        t.validate()?;
        let index = self.windows.partition_point(|w| !compare(t, w.end).is_lt());
        let window = self
            .windows
            .get(index)
            .filter(|w| !compare(t, w.start).is_lt())
            .ok_or(InvalidState("missing SAMI3 driver coverage"))?;
        let source = match &self.fism {
            Some(history) => history.at(t)?.0.source(),
            None => SolarEuv::Euvac,
        };
        Ok((window.drivers, source, until(t, window.end)))
    }
}
impl Sami3 {
    /// Preflight all driver coverage through the requested endpoint before
    /// advancing. The same API can run a spin-up and a subsequent forecast.
    pub fn run_until(&mut self, end: Epoch, history: &History, pool: &ThreadPool) -> Result<usize> {
        ModelTime::utc(end)?;
        if compare(self.epoch, end).is_gt() {
            return Err(InvalidState("SAMI3 cannot integrate backward"));
        }
        let mut probe = self.epoch;
        while compare(probe, end).is_lt() {
            let (d, _, limit) = history.at(probe)?;
            d.validate(self.configuration().requires_solar_wind())?;
            probe = probe.advance(limit.min(until(probe, end)))?;
        }
        let mut count = 0;
        while compare(self.epoch, end).is_lt() {
            let (d, source, limit) = history.at(self.epoch)?;
            self.step(d, source, limit.min(until(self.epoch, end)), pool)?;
            count += 1;
        }
        Ok(count)
    }
}
