//! Solver results have no editable wires. Keep their absolute power gain,
//! frequency and polarization separate from geometry imports.
use super::{decode_text, parse_num};
use crate::antenna::{pattern::GAIN_FLOOR_DBI, Pattern};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
mod openems;
mod sources;
mod table;
#[cfg(test)]
mod tests;

pub struct Imported {
    pub format: &'static str,
    pub pattern: Pattern,
    pub polarized: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub missing_mhz: Option<f64>,
    pub accepted_w: Option<f64>,
}
pub const EXTENSIONS: &[&str] = &[
    "ffe", "ffs", "ffd", "csv", "txt", "tsv", "dat", "out", "h5", "hdf5", "tab",
];
pub(super) fn read(
    name: &str,
    ext: &str,
    data: &[u8],
    mut opts: Options,
) -> Result<Vec<Imported>, String> {
    if data.starts_with(b"\x89HDF\r\n\x1a\n") {
        return openems::read(data);
    }
    if data.contains(&0) {
        return Err("Export a 3D far-field table or a supported wire model.".into());
    }
    let text = decode_text(data);
    let prefix = text
        .chars()
        .take(2048)
        .collect::<String>()
        .to_ascii_lowercase();
    opts.missing_mhz = frequency(name, None).or(opts.missing_mhz);
    match ext {
        "ffd" => sources::hfss(&text, opts),
        "ffs" => sources::cst(&text),
        "ffe" => table::parse(&text, opts, true),
        _ if prefix.contains("file type: far field") => table::parse(&text, opts, true),
        _ if prefix.contains("farfield source file") => sources::cst(&text),
        _ if text.contains("RADIATION PATTERNS") => table::nec_output(&text),
        _ => table::parse(&text, opts, false),
    }
}

fn unit(s: &str) -> Option<f64> {
    let s = s.to_ascii_lowercase();
    if s.contains("ghz") {
        Some(1000.)
    } else if s.contains("mhz") {
        Some(1.)
    } else if s.contains("khz") {
        Some(0.001)
    } else if s.contains("hz") {
        Some(1e-6)
    } else {
        None
    }
}
fn frequency(s: &str, default: Option<f64>) -> Option<f64> {
    let lower = s.to_ascii_lowercase();
    let (s, scale) = if let Some(pos) = lower.find("hz") {
        let u = unit(&lower[..pos + 2])?;
        (&lower[..pos - usize::from(u != 1e-6)], u)
    } else {
        (lower.as_str(), default?)
    };
    let end = s.trim_end_matches(|c: char| c.is_whitespace() || c == '[' || c == '(' || c == '\'');
    let v = end
        .rsplit(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '+' | '-' | 'e' | 'd'))
        .next()?;
    parse_num(v.trim_start_matches(['-', '+', 'e', 'd']))
        .map(|x| x * scale)
        .filter(|x| *x > 0.)
}

type Gains = [f64; 3]; // total, E-theta (vertical), E-phi (horizontal), linear power
fn components(v: f64, h: f64) -> Gains {
    [v + h, v, h]
}
fn field(a: &[f64]) -> Gains {
    components(a[0].hypot(a[1]).powi(2), a[2].hypot(a[3]).powi(2))
}
fn db(x: f64) -> f32 {
    ((10. * x.log10()) as f32).max(GAIN_FLOOR_DBI)
}
fn linear(db: f64) -> f64 {
    10f64.powf(db / 10.)
}
const DEG: i32 = 1000;
const TURN: i32 = 360 * DEG;
const MAX_POINTS: usize = 3_000_000;

#[derive(Default)]
struct Grid {
    // Angles in 10^-3 degrees to merge duplicate +/-180 and 0/360 seams.
    values: BTreeMap<(i32, i32), Gains>,
    polarized: Option<bool>,
}
impl Grid {
    fn add(&mut self, theta: f64, phi: f64, g: Gains, hv: bool) -> Result<(), String> {
        if !(-180.00001..=180.00001).contains(&theta)
            || !phi.is_finite()
            || phi.abs() > 720.
            || g.iter().any(|x| !x.is_finite() || *x < 0.)
        {
            return Err("Invalid direction or non-finite field power.".into());
        }
        if self.values.len() >= MAX_POINTS {
            return Err("Too many angular samples in one pattern.".into());
        }
        if self.polarized.replace(hv).is_some_and(|v| v != hv) {
            return Err("Inconsistent polarization columns.".into());
        }
        let theta_key = (theta.abs() * DEG as f64).round() as i32;
        let az = phi + if theta < 0. { 180. } else { 0. };
        let key = (
            theta_key,
            ((az * DEG as f64).round() as i32).rem_euclid(TURN),
        );
        if let Some(old) = self.values.insert(key, g) {
            if (old[0] - g[0]).abs() > 1e-7 + 0.025 * old[0].max(g[0]) {
                return Err("Conflicting power at the same angle. Export a single excitation and include frequency for each sweep.".into());
            }
        }
        Ok(())
    }

