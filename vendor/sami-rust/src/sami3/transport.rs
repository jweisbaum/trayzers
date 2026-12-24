//! VEXB_PHI and EXB. A single stored face velocity is used on both
//! sides of each longitude interface, including the cyclic seam.
use super::*;
use mesh::*;
use potential::edge_lat;

fn cross_norm(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[1] * b[2] - a[2] * b[1]).powi(2)
        + (a[2] * b[0] - a[0] * b[2]).powi(2)
        + (a[0] * b[1] - a[1] * b[0]).powi(2))
    .sqrt()
}
fn attenuation(c: &Configuration, h: f64) -> f64 {
    let x = if h < c.drift_cutoff_km {
        (c.drift_cutoff_km - h) / 20.
    } else if h > c.critical_radius_re * RE {
        (h - c.critical_radius_re * RE) / (2. * RE)
    } else {
        0.
    };
    (-x * x).exp()
}

/// All longitudes share these face metrics. The P faces include the polar halo.
pub(super) struct Metrics {
    p: Vec<f64>,
    h: Vec<f64>,
    attenuation: Vec<f64>,
}
impl Metrics {
    pub(super) fn new(m: &Mesh, c: Configuration) -> Self {
        let n = c.points_per_line();
        let faces = c.plane() + n;
        let projected = |q, field: [usize; 3], direction: [usize; 3]| {
            cross_norm(
                field.map(|key| m.at(key, q)),
                direction.map(|key| m.at(key, q)),
            )
        };
        Self {
            p: (0..faces)
                .map(|q| projected(q, [BDIRPX, BDIRPY, BDIRPZ], [EHPX, EHPY, EHPZ]))
                .collect(),
            h: (0..c.plane())
                .map(|q| projected(q, [BDIRHX, BDIRHY, BDIRHZ], [EPHX, EPHY, EPHZ]))
                .collect(),
            attenuation: (0..faces)
                .map(|q| attenuation(&c, m.at(BALTP, q + q / n)))
                .collect(),
        }
    }
}
// Face-centered electric fields before drift scaling, altitude attenuation
// and velocity clipping. CURRENT_JP_JPHI uses these same fields.
pub(super) struct Electric<'a> {
    g: &'a Grid,
    phi: &'a [f64],
    slope: f64,
}
impl<'a> Electric<'a> {
    pub(super) fn new(g: &'a Grid, phi: &'a [f64]) -> Self {
        let nf = g.config.field_lines;
        let slope =
            (edge_lat(g, nf) - edge_lat(g, nf - 2)) / (edge_lat(g, nf - 1) - edge_lat(g, nf - 2));
        Self { g, phi, slope }
    }
    fn potential(&self, j: usize, k: usize) -> f64 {
        let c = self.g.config;
        let (nf, nl) = (c.field_lines, c.longitudes);
        if j == nf {
            let lo = self.phi[(nf - 3) * nl + k];
            lo + (self.phi[(nf - 2) * nl + k] - lo) * self.slope
        } else {
            self.phi[j.saturating_sub(1) * nl + k]
        }
    }
    pub(super) fn ephi(&self, q: usize, j: usize, k: usize) -> f64 {
        let sin = self.g.metrics.p[q];
        -(self.potential(j, (k + 1) % self.g.config.longitudes) - self.potential(j, k))
            / self.g.mesh.at(DELHP, q)
            / sin
    }
    pub(super) fn ep(&self, q: usize, j: usize, k: usize) -> f64 {
        let sin = self.g.metrics.h[q];
        -(self.potential(j + 1, k) - self.potential(j, k)) / self.g.mesh.at(DELPH, q) / sin
    }
}
pub(super) fn velocities(g: &Grid, phi: &[f64], pool: &ThreadPool) -> Result<(Vec<Drift>, f64)> {
    let c = g.config;
    let (nz, nf, nl) = (c.points_per_line(), c.field_lines, c.longitudes);
    let plane = c.plane();
    let electric = Electric::new(g, phi);
    let m = &g.mesh;
    let mut out = vec![Drift::default(); c.len()];
    let attenuate = |q: usize, v: f64| {
        (v * g.metrics.attenuation[q]).clamp(-c.maximum_drift_cm_s, c.maximum_drift_cm_s)
    };
    let limit = pool.install(|| {
        out.par_chunks_mut(plane)
            .enumerate()
            .map(|(k, sector)| {
                let mut limit = 1e6_f64;
                let east = (k + 1) % nl;
                let projection = &g.projections[grid::wrapped(k, nl)];
                let bp = |q: usize| 0.5 * (g.sites[k * plane + q].b + g.sites[east * plane + q].b);
                let vp = |i: usize, j: usize| {
                    let q = i + nz * j;
                    let b = bp(i + nz * j.min(nf - 1));
                    electric.ephi(q, j, k) * 3e10 / 0.31 / b * c.drift_scale
                };
                for i in 0..nz {
                    let mut vh = 0.;
                    for j in 0..nf {
                        let q = i + nz * j;
                        let z = i + (nz + 1) * j;
                        let p = vp(i, j);
                        if j < nf - 1 {
                            let b = 0.5
                                * (g.sites[k * plane + q].b
                                    + g.sites[k * plane + q + usize::from(i + 1 < nz)].b);
                            vh = -electric.ep(q, j, k) * 3e10 / 0.31 / b * c.drift_scale;
                        } else {
                            let lat = m.at(BLATP, z - nz - 1);
                            let pole = if i + 1 >= nz / 2 { 90. } else { -90. };
                            vh *= (1. - (m.at(BLATP, z) - lat) / (pole - lat)) * c.drift_scale;
                        }
                        let [dp, dh] = projection[q];
                        let s = p * dp + vh * dh;
                        let outer = if j == nf - 1 {
                            attenuate(q + nz, vp(i, nf))
                        } else {
                            0.
                        };
                        if ![p, vh, s, outer].iter().all(|x| x.is_finite()) {
                            return Err(InvalidState("invalid E cross B velocity"));
                        }
                        sector[q] = Drift {
                            p: attenuate(q, p),
                            s: attenuate(q, s * c.drift_scale),
                            h: attenuate(q, vh),
                            outer,
                        };
                        let v = sector[q];
                        limit = limit
                            .min(m.at(XDELS, q) / v.s.abs().max(1.))
                            .min(m.at(XDELP, z) / v.p.abs().max(1.))
                            .min(m.at(XDELH, z) / v.h.abs().max(1.));
                    }
                }
                Ok(limit)
            })
            .try_reduce(|| 1e6_f64, |a, b| Ok(a.min(b)))
    })?;
    Ok((out, limit))
}

