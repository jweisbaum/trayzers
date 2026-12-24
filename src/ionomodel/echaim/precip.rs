//! Auroral precipitation, as E-CHAIM's `calcPrecip.c`, `energyFluxModel.c`
//! and `energyFunctions.c` compute it: mean energy and energy flux of the
//! precipitating electrons from AE-binned statistical maps in AACGM latitude
//! and MLT (`PRECIP_DB.db`), a Maxwellian-like spectrum from 10 eV to
//! 400 keV, the ionisation rate of Fang et al. (2010) in an NRLMSISE-00
//! atmosphere, and an effective recombination coefficient. The result is
//! q/alpha (cm^-6), which the profile adds to the square of the density.
//!
//! Only the AE-driven maps are embedded; the C turns to PC-driven maps when
//! AE is unknown but PC is known, which the app never is. With neither, the
//! C (and this port) use AE = 117.7.

use super::msis;
use super::{Indices, PRECIP_AE_SUBSTITUTE};

const PRECIP_BIN: &[u8] = include_bytes!("../../../assets/echaim_precip.bin");

const NAE: usize = 23;
const NMLT: usize = 50;
const NMLAT: usize = 100;
const NEN: usize = 90;

pub struct Precip {
    msis: msis::Params,
    ae_means: [f64; NAE],
    /// MLT of each column as the C searches it (first and last moved by -24 and +24 h).
    mlts: [f64; NMLT],
    mlats: [f64; NMLAT],
    /// `[bin][row (mlat)][column (mlt)]`.
    energy: Vec<f32>,
    flux: Vec<f32>,
    /// Energy nodes (keV), quadrature weights and the coefficients c[0..8] of
    /// the ionisation function at each energy.
    en: [f64; NEN],
    wt: [f64; NEN],
    cc: [[f64; 8]; NEN],
    /// ln(2 / E).
    ln2e: [f64; NEN],
}

/// What the precipitation part needs to know of a place.
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    pub mlat: f64,
    pub mlt: f64,
    pub t: [i32; 6],
    pub doy: f64,
    pub ind: Indices,
}

/// The precipitation at a place: spectrum and the neutral-atmosphere inputs.
#[derive(Clone, Debug)]
pub struct Point {
    /// Differential number flux at each energy node, or none below the C's 0.05 erg cm^-2 s^-1 cut.
    flux: Option<[f64; NEN]>,
    input: msis::Input,
    lat: f64,
}

/// q/alpha at a set of heights, for integrals.
pub struct Table {
    h: Vec<f64>,
    q: Vec<f64>,
}

impl Table {
    /// Interpolated in log between nodes (linearly next to zero); 0 outside.
    pub fn at(&self, h: f64) -> f64 {
        let (hs, qs) = (&self.h, &self.q);
        if !(h >= hs[0] && h <= hs[hs.len() - 1]) {
            return 0.0;
        }
        let i = hs.partition_point(|&x| x <= h).clamp(1, hs.len() - 1);
        let (h0, h1, q0, q1) = (hs[i - 1], hs[i], qs[i - 1], qs[i]);
        let f = (h - h0) / (h1 - h0);
        if q0 > 0.0 && q1 > 0.0 {
            (q0.ln() + f * (q1.ln() - q0.ln())).exp()
        } else {
            q0 + f * (q1 - q0)
        }
    }
}

const PIJ: [[f64; 8]; 4] = [
    [1.24616, 2.23976, 1.41754, 2.48775e-1, -4.65119e-1, 3.86019e-1, -6.45454e-1, 9.48930e-1],
    [1.45903, -4.22918E-7, 1.44597E-1, -1.50890E-1, -1.05081E-1, 1.75430E-3, 8.49555E-4, 1.97385E-1],
    [-2.42269e-1, 1.36458E-2, 1.70433E-2, 6.30894E-9, -8.95701E-2, -7.42960E-4, -4.28581E-2, -2.50660E-3],
    [5.95459e-2, 2.53332E-3, 6.39717E-4, 1.23707E-3, 1.22450E-2, 4.60881E-4, -2.99302E-3, -2.06938E-3],
];

fn min_ind(v: &[f64]) -> usize {
    let mut r = 0;
    for i in 1..v.len() {
        if v[i] < v[r] {
            r = i;
        }
    }
    r
}

/// The two nodes nearest a value: first the nearest, then the nearest of the rest.
fn two_nearest(nodes: &[f64], x: f64) -> (usize, usize) {
    let mut d: Vec<f64> = nodes.iter().map(|n| (n - x).abs()).collect();
    let a = min_ind(&d);
    d[a] = 1e6;
    (a, min_ind(&d))
}

