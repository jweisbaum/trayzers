//! Seven species and the 21 reactions of SAMI2 1.00 / SAMI3 3.22.
//! Internal units follow the reference: cm^-3, cm^3/s, kelvin.
//! Sources: reference/SAMI2-main/src/sami2-1.00.f (chemrate, recorate),
//! reference/sami3-3.22/chemistry.f90 and ichem.inp.
pub const SPECIES: usize = 7;
pub const H: usize = 0;
pub const O: usize = 1;
pub const NO: usize = 2;
pub const O2: usize = 3;
pub const HE: usize = 4;
pub const N2: usize = 5;
pub const N: usize = 6;
pub const MASS_AMU: [f64; 7] = [1., 16., 30., 32., 4., 28., 14.];
pub const POLARIZABILITY: [f64; 7] = [0.67, 0.79, 1.74, 1.59, 0.21, 1.76, 1.10];
/// (consumed ion, reacting neutral, produced ion), zero based.
pub const REACTIONS: [(usize, usize, usize); 21] = [
    (H, O, O),
    (HE, N2, N2),
    (HE, N2, N),
    (HE, O2, O),
    (HE, O2, O2),
    (N, O2, NO),
    (N, O2, O2),
    (N, O, O),
    (N, NO, NO),
    (O, H, H),
    (O, N2, NO),
    (O, O2, O2),
    (O, NO, NO),
    (N2, O, NO),
    (N2, O2, O2),
    (N2, O2, NO),
    (N2, NO, NO),
    (O2, N, NO),
    (O2, N, N),
    (O2, NO, NO),
    (O2, N2, NO),
];
#[derive(Debug, Clone, PartialEq)]
pub struct InvalidState(pub &'static str);
impl std::fmt::Display for InvalidState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for InvalidState {}
fn positive(x: f64) -> bool {
    x.is_finite() && x > 0.
}
/// Bimolecular reaction coefficients in the original species/reaction order.
pub fn rates(ti: &[f64; 7], tn: f64) -> Result<[f64; 21], InvalidState> {
    if !ti.iter().copied().all(positive) || !positive(tn) {
        return Err(InvalidState("temperatures must be finite and positive"));
    }
    let t = ti[O] / 300.;
    let oxygen_nitrogen = if ti[O] > 1700. {
        2.730e-12 - 1.155e-12 * t + 1.483e-13 * t * t
    } else {
        1.533e-12 - 5.920e-13 * t + 8.600e-14 * t * t
    };
    Ok([
        2.2e-11 * ti[H].sqrt(),
        3.5e-10,
        8.5e-10,
        8.0e-10,
        2.0e-10,
        2.0e-10,
        4.0e-10,
        1.0e-12,
        2.0e-11,
        2.5e-11 * tn.sqrt(),
        oxygen_nitrogen,
        2.820e-11 - 7.740e-12 * t + 1.073e-12 * t * t - 5.170e-14 * t.powi(3)
            + 9.650e-16 * t.powi(4),
        1.0e-12,
        1.4e-10 / t.powf(0.44),
        5.0e-11 / t.sqrt(),
        1.0e-14,
        3.3e-10,
        1.2e-10,
        2.5e-10,
        4.4e-10,
        5.0e-16,
    ])
}
/// Radiative and dissociative recombination coefficients in cm^3/s.
pub fn recombination(te: f64) -> Result<[f64; 7], InvalidState> {
    if !positive(te) {
        return Err(InvalidState(
            "electron temperature must be finite and positive",
        ));
    }
    let t = te / 300.;
    let a = 4.43e-12 / t.powf(0.7);
    Ok([
        a,
        a,
        4.2e-7 / t.powf(0.85),
        1.6e-7 / t.powf(0.55),
        a,
        1.8e-7 / t.powf(0.39),
        a,
    ])
}
/// Chemical production (cm^-3 s^-1) and first-order loss coefficients (s^-1).
/// Recombination is intentionally separate, as in the reference.
pub fn production_loss(
    ions: &[f64; 7],
    neutrals: &[f64; 7],
    coeff: &[f64; 21],
) -> Result<([f64; 7], [f64; 7]), InvalidState> {
    if !ions
        .iter()
        .chain(neutrals)
        .chain(coeff)
        .all(|v| v.is_finite() && *v >= 0.)
    {
        return Err(InvalidState(
            "densities and reaction coefficients must be finite and nonnegative",
        ));
    }
    let mut p = [0.; 7];
    let mut l = [0.; 7];
    for (k, &(ion, neutral, product)) in REACTIONS.iter().enumerate() {
        let loss = neutrals[neutral] * coeff[k];
        l[ion] += loss;
        p[product] += ions[ion] * loss;
    }
    if !p.iter().chain(&l).all(|x| x.is_finite()) {
        return Err(InvalidState("chemical rates overflowed"));
    }
    Ok((p, l))
}
