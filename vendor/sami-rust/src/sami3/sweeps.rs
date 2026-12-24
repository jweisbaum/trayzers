//! VSISOLV and DENSOLV2 for the seven-ion configuration. UPDATE already
//! consumed the incoming velocities and couples the species only through
//! its frozen source terms. Each species' density then uses its own
//! smoothed velocity. Keep the temperature solves after both sweeps.
use super::column::*;

type Row = [f64; 7];

/// The reference has four independent IFs. The last applicable assignment
/// wins, including the signs of the coefficients at a zero-speed interface.
#[inline]
fn upwind(left: f64, right: f64) -> [f64; 3] {
    if right <= 0. && left >= 0. {
        [-left, 0., right]
    } else if right >= 0. && left <= 0. {
        [0., right - left, 0.]
    } else if right <= 0. {
        [0., -left, right]
    } else {
        [-left, right, 0.]
    }
}

/// Thomas elimination. The first and last rows are Dirichlet conditions.
/// Within each row the seven recurrences are independent. No reduction
/// crosses lanes and the final row retains the separate RTRYDS division.
fn forward(
    alpha: &mut [Row],
    beta: &mut [Row],
    first: Row,
    last: Row,
    mut coefficients: impl FnMut(usize, usize) -> [f64; 4],
) {
    let end = alpha.len() - 1;
    alpha[0] = [-0.; 7];
    beta[0] = first;
    let mut u = alpha[0];
    let mut v = beta[0];
    for i in 1..end {
        for s in 0..7 {
            let [a, b, c, d] = coefficients(i, s);
            let z = 1. / (b + a * u[s]);
            u[s] = -c * z;
            v[s] = (d - a * v[s]) * z;
        }
        alpha[i] = u;
        beta[i] = v;
    }
    for s in 0..7 {
        beta[end][s] = (last[s] - 0. * v[s]) / (1. + 0. * u[s]);
    }
}

fn reverse(alpha: &[Row], beta: &[Row], out: &mut [f64]) {
    let n = alpha.len();
    let mut x = beta[n - 1];
    for s in 0..7 {
        out[n * s + n - 1] = x[s];
    }
    for i in (0..n - 1).rev() {
        for s in 0..7 {
            x[s] = x[s] * alpha[i][s] + beta[i][s];
            out[n * s + i] = x[s];
        }
    }
}

/// The compensator is in-place. Each wrap uses the already updated far
/// endpoint. Replacing these two sweeps by a symmetric stencil changes it.
fn smooth(v: &mut [f64], temp: &mut [f64]) {
    let last = v.len() - 1;
    let average = |a, b, c| 0.25 * (a + 2. * b + c);
    temp[0] = average(v[last], v[0], v[1]);
    for i in 1..last {
        temp[i] = average(v[i - 1], v[i], v[i + 1]);
    }
    temp[last] = average(v[last - 1], v[last], v[0]);
    let k = 1.4571072_f64.sqrt();
    for i in 0..last {
        v[i] = k * (temp[i] - 0.171573 * temp[i + 1]);
    }
    v[last] = k * (temp[last] - 0.171573 * v[0]);
    for i in (1..=last).rev() {
        v[i] = k * (v[i] - 0.171573 * v[i - 1]);
    }
    v[0] = k * (v[0] - 0.171573 * v[last]);
}