// Independent full-scan reference for the two fused minima.
#[cfg(test)]
pub(super) fn courant(
    g: &Grid,
    pool: &ThreadPool,
    drift: &[Drift],
    plasma: &[Plasma],
) -> Result<f64> {
    let c = g.config;
    let m = &g.mesh;
    let n = c.points_per_line();
    let dt = pool.install(|| {
        drift
            .par_chunks_exact(c.plane())
            .zip(plasma.par_chunks_exact(c.plane()))
            .map(|(sector, cells)| {
                let mut dt = 1e6_f64;
                for (q, (v, cell)) in sector.iter().zip(cells).enumerate() {
                    let z = q + q / n;
                    let speed = cell
                        .parallel_velocity_cm_s
                        .iter()
                        .fold(1_f64, |x, y| x.max(y.abs()));
                    dt = dt
                        .min(m.at(DELS, q) / speed)
                        .min(m.at(XDELS, q) / v.s.abs().max(1.))
                        .min(m.at(XDELP, z) / v.p.abs().max(1.))
                        .min(m.at(XDELH, z) / v.h.abs().max(1.));
                }
                dt
            })
            .reduce(|| 1e6_f64, f64::min)
    });
    bound(dt)
}

pub(super) fn bound(dt: f64) -> Result<f64> {
    if !dt.is_finite() || dt <= 0.01 {
        return Err(InvalidState("SAMI3 CFL timestep too small"));
    }
    Ok(1.5 * dt)
}

pub(super) fn advect(
    g: &Grid,
    pool: &ThreadPool,
    old: &[Plasma],
    drift: &[Drift],
    pole: &[Plasma],
    dt: f64,
    new: &mut [Plasma],
) -> Result<()> {
    let c = g.config;
    let n = c.points_per_line();
    let plane = c.plane();
    let m = &g.mesh;

    pool.install(|| {
        new.par_chunks_mut(plane)
            .enumerate()
            .try_for_each(|(k, col)| {
                let west = (k + c.longitudes - 1) % c.longitudes * plane;
                let east = (k + 1) % c.longitudes * plane;
                for j in 1..c.field_lines {
                    for (i, polar) in pole.iter().enumerate().take(n - 1).skip(1) {
                        let q = j * n + i;
                        let id = k * plane + q;
                        let z = j * (n + 1) + i;
                        let v = drift[id];
                        let outer = j + 1 == c.field_lines;
                        let v2 = if outer { v.outer } else { drift[id + n].p };
                        let next = if outer { polar } else { &old[id + n] };
                        let faces = [
                            (m.at(AREAP, q), v.p, &old[id - n], &old[id]),
                            (m.at(AREAP, q + n), v2, &old[id], next),
                            (m.at(AREAS, z), v.s, &old[id - 1], &old[id]),
                            (m.at(AREAS, z + 1), drift[id + 1].s, &old[id], &old[id + 1]),
                            (m.at(AREAH, q), v.h, &old[west + q], &old[id]),
                            (m.at(AREAH, q), drift[east + q].h, &old[id], &old[east + q]),
                        ]
                        .map(|(area, speed, a, b)| (area, speed, if speed >= 0. { a } else { b }));
                        let vol = m.at(VOL, q);
                        let cell = &mut col[q];
                        *cell = old[id];
                        for s in 0..15 {
                            if s < 14 && !c.active_ions[s % 7] {
                                continue;
                            }
                            let get = |p: &Plasma| match s {
                                0..=6 => p.ions_cm3[s],
                                7..=13 => p.ion_temperature_k[s - 7],
                                _ => p.electron_temperature_k,
                            };
                            let f = faces.map(|(area, v, p)| area * (get(p) * v));
                            let value = (get(&old[id]) * vol
                                + dt * (f[0] - f[1])
                                + dt * (f[2] - f[3])
                                + dt * (f[4] - f[5]))
                                / vol;
                            if !value.is_finite() {
                                return Err(InvalidState("invalid SAMI3 transported state"));
                            }
                            match s {
                                0..=6 => cell.ions_cm3[s] = value.max(c.density_floor_cm3),
                                7..=13 => cell.ion_temperature_k[s - 7] = value.max(200.),
                                _ => cell.electron_temperature_k = value.max(200.),
                            }
                        }
                    }
                }
                // Copy densities and temperatures only. Parallel momentum stays
                // on its own field line, including at the two endpoints.
                let mut copy = |q: usize, r: usize| {
                    col[q] = Plasma {
                        parallel_velocity_cm_s: old[k * plane + q].parallel_velocity_cm_s,
                        ..col[r]
                    }
                };
                for i in 1..n - 1 {
                    copy(i, i + n);
                }
                for q in (0..plane).step_by(n) {
                    copy(q, q + 1);
                    copy(q + n - 1, q + n - 2);
                }
                Ok(())
            })
    })
}
