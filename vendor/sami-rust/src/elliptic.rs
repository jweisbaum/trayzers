//! Madala SEVP solver with cyclic longitude, lower Neumann and upper
//! Dirichlet boundaries, matching SAMI3's madala_sevp configuration.
use crate::{
    chemistry::InvalidState,
    sevp_kernel::{SevpKernel, SCRATCH},
};
/// Arrays use Fortran ordering: longitude index varies fastest.
/// nx includes two cyclic ghost columns; ny includes both boundary rows.
pub struct EllipticProblem<'a> {
    pub nx: usize,
    pub ny: usize,
    pub blocks: usize,
    pub left: &'a [f64],
    pub down: &'a [f64],
    pub right: &'a [f64],
    pub up: &'a [f64],
    pub diagonal: &'a [f64],
    pub rhs: &'a [f64],
    /// phi(i,1) = phi(i,2) - lower_difference(i), with one-based row indices.
    pub lower_difference: &'a [f64],
    pub upper_value: &'a [f64],
}
pub struct EllipticSolution {
    pub potential: Vec<f64>,
    pub maximum_residual: f64,
}
pub fn solve(p: &EllipticProblem<'_>) -> Result<EllipticSolution, InvalidState> {
    Operator::new(
        p.nx,
        p.ny,
        p.blocks,
        [p.left, p.down, p.right, p.up, p.diagonal],
        false,
    )?
    .solve(p.rhs, p.lower_difference, p.upper_value)
}

/// The operator is immutable for one potential update. Only its source and
/// boundary values change during Hall iteration. Borrowing all five planes
/// prevents accidentally using a factorization with new conductances.
pub(crate) struct Operator<'a> {
    m: usize,
    n: usize,
    nb: usize,
    planes: [&'a [f64]; 5],
    kernel: SevpKernel,
    factored: bool,
}