impl Precip {
    pub fn embedded() -> Self {
        let b = PRECIP_BIN;
        assert!(&b[..4] == b"ECHP" && b.len() == 4 + 8 * (NAE + NMLT + NMLAT) + 4 * NAE * 2 * NMLAT * NMLT, "precipitation asset");
        let f64s = |at: usize, n: usize| -> Vec<f64> {
            b[at..at + 8 * n].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect()
        };
        let mut ae_means = [0.0; NAE];
        ae_means.copy_from_slice(&f64s(4, NAE));
        let mut mlts = [0.0; NMLT];
        mlts.copy_from_slice(&f64s(4 + 8 * NAE, NMLT));
        mlts[0] -= 24.0;
        mlts[NMLT - 1] += 24.0;
        let mut mlats = [0.0; NMLAT];
        mlats.copy_from_slice(&f64s(4 + 8 * (NAE + NMLT), NMLAT));
        let start = 4 + 8 * (NAE + NMLT + NMLAT);
        let all: Vec<f32> = b[start..].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let grid = NMLAT * NMLT;
        let mut energy = Vec::with_capacity(NAE * grid);
        let mut flux = Vec::with_capacity(NAE * grid);
        for k in 0..NAE {
            energy.extend_from_slice(&all[2 * k * grid..(2 * k + 1) * grid]);
            flux.extend_from_slice(&all[(2 * k + 1) * grid..(2 * k + 2) * grid]);
        }
        // `gauss_energy_spectrum`: nodes and weights (the flux shape is per place).
        let x = [
            -0.973906528517172, -0.865063366688985, -0.679409568299024, -0.433395394129247, -0.148874338981631,
            0.148874338981631, 0.433395394129247, 0.679409568299024, 0.865063366688985, 0.973906528517172,
        ];
        let w = [
            0.066671344308688, 0.149451349150580, 0.219086362515982, 0.269266719309996, 0.295524224714753,
            0.295524224714753, 0.269266719309996, 0.219086362515982, 0.149451349150580, 0.066671344308688,
        ];
        let er = [0.01f64.log10(), 400.0f64.log10()];
        let mut erange = [0.0; 10];
        for (i, e) in erange.iter_mut().enumerate() {
            *e = 10f64.powf(i as f64 / 9.0 * (er[1] - er[0]) + er[0]);
        }
        let mut en = [0.0; NEN];
        let mut wt = [0.0; NEN];
        for i in 0..9 {
            for j in 0..10 {
                en[i * 10 + j] = ((x[j] + 1.0) / 2.0) * (erange[i + 1] - erange[i]) + erange[i];
                wt[i * 10 + j] = 0.5 * w[j] * (erange[i + 1] - erange[i]);
            }
        }
        let mut cc = [[0.0; 8]; NEN];
        for (el, c) in cc.iter_mut().enumerate() {
            let le = en[el].ln();
            for (i, ci) in c.iter_mut().enumerate() {
                let mut pij = 0.0;
                for (j, row) in PIJ.iter().enumerate() {
                    pij += row[i] * le.powi(j as i32);
                }
                *ci = pij.exp();
            }
        }
        let ln2e = en.map(|e| (2.0 / e).ln());
        Self { msis: msis::Params::embedded(), ae_means, mlts, mlats, energy, flux, en, wt, cc, ln2e }
    }

    /// `energyFluxModel` and the set-up of `calcPrecip` at a place.
    pub fn point(&self, pl: Place) -> Option<Point> {
        let ind = pl.ind;
        let mut val = ind.ae;
        if val > 1300.0 {
            val = 1300.0;
        }
        if val.is_nan() {
            // The PC-driven maps are not embedded: AE unknown is taken as the C's
            // last resort whether or not PC is known.
            val = PRECIP_AE_SUBSTITUTE;
        }
        let (m1, m2) = two_nearest(&self.ae_means, val);
        let (ae1, ae2) = (self.ae_means[m1], self.ae_means[m2]);
        let (xt1, xt2) = two_nearest(&self.mlts, pl.mlt);
        let (yt1, yt2) = two_nearest(&self.mlats, pl.mlat);
        let (x1, x2, y1, y2) = (self.mlts[xt1], self.mlts[xt2], self.mlats[yt1], self.mlats[yt2]);
        let (mlt, mlat) = (pl.mlt, pl.mlat);
        let grid = NMLAT * NMLT;
        let at = |t: &[f32], bin: usize, row: usize, col: usize| t[bin * grid + row * NMLT + col] as f64;
        let bil = |t: &[f32], bin: usize| {
            let v = (1.0 / ((x2 - x1) * (y2 - y1)))
                * (at(t, bin, yt1, xt1) * (x2 - mlt) * (y2 - mlat)
                    + at(t, bin, yt1, xt2) * (mlt - x1) * (y2 - mlat)
                    + at(t, bin, yt2, xt1) * (x2 - mlt) * (mlat - y1)
                    + at(t, bin, yt2, xt2) * (mlt - x1) * (mlat - y1));
            if v.is_nan() || v < 0.0 {
                0.0
            } else {
                v
            }
        };
        let (en1, en2) = (bil(&self.energy, m1), bil(&self.energy, m2));
        let (fl1, fl2) = (bil(&self.flux, m1), bil(&self.flux, m2));
        let mut energy = en1 + (val - ae1) * (en2 - en1) / (ae2 - ae1);
        let mut eflux = fl1 + (val - ae1) * (fl2 - fl1) / (ae2 - ae1);
        if energy < 0.0 {
            energy = 0.0;
        }
        if eflux < 0.0 {
            eflux = 0.0;
        }
        let erg2ev = 6.2415e11;
        let ener_mean = energy / 2.0;
        let eflux_mean = eflux * erg2ev / 1000.0;
        let t = pl.t;
        let hr = t[3] as f64 + t[4] as f64 / 60.0 + t[5] as f64 / 3600.0;
        let sec = (t[5] as f64 + t[4] as f64 * 60.0 + t[3] as f64 * 3600.0) as i32 as f64;
        let input = msis::Input {
            doy: pl.doy as i64,
            sec,
            alt: 0.0,
            g_lat: pl.lat,
            g_long: pl.lon,
            lst: pl.lon * 24.0 / 360.0 + hr,
            f107a: ind.f10_81,
            f107: ind.f10,
            ap: if ind.ap8.is_nan() { 0.0 } else { ind.ap8 },
        };
        let flux = if eflux_mean / erg2ev * 1000.0 < 0.05 {
            None
        } else {
            let mut f = [0.0; NEN];
            let mut total = 0.0;
            for k in 0..NEN {
                f[k] = self.en[k] * (-self.en[k] / ener_mean).exp();
                total += f[k] * self.wt[k];
            }
            for v in f.iter_mut() {
                *v = *v / total * eflux_mean;
            }
            Some(f)
        };
        Some(Point { flux, input, lat: pl.lat })
    }

