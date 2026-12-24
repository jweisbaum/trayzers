//! Native little-endian checkpoints. The mesh and face velocities can be
//! rebuilt from the configuration and potential. Store the actual neutral
//! endpoints, since a restart can occur partway through a driver window.
use super::*;
use crate::inputs::SolarWind;
use std::io::{self, BufWriter, Read, Write};

const MAGIC: &[u8; 8] = b"SAMI3\0\0\x03";
fn invalid(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}
fn checked<T>(result: Result<T>) -> io::Result<T> {
    result.map_err(|e| invalid(e.0))
}
fn floats(w: &mut impl Write, x: &[f64]) -> io::Result<()> {
    for v in x {
        w.write_all(&v.to_le_bytes())?;
    }
    Ok(())
}
fn read_floats<const N: usize>(r: &mut impl Read) -> io::Result<[f64; N]> {
    let mut out = [0.; N];
    for v in &mut out {
        let mut a = [0; 8];
        r.read_exact(&mut a)?;
        *v = f64::from_le_bytes(a);
        if !v.is_finite() {
            return Err(invalid("nonfinite checkpoint field"));
        }
    }
    Ok(out)
}
// Read complete records in blocks. Never read ahead into the next checkpoint
// in a concatenated stream. Decode explicitly to preserve the v3 byte format.
fn records<const N: usize, T>(
    r: &mut impl Read,
    n: usize,
    mut convert: impl FnMut([f64; N]) -> io::Result<T>,
) -> io::Result<Vec<T>> {
    let mut out = Vec::new();
    out.try_reserve_exact(n)
        .map_err(|_| invalid("checkpoint too large"))?;
    let mut block = vec![[0u8; 8]; (8192 / N) * N];
    while out.len() < n {
        let count = (n - out.len()).min(block.len() / N);
        let bytes = &mut block[..count * N];
        r.read_exact(bytes.as_flattened_mut())?;
        for row in bytes.chunks_exact(N) {
            let numbers = std::array::from_fn(|i| f64::from_le_bytes(row[i]));
            if numbers.iter().any(|v| !v.is_finite()) {
                return Err(invalid("nonfinite checkpoint field"));
            }
            out.push(convert(numbers)?);
        }
    }
    Ok(out)
}
fn values(r: &mut impl Read, n: usize) -> io::Result<Vec<f64>> {
    records(r, n, |[v]| Ok(v))
}

/// Caller-owned cache for loading a sequence of checkpoints. Holds only the
/// last successfully decoded grid, never plasma, drivers or timestep scratch.
#[derive(Default, Clone)]
pub struct RestartCache(Option<Arc<Grid>>);
impl RestartCache {
    /// A different configuration or magnetic epoch triggers a fresh grid.
    pub fn read(&mut self, r: impl Read, pool: &ThreadPool) -> io::Result<Sami3> {
        let model = Sami3::decode_restart(r, pool, self.0.as_ref())?;
        self.0 = Some(model.grid.clone());
        Ok(model)
    }
}

impl Sami3 {
    /// Retain the immutable grid to accelerate later checkpoint loads.
    pub fn restart_cache(&self) -> RestartCache {
        RestartCache(Some(self.grid.clone()))
    }

    /// Write a complete buffered restart at the current step boundary.
    /// This format is specific to this Rust port.
    pub fn write_restart(&self, w: impl Write) -> io::Result<()> {
        let mut w = BufWriter::with_capacity(64 * 1024, w);
        let c = self.configuration();
        let t = self.epoch;
        let d = self.drivers;
        let a = d.solar_wind.unwrap_or(SolarWind {
            by_gsm_nt: 0.,
            bz_gsm_nt: 0.,
            speed_km_s: 0.,
            proton_density_cm3: 0.,
        });
        w.write_all(MAGIC)?;
        for i in [
            c.along_field,
            c.field_lines,
            c.longitudes,
            t.year as usize,
            t.day as usize,
        ] {
            w.write_all(&(i as u16).to_le_bytes())?;
        }
        w.write_all(&[u8::from(c.hall), u8::from(!self.phi.is_empty())])?;
        floats(
            &mut w,
            &[
                c.maximum_step_seconds,
                t.utc_seconds,
                self.background_age,
                self.potential_age,
                self.next_step,
                d.f107_previous_day,
                d.f107_mean,
                d.ap_daily,
                d.kp,
                a.by_gsm_nt,
                a.bz_gsm_nt,
                a.speed_km_s,
                a.proton_density_cm3,
            ],
        )?;
        floats(&mut w, &[self.magnetic_epoch()])?;
        write_options(&mut w, &c, self.days_elapsed, d.solar_wind.is_some())?;
        for cell in self.plasma.iter().chain(&self.pole) {
            floats(&mut w, &cell.ions_cm3)?;
            floats(&mut w, &cell.ion_temperature_k)?;
            floats(&mut w, &cell.parallel_velocity_cm_s)?;
            floats(&mut w, &[cell.electron_temperature_k])?;
        }
        for n in self.before.iter().chain(self.after.iter()) {
            floats(&mut w, &n.density_cm3)?;
            floats(&mut w, &[n.temperature_k, n.north_cm_s, n.east_cm_s])?;
        }
        floats(&mut w, &self.precipitation)?;
        floats(&mut w, &self.phi)?;
        floats(&mut w, &self.dynamo)?;
        w.flush()
    }

