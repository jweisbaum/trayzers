//! Far-field gain pattern of a solved antenna model, and its binary file.
//!
//! The grid is 1° in elevation and azimuth. Elevation runs from `el_min_deg`
//! (0 over ground, −90 in free space) to +90 inclusive; azimuth is the model
//! azimuth φ, 0..359, measured from +x towards +y. Values are dBi.

use num_complex::Complex64;
use std::io::{Read, Write};

pub const N_AZ: usize = 360;
/// Floor for gains that are effectively zero (nulls), dBi.
pub const GAIN_FLOOR_DBI: f32 = -60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub freq_mhz: f64,
    /// 0 for a model over ground, −90 for free space.
    pub el_min_deg: i32,
    /// Total gain, dBi, elevation-major: `total[(el - el_min) * N_AZ + az]`.
    pub total: Vec<f32>,
    /// Vertically polarised (E_θ) component, dBi.
    pub vertical: Vec<f32>,
    /// Horizontally polarised (E_φ) component, dBi.
    pub horizontal: Vec<f32>,
}

/// Everything the solver reports about a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Solution {
    pub pattern: Pattern,
    /// Feed-point impedance seen by each source, ohms, in source order.
    pub impedances: Vec<Complex64>,
    /// Power delivered by the sources, watts.
    pub input_power_w: f64,
    /// Radiated power over input power (1 for a lossless structure).
    pub efficiency: f64,
    /// Current unknowns in the solved system.
    pub unknowns: usize,
    /// What the solver approximated, one sentence each.
    pub notes: Vec<String>,
}

impl Pattern {
    pub fn n_el(&self) -> usize {
        (90 - self.el_min_deg) as usize + 1
    }

    pub fn empty(freq_mhz: f64, el_min_deg: i32) -> Self {
        let n = ((90 - el_min_deg) as usize + 1) * N_AZ;
        Self {
            freq_mhz,
            el_min_deg,
            total: vec![GAIN_FLOOR_DBI; n],
            vertical: vec![GAIN_FLOOR_DBI; n],
            horizontal: vec![GAIN_FLOOR_DBI; n],
        }
    }

    #[inline]
    pub fn index(&self, el_deg: i32, az_deg: i32) -> usize {
        let el = el_deg.clamp(self.el_min_deg, 90);
        let az = az_deg.rem_euclid(N_AZ as i32);
        (el - self.el_min_deg) as usize * N_AZ + az as usize
    }

    /// Total gain at a grid point, dBi.
    #[cfg(test)]
    pub fn at(&self, el_deg: i32, az_deg: i32) -> f32 {
        self.total[self.index(el_deg, az_deg)]
    }

    /// Bilinearly interpolated total gain, dBi. Elevations outside the grid clamp.
    pub fn gain(&self, el_deg: f64, az_deg: f64) -> f32 {
        self.interp(&self.total, el_deg, az_deg)
    }

    /// A constant total gain has no directional information to colour terrain by.
    pub fn is_isotropic(&self) -> bool {
        self.total.windows(2).all(|pair| pair[0] == pair[1])
    }

    /// Highest gain from the local horizon up to the zenith at one model azimuth.
    pub fn peak_gain_above(&self, horizon_deg: f64, az_deg: f64) -> f32 {
        // Between elevation rows gain is linear, so check the interpolated
        // horizon itself and each whole-degree row above it. Reuse the same
        // azimuth weights for the entire column.
        let horizon = horizon_deg.clamp(self.el_min_deg as f64, 90.0);
        let first = (horizon.floor() as i32 + 1 - self.el_min_deg) as usize;
        let az = az_deg.rem_euclid(360.0);
        let left = az.floor() as usize % N_AZ;
        let right = (left + 1) % N_AZ;
        let weight = az.fract() as f32;
        self.total
            .chunks_exact(N_AZ)
            .skip(first)
            .map(|row| row[left] * (1.0 - weight) + row[right] * weight)
            .fold(self.gain(horizon, az), f32::max)
    }

