//! The optional 3.22 area-weighted sector map. Unlike a fixed geographic
//! vertical, the longitude of a mapped sector varies with height. The
//! endpoint and smoothing conventions are retained for reproducibility.
use super::*;
mod search;

#[derive(Debug, Clone, Copy)]
pub struct SectorPoint {
    pub position: Position,
    pub density_cm3: f64,
    /// An enclosing cell existed in the original magnetic grid. The
    /// reference sets other densities to 1 cm^-3 *before* smoothing.
    pub covered: bool,
}

pub struct SectorGrid {
    nx: usize,
    ny: usize,
    nl: usize,
    points: Vec<SectorPoint>,
}
impl SectorGrid {
    /// (geographic latitudes per sector, height levels, magnetic sectors).
    pub fn shape(&self) -> (usize, usize, usize) {
        (self.nx, self.ny, self.nl)
    }
    /// Latitude varies fastest, followed by height and magnetic sector.
    pub fn points(&self) -> &[SectorPoint] {
        &self.points
    }
    pub fn point(&self, x: usize, y: usize, k: usize) -> Option<&SectorPoint> {
        (x < self.nx && y < self.ny && k < self.nl)
            .then(|| &self.points[x + self.nx * (y + self.ny * k)])
    }
    /// Reproduce the original filled and optionally smoothed vertical slice.
    /// Inspect SectorPoint::covered before using these as observations.
    pub fn filled_profile(&self, latitude: usize, sector: usize) -> Result<Profile> {
        if latitude >= self.nx || sector >= self.nl {
            return Err(InvalidState("invalid sector profile index"));
        }
        let col =
            self.points[sector * self.nx * self.ny..][..self.nx * self.ny].chunks_exact(self.nx);
        let (h, n) = col
            .map(|row| {
                (
                    row[latitude].position.altitude_km,
                    Some(row[latitude].density_cm3),
                )
            })
            .unzip();
        Profile::new(h, n)
    }
}

#[derive(Clone, Copy)]
struct Xz(f64, f64);
impl Xz {
    fn at(lat: f64, h: f64) -> Self {
        let a = lat * (std::f64::consts::PI / 180.);
        Self((6370. + h) * a.cos(), (6370. + h) * a.sin())
    }
    fn cross(self, a: Self, p: Self) -> f64 {
        (a.0 - self.0) * (p.1 - self.1) - (a.1 - self.1) * (p.0 - self.0)
    }
    fn area(self, opposite: Self, adjacent: Self) -> f64 {
        let middle = Self(
            (opposite.0 + adjacent.0) * 0.5,
            (opposite.1 + adjacent.1) * 0.5,
        );
        let cross = self.cross(middle, opposite);
        0.5 * (cross * cross).sqrt()
    }
    fn weights(self, [a, b, c, d]: [Self; 4]) -> Option<[f64; 4]> {
        let axc = a.cross(b, self);
        let bxc = a.cross(d, self);
        if axc * bxc > 0. || axc > 0. {
            return None;
        }
        let axc = c.cross(b, self);
        let bxc = c.cross(d, self);
        if axc * bxc > 0. || axc < 0. {
            return None;
        }
        let w = [
            self.area(c, b) + self.area(c, d),
            self.area(d, c) + self.area(d, a),
            self.area(a, d) + self.area(a, b),
            self.area(b, a) + self.area(b, c),
        ];
        let total = w.iter().sum::<f64>();
        (total > 0. && total.is_finite()).then_some(w)
    }
}

#[derive(Clone, Copy)]
struct Geometry {
    nz: usize,
    nf: usize,
    nx: usize,
    ny: usize,
}
#[derive(Clone, Copy)]
pub(super) struct SectorNode {
    pub position: Position,
    pub first: usize,
    pub weights: [f64; 4],
}
impl SectorNode {
    pub(super) fn covered(self) -> bool {
        self.first != usize::MAX
    }
    fn combine(&self, [a, b, c, d]: [f64; 4]) -> f64 {
        let [w1, w2, w3, w4] = self.weights;
        (w1 * a + w2 * b + w4 * d + w3 * c) / (w1 + w2 + w3 + w4)
    }
}

