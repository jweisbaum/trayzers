//! Checked tridiagonal solve used by field-aligned implicit transport.
#[derive(Debug, Clone, PartialEq)]
pub enum SolveError {
    Shape,
    NonFinite,
    Singular(usize),
}
impl std::fmt::Display for SolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "tridiagonal solve failed: {self:?}")
    }
}
impl std::error::Error for SolveError {}
/// Thomas elimination, with caller-owned scratch/output buffers.
/// a[0] and c[n-1] must be zero; inputs remain unmodified.
pub fn tridiagonal(
    a: &[f64],
    b: &[f64],
    c: &[f64],
    d: &[f64],
    out: &mut [f64],
    alpha: &mut [f64],
    beta: &mut [f64],
) -> Result<(), SolveError> {
    let n = b.len();
    if n == 0
        || [
            a.len(),
            c.len(),
            d.len(),
            out.len(),
            alpha.len(),
            beta.len(),
        ]
        .iter()
        .any(|x| *x != n)
        || a[0] != 0.
        || c[n - 1] != 0.
    {
        return Err(SolveError::Shape);
    }
    if !a.iter().chain(b).chain(c).chain(d).all(|x| x.is_finite()) {
        return Err(SolveError::NonFinite);
    }
    for k in 0..n {
        let pivot = if k == 0 {
            b[k]
        } else {
            b[k] + a[k] * alpha[k - 1]
        };
        if !pivot.is_finite() || pivot == 0. {
            return Err(SolveError::Singular(k));
        }
        alpha[k] = -c[k] / pivot;
        beta[k] = (d[k] - if k == 0 { 0. } else { a[k] * beta[k - 1] }) / pivot;
    }
    out[n - 1] = beta[n - 1];
    for k in (0..n - 1).rev() {
        out[k] = out[k + 1] * alpha[k] + beta[k];
    }
    if !out.iter().all(|x| x.is_finite()) {
        return Err(SolveError::NonFinite);
    }
    Ok(())
}