    fn finish(self, format: &'static str, mhz: f64, scale: Scale) -> Result<Imported, String> {
        if !mhz.is_finite() || mhz <= 0. {
            return Err("A positive design frequency is required.".into());
        }
        let theta: Vec<_> = self
            .values
            .keys()
            .map(|k| k.0)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let phi: Vec<_> = self
            .values
            .keys()
            .map(|k| k.1)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let full = theta.last() == Some(&(180 * DEG));
        let end = if full { 180 } else { 90 };
        if theta.first() != Some(&0)
            || theta.last() != Some(&(end * DEG))
            || !theta.contains(&(90 * DEG)) && !full
            || phi.len() < 3
        {
            return Err("Export a complete 3D grid spanning all azimuths and at least the upper hemisphere (theta 0–90° or 0–180°). A single cut cannot define an antenna.".into());
        }
        // Include the wrap interval. Do not silently tile a partial angular cut.
        let mut gaps: Vec<_> = phi.windows(2).map(|a| a[1] - a[0]).collect();
        gaps.push(TURN + phi[0] - phi[phi.len() - 1]);
        gaps.sort_unstable();
        if gaps[gaps.len() - 1] > gaps[gaps.len() / 2] * 2 + 5 || gaps[gaps.len() - 1] > 180 * DEG {
            return Err("Incomplete azimuth coverage. Export a full 360° pattern.".into());
        }
        let n = theta
            .len()
            .checked_mul(phi.len())
            .filter(|n| *n <= MAX_POINTS)
            .ok_or("Angular grid too large")?;
        let mut p = Vec::with_capacity(n);
        for t in &theta {
            let pole = if *t == 0 || *t == 180 * DEG {
                self.values.range((*t, 0)..=(*t, TURN)).next().map(|x| x.1)
            } else {
                None
            };
            for a in &phi {
                p.push(*self.values.get(&(*t, *a)).or(pole).ok_or(
                    "Missing direction in the angular grid. Export a rectangular pattern.",
                )?);
            }
        }
        let peak = p.iter().map(|v| v[0]).fold(0., f64::max);
        if peak <= 0. {
            return Err("Empty radiation pattern.".into());
        }
        let mut notes = vec![format!(
            "{} polar angles × {} azimuths. Interpolated in linear power on the 1° Trayzers grid.",
            theta.len(),
            phi.len()
        )];
        let norm = match scale {
            Scale::Gain => 1.,
            Scale::Directivity => {
                notes.push(LOSSLESS.into());
                1.
            }
            Scale::Dmax(x) => {
                notes.push(LOSSLESS.into());
                x / peak
            }
            Scale::Watts(w) => {
                notes.push(format!(
                    "Peak complex electric field referenced to {w} W accepted power."
                ));
                2. * PI / (crate::antenna::model::ETA0 * w)
            }
            Scale::Normalize => {
                if !full {
                    return Err(
                        "Specify accepted power (W) for an HFSS file without a complete sphere."
                            .into(),
                    );
                }
                notes.push(LOSSLESS.into());
                let mut sum = 0.;
                for (it, ts) in theta.windows(2).enumerate() {
                    let dz = (ts[0] as f64 / DEG as f64).to_radians().cos()
                        - (ts[1] as f64 / DEG as f64).to_radians().cos();
                    let k = phi.len();
                    for j in 0..k {
                        let j2 = (j + 1) % k;
                        let da = (phi[j2] - phi[j]).rem_euclid(TURN) as f64 / TURN as f64;
                        let at = |t: usize, i: usize| p[t * k + i][0];
                        sum += dz * da * (at(it, j) + at(it, j2) + at(it + 1, j) + at(it + 1, j2))
                            / 8.;
                    }
                }
                1. / sum
            }
        };
        if !(norm > 0. && (peak * norm).is_finite() && peak * norm > 0.) {
            return Err("Invalid power normalization.".into());
        }
        let mut pattern = Pattern::empty(mhz, 90 - end);
        let az: Vec<_> = (0..360).map(|a| bracket(&phi, a * DEG)).collect();
        for el in pattern.el_min_deg..=90 {
            let (i0, i1, ft) = bracket(&theta, (90 - el) * DEG);
            for (a, &(j0, j1, fa)) in az.iter().enumerate() {
                let idx = pattern.index(el, a as i32);
                let gain = |k: usize| {
                    let row = |i: usize| {
                        (1. - fa) * p[i * phi.len() + j0][k] + fa * p[i * phi.len() + j1][k]
                    };
                    db(norm * ((1. - ft) * row(i0) + ft * row(i1)))
                };
                pattern.total[idx] = gain(0);
                pattern.vertical[idx] = gain(1);
                pattern.horizontal[idx] = gain(2);
            }
        }
        let polarized = self.polarized == Some(true);
        if !polarized {
            notes.push(
                "Uses total gain only. Separate horizontal and vertical powers were unavailable."
                    .into(),
            )
        }
        Ok(Imported {
            format,
            pattern,
            polarized,
            notes,
        })
    }
}
#[derive(Clone, Copy)]
enum Scale {
    Gain,
    Directivity,
    Dmax(f64),
    Watts(f64),
    Normalize,
}
const LOSSLESS:&str="Directivity used as gain assuming 100% radiation efficiency. Export absolute gain to include antenna losses.";
fn bracket(xs: &[i32], x: i32) -> (usize, usize, f64) {
    let i = xs.partition_point(|v| *v <= x);
    let lo = (i + xs.len() - 1) % xs.len();
    if xs[lo] == x {
        return (lo, lo, 0.);
    }
    let hi = i % xs.len();
    (
        lo,
        hi,
        (x - xs[lo]).rem_euclid(TURN) as f64 / (xs[hi] - xs[lo]).rem_euclid(TURN) as f64,
    )
}