impl<'a> Operator<'a> {
    pub(crate) fn new(
        m: usize,
        n: usize,
        nb: usize,
        planes: [&'a [f64]; 5],
        hall: bool,
    ) -> Result<Self, InvalidState> {
        let [left, down, right, up, diagonal] = planes;
        if !(4..=512).contains(&m) || !(5..=1024).contains(&n) || nb == 0 || nb > n - 3 {
            return Err(InvalidState("invalid elliptic grid or block count"));
        }
        let block_min = (n - nb - 1) / nb;
        if block_min == 0 || (n - nb - 1).div_ceil(nb) + 3 > 14 {
            return Err(InvalidState(
                "elliptic block sizes outside reference limits",
            ));
        }
        let len = m * n;
        if planes
            .iter()
            .any(|x| x.len() != len || x.iter().any(|v| !v.is_finite()))
        {
            return Err(InvalidState("elliptic array shape or finite-value error"));
        }
        for j in 1..n - 1 {
            for i in 1..m - 1 {
                let q = i + m * j;
                if diagonal[q] >= 0.
                    || up[q] == 0.
                    || (!hall && (left[q] < 0. || right[q] < 0. || up[q] <= 0. || down[q] <= 0.))
                {
                    return Err(InvalidState(
                        "elliptic operator has invalid coefficient signs",
                    ));
                }
            }
        }
        let m2 = m - 2;
        let storage = 8 * len + 2 * m2 * m2 * nb + 20 * (m + n + nb) + m2 * m2 + SCRATCH;
        if storage > 64 * 1024 * 1024 {
            return Err(InvalidState("elliptic workspace exceeds 512 MiB"));
        }
        Ok(Self {
            m,
            n,
            nb,
            planes,
            kernel: SevpKernel::new(),
            factored: false,
        })
    }

    pub(crate) fn solve(
        &mut self,
        rhs: &[f64],
        lower: &[f64],
        upper: &[f64],
    ) -> Result<EllipticSolution, InvalidState> {
        let (m, n, nb) = (self.m, self.n, self.nb);
        let len = m * n;
        let m2 = m - 2;
        let [left, down, right, up, diagonal] = self.planes;
        if rhs.len() != len
            || lower.len() != m
            || upper.len() != m
            || rhs.iter().chain(lower).chain(upper).any(|v| !v.is_finite())
        {
            return Err(InvalidState("elliptic array shape or finite-value error"));
        }

        // The translated routine modifies its coefficient and boundary inputs.
        // Restore those on every solve and retain just RINV and RINV1 (IFLG=0).
        let k = &mut self.kernel;
        let mut size = SCRATCH;
        let mut reserve = |count: usize| {
            let start = size;
            size += count.max(1);
            start
        };
        let [ax, ay, cx, cy, bb, f] = [len; 6].map(&mut reserve);
        let rinv = reserve(m2 * m2 * nb);
        let rinv1 = reserve(m2 * m2 * (nb - 1));
        let rcor = reserve(m * 3);
        let [nbs, is, ie] = [nb; 3].map(&mut reserve);
        let inx = reserve(m);
        let sumf = reserve(nb);
        let dummy = reserve(m2 * m2);
        let rtil = reserve(m2);
        let [x, err] = [len; 2].map(&mut reserve);
        let [f11, f1n, f21, f2m] = [m, m, n, n].map(&mut reserve);
        let [b1, b2] = [m2; 2].map(&mut reserve);
        let args = reserve(16);
        k.m.resize(size, 0.);
        let reuse = std::mem::take(&mut self.factored);
        if reuse {
            k.m[..SCRATCH].fill(0.);
            k.m[rcor..].fill(0.);
        } else {
            k.m.fill(0.);
        }
        for (offset, values) in [ax, ay, cx, cy, bb, f]
            .into_iter()
            .zip([left, down, right, up, diagonal, rhs])
        {
            k.m[offset..offset + len].copy_from_slice(values);
        }
        k.m[f11..f11 + m].copy_from_slice(lower);
        k.m[x + m * (n - 1)..x + len].copy_from_slice(upper);
        let values = [
            m as f64,
            n as f64,
            (m - 1) as f64,
            (n - 1) as f64,
            m2 as f64,
            (n - 2) as f64,
            nb as f64,
            (nb - 1) as f64,
            1.,
            0.,
            0.,
            0.,
            1.,
            1e-8,
            f64::from(!reuse),
            0.,
        ];
        k.m[args..args + 16].copy_from_slice(&values);
        k.sevp(
            ax,
            ay,
            cx,
            cy,
            bb,
            rinv,
            rinv1,
            rcor,
            nbs,
            is,
            ie,
            inx,
            sumf,
            dummy,
            rtil,
            x,
            f,
            err,
            f11,
            f1n,
            f21,
            f2m,
            args,
            args + 1,
            args + 2,
            args + 3,
            args + 4,
            args + 5,
            args + 6,
            args + 7,
            b1,
            b2,
            args + 8,
            args + 9,
            args + 10,
            args + 11,
            args + 12,
            args + 13,
            args + 14,
            args,
            args + 1,
        );
        let potential = k.m[x..x + len].to_vec();
        if potential.iter().any(|v| !v.is_finite()) {
            return Err(InvalidState("non-finite elliptic solution"));
        }
        let mut residual = 0_f64;
        let mut scale = 1_f64;
        for j in 1..n - 1 {
            for i in 1..m - 1 {
                let q = i + m * j;
                let terms = left[q] * potential[q - 1]
                    + right[q] * potential[q + 1]
                    + down[q] * potential[q - m]
                    + up[q] * potential[q + m]
                    + diagonal[q] * potential[q];
                residual = residual.max((rhs[q] - terms).abs());
                scale = scale.max(rhs[q].abs());
            }
        }
        if residual > 1e-6 * scale {
            return Err(InvalidState("elliptic solve failed residual check"));
        }
        self.factored = true;
        Ok(EllipticSolution {
            potential,
            maximum_residual: residual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Operator;

    #[test]
    fn factor_reuse_is_exact_for_changing_sources_and_boundaries() {
        for (m, n, nb) in [(8, 10, 1), (18, 32, 5)] {
            let len = m * n;
            let horizontal = vec![1.; len];
            let vertical = vec![0.7; len];
            let diag = vec![-3.5; len];
            let build = || {
                Operator::new(
                    m,
                    n,
                    nb,
                    [&horizontal, &vertical, &horizontal, &vertical, &diag],
                    true,
                )
                .unwrap()
            };
            let mut operator = build();
            for t in 1usize..=5 {
                let make = |count: usize, k: usize| {
                    (0..count)
                        .map(|i| (0.019 * (i + t * k) as f64).sin())
                        .collect::<Vec<_>>()
                };
                let (rhs, lo, hi) = (make(len, 7), make(m, 2), make(m, 11));
                let control = build().solve(&rhs, &lo, &hi).unwrap();
                let got = operator.solve(&rhs, &lo, &hi).unwrap();
                assert!(operator.factored);
                assert_eq!(
                    control.maximum_residual.to_bits(),
                    got.maximum_residual.to_bits()
                );
                assert!(got
                    .potential
                    .iter()
                    .zip(control.potential)
                    .all(|(a, b)| a.to_bits() == b.to_bits()));
                assert!(operator.solve(&rhs, &lo, &[]).is_err());
                assert!(operator.solve(&rhs, &lo, &vec![f64::NAN; m]).is_err());
            }
        }
    }
}
