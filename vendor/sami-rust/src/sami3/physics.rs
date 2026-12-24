//! Inner loops of PHOTPROD and UPDATE. Keep the constant spectral coefficients
//! together and visit a Coulomb pair once, accumulating in the source order.
use super::column::*;
use crate::chemistry::MASS_AMU;

pub(super) struct Band {
    absorption: [f64; 3],
    ionization: [f64; 5],
    flux: f64,
}
const DAY: [usize; 5] = [6, 1, 4, 5, 3];

const LANES: usize = 8;

/// Independent positions share each band's coefficients. The sum in each
/// lane follows the original spectrum order, with no horizontal reduction.
fn daylight(mass: [[f64; 3]; LANES], bands: &[Band]) -> [[f64; LANES]; 5] {
    let mut rates = [[0.; LANES]; 5];
    for band in bands {
        let a = band.absorption;
        let flux = mass.map(|m| {
            let tau = m[0] * a[0] + m[1] * a[1] + m[2] * a[2];
            band.flux * (-tau.min(22.)).exp()
        });
        for (sum, cross) in rates.iter_mut().zip(band.ionization) {
            for lane in 0..LANES {
                sum[lane] += cross * flux[lane];
            }
        }
    }
    rates
}

impl Column {
    /// RTRYDS, with the two forward recurrences in scalar locals and a
    /// reverse integer sweep. Preserve the separate final division.
    pub(super) fn tridiagonal(&mut self, [a, b, c, d, x]: [usize; 5], n: usize) {
        let (u, v) = (self.o[LOCAL_ALFA], self.o[LOCAL_BETA]);
        let m = &mut self.m;
        let rb = 1. / m[b];
        let mut alpha = -m[c] * rb;
        let mut beta = m[d] * rb;
        m[u] = alpha;
        m[v] = beta;
        let last = n - 1;
        for i in 1..last {
            let k = m[a + i];
            let z = 1. / (m[b + i] + k * alpha);
            alpha = -m[c + i] * z;
            beta = (m[d + i] - k * beta) * z;
            m[u + i] = alpha;
            m[v + i] = beta;
        }
        let mut value = (m[d + last] - m[a + last] * beta) / (m[b + last] + m[a + last] * alpha);
        m[x + last] = value;
        for i in (0..last).rev() {
            value = value * m[u + i] + m[v + i];
            m[x + i] = value;
        }
    }

    pub(super) fn bands(&self) -> Vec<Band> {
        let (n, absorption, ionization, flux) = if self.m[LFISM] != 0. {
            (105, SIGABSDT_FISM, SIGIDT_FISM, FLUX_FISM)
        } else {
            (37, SIGABSDT_EUVAC, SIGIDT_EUVAC, FLUX_EUVAC)
        };
        (0..n)
            .map(|l| Band {
                absorption: std::array::from_fn(|s| self.m[absorption + n * s + l]),
                ionization: DAY.map(|s| self.m[ionization + n * s + l]),
                flux: self.m[flux + l],
            })
            // No contribution to any of the five daytime species.
            .filter(|b| b.flux != 0. && b.ionization.iter().any(|&v| v != 0.))
            .collect()
    }

    #[inline]
    pub(super) fn photon_columns(&self, nz: usize, z: usize, angle: f64) -> [f64; 3] {
        const HCOF: f64 = 1e-5 * 1.38044e-16 / (980.665 * 1.67252e-24 * (6371.2 * 6371.2));
        let h = self.m[self.o[ALTS] + z];
        let rp = h + 6371.2;
        let base = HCOF * self.m[self.o[TN] + z] * (rp * rp);
        let chapman = crate::sami3_photo::ChapmanAngle::new(57.29578 * angle);
        [1, 5, 3].map(|s| {
            let scale = base / MASS_AMU[s];
            let ch = chapman.evaluate(rp / scale);
            self.m[self.o[DENN] + nz * s + z] * scale * ch * 1e5
        })
    }
    #[inline]
    pub(super) fn photo_factor(&self, z: usize) -> f64 {
        let h = self.m[self.o[ALTS] + z];
        1. + if h > 200. {
            0.2
        } else if h >= 140. {
            (-(h - 140.) / 37.).exp()
        } else {
            (-(h - 140.) / 14.).exp()
        }
    }

    // Form the host part of the field equations without waiting for a GPU
    // reply. The device adds daylight, chemistry and ion-pair terms once.
    pub(super) fn field_background(&mut self, n: usize, night: &[f64]) {
        for key in [LOCAL_CHLOSS, LOCAL_CHPROD] {
            self.m[self.o[key]..][..7 * n].fill(0.);
        }
        for z in 0..n {
            let angle = self.m[self.o[CX] + z].acos();
            self.finish_photons(n, self.o[LOCAL_PHPRODR], z, angle, night, [0.; 7]);
        }
    }

