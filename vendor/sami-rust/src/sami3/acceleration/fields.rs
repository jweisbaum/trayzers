//! Mixed-precision, replayable field-line batches. A tile always contains
//! complete lines. Nothing here mutates the accepted plasma or model clock.
use super::{
    dispatch::{FieldJob, FieldReply, FieldTable},
    *,
};
use crate::sami3::{
    column::*,
    field::{self, Integrated, Step},
};
use std::collections::VecDeque;

// Bound both the column workspaces and all GPU bindings independently of
// the number of longitudes. Even the largest binding is below 7 MiB.
pub(super) const TILE_CELLS: usize = 16384;
pub(super) const IN_FLIGHT: usize = 3;
// Float counts per cell. The device retains the 50 equation inputs and
// the 14 temporary Thomas coefficients until both sweeps have completed.
pub(super) const INPUT: usize = 92;
pub(super) const EQUATIONS: usize = 50;
pub(super) const RESULT: usize = 19;
pub(super) const SCRATCH: usize = 14;

fn source_data(k: &mut Column, n: usize, buf: &mut [f32]) {
    // Keep the reference temperature fits, including the 1700 K switch.
    let rates = k.o[98];
    k.chemrate(rates, 1., 1.);
    for (z, row) in buf.chunks_exact_mut(INPUT).enumerate() {
        for (dst, key) in row[..28].chunks_exact_mut(7).zip([DENI, TI, VSI, DENN]) {
            for (s, x) in dst.iter_mut().enumerate() {
                *x = k.m[k.o[key] + z + s * n] as f32;
            }
        }
        let cx = k.m[k.o[CX] + z];
        if cx < k.m[k.o[COSCHICRIT] + z] {
            row[28] = -1.;
        } else {
            let cols = k.photon_columns(n, z, cx.acos());
            row[28..31].copy_from_slice(&cols.map(|x| x as f32));
        }
        for (j, x) in row[31..52].iter_mut().enumerate() {
            *x = k.m[rates + z + j * n] as f32;
        }
        // The CPU has applied nightglow, precipitation, recombination,
        // neutral collisions and pressure gradients. Ion terms follow on
        // device. Split the signed force to retain small residuals.
        for s in 0..7 {
            let i = z + s * n;
            let force = k.m[k.o[VSID] + i] + k.m[k.o[LOCAL_VSI_OLD] + i] / k.m[DT];
            row[52 + s] = force as f32;
            row[59 + s] = k.m[k.o[LOCAL_NUINT] + i] as f32;
            row[66 + s] = k.m[k.o[LOCAL_PROD] + i] as f32;
            row[73 + s] = k.m[k.o[LOCAL_LOSS] + i] as f32;
            row[85 + s] = (force - row[52 + s] as f64) as f32;
        }
        for (j, key) in [BMS, D22S, TE].into_iter().enumerate() {
            row[80 + j] = k.m[k.o[key] + z] as f32;
        }
        row[83] = k.photo_factor(z) as f32;
        row[84] = f32::from(k.m[k.o[ALTS] + z] < 90.);
    }
}

fn install(k: &mut Column, n: usize, data: &[f32], line: usize, lines: usize) -> Result<()> {
    let plane = lines * n * 7;
    for i in 0..n {
        let cell = i * lines + line;
        let day = 2 * plane + cell * 5;
        let rates = &data[day..day + 5];
        if rates.iter().any(|&v| !v.is_finite() || v < 0.) {
            return Err(InvalidState("invalid GPU field source"));
        }
        k.add_daylight(n, i, rates);
        for s in 0..7 {
            let velocity = data[cell * 7 + s] as f64;
            let density = data[plane + cell * 7 + s] as f64;
            if !velocity.is_finite() || !density.is_finite() || density < 0. {
                return Err(InvalidState("invalid GPU field solution"));
            }
            let mut floor = k.m[DENMIN];
            if k.m[k.o[ALTS] + i] > k.m[PCRIT] * RE {
                if s == 0 {
                    floor = floor.max(0.1);
                }
                if s == 4 {
                    floor = floor.max(0.01);
                }
            }
            k.m[k.o[VSI] + s * n + i] = velocity;
            k.m[k.o[DENI] + s * n + i] = density.max(floor);
        }
    }
    k.temperatures(n);
    Ok(())
}

// Compare complete control lines against the untouched f64 implementation.
// Use an absolute tolerance around zero velocity and tiny populations.
fn check_line(cpu: &Column, gpu: &Column, n: usize) -> Result<()> {
    for (key, len, atol) in [
        (DENI, 7 * n, 1e-8),
        (VSI, 7 * n, 0.25),
        (TE, n, 0.002),
        (TI, 7 * n, 0.002),
    ] {
        let start = cpu.o[key];
        for (&a, &b) in cpu.m[start..start + len].iter().zip(&gpu.m[start..]) {
            if !a.is_finite() || !b.is_finite() || (a - b).abs() > atol + 2e-4 * a.abs() {
                return Err(InvalidState("GPU field line disagrees with CPU control"));
            }
        }
    }
    Ok(())
}