impl Column {
    pub(super) fn all_ions(&mut self, n: usize) {
        let dt = self.m[DT];
        let drag = self.m[ANU_DRAG0];
        let floor = self.m[DENMIN];
        let threshold = self.m[PCRIT] * super::RE;
        let passes = self.m[PSMOOTH] as usize;
        let mass: Row = self.m[AMI..AMI + 7].try_into().unwrap();
        let species = |key: usize| self.o[key]..self.o[key] + 7 * n;
        let line = |key: usize| self.o[key]..self.o[key] + n;
        // Reuse the scalar solver's staging buffers for the two recurrence
        // arrays. All subranges are checked once for extent and aliasing.
        let [alpha, beta, velocity, density, old_v, old_n, forcing, collisions, prod, loss, te, bms, ds, h, temp] =
            self.m
                .get_disjoint_mut([
                    species(LOCAL_VSIN),
                    species(LOCAL_VSIDN),
                    species(VSI),
                    species(DENI),
                    species(LOCAL_VSI_OLD),
                    species(LOCAL_DENI_OLD),
                    species(VSID),
                    species(LOCAL_SUMNUJ),
                    species(LOCAL_PROD),
                    species(LOCAL_LOSS),
                    line(TE),
                    line(BMS),
                    line(D22S),
                    line(ALTS),
                    line(LOCAL_TEMPZ),
                ])
                .expect("independent TRANSPRT slices");
        let alpha = alpha.as_chunks_mut::<7>().0;
        let beta = beta.as_chunks_mut::<7>().0;
        forward(alpha, beta, [0.; 7], [0.; 7], |i, s| {
            let q = s * n + i;
            let v = velocity[q];
            let [a, b, c] = upwind(0.25 * (v + velocity[q - 1]), 0.25 * (v + velocity[q + 1]));
            let cs = 979000. * (1.6667 * 8.6174e-5 * te[i] / mass[s]).sqrt();
            let pos = (v - 0.9 * cs) / (0.1 * cs);
            let neg = (v + 0.9 * cs) / (0.1 * cs);
            let damping = 0.5 * drag * (1. + pos.tanh()) + 0.5 * drag * (1. - neg.tanh());
            [
                a / ds[i] * bms[i],
                1. / dt + collisions[q] + b / ds[i] * bms[i] + damping,
                c / ds[i] * bms[i],
                old_v[q] / dt + forcing[q],
            ]
        });
        reverse(alpha, beta, velocity);
        for row in velocity.chunks_exact_mut(n) {
            for _ in 0..passes {
                smooth(row, temp);
            }
        }
        let boundary = |i: usize| {
            std::array::from_fn(|s| {
                let q = s * n + i;
                (density[q] * prod[q] / loss[q]).sqrt() + floor
            })
        };
        let mut prev: Row = std::array::from_fn(|s| velocity[s * n] / bms[0]);
        let mut curr: Row = std::array::from_fn(|s| velocity[s * n + 1] / bms[1]);
        forward(alpha, beta, boundary(0), boundary(n - 1), |i, s| {
            let q = s * n + i;
            let next = velocity[q + 1] / bms[i + 1];
            let [a, b, c] = upwind(0.5 * (curr[s] + prev[s]), 0.5 * (curr[s] + next));
            prev[s] = curr[s];
            curr[s] = next;
            let m = bms[i].powi(2);
            [
                a * m / ds[i],
                1. / dt + loss[q] + b * m / ds[i],
                c * m / ds[i],
                old_n[q] / dt + prod[q],
            ]
        });
        reverse(alpha, beta, density);
        for x in density.iter_mut() {
            *x = x.max(floor);
        }
        for i in 0..n {
            if h[i] > threshold {
                density[i] = density[i].max(0.1);
                density[4 * n + i] = density[4 * n + i].max(0.01);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sami3::{field, Configuration};

    fn prepare(n: usize, passes: usize) -> Column {
        let c = Configuration {
            velocity_smoothing_passes: passes,
            ..Configuration::REFERENCE
        };
        let mut k = field::configured_column(Column::solver(n), c, 6.4, 134);
        for i in 0..n {
            let angle = 0.125 * i as f64;
            k.m[k.o[TE] + i] = 1000. + 200. * angle.cos();
            k.m[k.o[D22S] + i] = 1e6 + 3e5 * angle.sin();
            k.m[k.o[BMS] + i] = 0.6 + 0.4 * angle.cos();
            k.m[k.o[ALTS] + i] = if i % 3 == 1 { 2e6 } else { 400. };
            for s in 0..7 {
                let q = s * n + i;
                let wave = (angle + s as f64).sin();
                let v = if i % 11 < 2 { 0. } else { wave * 1e5 };
                for (key, value) in [
                    (VSI, v),
                    (LOCAL_VSI_OLD, v + 1.),
                    (VSID, 1e3 * wave),
                    (LOCAL_SUMNUJ, 0.2 + wave * 0.15),
                    (DENI, 200. + wave * 20.),
                    (LOCAL_DENI_OLD, 200. + wave * 20.),
                    (LOCAL_LOSS, 0.15),
                    (LOCAL_PROD, 2. + wave),
                ] {
                    k.m[k.o[key] + q] = value;
                }
            }
        }
        k
    }

    #[test]
    fn batched_sweeps_match_scalar_equations() {
        for (n, passes) in [(32, 0), (40, 1), (64, 2), (304, 1), (1024, 5)] {
            let mut a = prepare(n, passes);
            let mut b = a.clone();
            a.scalar_ions(n);
            b.all_ions(n);
            for key in [VSI, DENI, VSID] {
                for q in 0..n * 7 {
                    assert_eq!(
                        a.m[a.o[key] + q].to_bits(),
                        b.m[b.o[key] + q].to_bits(),
                        "field {key} at {q} with n={n} and {passes} passes"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "release timing of 304-point velocity and density sweeps"]
    fn time_sweeps() {
        let n = 304;
        let base = prepare(n, 1);
        let mut k = base.clone();
        let mut run = |batched| {
            let start = std::time::Instant::now();
            for _ in 0..1000 {
                for key in [VSI, DENI] {
                    k.m[k.o[key]..][..7 * n].copy_from_slice(&base.m[base.o[key]..][..7 * n]);
                }
                if batched {
                    k.all_ions(n);
                } else {
                    k.scalar_ions(n);
                }
                std::hint::black_box(&k);
            }
            start.elapsed().as_nanos()
        };
        for i in 0..9 {
            let (scalar, batched) = if i % 2 == 0 {
                (run(false), run(true))
            } else {
                let batched = run(true);
                (run(false), batched)
            };
            eprintln!("sweeps,{i},{scalar},{batched}");
        }
    }
}
