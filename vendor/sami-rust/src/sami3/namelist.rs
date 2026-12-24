//! Numeric &go namelist used by the SAMI3 3.22 distribution. Keep the
//! model switches separate from the time series and output schedule.
use super::*;
use crate::{fism::DailyHistory, inputs::SolarWind};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Namelist {
    pub configuration: Configuration,
    /// Explicit driver choice, independent of the archived &go parameters.
    pub courant: Courant,
    pub start: Epoch,
    pub duration_seconds: f64,
    pub maximum_steps: usize,
    pub first_output_seconds: f64,
    pub output_interval_seconds: f64,
    pub restart: bool,
    pub fism: bool,
    /// (month, day) limits used by the original external OMNI reader.
    pub omni_dates: Option<[(u32, u32); 2]>,
    /// GTD8D ignores MMASS. VER and VEH are read but unused by 3.22.
    pub mmass: usize,
    pub ver: f64,
    pub veh: f64,
    daily: Vec<(Epoch, Drivers)>,
}

struct Parameters(BTreeMap<String, Vec<String>>);
impl Parameters {
    fn parse(input: &str) -> Result<Self> {
        let clean = input
            .lines()
            .map(|s| s.split('!').next().unwrap())
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
            .replace('=', " = ")
            .replace(',', " ")
            .replace('/', " / ");
        let tokens = clean.split_whitespace().collect::<Vec<_>>();
        if tokens.first() != Some(&"&go") || !matches!(tokens.last(), Some(&"&end" | &"/")) {
            return Err(InvalidState("expected SAMI3 &go group ending in &end or /"));
        }
        let mut map = BTreeMap::new();
        let mut i = 1;
        while i < tokens.len() - 1 {
            let key = tokens[i];
            if tokens.get(i + 1) != Some(&"=") {
                return Err(InvalidState("missing namelist assignment"));
            }
            i += 2;
            let mut values = Vec::new();
            while i < tokens.len() - 1 && tokens[i + 1] != "=" {
                let (count, value) = match tokens[i].split_once('*') {
                    Some((count, v)) => (
                        count
                            .parse::<usize>()
                            .map_err(|_| InvalidState("invalid namelist repeat"))?,
                        v,
                    ),
                    None => (1, tokens[i]),
                };
                if count == 0 || count > 8 || values.len() + count > 8 {
                    return Err(InvalidState("invalid SAMI3 array length"));
                }
                values.extend(std::iter::repeat_n(value.to_owned(), count));
                i += 1;
            }
            if values.is_empty() || map.insert(key.to_owned(), values).is_some() {
                return Err(InvalidState("missing or duplicate namelist value"));
            }
        }
        Ok(Self(map))
    }
    fn one(&mut self, key: &str) -> Result<Option<String>> {
        match self.0.remove(key) {
            Some(mut v) if v.len() == 1 => Ok(v.pop()),
            None => Ok(None),
            _ => Err(InvalidState("expected scalar namelist option")),
        }
    }
    fn flag(&mut self, key: &str, default: bool) -> Result<bool> {
        match self.one(key)?.as_deref() {
            Some(".true." | "true" | "t" | ".t.") => Ok(true),
            Some(".false." | "false" | "f" | ".f.") => Ok(false),
            None => Ok(default),
            _ => Err(InvalidState("invalid namelist logical")),
        }
    }
    fn number(s: &str) -> Result<f64> {
        s.replace('d', "e")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or(InvalidState("invalid namelist number"))
    }
    fn scalar(&mut self, key: &str, default: f64) -> Result<f64> {
        self.one(key)?
            .as_deref()
            .map(Self::number)
            .unwrap_or(Ok(default))
    }
    fn integer(&mut self, key: &str, default: usize) -> Result<usize> {
        self.one(key)?
            .map(|s| {
                s.parse()
                    .map_err(|_| InvalidState("invalid namelist integer"))
            })
            .unwrap_or(Ok(default))
    }
    fn array(&mut self, key: &str) -> Result<Vec<f64>> {
        self.0
            .remove(key)
            .ok_or(InvalidState("missing namelist input array"))?
            .iter()
            .map(|v| Self::number(v))
            .collect()
    }
}