impl Geometry {
    fn interpolate(
        self,
        p: &[Position],
        base: usize,
        out: &mut [SectorNode],
        filter: bool,
    ) -> Result<()> {
        let Self { nz, nf, nx, ny } = self;
        let h0 = p[..nz].iter().map(|v| v.altitude_km).fold(85., f64::max);
        if h0 >= 2000. {
            return Err(InvalidState(
                "innermost SAMI3 shell above sector map ceiling",
            ));
        }
        let mut high = 0_f64;
        let ceilings: Vec<_> = p
            .chunks_exact(nz)
            .map(|line| {
                for pos in line {
                    high = high.max(pos.altitude_km);
                }
                high
            })
            .collect();
        let min = p.iter().map(|v| v.latitude_deg).fold(90., f64::min);
        let max = p.iter().map(|v| v.latitude_deg).fold(-90., f64::max);
        let step = (max - min) / (nx - 1) as f64;
        let nodes: Vec<_> = p
            .iter()
            .map(|v| Xz::at(v.latitude_deg, v.altitude_km))
            .collect();
        let mut targets = Vec::with_capacity(nx * ny);
        let mut rows = Vec::with_capacity(ny);
        for y in 0..ny {
            let dy = (ny - 1 - y) as f64 / (ny - 1) as f64;
            let s = dy * 3_f64.sinh();
            let h = h0 + (2000. - h0) * (1. - (s + (s * s + 1.).sqrt()).ln() / 3.);
            let start = ceilings
                .partition_point(|&high| h > high)
                .min(nf - 1)
                .saturating_sub(1);
            rows.push(search::Row {
                start: start * nz,
                first: 0,
            });
            for x in 0..nx {
                let lat = min + step * x as f64;
                targets.push(Xz::at(lat, h));
                out[y * nx + x] = SectorNode {
                    position: Position {
                        latitude_deg: lat,
                        longitude_deg: 0.,
                        altitude_km: h,
                    },
                    first: usize::MAX,
                    weights: [0.; 4],
                };
            }
        }
        search::Search {
            geometry: self,
            base,
            positions: p,
            source: &nodes,
            targets: &targets,
            rows: &mut rows,
            out,
        }
        .solve(filter);
        Ok(())
    }
    fn prepare(self, pos: &[Position], pool: &ThreadPool) -> Result<SectorMap> {
        let Self { nx, ny, nz, nf } = self;
        let nl = pos.len() / (nz * nf);
        let count = nx.checked_mul(ny).and_then(|n| n.checked_mul(nl));
        let Some(count) = count.filter(|_| nx >= 3 && ny >= 2 && nl >= 2) else {
            return Err(InvalidState("invalid SAMI3 sector grid size"));
        };
        let mut points = Vec::new();
        points
            .try_reserve_exact(count)
            .map_err(|_| InvalidState("sector grid too large"))?;
        points.resize(
            count,
            SectorNode {
                position: pos[0],
                first: usize::MAX,
                weights: [0.; 4],
            },
        );
        pool.install(|| {
            points
                .par_chunks_mut(nx * ny)
                .zip(pos.par_chunks_exact(nz * nf))
                .enumerate()
                .try_for_each(|(k, (out, p))| self.interpolate(p, k * nz * nf, out, true))
        })?;
        let mut last = 0;
        for plane in points.chunks_exact_mut(nx * ny) {
            for x in 0..nx {
                for y in 0..ny {
                    let q = y * nx + x;
                    if plane[q].position.longitude_deg != 0. {
                        last = y;
                    } else {
                        plane[q].position.longitude_deg =
                            plane[last * nx + x].position.longitude_deg;
                    }
                }
            }
            for row in plane.chunks_exact_mut(nx) {
                row[0].position.longitude_deg = row[1].position.longitude_deg;
                row[nx - 1].position.longitude_deg = row[nx - 2].position.longitude_deg;
            }
        }
        Ok(SectorMap {
            nx,
            ny,
            nl,
            nz,
            nodes: points,
        })
    }
}