    fn interp(&self, grid: &[f32], el_deg: f64, az_deg: f64) -> f32 {
        let el = el_deg.clamp(self.el_min_deg as f64, 90.0);
        let e0 = el.floor();
        let fe = (el - e0) as f32;
        let az = az_deg.rem_euclid(360.0);
        let a0 = az.floor();
        let fa = (az - a0) as f32;
        let (e0, a0) = (e0 as i32, a0 as i32);
        let g = |e: i32, a: i32| grid[self.index(e, a)];
        let top = g(e0, a0) * (1.0 - fa) + g(e0, a0 + 1) * fa;
        let bottom = g(e0 + 1, a0) * (1.0 - fa) + g(e0 + 1, a0 + 1) * fa;
        top * (1.0 - fe) + bottom * fe
    }

    /// Peak total gain and where it is: (dBi, elevation, azimuth).
    /// Among equal maxima the upper hemisphere wins (a free-space dipole is
    /// symmetric, and the sky side is the one that matters here).
    pub fn peak(&self) -> (f32, i32, i32) {
        let mut best = (f32::NEG_INFINITY, 0, 0);
        let upper = ((-self.el_min_deg).max(0) as usize * N_AZ).min(self.total.len());
        let order = (upper..self.total.len()).chain(0..upper);
        for i in order {
            let g = self.total[i];
            if g > best.0 {
                best = (g, (i / N_AZ) as i32 + self.el_min_deg, (i % N_AZ) as i32);
            }
        }
        best
    }

    /// Total gain around the horizon at `el_deg`, one value per degree of azimuth.
    pub fn azimuth_cut(&self, el_deg: f64) -> Vec<f32> {
        (0..N_AZ).map(|a| self.gain(el_deg, a as f64)).collect()
    }

    /// Total gain in the vertical plane through model azimuth `az_deg`:
    /// 360 values indexed by the angle from the +az horizon up over the
    /// zenith and down the opposite side (0 = horizon at az, 90 = zenith,
    /// 180 = horizon at az + 180, 270 = nadir), with the ground half at the
    /// floor for models over ground.
    pub fn elevation_cut(&self, az_deg: f64) -> Vec<f32> {
        (0..360)
            .map(|k| {
                let k = k as f64;
                let (el, az) = if k <= 90.0 {
                    (k, az_deg)
                } else if k <= 270.0 {
                    (180.0 - k, az_deg + 180.0)
                } else {
                    (k - 360.0, az_deg)
                };
                if el < self.el_min_deg as f64 {
                    GAIN_FLOOR_DBI
                } else {
                    self.gain(el, az)
                }
            })
            .collect()
    }

    /// Elevation of the strongest lobe in the vertical plane at model azimuth `az_deg`.
    pub fn takeoff_angle(&self, az_deg: f64) -> f64 {
        let mut best = (f32::NEG_INFINITY, 0.0);
        for el in self.el_min_deg.max(0)..=90 {
            let g = self.gain(el as f64, az_deg);
            if g > best.0 {
                best = (g, el as f64);
            }
        }
        best.1
    }

    pub fn write_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
        w.write_all(MAGIC)?;
        w.write_all(&VERSION.to_le_bytes())?;
        w.write_all(&self.freq_mhz.to_le_bytes())?;
        w.write_all(&self.el_min_deg.to_le_bytes())?;
        w.write_all(&(self.total.len() as u32).to_le_bytes())?;
        for arr in [&self.total, &self.vertical, &self.horizontal] {
            for v in arr.iter() {
                w.write_all(&v.to_le_bytes())?;
            }
        }
        w.flush()
    }

    pub fn read_from(path: &std::path::Path) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind};
        let mut r = std::io::BufReader::new(std::fs::File::open(path)?);
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(Error::new(ErrorKind::InvalidData, "not a pattern file"));
        }
        let mut b4 = [0u8; 4];
        let mut b8 = [0u8; 8];
        r.read_exact(&mut b4)?;
        if u32::from_le_bytes(b4) != VERSION {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "unsupported pattern version",
            ));
        }
        r.read_exact(&mut b8)?;
        let freq_mhz = f64::from_le_bytes(b8);
        r.read_exact(&mut b4)?;
        let el_min_deg = i32::from_le_bytes(b4);
        r.read_exact(&mut b4)?;
        let n = u32::from_le_bytes(b4) as usize;
        if !(-90..=0).contains(&el_min_deg) || n != ((90 - el_min_deg) as usize + 1) * N_AZ {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "pattern grid size mismatch",
            ));
        }
        let mut read_arr = || -> std::io::Result<Vec<f32>> {
            let mut buf = vec![0u8; n * 4];
            r.read_exact(&mut buf)?;
            Ok(buf
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect())
        };
        let total = read_arr()?;
        let vertical = read_arr()?;
        let horizontal = read_arr()?;
        Ok(Self {
            freq_mhz,
            el_min_deg,
            total,
            vertical,
            horizontal,
        })
    }
}

