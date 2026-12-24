//! POTPPHI on the full periodic ring. Five extra rows continue the
//! conductances equatorward to the insulating boundary.
use super::*;
use crate::elliptic::Operator;
use field::Integrated;

const EXTRA: usize = 5;
pub(super) fn edge_lat(g: &Grid, j: usize) -> f64 {
    let nz = g.config.points_per_line();
    g.mesh.at(mesh::BLATP, j * (nz + 1) + nz - 2)
}

pub(super) fn dynamo(g: &Grid, lines: &[Integrated], previous: &[f64]) -> Result<Vec<f64>> {
    let c = g.config;
    let (nf, nl) = (c.field_lines, c.longitudes);
    let (m, n) = (nl + 2, nf - 1 + EXTRA);
    let len = m * n;
    if !c.dynamo {
        return Ok(vec![0.; len]);
    }
    let mut p = vec![0.; n];
    let mut dp = p.clone();
    let mut a = vec![[0.; 7]; len];
    let dx = 360. / nl as f64 * PIE / 180.;
    for j in 0..nf - 1 {
        let y = j + EXTRA;
        let b = y * m;
        p[y] = g.mesh.at(mesh::PP, j * (c.points_per_line() + 1));
        dp[y] = g.mesh.at(mesh::PP, (j + 1) * (c.points_per_line() + 1)) - p[y];
        for x in 1..nl {
            let q = j + nf * (x - 1);
            a[b + x] = std::array::from_fn(|s| {
                0.25 * (lines[q].0[s]
                    + lines[q + nf].0[s]
                    + lines[q + 1].0[s]
                    + lines[q + nf + 1].0[s])
            });
        }
        // SAMI3 averages the two adjacent interpolants at the seam.
        a[b] = std::array::from_fn(|s| 0.5 * (a[b + 1][s] + a[b + nl - 1][s]));
        a[b + nl] = a[b];
        a[b + nl + 1] = a[b + 1];
    }
    for y in (0..EXTRA).rev() {
        dp[y] = dp[y + 1] * 1.4;
        p[y] = p[y + 1] - dp[y];
        for q in y * m..(y + 1) * m {
            a[q] = std::array::from_fn(|s| a[q + m][s] * if s < 3 { 0.02 } else { 0.01 });
        }
    }
    let [mut left, mut down, mut right, mut up, mut diagonal, mut source] =
        std::array::from_fn(|_| vec![0.; len]);
    let mut corners = vec![[0.; 4]; len];
    for y in 1..n - 1 {
        let ix = 1. / (2. * dx);
        let iy = 1. / (dp[y] + dp[y + 1]);
        let xy = ix * iy;
        for q in y * m + 1..y * m + m - 1 {
            let mean = |r: usize, s: usize| 0.5 * (a[q][s] + a[r][s]);
            let [hm, hp, vm, vp] = [q - 1, q + 1, q - m, q + m].map(|r| mean(r, 2));
            let w = 2. * ix * (mean(q - 1, 1) / p[y]) / dx;
            let e = 2. * ix * (mean(q + 1, 1) / p[y]) / dx;
            let s = 2. * iy * (mean(q - m, 0) * (0.5 * (p[y - 1] + p[y]))) / dp[y];
            let t = 2. * iy * (mean(q + m, 0) * (0.5 * (p[y + 1] + p[y]))) / dp[y + 1];
            left[q] = w + xy * (vp - vm);
            right[q] = e - xy * (vp - vm);
            down[q] = s - xy * (hp - hm);
            up[q] = t + xy * (hp - hm);
            diagonal[q] = -e - w - t - s;
            let horizontal = |i| mean(q + 1, i) - mean(q - 1, i);
            let vertical = |i| mean(q + m, i) - mean(q - m, i);
            source[q] = 2. * horizontal(6) * ix + 2. * horizontal(4) * ix - 2. * vertical(5) * iy
                + 2. * vertical(3) * iy;
            corners[q] = [
                -xy * (hp - vp),
                xy * (hp - vm),
                xy * (hm - vp),
                -xy * (hm - vm),
            ];
        }
    }
    let lower = vec![0.; m];
    let mut upper = lower.clone();
    let mut phi = if previous.is_empty() {
        vec![0.; len]
    } else {
        previous.to_vec()
    };
    let slope = (edge_lat(g, nf - 2) - 90.) / (edge_lat(g, nf - 3) - 90.);
    let center = nl.div_ceil(2) - 1 + m * (n / 2 - 1);
    let mut rhs = source.clone();
    let mut operator = Operator::new(m, n, n / 5, [&left, &down, &right, &up, &diagonal], true)?;
    for _ in 0..=10 {
        for y in 1..n - 1 {
            for q in y * m + 1..y * m + m - 1 {
                let [ne, se, nw, sw] = corners[q];
                rhs[q] = source[q]
                    + ne * phi[q + m + 1]
                    + se * phi[q - m + 1]
                    + nw * phi[q + m - 1]
                    + sw * phi[q - m - 1];
            }
        }
        for i in 0..m {
            upper[i] = phi[(n - 2) * m + i] * slope;
        }
        let next = operator.solve(&rhs, &lower, &upper)?.potential;
        let err = (phi[center] - next[center]).abs() / (phi[center] + 1e-5).abs();
        phi = next;
        if err <= 0.02 {
            break;
        }
    }
    Ok(phi)
}

