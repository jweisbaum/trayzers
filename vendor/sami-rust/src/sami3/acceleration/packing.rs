//! Convert immutable plans once, keep host masks and never upload the
//! complete plasma structure. No conversion can affect simulation state.
use super::{
    dispatch::{Job, Reduction, WORDS},
    *,
};
use crate::sami3::sample::{Cut, Edge, Stencil};

fn zeros<T: Copy + Default>(n: usize) -> Option<Vec<T>> {
    let mut values = Vec::new();
    values.try_reserve_exact(n).ok()?;
    values.resize(n, T::default());
    Some(values)
}

fn orient(a: usize, b: usize, f: f64) -> (u32, u32, f32) {
    // Round the smaller barycentric weight directly, even very near a vertex.
    if f > 0.5 {
        (b as u32, a as u32, (1. - f) as f32)
    } else {
        (a as u32, b as u32, f as f32)
    }
}
fn pack(sample: Option<Stencil>) -> ([u32; 7], [f32; 4]) {
    let Some(s) = sample else {
        return ([0; 7], [0.; 4]);
    };
    let (west, east, lon) = orient(s.west, s.east, s.fraction);
    let (first, last, alpha, kind) = match s.cut {
        Cut::Vertex(q) => (Edge(q, q, 0.), Edge(q, q, 0.), 0., 1),
        Cut::One(e) => (e, e, 0., 1),
        Cut::Blend(a, b, w) => (a, b, w, 1),
        Cut::Vertical(a, b, w) => (a, b, w, 2),
    };
    let (first, last, alpha) = if alpha > 0.5 {
        (last, first, 1. - alpha)
    } else {
        (first, last, alpha)
    };
    let (a, b, u) = orient(first.0, first.1, first.2);
    let (c, d, v) = orient(last.0, last.1, last.2);
    ([west, east, a, b, c, d, kind], [lon, u, v, alpha as f32])
}

impl GeographicPlan {
    fn gpu_tables(&self, pool: &ThreadPool) -> Option<Arc<Tables>> {
        self.packed
            .get_or_init(|| {
                // Reserve a zero destination offset for the first device tile.
                let mut ids = zeros::<u32>(1 + 7 * self.samples.len())?;
                let mut weights = zeros::<f32>(4 * self.samples.len())?;
                pool.install(|| {
                    ids[1..]
                        .par_chunks_exact_mut(7)
                        .zip(weights.par_chunks_exact_mut(4))
                        .zip(self.samples.par_iter())
                        .for_each(|((id, w), s)| {
                            let (ix, coef) = pack(*s);
                            id.copy_from_slice(&ix);
                            w.copy_from_slice(&coef);
                        })
                });
                let nz = self.heights.len();
                let first_gap = pool.install(|| {
                    ids[1..]
                        .par_chunks_exact(nz * 7)
                        .map(|row| row.chunks_exact(7).position(|x| x[6] == 0).unwrap_or(nz) as u32)
                        .collect()
                });
                Some(Arc::new(Tables {
                    ids,
                    weights,
                    first_gap,
                    sector: false,
                }))
            })
            .clone()
    }
}

impl SectorPlan {
    fn gpu_tables(&self, pool: &ThreadPool) -> Option<Arc<Tables>> {
        self.packed
            .get_or_init(|| {
                let m = &self.map;
                let mut ids = zeros::<u32>(m.nodes.len() + 5)?;
                ids[..4].copy_from_slice(&[m.nx as u32, m.ny as u32, m.nl as u32, m.nz as u32]);
                let mut weights = zeros::<f32>(4 * m.nodes.len())?;
                pool.install(|| {
                    ids[5..]
                        .par_iter_mut()
                        .zip(weights.par_chunks_exact_mut(4))
                        .zip(m.nodes.par_iter())
                        .for_each(|((id, w), node)| {
                            if node.covered() {
                                *id = (node.first + 1) as u32;
                                let sum = node.weights.iter().sum::<f64>();
                                w.copy_from_slice(&node.weights.map(|v| (v / sum) as f32));
                            }
                        })
                });
                Some(Arc::new(Tables {
                    ids,
                    weights,
                    first_gap: Vec::new(),
                    sector: true,
                }))
            })
            .clone()
    }
}