    /// q/alpha at a height, cm^-6 (0 at and above 400 km, as the C).
    pub fn q_over_alpha(&self, p: &Point, alt: f64) -> f64 {
        let Some(flux) = &p.flux else { return 0.0 };
        if !(alt < 400.0) {
            return 0.0;
        }
        let out = msis::gtd7(&self.msis, &msis::Input { alt, ..p.input });
        self.q_from(flux, p.lat, alt, &out)
    }

    /// `eion_rate` and the recombination coefficient of `calcPrecip`.
    fn q_from(&self, flux: &[f64; NEN], lat: f64, alt: f64, out: &msis::Output) -> f64 {
        let d5 = out.d[5];
        let n = out.d[0] + out.d[1] + out.d[2] + out.d[3] + out.d[4] + out.d[6] + out.d[7];
        let temp = out.t[1];
        let d2r = 0.017453292519943295769;
        let k = 1.38064852e-23;
        let g = (1.0 + 0.0053024 * (lat * d2r).sin().powi(2) - 0.0000058 * (2.0 * lat * d2r).sin()) * 9.780318
            - 0.000003085 * alt * 1000.0;
        let atm_mass = d5 / n / 1000.0;
        let sh = k * temp / atm_mass / g * 100.0;
        // y = (2 / E) (rho H / 6e-6)^0.7, its powers taken as exp(c ln y).
        let lbase = 0.7 * (d5 * sh / 6e-6).ln();
        let mut qtot = 0.0;
        for el in 0..NEN {
            // Nodes with no flux add nothing (the spectrum underflows to 0 at high energy).
            if flux[el] == 0.0 {
                continue;
            }
            let c = &self.cc[el];
            let ly = self.ln2e[el] + lbase;
            let ifunc = c[0] * (c[1] * ly - c[2] * (c[3] * ly).exp()).exp() + c[4] * (c[5] * ly - c[6] * (c[7] * ly).exp()).exp();
            qtot += ifunc * flux[el] * self.wt[el];
        }
        qtot = qtot / 35e-3 / sh;
        let alpha = 4.3e-6 * (-2.42e-2 * alt).exp() + 8.16e12 * (-0.524 * alt).exp();
        let alpha_ceil = if alt > 130.0 { 4.3e-6 * (-2.42e-2 * 130.0f64).exp() + 8.16e12 * (-0.524 * 130.0f64).exp() } else { alpha };
        let sigmoid = 1.0 / (1.0 + ((130.0 - alt) / 40.0).exp());
        let alpha2 = alpha * (1.0 - sigmoid) + sigmoid * alpha_ceil;
        let q = qtot / alpha2;
        if q.is_nan() {
            0.0
        } else {
            q
        }
    }

    /// q/alpha at fixed heights from 60 to 400 km.
    pub fn table(&self, p: &Point) -> Table {
        let mut h: Vec<f64> = (0..4).map(|i| 60.0 + 5.0 * i as f64).collect();
        h.extend((0..=30).map(|i| 80.0 + 4.0 * i as f64));
        h.extend((1..=8).map(|i| 200.0 + 25.0 * i as f64));
        let q = match &p.flux {
            None => vec![0.0; h.len()],
            Some(flux) => {
                let mut col = msis::Column::new(&self.msis, &p.input);
                h.iter().map(|&a| if a < 400.0 { self.q_from(flux, p.lat, a, &col.at(a)) } else { 0.0 }).collect()
            }
        };
        Table { h, q }
    }
}