    // Keep electron heating in f64. The host has already evaluated nightglow.
    #[cfg(feature = "wgpu")]
    pub(super) fn add_daylight(&mut self, n: usize, z: usize, rates: &[f32]) {
        let factor = self.photo_factor(z);
        for (s, &rate) in DAY.into_iter().zip(rates) {
            let scale = match s {
                1 | 5 => factor,
                3 => 1.2,
                _ => 1.,
            };
            self.m[self.o[LOCAL_PHPRODR] + z + n * s] += rate as f64 * scale;
        }
    }

    #[cfg(feature = "wgpu")]
    pub(super) fn source_table(&self) -> Vec<f32> {
        let mut table = Vec::from(MASS_AMU.map(|a| a as f32));
        for a in MASS_AMU {
            table.extend(MASS_AMU.map(|b| ((b / a) / (a + b)).sqrt() as f32));
        }
        for band in self.bands() {
            table.extend(band.absorption.map(|a| a as f32));
            table.push(band.flux as f32);
            table.extend(band.ionization.map(|x| x as f32));
        }
        table
    }

    pub(super) fn photons(&mut self, nz: usize, output: usize, night: &[f64], bands: &[Band]) {
        let mut first = 0;
        while first < nz {
            // Preserve the inexpensive scalar path through shadow. Start
            // each group at a lit cell instead of evaluating dark groups.
            let cx = self.m[self.o[CX] + first];
            if cx < self.m[self.o[COSCHICRIT] + first] {
                self.finish_photons(nz, output, first, cx.acos(), night, [0.; 7]);
                first += 1;
                continue;
            }
            let width = (nz - first).min(LANES);
            let mut angles = [0.; LANES];
            let mut masses = [[0.; 3]; LANES];
            let mut factors = [0.; LANES];
            for lane in 0..width {
                let z = first + lane;
                let cx = self.m[self.o[CX] + z];
                angles[lane] = cx.acos();
                if cx >= self.m[self.o[COSCHICRIT] + z] {
                    masses[lane] = self.photon_columns(nz, z, angles[lane]);
                    factors[lane] = self.photo_factor(z);
                }
            }
            let day = daylight(masses, bands);
            for lane in 0..width {
                let z = first + lane;
                let angle = angles[lane];
                let mut rate = [0.; 7];
                // A zero factor means this position is in shadow. Ignore its
                // dummy spectral lane, even in tiles crossing the terminator.
                let factor = factors[lane];
                if factor != 0. {
                    for (s, values) in DAY.into_iter().zip(&day) {
                        rate[s] = values[lane];
                    }
                    rate[1] *= factor;
                    rate[5] *= factor;
                    rate[3] *= 1.2;
                }
                self.finish_photons(nz, output, z, angle, night, rate);
            }
            first += width;
        }
    }

    #[inline]
    fn finish_photons(
        &mut self,
        nz: usize,
        output: usize,
        z: usize,
        angle: f64,
        night: &[f64],
        mut rate: [f64; 7],
    ) {
        let theta = angle / 0.01745329;
        let first = (theta as usize).saturating_sub(91);
        let del = theta.fract();
        for l in 0..4 {
            let ix = z + nz * (first + 91 * l);
            let flux = if theta < 91. {
                night[ix]
            } else {
                night[ix] * (1. - del) + night[ix + nz] * del
            };
            for s in [1, 5, 2, 3] {
                rate[s] += self.m[SIGINT + 4 * s + l] * flux;
            }
        }
        for (s, r) in rate.into_iter().enumerate() {
            self.m[output + z + nz * s] = if self.m[ION_ON + s] != 0. { r } else { 0. };
        }
    }

    pub(super) fn ion_collisions(&mut self, nz: usize, nuint: usize, sumnuj: usize) {
        self.pairs::<false>(nz, nuint, sumnuj)
    }

    /// Keep the 7 by 7 matrix only when diagnostic output was requested.
    pub(super) fn pairs<const STORE: bool>(&mut self, nz: usize, nuint: usize, sumnuj: usize) {
        let active = std::array::from_fn(|s| self.m[ION_ON + s] != 0.);
        if active == [true; 7] {
            self.pair_sums::<STORE, true>(nz, nuint, sumnuj, active);
        } else {
            self.pair_sums::<STORE, false>(nz, nuint, sumnuj, active);
        }
    }