fn omni_bounds(year: i32, [first, last]: [(u32, u32); 2]) -> Result<(Epoch, Epoch)> {
    if first == last {
        return Err(InvalidState("empty OMNI date interval"));
    }
    let begin = Epoch::from_calendar(year, first.0, first.1)?;
    let end = Epoch::from_calendar(year + i32::from(last < first), last.0, last.1)?;
    Ok((begin, end))
}

impl Namelist {
    /// Parse the supplied archive format with reference defaults for omitted
    /// switches. Driver arrays and the year must be explicit.
    pub fn parse(input: &str) -> Result<Self> {
        let mut p = Parameters::parse(input)?;
        let mut c = Configuration::REFERENCE;
        macro_rules! controls {
            ($method:ident, $($name:literal => $field:ident),+) => {
                $(c.$field=p.$method($name,c.$field)?;)+
            };
        }
        controls!(integer,"nz0"=>along_field,"nf"=>field_lines,"nlt"=>longitudes,"nextra"=>extra_points,"nseg"=>segments,"psmooth"=>velocity_smoothing_passes);
        controls!(flag,"hall"=>hall,"lmadala"=>dynamo,"lcr"=>corotation);
        controls!(scalar,"dt0"=>maximum_step_seconds,"rmin"=>rmin,"altmin"=>minimum_altitude_km,
            "gams"=>gams,"gamp"=>gamp,"alt_crit_avg"=>polar_average_limit_km,
            "blat_min"=>minimum_latitude_deg,"blat_max"=>maximum_latitude_deg,
            "tvn0"=>wind_scale,"tvexb0"=>drift_scale,"vw"=>vertical_wind_cm_s,
            "stn"=>neutral_temperature_scale,"denmin"=>density_floor_cm3,
            "alt_crit"=>drift_cutoff_km,"vexb_max"=>maximum_drift_cm_s,"cqe"=>electron_heating,
            "storm_ti"=>storm_start_hour,"storm_tf"=>storm_end_hour,"decay_time"=>decay_seconds,
            "pcrit"=>critical_radius_re,"anu_drag0"=>ion_drag,"xhardy"=>hardy_scale,
            "tphi"=>potential_interval_seconds,"euv_fac"=>euvac_scale,"tmax"=>maximum_temperature_k);
        if p.0.contains_key("snn") {
            c.neutral_density_scale = p
                .array("snn")?
                .try_into()
                .map_err(|_| InvalidState("SNN requires seven neutral density factors"))?;
        }
        c.set_ion_range(p.integer("nion1", 1)?, p.integer("nion2", 7)?)?;
        let h14 = p.flag("lhwm14", false)?;
        c.wind = match (p.flag("lhwm93", !h14)?, h14) {
            (true, false) => WindModel::Hwm93,
            (false, true) => WindModel::Hwm14,
            (false, false) => WindModel::Calm,
            _ => return Err(InvalidState("select only one horizontal wind model")),
        };
        let vs = p.flag("lvs", false)?;
        c.convection = match (p.flag("lweimer", !vs)?, vs) {
            (true, false) => Convection::Weimer,
            (false, true) => Convection::VollandStern,
            (false, false) => Convection::None,
            _ => return Err(InvalidState("select only one external convection model")),
        };
        c.validate()?;
        let year =
            i32::try_from(p.integer("iyear", 0)?).map_err(|_| InvalidState("invalid IYEAR"))?;
        let days = p.array("nday")?;
        let fbar = p.array("fbar")?;
        let f107 = p.array("f10p7")?;
        let ap = p.array("ap")?;
        let kp = p.array("kp")?;
        if [fbar.len(), f107.len(), ap.len(), kp.len()]
            .iter()
            .any(|n| *n != days.len())
        {
            return Err(InvalidState("daily SAMI3 driver array lengths differ"));
        }
        let mut daily = Vec::new();
        let mut date = Epoch {
            year,
            day: days[0] as u32,
            utc_seconds: 0.,
        };
        date.validate()?;
        for (i, &day) in days.iter().enumerate() {
            if i != 0 {
                date = date.advance(86400.)?;
            }
            if date.day as f64 != day {
                return Err(InvalidState("nonconsecutive NDAY values"));
            }
            let d = Drivers {
                f107_previous_day: f107[i],
                f107_mean: fbar[i],
                ap_daily: ap[i],
                kp: kp[i],
                solar_wind: None,
            };
            d.validate(false)?;
            daily.push((date, d));
        }
        let start = Epoch {
            utc_seconds: p.scalar("hrinit", 0.)? * 3600.,
            ..daily[0].0
        };
        start.validate()?;
        let omni_dates = if ["imonth_1", "iday_1", "imonth_2", "iday_2"]
            .iter()
            .any(|k| p.0.contains_key(*k))
        {
            let mut dates = [(0, 0); 2];
            for (i, d) in dates.iter_mut().enumerate() {
                let month = p.integer(&format!("imonth_{}", i + 1), 0)?;
                let day = p.integer(&format!("iday_{}", i + 1), 0)?;
                let number = |v| u32::try_from(v).map_err(|_| InvalidState("invalid OMNI date"));
                *d = (number(month)?, number(day)?);
            }
            omni_bounds(start.year, dates)?;
            Some(dates)
        } else {
            None
        };
        let out = Self {
            configuration: c,
            courant: Courant::default(),
            start,
            daily,
            omni_dates,
            duration_seconds: p.scalar("hrmax", 0.25)? * 3600.,
            first_output_seconds: p.scalar("hrpr", 0.)? * 3600.,
            output_interval_seconds: p.scalar("dthr", 0.01667)? * 3600.,
            maximum_steps: p.integer("maxstep", 100)?,
            restart: p.flag("restart", false)?,
            fism: p.flag("lfism", false)?,
            mmass: p.integer("mmass", 48)?,
            ver: p.scalar("ver", 0.)?,
            veh: p.scalar("veh", 0.)?,
        };
        if !p.0.is_empty() {
            return Err(InvalidState("unknown SAMI3 namelist parameter"));
        }
        out.validate()?;
        Ok(out)
    }