const MAGIC: &[u8; 4] = b"AZAP";
const VERSION: u32 = 1;

/// Power ratio to dBi with the floor applied.
pub fn to_dbi(ratio: f64) -> f32 {
    if ratio <= 0.0 || !ratio.is_finite() {
        GAIN_FLOOR_DBI
    } else {
        (10.0 * ratio.log10()).max(GAIN_FLOOR_DBI as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_round_trip_and_lookup() {
        let mut p = Pattern::empty(14.1, 0);
        for el in 0..=90 {
            for az in 0..N_AZ as i32 {
                let i = p.index(el, az);
                p.total[i] = el as f32 * 0.1 + az as f32 * 0.01;
                p.vertical[i] = -1.0;
                p.horizontal[i] = -2.0;
            }
        }
        assert_eq!(p.n_el(), 91);
        assert!((p.gain(10.5, 20.5) - (1.05 + 0.205)).abs() < 1e-3);
        assert_eq!(p.at(5, 365), p.at(5, 5));
        let (g, el, az) = p.peak();
        assert_eq!((el, az), (90, 359));
        assert!((g - (9.0 + 3.59)).abs() < 1e-3);
        let dir = std::env::temp_dir().join(format!("trayzers_pattern_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.bin");
        p.write_to(&file).unwrap();
        let back = Pattern::read_from(&file).unwrap();
        assert_eq!(back, p);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn peak_above_horizon_interpolates_the_cutoff_and_wraps_azimuth() {
        let mut p = Pattern::empty(14.0, -90);
        p.total.fill(0.0);
        assert!(p.is_isotropic());
        for (el, az, dbi) in [(-1, 0, 20.), (5, 0, 10.), (5, 359, 6.), (90, 0, 4.)] {
            let i = p.index(el, az);
            p.total[i] = dbi;
        }
        assert!(!p.is_isotropic());
        assert_eq!(p.peak_gain_above(-1., 0.), 20.);
        assert_eq!(p.peak_gain_above(0., -0.5), 8.);
        assert_eq!(p.peak_gain_above(5.5, 359.5), 4.);
        assert_eq!(p.peak_gain_above(6., 359.5), 2.);
        assert_eq!(p.peak_gain_above(90., 0.), 4.);
    }

    #[test]
    fn peak_prefers_the_sky_on_ties() {
        let mut p = Pattern::empty(14.0, -90);
        for az in 0..N_AZ as i32 {
            let i = p.index(-40, az);
            p.total[i] = 2.0;
            let j = p.index(40, az);
            p.total[j] = 2.0;
        }
        assert_eq!(p.peak(), (2.0, 40, 0));
        let k = p.index(-40, 7);
        p.total[k] = 2.5;
        assert_eq!(p.peak(), (2.5, -40, 7));
    }

    #[test]
    fn elevation_cut_covers_both_sides() {
        let mut p = Pattern::empty(7.0, 0);
        let i = p.index(30, 0);
        p.total[i] = 5.0;
        let j = p.index(30, 180);
        p.total[j] = 2.0;
        let cut = p.elevation_cut(0.0);
        assert_eq!(cut.len(), 360);
        assert!((cut[30] - 5.0).abs() < 1e-6);
        assert!((cut[150] - 2.0).abs() < 1e-6);
        assert_eq!(cut[270], GAIN_FLOOR_DBI);
        assert_eq!(p.takeoff_angle(0.0), 30.0);
    }

    #[test]
    fn dbi_conversion() {
        assert!((to_dbi(1.0)).abs() < 1e-6);
        assert!((to_dbi(2.0) - 3.0103).abs() < 1e-3);
        assert_eq!(to_dbi(0.0), GAIN_FLOOR_DBI);
    }
}