/// Interpolation weights, unmodified coverage and seam-adjusted longitudes
/// for one sector geometry. No density or smoothing result is cached.
pub struct SectorPlan {
    key: products::MappingKey,
    pub(super) map: SectorMap,
    #[cfg(feature = "wgpu")]
    pub(super) packed: std::sync::OnceLock<Option<Arc<acceleration::Tables>>>,
}

impl Sami3 {
    /// Run INTERP-3D-MAPG and INTERP-3D-DENE_NG. Use two smoothing passes
    /// for the 3.22 defaults. Use GeographicGrid for fixed geodetic profiles.
    pub fn sector_grid(
        &self,
        latitudes: usize,
        levels: usize,
        smoothing_passes: usize,
        pool: &ThreadPool,
    ) -> Result<SectorGrid> {
        check_smoothing(smoothing_passes)?;
        self.sector_plan(latitudes, levels, pool)?
            .evaluate(self, smoothing_passes, pool)
    }
    /// Locate sector cells once, for repeated maps of later plasma states.
    pub fn sector_plan(
        &self,
        latitudes: usize,
        levels: usize,
        pool: &ThreadPool,
    ) -> Result<SectorPlan> {
        let c = self.configuration();
        let geometry = Geometry {
            nz: c.points_per_line(),
            nf: c.field_lines,
            nx: latitudes,
            ny: levels,
        };
        Ok(SectorPlan {
            key: products::MappingKey::new(self),
            map: geometry.prepare(self.positions(), pool)?,
            #[cfg(feature = "wgpu")]
            packed: Default::default(),
        })
    }
}

pub(super) fn check_smoothing(passes: usize) -> Result<()> {
    if passes > 100 {
        return Err(InvalidState("invalid SAMI3 sector smoothing count"));
    }
    Ok(())
}
impl SectorPlan {
    pub fn matches(&self, model: &Sami3) -> bool {
        self.key == products::MappingKey::new(model)
    }
    pub fn evaluate(
        &self,
        model: &Sami3,
        smoothing_passes: usize,
        pool: &ThreadPool,
    ) -> Result<SectorGrid> {
        check_smoothing(smoothing_passes)?;
        if !self.matches(model) {
            return Err(InvalidState(
                "sector plan does not match this grid or rotation",
            ));
        }
        Ok(self.map.evaluate(
            model.plasma(),
            smoothing_passes,
            pool,
            &mut products::Densities::default(),
        ))
    }
}
pub(super) struct SectorMap {
    pub nx: usize,
    pub ny: usize,
    pub nl: usize,
    pub nz: usize,
    pub nodes: Vec<SectorNode>,
}
impl SectorMap {
    pub(super) fn evaluate(
        &self,
        cells: &[Plasma],
        smoothing: usize,
        pool: &ThreadPool,
        cache: &mut products::Densities,
    ) -> SectorGrid {
        // Sector nodes have fewer neighbors and better spatial locality
        // than geographic samples. Only build a new plane for very dense maps.
        let dense = self.nodes.len() / 8 >= cells.len();
        let mut density = if let Some(n) = cache.for_gather(cells, pool, dense) {
            self.gather(pool, |q| n[q])
        } else {
            self.gather(pool, |q| cells[q].ions_cm3.iter().sum())
        };
        if smoothing > 0 {
            self.smooth(&mut density, smoothing, pool);
        }
        self.assemble(&density, pool)
    }

    fn gather(&self, pool: &ThreadPool, get: impl Fn(usize) -> f64 + Sync) -> Vec<f64> {
        pool.install(|| {
            self.nodes
                .par_iter()
                .map(|node| {
                    if !node.covered() {
                        return 1.;
                    }
                    let a = node.first;
                    node.combine([a, a + 1, a + self.nz + 1, a + self.nz].map(&get))
                })
                .collect::<Vec<f64>>()
        })
    }

