//! SAMI3 Apex mapping and base vectors fitted to IGRF-14 at five-year epochs.
use crate::{
    apex_kernel as k,
    chemistry::InvalidState,
    igrf14::{ModelTime, EPOCHS},
    inputs::Position,
};
const TERMS: usize = 405;
// Fortran records: five i32 dimensions, f64 epochs and six coefficient blocks.
const TABLE: &[u8; 36 + 8 * EPOCHS * (1 + TERMS * 6)] =
    include_bytes!("../reference/igrf14/apexsh.dat");
fn coefficient(term: usize, epoch: usize, coord: usize) -> f64 {
    let i = 32 + 8 * (EPOCHS + term + TERMS * (epoch + EPOCHS * coord));
    f64::from_le_bytes(TABLE[i..i + 8].try_into().unwrap())
}
#[derive(Clone)]
pub struct Apex {
    kernel: k::ApexKernel,
}
pub struct Coordinates {
    pub quasi_latitude_deg: f64,
    pub quasi_longitude_deg: f64,
    pub modified_latitude_deg: f64,
    pub modified_longitude_deg: f64,
    pub f1: [f64; 2],
    pub f2: [f64; 2],
    pub f: f64,
    pub d_vectors: [[f64; 3]; 3],
    pub d: f64,
    pub e_vectors: [[f64; 3]; 3],
}
impl Apex {
    pub fn new(decimal_year: f64) -> Result<Self, InvalidState> {
        let time = ModelTime::new(decimal_year)?;
        let mut kernel = k::ApexKernel::new();
        let (lo, weight) = (time.lower, time.weight);
        for coord in 0..3 {
            for term in 0..TERMS {
                kernel.m[k::QCOEFF0 + term + TERMS * coord] = (1. - weight)
                    * coefficient(term, lo, coord)
                    + weight * coefficient(term, lo + 1, coord);
                kernel.m[k::GCOEFF0 + term + TERMS * coord] = (1. - weight)
                    * coefficient(term, lo, coord + 3)
                    + weight * coefficient(term, lo + 1, coord + 3);
            }
        }
        kernel.m[k::POLYNOMQ] = 1.;
        kernel.m[k::POLYNOMG] = 1.;
        kernel.m[k::ALTLASTQ] = -999.;
        kernel.m[k::ALTLASTG] = -999.;
        let b = k::SCRATCH;
        kernel.m[b] = 8.;
        kernel.alfbasisinit(b, b);
        Ok(Self { kernel })
    }
    /// Quasi-dipole coordinates alone, for fixed-height sampling. A sampler
    /// owns this workspace and does not require the derivative vectors.
    pub(crate) fn quasi_only(&mut self, p: Position) -> Result<[f64; 2], InvalidState> {
        p.validate()?;
        // Position::validate requires at least 85 km, above the 57 km
        // reference surface used by the full SAMI3 mapping.
        let b = k::SCRATCH;
        let a = &mut self.kernel;
        a.m[b..b + 4].copy_from_slice(&[p.latitude_deg, p.longitude_deg, p.altitude_km, 0.]);
        a.apxg2q(b, b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 8, b + 10);
        let q = [a.m[b + 4], a.m[b + 5]];
        if q.iter().any(|v| !v.is_finite() || *v == -9999.) {
            return Err(InvalidState("Apex mapping failed"));
        }
        Ok(q)
    }

    pub fn geographic_to_apex(
        &mut self,
        position: Position,
        reference_height_km: f64,
    ) -> Result<Coordinates, InvalidState> {
        position.validate()?;
        self.forward_grid(position, reference_height_km)
    }
    pub(crate) fn forward_grid(
        &mut self,
        position: Position,
        reference_height_km: f64,
    ) -> Result<Coordinates, InvalidState> {
        if !reference_height_km.is_finite()
            || reference_height_km < 0.
            || reference_height_km > position.altitude_km
        {
            return Err(InvalidState("invalid Apex reference height"));
        }
        let b = k::SCRATCH;
        let kernel = &mut self.kernel;
        kernel.m[b..b + 5].copy_from_slice(&[
            position.latitude_deg,
            position.longitude_deg,
            position.altitude_km,
            reference_height_km,
            1.,
        ]);
        kernel.apxg2all(
            b,
            b + 1,
            b + 2,
            b + 3,
            b + 4,
            b + 5,
            b + 6,
            b + 7,
            b + 8,
            b + 9,
            b + 11,
            b + 13,
            b + 14,
            b + 17,
            b + 20,
            b + 23,
            b + 24,
            b + 27,
            b + 30,
        );
        let v = &kernel.m[b..b + 33];
        if v[5..].iter().any(|x| !x.is_finite() || *x == -9999.) {
            return Err(InvalidState("Apex mapping failed"));
        }
        Ok(Coordinates {
            quasi_latitude_deg: v[5],
            quasi_longitude_deg: v[6],
            modified_latitude_deg: v[7],
            modified_longitude_deg: v[8],
            f1: [v[9], v[10]],
            f2: [v[11], v[12]],
            f: v[13],
            d_vectors: std::array::from_fn(|i| std::array::from_fn(|j| v[14 + 3 * i + j])),
            d: v[23],
            e_vectors: std::array::from_fn(|i| std::array::from_fn(|j| v[24 + 3 * i + j])),
        })
    }
    /// Map quasi-dipole coordinates to geodetic coordinates. Longitudes
    /// differing by whole rotations identify the same point.
    pub fn quasi_to_geographic(
        &mut self,
        latitude_deg: f64,
        longitude_deg: f64,
        altitude_km: f64,
        tolerance_deg: f64,
    ) -> Result<(Position, f64), InvalidState> {
        Position {
            latitude_deg,
            longitude_deg,
            altitude_km,
        }
        .validate()?;
        // APXQ2G's angular correction assumes a difference of at most one
        // turn from atan2. Passing 181.875° directly can reverse the sign
        // of a small positive correction just west of the magnetic seam.
        let mut signed = longitude_deg % 360.;
        if signed >= 180. {
            signed -= 360.;
        } else if signed < -180. {
            signed += 360.;
        }
        let (p, error) = self.inverse_grid(latitude_deg, signed, altitude_km, tolerance_deg)?;
        if error > tolerance_deg {
            return Err(InvalidState("inverse Apex mapping did not converge"));
        }
        Ok((p, error))
    }
    pub(crate) fn inverse_grid(
        &mut self,
        latitude_deg: f64,
        longitude_deg: f64,
        altitude_km: f64,
        tolerance_deg: f64,
    ) -> Result<(Position, f64), InvalidState> {
        if !tolerance_deg.is_finite() || tolerance_deg <= 0. || tolerance_deg > 1. {
            return Err(InvalidState("invalid inverse Apex tolerance"));
        }
        let b = k::SCRATCH;
        let kernel = &mut self.kernel;
        kernel.m[b..b + 4].copy_from_slice(&[
            latitude_deg,
            longitude_deg,
            altitude_km,
            tolerance_deg,
        ]);
        kernel.apxq2g(b, b + 1, b + 2, b + 3, b + 4, b + 5, b + 6);
        let position = Position {
            latitude_deg: kernel.m[b + 4],
            longitude_deg: kernel.m[b + 5],
            altitude_km,
        };
        if !(-90.0..=90.0).contains(&position.latitude_deg) || !position.longitude_deg.is_finite() {
            return Err(InvalidState("invalid inverse Apex position"));
        }
        let error = kernel.m[b + 6];
        if !error.is_finite() || error < 0. {
            return Err(InvalidState("inverse Apex mapping did not converge"));
        }
        Ok((position, error))
    }
}