/// The Volland–Stern ramp uses continuous hours, including days elapsed
/// across UTC and year boundaries. The archived POTPPHI fixes FKP at six.
fn volland_stern(c: &Configuration, hours: f64) -> f64 {
    let ramp =
        ((hours - c.storm_start_hour) / (c.storm_end_hour - c.storm_start_hour)).clamp(0., 1.);
    (11.25 + (45. - 11.25) * ramp) / (1_f64 - 0.159 * 6. + 0.0093 * 36.).powi(3)
}

pub(super) fn combined(
    g: &Grid,
    t: Epoch,
    d: Drivers,
    dynamo: &[f64],
    days_elapsed: u32,
) -> Result<Vec<f64>> {
    let c = g.config;
    let nl = c.longitudes;
    let ny = c.field_lines - 1;
    let q = c.points_per_line() / 2 - 1;
    let offset = g.positions[q].longitude_deg - g.mesh.at(mesh::BLONS, q);
    let angut = if c.corotation {
        0.
    } else {
        (t.utc_seconds * 2. * PIE / 86400. * 57.295780 + offset).rem_euclid(360.)
    };
    let mut phi = vec![0.; nl * ny];
    if c.convection == Convection::Weimer {
        let w = weimer::Weimer::new(
            d.solar_wind.ok_or(InvalidState("missing solar wind"))?,
            weimer::tilt(Epoch {
                utc_seconds: t.utc_seconds - t.utc_seconds % 900.,
                ..t
            })?,
        )?;
        let shift = angut * nl as f64 / 360.;
        let mut values = vec![0.; nl];
        for j in 0..ny {
            let lat = edge_lat(g, j);
            for (k, v) in values.iter_mut().enumerate() {
                *v = w.kv(lat, 360. * k as f64 / nl as f64) * 1e3 / 300.;
            }
            for k in 0..nl {
                let i = (k + shift as usize) % nl;
                phi[j * nl + k] =
                    values[(i + 1) % nl] * shift.fract() + values[i] * (1. - shift.fract());
            }
        }
        for k in 0..nl {
            phi[(ny - 2) * nl + k] = 0.5 * (phi[(ny - 3) * nl + k] + phi[(ny - 1) * nl + k]);
        }
    }
    let akp = volland_stern(&c, days_elapsed as f64 * 24. + t.utc_seconds / 3600.);
    for j in 0..ny {
        let p = g.mesh.at(mesh::PP, j * (c.points_per_line() + 1) + q);
        let corot = if c.corotation { -92e3 / 300. / p } else { 0. };
        for i in 0..nl {
            let vs = if c.convection == Convection::VollandStern {
                let blang = -(360. * i as f64 / nl as f64) * PIE / 180.;
                -akp * p * p * (blang - angut * PIE / 180.).sin() / 300.
            } else {
                0.
            };
            phi[j * nl + i] += dynamo[(j + EXTRA) * (nl + 2) + i] + corot + vs;
        }
    }
    if phi.iter().any(|p| !p.is_finite()) {
        return Err(InvalidState("nonfinite SAMI3 potential"));
    }
    Ok(phi)
}