impl Accelerator {
    fn dispatch_field(&mut self, job: FieldJob) -> Result<FieldReply> {
        if job.input.iter().any(|x| !x.is_finite()) {
            return Err(InvalidState("field input outside GPU precision range"));
        }
        self.worker
            .as_mut()
            .ok_or(InvalidState("no field device"))?
            .submit_field(job)
            .map_err(|_| InvalidState("GPU field worker unavailable"))
    }

    fn read_field(&mut self, pending: FieldReply) -> Result<Vec<f32>> {
        pending.wait().map_err(|reason| {
            self.notes
                .push(format!("{} field dispatch failed ({reason})", self.active));
            InvalidState("field dispatch failed")
        })
    }

    pub(in crate::sami3) fn advance_lines(
        &mut self,
        step: &Step<'_>,
        pool: &ThreadPool,
        input: &[Plasma],
        scratch: &mut Scratch,
        conductance: bool,
    ) -> Result<(Vec<Integrated>, f64)> {
        let c = step.grid.config;
        let n = c.points_per_line();
        let lines = c.field_lines * c.longitudes;
        let tile = lines.div_ceil(lines.div_ceil(TILE_CELLS / n));
        let batch = (tile * IN_FLIGHT).min(lines);
        let kernel = step.kernel(Column::solver(n));
        let mut coeff = kernel.source_table();
        coeff.extend([
            (1. / step.dt) as f32,
            c.ion_drag as f32,
            c.density_floor_cm3 as f32,
        ]);
        if coeff.iter().any(|x| !x.is_finite()) {
            return Err(InvalidState("field table outside GPU precision range"));
        }
        let mut ids: Vec<_> = kernel.m[ICHEM..ICHEM + 63]
            .iter()
            .map(|&v| v as u32 - 1)
            .collect();
        ids.extend([n as u32, c.velocity_smoothing_passes as u32]);
        let table = Arc::new(FieldTable { ids, coeff });
        let bands = kernel.bands();
        let mut minimum = 1e6_f64;
        let mut integrals = vec![Integrated::default(); if conductance { lines } else { 0 }];
        scratch.field.resize(c.len(), Plasma::default());
        scratch.transported.resize(c.len(), Plasma::default());
        let mut work = std::mem::take(&mut self.columns);
        if work.first().is_some_and(|k| k.m.len() != kernel.m.len()) {
            work.clear();
        }
        work.resize(batch, kernel.clone());
        // Refill each slot as soon as its previous tile is consumed. Keep
        // the original input immutable through the last control-line check.
        let mut free: Vec<_> = work.chunks_mut(tile).collect();
        let mut pending = VecDeque::with_capacity(IN_FLIGHT);
        let mut next = 0;
        while next < lines || !pending.is_empty() {
            while next < lines && !free.is_empty() {
                let slot = free.pop().unwrap();
                let count = slot.len().min(lines - next);
                let mut data = vec![0.; INPUT * count * n];
                pool.install(|| {
                    slot[..count]
                        .par_iter_mut()
                        .zip(data.par_chunks_exact_mut(INPUT * n))
                        .enumerate()
                        .for_each(|(j, (k, buf))| {
                            k.m[..ARG + 16].copy_from_slice(&kernel.m[..ARG + 16]);
                            let night = step.prepare(k, next + j, input);
                            k.transprt(1., 1., night, &[], conductance, true, field::Rates::Device);
                            source_data(k, n, buf);
                        })
                });
                let reply = self.dispatch_field(FieldJob {
                    input: data,
                    table: Arc::clone(&table),
                })?;
                pending.push_back((next, count, slot, reply));
                next += count;
            }
            let (base, count, slot, reply) = pending.pop_front().unwrap();
            let columns = &mut slot[..count];
            let cells = count * n;
            let solved = self.read_field(reply)?;
            let out = &mut scratch.field[base * n..base * n + cells];
            let mut tile_integrals = vec![Integrated::default(); count];
            let limit = pool.install(|| {
                columns
                    .par_iter_mut()
                    .zip(out.par_chunks_exact_mut(n))
                    .zip(tile_integrals.par_iter_mut())
                    .enumerate()
                    .map(|(j, ((k, dst), integral))| {
                        install(k, n, &solved, j, count)?;
                        if j == 0 || j + 1 == count {
                            let mut cpu = kernel.clone();
                            let night = step.prepare(&mut cpu, base + j, input);
                            cpu.transprt(
                                1.,
                                1.,
                                night,
                                &bands,
                                conductance,
                                false,
                                field::Rates::Direct,
                            );
                            check_line(&cpu, k, n)?;
                        }
                        field::finish_line(k, dst, conductance.then_some(integral), &c)
                    })
                    .try_reduce(|| 1e6_f64, |a, b| Ok(a.min(b)))
            })?;
            minimum = minimum.min(limit);
            if conductance {
                integrals[base..base + count].copy_from_slice(&tile_integrals);
            }
            free.push(slot);
        }
        self.columns = work;
        Ok((integrals, minimum))
    }
}
