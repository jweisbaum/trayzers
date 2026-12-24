//! SAMI3 3.22 EUVAC/FISM and reference cubic Chapman-table interpolation.
use crate::{chemistry::InvalidState, inputs::Drivers, sami3_photo_kernel as k};
pub const NZ: usize = k::NZ;
#[allow(clippy::approx_constant)] // Preserve the reference terminator.
const REFERENCE_PI: f64 = 3.1415927;
const NX: usize = 2000;
const NY: usize = 1800;
const TABLE: &[u8] = include_bytes!("../reference/sami3-3.22/chapmanfnc.inp");
const _: [(); (NX + NY + NX * NY) * 8] = [(); TABLE.len()];
fn datum(i: usize) -> f64 {
    f64::from_le_bytes(TABLE[8 * i..8 * i + 8].try_into().unwrap())
}
fn weights(d: f64) -> [f64; 4] {
    let d1 = d + 1.;
    let d2 = 1. - d;
    let d3 = 2. - d;
    [
        1.5 * d * d * d - 2.5 * d * d + 1.,
        -0.5 * d1 * d1 * d1 + 2.5 * d1 * d1 - 4. * d1 + 2.,
        1.5 * d2 * d2 * d2 - 2.5 * d2 * d2 + 1.,
        -0.5 * d3 * d3 * d3 + 2.5 * d3 * d3 - 4. * d3 + 2.,
    ]
}
/// The zenith interpolation stencil is shared by the three neutral masses.
pub(crate) struct ChapmanAngle {
    offsets: [usize; 4],
    weights: [f64; 4],
}
impl ChapmanAngle {
    pub(crate) fn new(zenith_deg: f64) -> Self {
        let y = zenith_deg.clamp(1., 177.) / 0.1;
        let j = y as usize;
        Self {
            offsets: [j, j - 1, j + 1, j + 2].map(|r| NX + NY + NX * r),
            weights: weights((y - datum(NX + j)).abs()),
        }
    }
    pub(crate) fn evaluate(&self, x: f64) -> f64 {
        let x = x.clamp(1., 1997.);
        let i = x as usize;
        let wx = weights((x - datum(i)).abs());
        let wy = self.weights;
        let rows = self.offsets.map(|b| {
            datum(b + i) * wx[0]
                + datum(b + i - 1) * wx[1]
                + datum(b + i + 1) * wx[2]
                + datum(b + i + 2) * wx[3]
        });
        (wy[0] * rows[0] + wy[1] * rows[1] + wy[2] * rows[2] + wy[3] * rows[3])
            .exp()
            .min(1e22)
    }
}
pub(crate) fn chapman_unchecked(x: f64, zenith_deg: f64) -> f64 {
    ChapmanAngle::new(zenith_deg).evaluate(x)
}
pub fn chapman(x: f64, zenith_deg: f64) -> Result<f64, InvalidState> {
    if !x.is_finite() || x < 0. || !zenith_deg.is_finite() || !(0. ..=180.).contains(&zenith_deg) {
        return Err(InvalidState("invalid Chapman table argument"));
    }
    let value = chapman_unchecked(x, zenith_deg);
    if !value.is_finite() || value < 0. {
        return Err(InvalidState("invalid Chapman table value"));
    }
    Ok(value)
}
#[derive(Clone, Copy, Debug)]
pub enum SolarEuv<'a> {
    Euvac,
    /// Exactly 105 band-integrated photon fluxes in cm^-2 s^-1, in SAMI3 order.
    Fism(&'a [f64]),
}
pub struct Photoionization {
    kernel: k::PhotoKernel,
}
impl Default for Photoionization {
    fn default() -> Self {
        Self::new()
    }
}
impl Photoionization {
    pub fn new() -> Self {
        Self {
            kernel: k::PhotoKernel::new(),
        }
    }
    pub fn evaluate_field(
        &mut self,
        drivers: Drivers,
        source: SolarEuv<'_>,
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
                || neutrals_cm3[i].iter().any(|v| !v.is_finite() || *v < 0.)
            {
                return Err(InvalidState("invalid SAMI3 photoionization field"));
            }
        }
        let k = &mut self.kernel;
        match source {
            SolarEuv::Euvac => {
                k.m[k::LFISM] = 0.;
                let p = 0.5 * (drivers.f107_previous_day + drivers.f107_mean);
                for (i, row) in k::EUVAC.iter().enumerate() {
                    k.m[k::FLUX_EUVAC + i] = row[0] * (1. + row[1] * (p - 80.)).max(0.8) * 1e9;
                }
            }
            SolarEuv::Fism(spectrum) => {
                if spectrum.len() != 105 || spectrum.iter().any(|v| !v.is_finite() || *v < 0.) {
                    return Err(InvalidState(
                        "FISM requires 105 finite nonnegative photon-flux bands",
                    ));
                }
                k.m[k::LFISM] = 1.;
                k.m[k::FLUX_FISM..k::FLUX_FISM + 105].copy_from_slice(spectrum);
            }
        }
        for i in 0..NZ {
            k.m[k::ALTS + i] = altitude_km[i];
            k.m[k::TN + i] = temperature_k[i];
            k.m[k::CX + i] = cos_zenith[i];
            k.m[k::COSCHICRIT + i] =
                (REFERENCE_PI - (1. / (1. + altitude_km[i] / 6371.2)).asin()).cos();
            for (s, &density) in neutrals_cm3[i].iter().enumerate() {
                k.m[k::DENN + i + NZ * s] = density;
            }
        }
        let b = k::SCRATCH;
        k.m[b + 1] = 1.;
        k.m[b] = 1.;
        k.sf1026(k::FLUXNT, b, b + 1, b + 1);
        k.m[b] = 2.;
        k.sf584(k::FLUXNT + NZ * 91, b, b + 1, b + 1);
        k.m[b] = 3.;
        k.sf304(k::FLUXNT + 2 * NZ * 91, b, b + 1, b + 1);
        k.m[b] = 4.;
        k.sf1216(k::FLUXNT + 3 * NZ * 91, b, b + 1, b + 1);
        k.photprod(b + 2, b + 1, b + 1);
        let result = std::array::from_fn(|i| std::array::from_fn(|s| k.m[b + 2 + i + NZ * s]));
        if result
            .iter()
            .flatten()
            .any(|v: &f64| !v.is_finite() || *v < 0.)
        {
            return Err(InvalidState("invalid SAMI3 photoionization output"));
        }
        Ok(result)
    }
}
