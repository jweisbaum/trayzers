//! SAMI2 EUVAC absorption and four-line nighttime photoionization.
//! Rates are per neutral atom per second, in [H,O,NO,O2,He,N2,N] order.
use crate::{chemistry::InvalidState, inputs::Drivers, photo_kernel::*};
pub const NZ: usize = 101;
pub struct Photoionization {
    kernel: PhotoKernel,
}
impl Default for Photoionization {
    fn default() -> Self {
        Self::new()
    }
}
impl Photoionization {
    pub fn new() -> Self {
        Self {
            kernel: PhotoKernel::new(),
        }
    }
    pub fn evaluate_field(
        &mut self,
        drivers: Drivers,
        altitude_km: &[f64; NZ],
        temperature_k: &[f64; NZ],
        neutrals_cm3: &[[f64; 7]; NZ],
        cos_zenith: &[f64; NZ],
    ) -> Result<[[f64; 7]; NZ], InvalidState> {
        drivers.validate(false)?;
        for i in 0..NZ {
            if !altitude_km[i].is_finite()
                || !(85. ..=20000.).contains(&altitude_km[i])
                || !temperature_k[i].is_finite()
                || temperature_k[i] <= 0.
                || !cos_zenith[i].is_finite()
                || !(-1. ..=1.).contains(&cos_zenith[i])
                || neutrals_cm3[i].iter().any(|x| !x.is_finite() || *x < 0.)
            {
                return Err(InvalidState("invalid photoionization field"));
            }
        }
        let k = &mut self.kernel;
        for i in 0..NZ {
            k.m[ALTS + i] = altitude_km[i];
            k.m[TN + i] = temperature_k[i];
            k.m[COSCHICRIT + i] =
                (std::f64::consts::PI - (1. / (1. + altitude_km[i] / 6370.)).asin()).cos();
            for (j, &density) in neutrals_cm3[i].iter().enumerate() {
                k.m[DENN + i + NZ * j] = density;
            }
        }
        let p = 0.5 * (drivers.f107_previous_day + drivers.f107_mean);
        for (i, row) in EUVAC.iter().enumerate() {
            k.m[FLUX + i] = row[0] * (1. + row[1] * (p - 80.)).max(0.8) * 1e9;
        }
        let b = SCRATCH;
        k.m[b] = 1.;
        k.m[b + 1] = 1.;
        k.sf1026(FLUXNT, b, b + 1);
        k.m[b] = 2.;
        k.sf584(FLUXNT + NZ * 91, b, b + 1);
        k.m[b] = 3.;
        k.sf304(FLUXNT + 2 * NZ * 91, b, b + 1);
        k.m[b] = 4.;
        k.sf1216(FLUXNT + 3 * NZ * 91, b, b + 1);
        k.m[b + 2..b + 2 + NZ].copy_from_slice(cos_zenith);
        k.photprod(b + 2, b + 2 + NZ, b + 1);
        let out = std::array::from_fn(|i| std::array::from_fn(|j| k.m[b + 2 + NZ + i + j * NZ]));
        if out
            .iter()
            .flatten()
            .any(|x: &f64| !x.is_finite() || *x < 0.)
        {
            return Err(InvalidState("non-finite or negative photoionization rate"));
        }
        Ok(out)
    }
}