    fn validate(&self) -> Result<()> {
        self.configuration.validate()?;
        ModelTime::utc(self.start)?;
        if self.duration_seconds <= 0.
            || self.maximum_steps == 0
            || !self.output_interval_seconds.is_finite()
            || self.output_interval_seconds < 0.01
            || !self.first_output_seconds.is_finite()
            || self.first_output_seconds < 0.
            || self.start.utc_seconds + self.duration_seconds > 86400. * self.daily.len() as f64
            || (self.start.year, self.start.day) != (self.daily[0].0.year, self.daily[0].0.day)
        {
            return Err(InvalidState(
                "invalid SAMI3 run schedule or missing daily coverage",
            ));
        }
        ModelTime::utc(self.start.advance(self.duration_seconds)?)?;
        Ok(())
    }

    /// Select the UTC quarter hours used by the run from one-minute OMNI.
    /// IMONTH_1/IDAY_1 and IMONTH_2/IDAY_2 bound the simulated interval
    /// at midnight (exclusive end). The first date is in IYEAR. An earlier
    /// second calendar date refers to the following year. The centered
    /// windows can still use observations outside these bounds.
    pub fn omni_quarters(
        &self,
        data: &omni::Omni,
        policy: omni::GapPolicy,
    ) -> Result<Vec<omni::QuarterHour>> {
        self.validate()?;
        if !self.configuration.requires_solar_wind() {
            return Err(InvalidState("OMNI supplied while Weimer is off"));
        }
        if let Some(dates) = self.omni_dates {
            let (begin, end) = omni_bounds(self.start.year, dates)?;
            if history::compare(self.start, begin).is_lt()
                || history::compare(self.start.advance(self.duration_seconds)?, end).is_gt()
            {
                return Err(InvalidState("run falls outside the OMNI namelist dates"));
            }
        }
        data.quarters(self.start, self.duration_seconds, policy)
    }

