//! One-minute CDAWeb OMNI_HRO_1MIN text as consumed by WEIMER_OMNI.
//! The two IMF components are one observation. Velocity and density are
//! independent observations. Centered means include both window endpoints.
use super::*;
use crate::inputs::SolarWind;
use std::io::{self, BufRead};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapPolicy {
    /// Require all 31 observations of each variable.
    Strict,
    /// Use the 3.22 rule (at least four good samples for a mean), otherwise
    /// interpolate between observations separated by at most this many minutes.
    /// Zero permits partial means but disables interpolation.
    Weimer { maximum_span_minutes: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct QuarterHour {
    pub epoch: Epoch,
    pub wind: SolarWind,
    /// Valid sample counts for the IMF pair, GSE Vx and density, respectively.
    /// Counts below four indicate interpolation.
    pub samples: [u8; 3],
}

#[derive(Clone, Copy)]
struct Minute {
    time: i64,
    data: [f64; 4],
}

/// Parsed one-minute measurements. No automatic extrapolation at the ends.
pub struct Omni {
    records: Vec<Minute>,
}

fn minute(t: Epoch) -> i64 {
    let y = i64::from(t.year) - 1;
    let days = y * 365 + y / 4 - y / 100 + y / 400 + i64::from(t.day - 1);
    days * 1440 + (t.utc_seconds / 60.) as i64
}

fn timestamp(date: &str, clock: &str) -> Option<Epoch> {
    let mut d = date.split('-');
    let day: u32 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let year = d.next()?.parse().ok()?;
    let mut h = clock.split(':');
    let hour: u32 = h.next()?.parse().ok()?;
    let min: u32 = h.next()?.parse().ok()?;
    let sec: f64 = h.next()?.parse().ok()?;
    if d.next().is_some() || h.next().is_some() || hour >= 24 || min >= 60 || sec != 0. {
        return None;
    }
    let mut t = Epoch::from_calendar(year, month, day).ok()?;
    t.utc_seconds = f64::from(3600 * hour + 60 * min);
    Some(t)
}

fn record(line: &str) -> Option<Minute> {
    let mut fields = line.split_whitespace();
    let epoch = timestamp(fields.next()?, fields.next()?)?;
    // IMF and plasma spacecraft identifiers, then By, Bz, Vx and Np.
    fields.next()?.parse::<i32>().ok()?;
    fields.next()?.parse::<i32>().ok()?;
    let mut data = [0.; 4];
    for x in &mut data {
        *x = fields.next()?.parse::<f64>().ok()?;
        if !x.is_finite() {
            return None;
        }
    }
    if fields.next().is_some() {
        return None;
    }
    if data[0].abs() >= 9999. || data[1].abs() >= 9999. {
        data[0] = f64::NAN;
        data[1] = f64::NAN;
    }
    data[2] = if data[2].abs() >= 99999. {
        f64::NAN
    } else {
        -data[2]
    };
    if data[3].abs() >= 999. {
        data[3] = f64::NAN;
    }
    if data[2] <= 0. || data[3] < 0. {
        return None;
    }
    Some(Minute {
        time: minute(epoch),
        data,
    })
}

impl Omni {
    /// Read the original eight-column export, with or without its CDAWeb
    /// header. Dates must be chronological. Absent minutes retain their gaps.
    pub fn read(mut reader: impl BufRead) -> io::Result<Self> {
        let mut records = Vec::new();
        let mut line = String::new();
        let mut row = 0;
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                break;
            }
            row += 1;
            let text = line.trim();
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            if records.is_empty() {
                if text.starts_with("dd-mm-yyyy") {
                    continue;
                }
                if text.starts_with("EPOCH_TIME") {
                    let names: Vec<_> = text.split_whitespace().collect();
                    if names.get(3..)
                        != Some(&["BY,_GSM", "BZ,_GSM", "VX_VELOCITY,_GSE", "PROTON_DENSITY"][..])
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "expected OMNI By/Bz GSM, Vx GSE and proton density",
                        ));
                    }
                    continue;
                }
            }
            let r = record(text).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid OMNI record on line {row}"),
                )
            })?;
            if records
                .last()
                .is_some_and(|prev: &Minute| prev.time >= r.time)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("duplicate or unordered OMNI timestamp on line {row}"),
                ));
            }
            records.push(r);
        }
        if records.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "empty OMNI file",
            ));
        }
        Ok(Self { records })
    }

    pub fn at(&self, epoch: Epoch, policy: GapPolicy) -> Result<QuarterHour> {
        epoch.validate()?;
        if epoch.utc_seconds % 900. != 0. {
            return Err(InvalidState("OMNI center must be a UTC quarter hour"));
        }
        let center = minute(epoch);
        let rows = &self.records;
        if rows[0].time > center - 15 || rows[rows.len() - 1].time < center + 15 {
            return Err(InvalidState(
                "OMNI file must span the centered 31-minute window",
            ));
        }
        let start = rows.partition_point(|x| x.time < center - 15);
        let stop = rows.partition_point(|x| x.time <= center + 15);
        let mut values = [0.; 4];
        let mut counts = [0u8; 4];
        for r in &rows[start..stop] {
            for (i, &v) in r.data.iter().enumerate() {
                if v.is_finite() {
                    values[i] += v;
                    counts[i] += 1;
                }
            }
        }
        for i in 0..4 {
            let count = counts[i];
            if policy == GapPolicy::Strict && count != 31 {
                return Err(InvalidState("incomplete OMNI window"));
            }
            if count >= 4 {
                values[i] /= f64::from(count);
                continue;
            }
            let GapPolicy::Weimer {
                maximum_span_minutes,
            } = policy
            else {
                unreachable!()
            };
            let mid = rows.partition_point(|x| x.time <= center);
            let left = rows[..mid]
                .iter()
                .rev()
                .take_while(|r| center - r.time <= i64::from(maximum_span_minutes))
                .find(|r| r.data[i].is_finite());
            let right = rows[mid..]
                .iter()
                .take_while(|r| r.time - center <= i64::from(maximum_span_minutes))
                .find(|r| r.data[i].is_finite());
            let Some((a, b)) = left
                .zip(right)
                .filter(|(a, b)| b.time - a.time <= i64::from(maximum_span_minutes))
            else {
                return Err(InvalidState(
                    "sparse OMNI window lacks bounded interpolation endpoints",
                ));
            };
            let f = (center - a.time) as f64 / (b.time - a.time) as f64;
            values[i] = a.data[i] - (a.data[i] - b.data[i]) * f;
        }
        let wind = SolarWind {
            by_gsm_nt: values[0],
            bz_gsm_nt: values[1],
            speed_km_s: values[2],
            proton_density_cm3: values[3],
        };
        wind.validate()?;
        Ok(QuarterHour {
            epoch,
            wind,
            samples: [counts[0], counts[2], counts[3]],
        })
    }

    /// The first center is the quarter hour at or immediately before start.
    pub fn quarters(
        &self,
        start: Epoch,
        duration_seconds: f64,
        policy: GapPolicy,
    ) -> Result<Vec<QuarterHour>> {
        start.validate()?;
        if duration_seconds <= 0. {
            return Err(InvalidState("OMNI duration must be positive"));
        }
        start.advance(duration_seconds)?;
        let offset = start.utc_seconds % 900.;
        let first = Epoch {
            utc_seconds: start.utc_seconds - offset,
            ..start
        };
        let n = ((duration_seconds + offset) / 900.).ceil() as usize;
        (0..n)
            .map(|i| self.at(first.advance(i as f64 * 900.)?, policy))
            .collect()
    }
}
