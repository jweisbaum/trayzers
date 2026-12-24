//! Fixed degree-eight Apex harmonics. Preserve the reference order of
//! each recurrence and reduction, including the order of the W updates.
//! The generated kernel also calls these from its inverse iteration.
use crate::apex_kernel::*;

impl ApexKernel {
    pub fn shcalc(&mut self, theta: usize, phi: usize) {
        let t = self.m[theta];
        let lon = self.m[phi];
        let (c, s) = (t.cos(), t.sin());
        let mut p = [0.; 81];
        let mut w = [0.; 81];
        let mut v = [0.; 81];
        p[0] = 0.7071067811865475_f64;
        let m = &mut self.m[..SCRATCH];
        for j in 1..9 {
            let i = j * 10;
            w[i] = m[CM + j] * p[i - 10];
            p[i] = s * w[i];
            for n in j + 1..9 {
                let k = 9 * j + n;
                w[k] = m[ANM + k] * c * w[k - 1] - m[BNM + k] * w[k - 2];
                p[k] = s * w[k];
                v[k] = m[NARR + n] * c * w[k] - m[DNM + k] * w[k - 1];
                w[k - 2] *= m[MARR + j];
            }
            w[9 * j + 7] *= m[MARR + j];
            w[9 * j + 8] *= m[MARR + j];
            v[i] = c * w[i];
        }
        p[1] = m[ANM + 1] * c * p[0];
        v[1] = -m[EN + 1] * p[10];
        for n in 2..9 {
            p[n] = m[ANM + n] * c * p[n - 1] - m[BNM + n] * p[n - 2];
            v[n] = -m[EN + n] * p[n + 9];
        }
        m[SH..SH + 9].copy_from_slice(&p[..9]);
        m[SHGRADTHETA..SHGRADTHETA + 9].copy_from_slice(&v[..9]);
        m[SHGRADPHI..SHGRADPHI + 9].fill(0.);
        let mut idx = 9;
        for j in 1..9 {
            let a = j as f64 * lon;
            let (co, si) = (a.cos(), a.sin());
            for n in j..9 {
                let i = 9 * j + n;
                m[SH + idx] = p[i] * co;
                m[SH + idx + 1] = p[i] * si;
                if m[VECFLAG] != 0. {
                    m[SHGRADTHETA + idx] = v[i] * co;
                    m[SHGRADTHETA + idx + 1] = v[i] * si;
                    m[SHGRADPHI + idx] = -w[i] * si;
                    m[SHGRADPHI + idx + 1] = w[i] * co;
                }
                idx += 2;
            }
        }
    }

    pub fn dot81(&self, a: usize, b: usize) -> f64 {
        let x = &self.m[a..a + 81];
        let y = &self.m[b..b + 81];
        let mut z = 0.;
        for j in 0..81 {
            z += x[j] * y[j];
        }
        z
    }
}
#[test]
fn basis_matches_scalar_at_sites_and_rotations() {
    let mut f = ApexKernel::new();
    f.m[SCRATCH] = 8.;
    f.alfbasisinit(SCRATCH, SCRATCH);
    let mut r = f.clone();
    let mut count = 0;
    for flag in [0., 1.] {
        for i in 0..73 * 145 + 1000 {
            let (lat, lon) = if i < 73 * 145 {
                (
                    -90. + (i / 145) as f64 * 2.5,
                    -180. + (i % 145) as f64 * 2.5,
                )
            } else {
                (
                    (i as f64 * 0.1112).sin() * 90.,
                    (i as f64 * 0.34).cos() * 360.,
                )
            };
            for a in [&mut r, &mut f] {
                a.m[VECFLAG] = flag;
                a.m[SCRATCH] = (90. - lat).to_radians();
                a.m[SCRATCH + 1] = lon.to_radians();
            }
            f.shcalc(SCRATCH, SCRATCH + 1);
            r.original_shcalc(SCRATCH, SCRATCH + 1);
            for off in [SH, SHGRADPHI, SHGRADTHETA] {
                if flag == 0. && off != SH {
                    continue;
                }
                for j in 0..81 {
                    assert_eq!(
                        f.m[off + j].to_bits(),
                        r.m[off + j].to_bits(),
                        "site {} flag {} index {}+{}",
                        i,
                        flag,
                        off,
                        j
                    );
                }
                assert_eq!(
                    f.dot81(off, SH).to_bits(),
                    r.original_dot81(off, SH).to_bits()
                );
            }
            count += 1;
        }
    }
    assert_eq!(count, 23170);
}