    pub(super) fn assemble<T: Sync + Copy + Into<f64>>(
        &self,
        density: &[T],
        pool: &ThreadPool,
    ) -> SectorGrid {
        assert_eq!(density.len(), self.nodes.len());
        let points = pool.install(|| {
            self.nodes
                .par_iter()
                .zip(density.par_iter())
                .map(|(node, &d)| SectorPoint {
                    position: node.position,
                    covered: node.covered(),
                    density_cm3: d.into(),
                })
                .collect()
        });
        SectorGrid {
            nx: self.nx,
            ny: self.ny,
            nl: self.nl,
            points,
        }
    }

    // Keep half-averages in the reference order. The last longitude uses
    // sector 2 as the eastern halo (the archived duplicated meridian).
    fn smooth(&self, a: &mut Vec<f64>, smoothing: usize, pool: &ThreadPool) {
        let (nx, ny, nl) = (self.nx, self.ny, self.nl);
        let mut b = vec![0.; a.len()];
        let combine = |lo: f64, v: f64, hi: f64| 0.5 * (0.5 * (v + hi) + 0.5 * (lo + v));
        pool.install(|| {
            for _ in 0..smoothing {
                for axis in 0..3 {
                    b.par_chunks_exact_mut(nx)
                        .enumerate()
                        .for_each(|(row, out)| {
                            let center = &a[row * nx..][..nx];
                            if axis == 0 {
                                out[0] = combine(center[0], center[0], center[1]);
                                for i in 1..nx - 1 {
                                    out[i] = combine(center[i - 1], center[i], center[i + 1]);
                                }
                                out[nx - 1] =
                                    combine(center[nx - 2], center[nx - 1], center[nx - 1]);
                            } else {
                                let (low, high) = if axis == 1 {
                                    (
                                        if row % ny == 0 { row } else { row - 1 },
                                        if row % ny == ny - 1 { row } else { row + 1 },
                                    )
                                } else {
                                    (
                                        if row < ny {
                                            row + (nl - 1) * ny
                                        } else {
                                            row - ny
                                        },
                                        if row >= (nl - 1) * ny {
                                            row - (nl - 2) * ny
                                        } else {
                                            row + ny
                                        },
                                    )
                                };
                                let left = &a[nx * low..][..nx];
                                let right = &a[nx * high..][..nx];
                                for i in 0..nx {
                                    out[i] = combine(left[i], center[i], right[i]);
                                }
                            }
                        });
                    std::mem::swap(a, &mut b);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compare_search(c: Configuration, nx: usize, ny: usize) {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let time = ModelTime::utc(Epoch {
            year: 2019,
            day: 134,
            utc_seconds: 0.,
        })
        .unwrap();
        let grid = Grid::new(c, time, &pool).unwrap();
        let g = Geometry {
            nx,
            ny,
            nz: c.points_per_line(),
            nf: c.field_lines,
        };
        let evaluate = |filter: bool| {
            let start = std::time::Instant::now();
            let mut result = vec![
                SectorNode {
                    position: grid.positions[0],
                    first: usize::MAX,
                    weights: [0.; 4],
                };
                nx * ny * c.longitudes
            ];
            pool.install(|| {
                result
                    .par_chunks_exact_mut(nx * ny)
                    .zip(grid.positions.par_chunks_exact(c.plane()))
                    .enumerate()
                    .for_each(|(k, (out, pos))| {
                        g.interpolate(pos, k * c.plane(), out, filter).unwrap();
                    })
            });
            eprintln!(
                "{} points, filtered={filter}, {:?}",
                result.len(),
                start.elapsed()
            );
            result
        };
        let slow = evaluate(false);
        let fast = evaluate(true);
        for (q, (a, b)) in slow.iter().zip(&fast).enumerate() {
            assert_eq!(a.first, b.first, "different sector cell at {q}");
            assert_eq!(a.weights.map(f64::to_bits), b.weights.map(f64::to_bits));
            assert_eq!(a.position, b.position);
        }
    }

    #[test]
    fn filtered_search_preserves_seams_and_cell_order() {
        compare_search(Configuration::REDUCED, 39, 21);
    }
    #[test]
    #[ignore = "manual reference-grid comparison with exhaustive sector search"]
    fn time_sector_search() {
        compare_search(Configuration::REFERENCE, 256, 128);
    }

    #[test]
    fn row_smoothing_matches_reference_boundary_order() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        for (nx, ny, nl) in [(3, 2, 2), (13, 11, 4), (64, 17, 5)] {
            let map = SectorMap {
                nx,
                ny,
                nl,
                nz: 1,
                nodes: Vec::new(),
            };
            let mut expected: Vec<_> = (0..nx * ny * nl)
                .map(|i| 1. + 1e5 * (0.025 * i as f64).sin().abs())
                .collect();
            let mut packed = expected.clone();
            for passes in [1, 2, 8] {
                for _ in 0..passes {
                    for (stride, n, wrap) in [(1, nx, false), (nx, ny, false), (nx * ny, nl, true)]
                    {
                        let f = expected.clone();
                        for (q, x) in expected.iter_mut().enumerate() {
                            let i = q / stride % n;
                            let a = if i > 0 {
                                q - stride
                            } else if wrap {
                                q + stride * (n - 1)
                            } else {
                                q
                            };
                            let b = if i + 1 < n {
                                q + stride
                            } else if wrap {
                                q - stride * (n - 2)
                            } else {
                                q
                            };
                            *x = 0.5 * (0.5 * (f[q] + f[b]) + 0.5 * (f[a] + f[q]));
                        }
                    }
                }
                map.smooth(&mut packed, passes, &pool);
                assert!(packed
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.to_bits() == b.to_bits()));
            }
        }
    }
    #[test]
    fn matches_reference_area_weights_longitude_gaps_and_smoothing() {
        let g = Geometry {
            nz: 17,
            nf: 7,
            nx: 13,
            ny: 11,
        };
        let (mut pos, mut cells) = (Vec::new(), Vec::new());
        for k in 0..4 {
            for j in 0..7 {
                for i in 0..17 {
                    let (k, j, t) = (k as f64, j as f64, (i as f64 - 8.) / 8.);
                    let latitude_deg = (9. + 10. * j) * t + 0.4 * k;
                    let longitude_deg = (356. + k * 87. + 5. * t + 0.15 * j).rem_euclid(360.);
                    let altitude_km = 85. + (35. + 70. * j * j) * (1. - t * t);
                    let mut cell = Plasma::default();
                    cell.ions_cm3[0] = 200.
                        + 1000. * (k + 1.)
                        + 100000. * (-((altitude_km - 320.) / 110.).powi(2)).exp() * (1. + 0.2 * t);
                    cells.push(cell);
                    pos.push(Position {
                        latitude_deg,
                        longitude_deg,
                        altitude_km,
                    });
                }
            }
        }
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let map = g.prepare(&pos, &pool).unwrap();
        let result = map.evaluate(&cells, 2, &pool, &mut products::Densities::default());
        assert_eq!(result.shape(), (13, 11, 4));
        let rows = include_str!("../../tests/data/sami3_sector.csv").lines();
        assert_eq!(result.points.len(), rows.clone().count());
        for (i, (x, line)) in result.points().iter().zip(rows).enumerate() {
            let expected = line.split(',').map(|v| v.parse::<f64>().unwrap());
            for (v, w) in [
                x.position.latitude_deg,
                x.position.longitude_deg,
                x.position.altitude_km,
                x.density_cm3,
                f64::from(x.covered),
            ]
            .into_iter()
            .zip(expected)
            {
                assert!(
                    (v - w).abs() <= 1e-10 * w.abs() + 1e-10,
                    "sector point {i}: {v:.12e} vs {w:.12e}"
                );
            }
        }
    }
}