    fn pair_sums<const STORE: bool, const ALL: bool>(
        &mut self,
        nz: usize,
        nuint: usize,
        sumnuj: usize,
        active: [bool; 7],
    ) {
        let m = MASS_AMU;
        let factors = m.map(|a| m.map(|b| ((b / a) / (a + b)).sqrt()));
        for z in 0..nz {
            let load = |var: usize| -> [f64; 7] {
                std::array::from_fn(|i| self.m[self.o[var] + z + nz * i])
            };
            let t = load(TI);
            let v = load(VSI);
            let d = load(DENI);
            let scale = t.map(|x| x.powi(3).sqrt());
            let charge: [f64; 7] = std::array::from_fn(|i| d[i] * 11604. / t[i]);
            let mut total = [0.; 7];
            let mut momentum = [0.; 7];
            for i in 0..7 {
                if !ALL && !active[i] {
                    continue;
                }
                for j in (i + 1)..7 {
                    if !ALL && !active[j] {
                        continue;
                    }
                    let a = (m[i] + m[j]) * 11604. / (m[i] * t[j] + m[j] * t[i]);
                    let log_factor = 0.092 * (23. - (a * (charge[i] + charge[j]).sqrt()).ln());
                    let ij = log_factor * factors[i][j] * d[j] / scale[i];
                    let ji = log_factor * factors[j][i] * d[i] / scale[j];
                    if STORE {
                        self.m[self.o[LOCAL_NUIJ] + z + nz * (i + 7 * j)] = ij;
                        self.m[self.o[LOCAL_NUIJ] + z + nz * (j + 7 * i)] = ji;
                    }
                    total[i] += ij;
                    total[j] += ji;
                    momentum[i] += ij * v[j];
                    momentum[j] += ji * v[i];
                }
                let q = z + nz * i;
                self.m[self.o[SUMVSI] + q] = momentum[i];
                self.m[sumnuj + q] = total[i] + self.m[nuint + q];
                self.m[self.o[NUIN_TOT] + q] = self.m[nuint + q];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scalar_sweeps_match_literal_rtryds() {
        for n in [32, 40, 64, 304, 1024] {
            let mut column = Column::new(n, 1, 1);
            let a = column.o[FLUXNT];
            let [a, b, c, d, x] = std::array::from_fn(|j| a + n * j);
            for i in 0..n {
                let t = (i as f64 * 0.321).sin();
                column.m[a + i] = -0.5 + 0.1 * t;
                column.m[b + i] = 1.1 + t * t;
                column.m[c + i] = -0.4 + 0.2 * t;
                column.m[d + i] = t * 1e6;
            }
            column.rtryds(a, b, c, d, x, n as f64);
            let reference = column.m[x..x + n].to_vec();
            column.tridiagonal([a, b, c, d, x], n);
            assert_eq!(reference, column.m[x..x + n]);
        }
    }

    #[test]
    fn packed_spectra_match_literal_photprod() {
        // Cover a full group, a short tail, and a mix of illuminated and
        // shadowed cells. Exercise both spectra with and without all ions.
        for (n, all) in [(40, true), (43, true), (37, false), (304, false)] {
            let mut col = Column::new(n, 1, 1);
            col.m[AMN..AMN + 7].copy_from_slice(&MASS_AMU);
            col.m[ION_ON..ION_ON + 7].fill(1.);
            if !all {
                col.m[ION_ON + 3] = 0.;
                col.m[ION_ON + 4] = 0.;
            }
            for z in 0..n {
                let angle = [0., 83.7, 89.9, 90., 90.7, 91., 92.25, 105.7, 170., 180.][z % 10];
                let h = [95., 140., 187., 500.][(z / 10) % 4];
                col.m[col.o[CX] + z] = f64::cos(f64::to_radians(angle));
                col.m[col.o[COSCHICRIT] + z] = -0.2;
                col.m[col.o[ALTS] + z] = h;
                col.m[col.o[TN] + z] = 500. + h;
                for s in 0..7 {
                    col.m[col.o[DENN] + s * n + z] = 1e10 * (s + 1) as f64;
                }
            }
            let night: Vec<_> = (0..364 * n).map(|i| 1e8 + i as f64 * 1234.).collect();
            let f = col.o[FLUXNT];
            col.m[f..f + night.len()].copy_from_slice(&night);
            let output = col.o[LOCAL_PHPRODR];
            for (mode, flux, count) in [(0., FLUX_EUVAC, 37), (1., FLUX_FISM, 105)] {
                col.m[LFISM] = mode;
                for l in 0..count {
                    col.m[flux + l] = if all || l % 4 != 0 {
                        1e8 * (l + 1) as f64
                    } else {
                        0.
                    };
                }
                let mut reference = col.clone();
                reference.photprod(output, 1., 1.);
                let bands = col.bands();
                col.photons(n, output, &night, &bands);
                assert_eq!(
                    &col.m[output..output + 7 * n],
                    &reference.m[output..output + 7 * n]
                );
            }
        }
    }
}