    /// Compose the day-indexed drivers with quarter-hour Weimer samples.
    /// The wind series starts at the quarter hour containing HRINIT.
    /// Supply an empty series for other convection modes.
    pub fn history(
        &self,
        wind: &[(Epoch, SolarWind)],
        spectra: Option<DailyHistory>,
    ) -> Result<History> {
        self.validate()?;
        if spectra.is_some() != self.fism {
            return Err(InvalidState("LFISM does not match supplied daily spectra"));
        }
        let weimer = self.configuration.requires_solar_wind();
        if !weimer && !wind.is_empty() {
            return Err(InvalidState("solar wind supplied while Weimer is off"));
        }
        let mut windows = Vec::new();
        let mut elapsed = 0.;
        let mut i = 0;
        let mut day = 0;
        while elapsed < self.duration_seconds {
            let start = self.start.advance(elapsed)?;
            if (self.daily[day].0.year, self.daily[day].0.day) != (start.year, start.day) {
                day += 1;
            }
            let mut drivers = self
                .daily
                .get(day)
                .ok_or(InvalidState("missing daily driver coverage"))?
                .1;
            let mut width = 86400. - start.utc_seconds;
            if weimer {
                let center = Epoch {
                    utc_seconds: start.utc_seconds - start.utc_seconds % 900.,
                    ..start
                };
                let &(date, sw) = wind
                    .get(i)
                    .ok_or(InvalidState("missing quarter-hour solar wind"))?;
                if date != center {
                    return Err(InvalidState("misaligned quarter-hour solar wind"));
                }
                drivers.solar_wind = Some(sw);
                width = 900. - start.utc_seconds % 900.;
                i += 1;
            }
            let next = (elapsed + width).min(self.duration_seconds);
            if next <= elapsed {
                return Err(InvalidState("unrepresentable SAMI3 driver boundary"));
            }
            let end = self.start.advance(next)?;
            windows.push(Window {
                start,
                end,
                drivers,
            });
            elapsed = next;
        }
        let history = History::new(windows, spectra)?;
        for w in &history.windows {
            history.at(w.start)?;
        }
        Ok(history)
    }

    /// Run a cold start, supplied initial model or native restart. Invoke the
    /// callback at HRPR and every DTHR thereafter. MAXSTEP and HRMAX both
    /// bound the run. Inspect the returned epoch to see which limit was hit.
    pub fn run(
        &self,
        initial: Option<Sami3>,
        wind: &[(Epoch, SolarWind)],
        spectra: Option<DailyHistory>,
        pool: &ThreadPool,
        mut output: impl FnMut(&Sami3) -> Result<()>,
    ) -> Result<Sami3> {
        self.run_with_output(initial, wind, spectra, pool, |m, _| output(m))
    }

    /// Like [Self::run], also pass the photon spectrum used by the last
    /// accepted step. This keeps snapshot diagnostics consistent with the
    /// stored drivers at a UTC day boundary. The initial output uses the
    /// starting spectrum. Callback errors (including I/O errors) propagate.
    pub fn run_with_output<E: From<InvalidState>>(
        &self,
        initial: Option<Sami3>,
        wind: &[(Epoch, SolarWind)],
        spectra: Option<DailyHistory>,
        pool: &ThreadPool,
        mut output: impl FnMut(&Sami3, SolarEuv<'_>) -> std::result::Result<(), E>,
    ) -> std::result::Result<Sami3, E> {
        let history = self.history(wind, spectra)?;
        let mut model = match initial {
            Some(m) if m.epoch() == self.start && m.configuration() == self.configuration => m,
            Some(_) => return Err(InvalidState("initial model and namelist disagree").into()),
            None if self.restart => {
                return Err(InvalidState("RESTART requires a restored model").into())
            }
            None => Sami3::from_reference(
                self.configuration,
                self.start,
                history.at(self.start)?.0,
                pool,
            )?,
        };
        let mut next = self.first_output_seconds;
        if next == 0. {
            output(&model, history.at(self.start)?.1)?;
            next = self.output_interval_seconds;
        }
        // Subtract UTC epochs instead of accumulating a second copy of the
        // model clock. Otherwise long runs can miss a midnight boundary.
        let end = self.start.advance(self.duration_seconds)?;
        for _ in 0..self.maximum_steps {
            let t = model.epoch();
            let (d, s, until) = history.at(t)?;
            let target = self.start.advance(next.min(self.duration_seconds))?;
            model.step_with_courant(
                d,
                s,
                until.min(history::until(t, target)),
                self.courant,
                pool,
            )?;
            if model.epoch() == target && next <= self.duration_seconds + 1e-9 {
                output(&model, s)?;
                next += self.output_interval_seconds;
            }
            if model.epoch() == end {
                break;
            }
        }
        Ok(model)
    }
}