    /// Read a native checkpoint without asking for fresh IRI or driver
    /// data. Inputs to the next step apply at the restored UTC epoch.
    pub fn read_restart(r: impl Read, pool: &ThreadPool) -> io::Result<Self> {
        Self::decode_restart(r, pool, None)
    }
    fn decode_restart(
        mut r: impl Read,
        pool: &ThreadPool,
        cached: Option<&Arc<Grid>>,
    ) -> io::Result<Self> {
        let mut magic = [0; 8];
        r.read_exact(&mut magic)?;
        if magic[..7] == MAGIC[..7] && matches!(magic[7], 1 | 2) {
            return Err(invalid(
                "checkpoint predates IGRF-14, initialize a new SAMI3 run",
            ));
        }
        if &magic != MAGIC {
            return Err(invalid("unknown SAMI3 checkpoint version"));
        }
        let mut dims = [0; 5];
        for i in &mut dims {
            let mut b = [0; 2];
            r.read_exact(&mut b)?;
            *i = u16::from_le_bytes(b) as usize;
        }
        let [along_field, field_lines, longitudes, year, day] = dims;
        let mut flags = [0; 2];
        r.read_exact(&mut flags)?;
        if flags.iter().any(|&v| v > 1) {
            return Err(invalid("invalid SAMI3 checkpoint flags"));
        }
        let [maximum_step_seconds, utc_seconds, background_age, potential_age, next_step, f107_previous_day, f107_mean, ap_daily, kp, by_gsm_nt, bz_gsm_nt, speed_km_s, proton_density_cm3] =
            read_floats(&mut r)?;
        let mut c = Configuration {
            along_field,
            field_lines,
            longitudes,
            maximum_step_seconds,
            hall: flags[0] != 0,
            ..Configuration::REFERENCE
        };
        let time = checked(ModelTime::new(read_floats::<1>(&mut r)?[0]))?;
        let (days_elapsed, has_wind) = read_options(&mut r, &mut c)?;
        let epoch = Epoch {
            year: year as i32,
            day: day as u32,
            utc_seconds,
        };
        let drivers = Drivers {
            f107_previous_day,
            f107_mean,
            ap_daily,
            kp,
            solar_wind: has_wind.then_some(SolarWind {
                by_gsm_nt,
                bz_gsm_nt,
                speed_km_s,
                proton_density_cm3,
            }),
        };
        checked(c.validate())?;
        if time.year > checked(ModelTime::utc(epoch))?.year {
            return Err(invalid("IGRF-14 mesh epoch is later than checkpoint UTC"));
        }
        checked(drivers.validate(c.requires_solar_wind()))?;
        if !(0. ..=900.).contains(&background_age)
            || !(0. ..=c.potential_interval_seconds).contains(&potential_age)
            || next_step <= 0.
            || next_step > maximum_step_seconds
        {
            return Err(invalid("invalid SAMI3 restart time"));
        }
        let mut read_cells = |n: usize, polar: bool| -> io::Result<Vec<Plasma>> {
            records::<22, _>(&mut r, n, |row| {
                let p = Plasma {
                    ions_cm3: row[..7].try_into().unwrap(),
                    ion_temperature_k: row[7..14].try_into().unwrap(),
                    parallel_velocity_cm_s: row[14..21].try_into().unwrap(),
                    electron_temperature_k: row[21],
                };
                if !p.valid(&c) && !(polar && p == Plasma::default()) {
                    return Err(invalid("invalid restart plasma"));
                }
                Ok(p)
            })
        };
        let plasma = read_cells(c.len(), false)?;
        let pole = read_cells(c.points_per_line(), true)?;
        let mut read_bg = || -> io::Result<Vec<Neutral>> {
            records::<10, _>(&mut r, c.len(), |row| {
                let density_cm3: [f64; 7] = row[..7].try_into().unwrap();
                let [temperature_k, north_cm_s, east_cm_s] = [row[7], row[8], row[9]];
                if temperature_k <= 0. || density_cm3.iter().any(|&x| x < 0.) {
                    return Err(invalid("invalid restart atmosphere"));
                }
                Ok(Neutral {
                    density_cm3,
                    temperature_k,
                    north_cm_s,
                    east_cm_s,
                })
            })
        };
        let before = Arc::new(read_bg()?);
        let after = Arc::new(read_bg()?);
        let precipitation = Arc::new(values(&mut r, c.len())?);
        if precipitation.iter().any(|&x| x < 0.) {
            return Err(invalid("invalid restart precipitation"));
        }
        let (phi, dynamo) = if flags[1] == 1 {
            (
                values(&mut r, (field_lines - 1) * longitudes)?,
                values(&mut r, (field_lines + 4) * (longitudes + 2))?,
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let grid = match cached {
            Some(grid)
                if grid.config == c && grid.magnetic_epoch.to_bits() == time.year.to_bits() =>
            {
                grid.clone()
            }
            _ => Arc::new(checked(Grid::new(c, time, pool))?),
        };
        let (drift, drift_limit) = if phi.is_empty() {
            (vec![Drift::default(); c.len()], 1e6)
        } else {
            checked(transport::velocities(&grid, &phi, pool))?
        };
        Ok(Self {
            rotated: grid.rotated_positions(epoch),
            days_elapsed,
            grid,
            epoch,
            plasma,
            scratch: Scratch::default(),
            drift: Arc::new(drift),
            drift_limit,
            pole,
            phi,
            dynamo,
            before,
            after,
            precipitation,
            background_age,
            potential_age,
            drivers,
            next_step,
        })
    }
}

fn write_options(w: &mut impl Write, c: &Configuration, days: u32, wind: bool) -> io::Result<()> {
    w.write_all(&days.to_le_bytes())?;
    for x in [c.segments, c.extra_points, c.velocity_smoothing_passes] {
        w.write_all(&(x as u16).to_le_bytes())?;
    }
    let ions = c
        .active_ions
        .iter()
        .enumerate()
        .fold(0u8, |mask, (i, v)| mask | ((*v as u8) << i));
    w.write_all(&[
        wind as u8,
        c.dynamo as u8,
        c.corotation as u8,
        ions,
        match c.wind {
            WindModel::Hwm93 => 0,
            WindModel::Hwm14 => 1,
            WindModel::Calm => 2,
        },
        match c.convection {
            Convection::Weimer => 0,
            Convection::VollandStern => 1,
            Convection::None => 2,
        },
    ])?;
    floats(w, &c.neutral_density_scale)?;
    floats(
        w,
        &[
            c.minimum_altitude_km,
            c.minimum_latitude_deg,
            c.maximum_latitude_deg,
            c.rmin,
            c.gams,
            c.gamp,
            c.polar_average_limit_km,
            c.wind_scale,
            c.vertical_wind_cm_s,
            c.drift_scale,
            c.neutral_temperature_scale,
            c.density_floor_cm3,
            c.drift_cutoff_km,
            c.maximum_drift_cm_s,
            c.electron_heating,
            c.storm_start_hour,
            c.storm_end_hour,
            c.decay_seconds,
            c.critical_radius_re,
            c.ion_drag,
            c.hardy_scale,
            c.potential_interval_seconds,
            c.euvac_scale,
            c.maximum_temperature_k,
        ],
    )
}
fn read_options(r: &mut impl Read, c: &mut Configuration) -> io::Result<(u32, bool)> {
    let mut days = [0; 4];
    r.read_exact(&mut days)?;
    let days = u32::from_le_bytes(days);
    for dst in [
        &mut c.segments,
        &mut c.extra_points,
        &mut c.velocity_smoothing_passes,
    ] {
        let mut b = [0; 2];
        r.read_exact(&mut b)?;
        *dst = u16::from_le_bytes(b) as usize;
    }
    let mut flags = [0; 6];
    r.read_exact(&mut flags)?;
    let [wind, dynamo, corot, ions, model, convection] = flags;
    if days > 3660000 || wind > 1 || dynamo > 1 || corot > 1 || ions >= 128 {
        return Err(invalid("invalid SAMI3 options"));
    }
    c.dynamo = dynamo != 0;
    c.corotation = corot != 0;
    c.active_ions = std::array::from_fn(|i| ions & (1 << i) != 0);
    c.wind = match model {
        0 => WindModel::Hwm93,
        1 => WindModel::Hwm14,
        2 => WindModel::Calm,
        _ => return Err(invalid("invalid wind option")),
    };
    c.convection = match convection {
        0 => Convection::Weimer,
        1 => Convection::VollandStern,
        2 => Convection::None,
        _ => return Err(invalid("invalid convection option")),
    };
    c.neutral_density_scale = read_floats(r)?;
    [
        c.minimum_altitude_km,
        c.minimum_latitude_deg,
        c.maximum_latitude_deg,
        c.rmin,
        c.gams,
        c.gamp,
        c.polar_average_limit_km,
        c.wind_scale,
        c.vertical_wind_cm_s,
        c.drift_scale,
        c.neutral_temperature_scale,
        c.density_floor_cm3,
        c.drift_cutoff_km,
        c.maximum_drift_cm_s,
        c.electron_heating,
        c.storm_start_hour,
        c.storm_end_hour,
        c.decay_seconds,
        c.critical_radius_re,
        c.ion_drag,
        c.hardy_scale,
        c.potential_interval_seconds,
        c.euvac_scale,
        c.maximum_temperature_k,
    ] = read_floats::<24>(r)?;
    Ok((days, wind != 0))
}
