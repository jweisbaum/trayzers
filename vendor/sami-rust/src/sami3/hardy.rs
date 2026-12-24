//! EAVEKP, ELEKP (number flux), and HARDY_SAMI3 in hardy_sami3.f90.
use super::*;
use std::sync::LazyLock;

fn parse(data: &str) -> Vec<f64> {
    data.split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect()
}
static ENERGY: LazyLock<Vec<f64>> =
    LazyLock::new(|| parse(include_str!("../../reference/sami3-3.22/eavekp.inp")));
static FLUX: LazyLock<Vec<f64>> = LazyLock::new(|| {
    include_str!("../../reference/sami3-3.22/elekp.inp")
        .lines()
        .take(7 * 18)
        .enumerate()
        .filter(|(i, _)| i % 18 != 0)
        .flat_map(|(_, s)| parse(s))
        .collect()
});
static ATM: LazyLock<Vec<f64>> = LazyLock::new(|| {
    parse(include_str!(
        "../../reference/sami3-3.22/atm_params_int.inp"
    ))
});
static RANGE: LazyLock<Vec<f64>> =
    LazyLock::new(|| parse(include_str!("../../reference/sami3-3.22/lambda_zor.inp")));

struct Harmonics {
    energy: [(f64, f64); 6],
    flux: [(f64, f64); 8],
}
impl Harmonics {
    #[allow(clippy::approx_constant)] // ELEKP uses its own truncated pi.
    fn new(mlt: f64) -> Self {
        Self {
            energy: std::array::from_fn(|i| {
                (mlt * std::f64::consts::PI / 12. * (i + 1) as f64).sin_cos()
            }),
            flux: std::array::from_fn(|i| (3.14159265 * mlt / 12. * (i + 1) as f64).sin_cos()),
        }
    }
    fn spectrum(&self, kp: usize, lat: f64) -> (f64, f64) {
        let h = lat.abs().max(50.);
        let x = (h.min(89.) - 50.) / 20. - 1.;
        let x = x.signum() * x.abs().powf(2. / 3.);
        let mut y = [1.; 10];
        y[1] = x;
        for j in 2..10 {
            y[j] = 2. * x * y[j - 1] - y[j - 2];
        }
        let coef = &ENERGY[kp * 133 + 3..];
        let mut av = 0.;
        for (i, t) in y.into_iter().enumerate() {
            av += t * coef[i];
            for j in 1..=6 {
                let (s, c) = self.energy[j - 1];
                av += t * coef[i + j * 10] * s;
                av += t * coef[i + 60 + j * 10] * c;
            }
        }
        let row = &FLUX[kp * 17 * 7..];
        let [r0, h0, r1, h1, s0, s2] = std::array::from_fn(|i| {
            let mut v = row[i + 1] * 0.5;
            for j in 1..=8 {
                let (s, c) = self.flux[j - 1];
                v += c * row[7 * j + i + 1];
                v += s * row[7 * (j + 8) + i + 1];
            }
            v
        });
        let b1 = ((1. + (h1 - h0).exp()) / 2.).ln();
        let b2 = (2. / (1. + (h0 - h1).exp())).ln();
        let s1 = (r1 - r0 - s0 * (h1 - h0) + s0 * b1 - s2 * b2) / (b1 - b2);
        let mut eh = r0 + s0 * (h - h0);
        eh += (s1 - s0) * ((1. + (h - h0).exp()) / 2.).ln();
        eh += (s2 - s1) * ((1. + (h - h1).exp()) / (1. + (h0 - h1).exp())).ln();
        if h > h1 {
            eh = eh.max(
                [
                    7.07292, 7.02709, 7.00417, 6.98750, 6.68333, 6.82708, 6.49167,
                ][kp],
            );
        }
        (av.exp(), 10_f64.powf(eh.max(0.)))
    }
}

#[cfg(test)]
pub(super) fn spectrum(kp: usize, lat: f64, mlt: f64) -> (f64, f64) {
    Harmonics::new(mlt).spectrum(kp, lat)
}

pub(super) fn production(g: &Grid, t: Epoch, kp: f64, pool: &ThreadPool) -> Result<Vec<f64>> {
    let c = g.config;
    let n = c.points_per_line();
    let mut out = vec![0.; c.len()];
    // The seven Hardy bins run from Kp 0 through 6 and above.
    let bin = (kp.round() as usize).min(6);
    pool.install(|| {
        out.par_chunks_mut(c.plane())
            .enumerate()
            .try_for_each(|(k, sector)| {
                let lon = grid::longitude(k, c.longitudes);
                let harmonics = Harmonics::new((t.utc_seconds / 3600. + lon / 15.) % 24.);
                for (line, cells) in sector.chunks_exact_mut(n).enumerate() {
                    let q = line * n;
                    for north in [false, true] {
                        let lat = g.mesh.at(mesh::BLATS, q + if north { n - 1 } else { 0 });
                        let (energy, flux) = harmonics.spectrum(bin, lat);
                        let r = 4.57e-6 * energy.powf(1.75);
                        let start = (0..250)
                            .find(|i| ATM[5 * i + 1] >= r)
                            .ok_or(InvalidState("Hardy range outside atmosphere table"))?;
                        let r0 = r / ATM[5 * start + 2];
                        for offset in 0..if north { n / 2 } else { n / 2 - 1 } {
                            let i = if north { n - 1 - offset } else { offset };
                            let alt = g.mesh.at(mesh::ALTS, q + i);
                            if alt > 300. {
                                break;
                            }
                            let mut k = start;
                            while k > 0 && alt > ATM[5 * k] {
                                k -= 1
                            }
                            if k < start && r > 0. {
                                let idx = ((ATM[5 * k + 1] / r) * 250.) as usize;
                                if idx >= 250 {
                                    return Err(InvalidState("invalid Hardy range index"));
                                }
                                cells[i] = (energy / r0) / 0.035
                                    * RANGE[2 * idx + 1]
                                    * flux
                                    * ATM[5 * k + 4]
                                    / ATM[5 * start + 4];
                            }
                        }
                    }
                }
                Ok(())
            })
    })?;
    Ok(out)
}