impl Batch<'_> {
    fn skip(&mut self, note: &str) {
        if !self.accelerator.notes.iter().any(|s| s == note) {
            self.accelerator.notes.push(note.to_string());
        }
    }

    fn density(&mut self, output_len: usize) -> Option<Arc<Vec<f32>>> {
        self.accelerator.worker.as_ref()?;
        if self.model.plasma().len() > WORDS || output_len > WORDS {
            self.skip("CPU used for output larger than the portable GPU buffer limit");
            return None;
        }
        if self.plasma.is_none() {
            // Keep the indexed Rayon collection. Collecting Option<Vec<_>>
            // loses exact lengths and copies an entire density plane.
            let invalid = std::sync::atomic::AtomicBool::new(false);
            let mut plasma = Vec::new();
            if plasma.try_reserve_exact(self.model.plasma().len()).is_err() {
                self.skip("CPU used after a density staging allocation failed");
                return None;
            }
            let convert = |n: f64| {
                let value = n as f32;
                if n != 0. && !(1e-20..=1e28).contains(&value) {
                    invalid.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                value
            };
            self.pool.install(|| {
                if let Some(n) = self.densities.plane() {
                    n.par_iter()
                        .copied()
                        .map(convert)
                        .collect_into_vec(&mut plasma);
                } else {
                    self.model
                        .plasma()
                        .par_iter()
                        .map(|cell| convert(cell.ions_cm3.iter().sum()))
                        .collect_into_vec(&mut plasma);
                }
            });
            if invalid.into_inner() {
                self.skip("CPU used for densities outside the GPU precision range");
                return None;
            }
            self.plasma = Some(Arc::new(plasma));
        }
        self.plasma.clone()
    }

    fn geographic_job(&mut self, plan: &GeographicPlan) -> Option<Job> {
        let plasma = self.density(plan.samples.len())?;
        Some(Job {
            plasma,
            tables: plan.gpu_tables(self.pool).or_else(|| {
                self.skip("CPU used after a plan staging allocation failed");
                None
            })?,
            passes: 0,
            reduction: None,
        })
    }

    pub(super) fn gpu_profiles(&mut self, plan: &GeographicPlan) -> Option<Vec<Profile>> {
        let job = self.geographic_job(plan)?;
        let pool = self.pool;
        let nz = plan.heights.len();
        self.accelerator.run(&job, |values| {
            pool.install(|| {
                values
                    .par_chunks_exact(nz)
                    .zip(job.tables.ids[1..].par_chunks_exact(nz * 7))
                    .map(|(row, ids)| {
                        let mut density = Vec::with_capacity(nz);
                        for (&v, entry) in row.iter().zip(ids.chunks_exact(7)) {
                            if entry[6] == 0 {
                                if v != -1. {
                                    return None;
                                }
                                density.push(None);
                            } else {
                                density.push(Some(v as f64));
                            }
                        }
                        // Validates finite, nonnegative densities for covered points.
                        Profile::from_levels(plan.heights.clone(), density).ok()
                    })
                    .collect()
            })
        })
    }

    pub(super) fn gpu_sector(&mut self, plan: &SectorPlan, passes: usize) -> Option<SectorGrid> {
        let plasma = self.density(plan.map.nodes.len())?;
        let job = Job {
            plasma,
            tables: plan.gpu_tables(self.pool).or_else(|| {
                self.skip("CPU used after a plan staging allocation failed");
                None
            })?,
            passes,
            reduction: None,
        };
        let pool = self.pool;
        self.accelerator.run(&job, |values| {
            pool.install(|| {
                values
                    .par_iter()
                    .zip(job.tables.ids[5..].par_iter())
                    .all(|(&x, &id)| x.is_finite() && x >= 0. && (passes > 0 || id != 0 || x == 1.))
            })
            .then(|| plan.map.assemble(values, pool))
        })
    }

    pub(super) fn gpu_products<const N: usize>(
        &mut self,
        plan: &GeographicPlan,
        tops: [usize; N],
        method: Quadrature,
        (low, high): (f64, f64),
    ) -> Option<Vec<VerticalProducts<N>>> {
        let h = &plan.heights;
        let nz = h.len();
        // Bound the accumulated f32 roundoff and avoid subnormal intervals.
        if nz > 256 || h.windows(2).any(|x| x[1] - x[0] < 1e-9) {
            if self.accelerator.worker.is_some() {
                self.skip("CPU used for tall or closely spaced vertical reductions");
            }
            return None;
        }
        let mut job = self.geographic_job(plan)?;
        let mut levels: Vec<_> = tops.into_iter().filter(|&i| i > 0 && i < nz).collect();
        levels.sort_unstable();
        levels.dedup();
        let (start, end) = if low.is_finite()
            && high.is_finite()
            && low < high
            && h[0] <= low
            && h[nz - 1] >= high
        {
            (
                h.partition_point(|&v| v < low),
                h.partition_point(|&v| v <= high),
            )
        } else {
            (0, 0)
        };
        let mut args = vec![
            nz as u32,
            levels.len() as u32,
            start as u32,
            end as u32,
            u32::from(method == Quadrature::Trapezoidal),
        ];
        args.extend(levels.iter().map(|&v| v as u32));
        let mut dz = vec![0.; nz];
        for i in 1..nz {
            dz[i] = (h[i] - h[i - 1]) as f32;
        }
        job.reduction = Some(Arc::new(Reduction { args, dz }));
        let width = levels.len() + 1;
        let indices = tops.map(|i| levels.binary_search(&i).ok());
        let pool = self.pool;
        let model = self.model;
        self.accelerator.run(&job, |values| {
            pool.install(|| {
                values
                    .par_chunks_exact(width)
                    .zip(plan.samples.par_chunks_exact(nz))
                    .zip(job.tables.first_gap.par_iter())
                    .map(|((row, stencils), &gap)| {
                        for (&level, &tec) in levels.iter().zip(row) {
                            if level < gap as usize {
                                if !tec.is_finite() || tec < 0. {
                                    return None;
                                }
                            } else if tec != -1. {
                                return None;
                            }
                        }
                        let tec = indices
                            .map(|slot| slot.and_then(|j| (row[j] >= 0.).then_some(row[j] as f64)));
                        let index = row[width - 1];
                        // Check the peak mask even when no TEC tops were
                        // requested. A gap below the F2 range is harmless.
                        let missing = end < start + 3
                            || (gap < end as u32
                                && stencils[start..end].iter().any(Option::is_none));
                        if (index == -1.) != missing {
                            return None;
                        }
                        let get = |j: usize| stencils[j].as_ref().map(|s| s.value(model));
                        let peak = if index == -1. {
                            None
                        } else if index == -3. || index == -4. {
                            let (edge, neighbor) = if index == -3. {
                                (start, start + 1)
                            } else {
                                (end - 1, end - 2)
                            };
                            if get(edge)? <= get(neighbor)? {
                                return None;
                            }
                            None
                        } else if index == -2. {
                            // An f32 tie can move an F2 maximum to or from a boundary.
                            let density = stencils
                                .iter()
                                .map(|s| s.as_ref().map(|s| s.value(model)))
                                .collect();
                            Profile::from_levels(plan.heights.clone(), density)
                                .ok()?
                                .f2_peak(low, high)
                        } else {
                            if !(index.fract() == 0.
                                && index > start as f32
                                && index + 1. < end as f32)
                            {
                                return None;
                            }
                            let i = index as usize;
                            let (a, b, c) = (get(i - 1)?, get(i)?, get(i + 1)?);
                            if b < a || b <= c {
                                return None;
                            }
                            Some(products::fitted_peak([h[i - 1], h[i], h[i + 1]], [a, b, c]))
                        };
                        Some(VerticalProducts { tec, peak })
                    })
                    .collect()
            })
        })
    }
}
