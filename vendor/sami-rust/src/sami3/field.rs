use super::column::*;
use super::*;
use crate::{
    chemistry::{MASS_AMU, POLARIZABILITY},
    sami3_photo_kernel::EUVAC,
};

// Nightglow depends only on altitude, shared by every longitude.
pub(super) fn nightglow(mesh: &mesh::Mesh, c: Configuration) -> Vec<f64> {
    let n = c.points_per_line();
    let mut k = Column::new(n, 1, 1);
    let mut table = Vec::with_capacity(c.plane() * 364);
    k.m[ARG] = 1.;
    for j in 0..c.field_lines {
        for i in 0..n {
            k.m[k.o[ALTS] + i] = mesh.at(mesh::ALTS, j * n + i);
        }
        table.extend_from_slice(nightglow_line(&mut k, n));
    }
    table
}

pub(super) fn nightglow_line(k: &mut Column, n: usize) -> &[f64] {
    let f = k.o[FLUXNT];
    k.m[ARG + 1] = 1.;
    k.sf1026(f, ARG + 1, ARG, ARG);
    k.m[ARG + 1] = 2.;
    k.sf584(f + 91 * n, ARG + 1, ARG, ARG);
    k.m[ARG + 1] = 3.;
    k.sf304(f + 182 * n, ARG + 1, ARG, ARG);
    k.m[ARG + 1] = 4.;
    k.sf1216(f + 273 * n, ARG + 1, ARG, ARG);
    &k.m[f..f + 364 * n]
}
#[derive(Clone, Copy, Default)]
pub(super) struct Integrated(pub [f64; 7]);
pub(super) struct Step<'a> {
    pub grid: &'a Grid,
    pub epoch: Epoch,
    pub dt: f64,
    pub drivers: Drivers,
    pub source: SolarEuv<'a>,
    pub drift: &'a [Drift],
    pub before: &'a [Neutral],
    pub after: &'a [Neutral],
    pub fraction: f64,
    pub precipitation: &'a [f64],
}
pub(super) fn configured_column(mut k: Column, c: Configuration, dt: f64, day: u32) -> Column {
    for (i, on) in c.active_ions.iter().enumerate() {
        k.m[ION_ON + i] = f64::from(*on);
    }
    for (i, x) in [
        (NION1, 1.),
        (NION2, 7.),
        (DENMIN, c.density_floor_cm3),
        (PSMOOTH, c.velocity_smoothing_passes as f64),
        (LCR, f64::from(c.corotation)),
        (CQE, c.electron_heating),
        (ANU_DRAG0, c.ion_drag),
        (DT, dt),
        (XHARDY, c.hardy_scale),
        (PCRIT, c.critical_radius_re),
        (DECAY_TIME, c.decay_seconds),
        (TMAX, c.maximum_temperature_k),
        (HALL, c.hall as u8 as f64),
        (NDAY, day as f64),
    ] {
        k.m[i] = x;
    }
    for (j, &a) in MASS_AMU.iter().enumerate() {
        k.m[AMI + j] = a;
        k.m[AMN + j] = a;
        for (i, &b) in MASS_AMU.iter().enumerate() {
            k.m[NUFACIN + i + 7 * j] =
                2.69e-9 / (a * b / (a + b)).sqrt() * (a / (a + b)) * POLARIZABILITY[j].sqrt();
        }
    }
    k
}
impl Step<'_> {
    pub(super) fn kernel(&self, k: Column) -> Column {
        let c = self.grid.config;
        let mut k = configured_column(k, c, self.dt, self.epoch.day);
        match self.source {
            SolarEuv::Fism(s) => {
                k.m[LFISM] = 1.;
                k.m[FLUX_FISM..FLUX_FISM + 105].copy_from_slice(s);
            }
            SolarEuv::Euvac => {
                let p = 0.5 * (self.drivers.f107_previous_day + self.drivers.f107_mean);
                for (i, row) in EUVAC.iter().enumerate() {
                    k.m[FLUX_EUVAC + i] =
                        row[0] * c.euvac_scale * (1. + row[1] * (p - 80.)).max(0.8) * 1e9;
                }
            }
        }
        k
    }
    /// Load a line into the same column workspace used for diagnostics and transport.
    pub(super) fn prepare(&self, k: &mut Column, line: usize, input: &[Plasma]) -> &[f64] {
        let g = self.grid;
        let c = g.config;
        let n = c.points_per_line();
        let f = self.fraction;
        let lerp = |a: f64, b: f64| a * (1. - f) + b * f;
        let j = line % c.field_lines;
        let o = &k.o;
        let range = j * n..(j + 1) * n;
        for (key, m) in [
            (DS, mesh::DS),
            (D2S, mesh::D2S),
            (D22S, mesh::D22S),
            (DELS, mesh::DELS),
            (BRS, mesh::BRS),
            (PS, mesh::PS),
            (BLATS, mesh::BLATS),
            (ALTS, mesh::ALTS),
        ] {
            k.m[o[key]..][..n].copy_from_slice(&g.mesh.m[g.mesh.o[m]..][range.clone()]);
        }
        k.m[o[COSCHICRIT]..][..n].copy_from_slice(&g.critical_cosines[range]);
        for (i, cell) in input[line * n..(line + 1) * n].iter().enumerate() {
            let id = line * n + i;
            let a = &self.before[id];
            let b = &self.after[id];
            let p = g.positions[id];
            let site = &g.sites[id];
            k.m[o[GLATS] + i] = p.latitude_deg;
            k.m[o[GLONS] + i] = p.longitude_deg;
            k.m[o[BMS] + i] = site.b;
            for r in 0..3 {
                for s in 0..3 {
                    k.m[o[DVEC] + i + n * (r + 3 * s)] = site.d[r][s];
                }
            }
            k.m[o[W] + i] = c.vertical_wind_cm_s * c.wind_scale;
            k.m[o[U] + i] = lerp(a.east_cm_s, b.east_cm_s);
            k.m[o[V] + i] = lerp(a.north_cm_s, b.north_cm_s);
            k.m[o[TN] + i] = lerp(a.temperature_k, b.temperature_k);
            k.m[o[TPN] + i] = self.precipitation[id];
            k.m[o[VEXBP] + i] = self.drift[id].p;
            k.m[o[TE] + i] = cell.electron_temperature_k;
            for s in 0..7 {
                let t = i + s * n;
                k.m[o[DENI] + t] = cell.ions_cm3[s];
                k.m[o[TI] + t] = cell.ion_temperature_k[s];
                k.m[o[VSI] + t] = cell.parallel_velocity_cm_s[s];
                k.m[o[DENN] + t] = lerp(a.density_cm3[s], b.density_cm3[s]);
            }
        }
        k.zenith(self.epoch.utc_seconds / 3600., 1., 1., 1.);
        &g.night[j * 364 * n..(j + 1) * 364 * n]
    }
    pub(super) fn solve(
        &self,
        pool: &ThreadPool,
        input: &[Plasma],
        scratch: &mut Scratch,
        conductance: bool,
        mode: RateMode,
        _accelerator: Option<&mut acceleration::Accelerator>,
    ) -> Result<(Vec<Integrated>, f64)> {
        #[cfg(feature = "wgpu")]
        if let Some(engine) = _accelerator {
            return engine.advance_lines(self, pool, input, scratch, conductance);
        }
        self.advance(pool, input, scratch, conductance, mode)
    }
    pub(super) fn advance(
        &self,
        pool: &ThreadPool,
        input: &[Plasma],
        scratch: &mut Scratch,
        conductance: bool,
        mode: RateMode,
    ) -> Result<(Vec<Integrated>, f64)> {
        let c = self.grid.config;
        let n = c.points_per_line();
        let lines = c.field_lines * c.longitudes;
        let kernel = self.kernel(Column::solver(n));
        let bands = kernel.bands();
        // Keep a bounded number of column allocations even with work stealing.
        let grain = lines.div_ceil(pool.current_num_threads() * 4).max(4);
        let width = grain * n;
        let Scratch { field, transported } = scratch;
        field.resize(c.len(), Plasma::default());
        transported.resize(c.len(), Plasma::default());
        let mut integrals = vec![Integrated::default(); if conductance { lines } else { 0 }];
        let batch = |chunk: usize,
                     out: &mut [Plasma],
                     cache: &mut [Plasma],
                     ints: &mut [Integrated]|
         -> Result<f64> {
            let mut k = kernel.clone();
            let mut minimum = 1e6_f64;
            for (j, (cells, slots)) in out
                .chunks_exact_mut(n)
                .zip(cache.chunks_exact_mut(n))
                .enumerate()
            {
                let line = chunk * grain + j;
                let night = self.prepare(&mut k, line, input);
                let rates = match mode {
                    RateMode::Direct => Rates::Direct,
                    RateMode::Record => Rates::Save(slots),
                    RateMode::Reuse => Rates::Replay(slots),
                };
                k.transprt(1., 1., night, &bands, conductance, false, rates);
                minimum = minimum.min(finish_line(&k, cells, ints.get_mut(j), &c)?);
            }
            Ok(minimum)
        };
        let minimum = pool.install(|| {
            let chunks = field
                .par_chunks_mut(width)
                .zip(transported.par_chunks_mut(width))
                .enumerate();
            if conductance {
                chunks
                    .zip(integrals.par_chunks_mut(grain))
                    .map(|((chunk, (out, cache)), ints)| batch(chunk, out, cache, ints))
                    .try_reduce(|| 1e6_f64, |a, b| Ok(a.min(b)))
            } else {
                chunks
                    .map(|(chunk, (out, cache))| batch(chunk, out, cache, &mut []))
                    .try_reduce(|| 1e6_f64, |a, b| Ok(a.min(b)))
            }
        })?;
        Ok((integrals, minimum))
    }
}

/// During one attempted step these three seven-species arrays are independent
/// of dt. The advection destination is idle until the final field solve. Its
/// storage is never read as plasma until advect has overwritten every cell.
#[derive(Clone, Copy)]
pub(super) enum RateMode {
    Direct,
    Record,
    Reuse,
}
pub(super) enum Rates<'a> {
    Direct,
    Save(&'a mut [Plasma]),
    Replay(&'a [Plasma]),
    #[cfg(feature = "wgpu")]
    Device,
}
impl<'a> Rates<'a> {
    pub(super) fn device(&self) -> bool {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Device => true,
            _ => false,
        }
    }
    pub(super) fn restore(&self, k: &mut Column, n: usize) -> bool {
        let Self::Replay(slots) = self else {
            return false;
        };
        debug_assert_eq!(slots.len(), n);
        for (z, slot) in slots.iter().enumerate() {
            for s in 0..7 {
                let q = z + s * n;
                k.m[k.o[LOCAL_PROD] + q] = slot.ions_cm3[s];
                k.m[k.o[LOCAL_LOSS] + q] = slot.ion_temperature_k[s];
                k.m[k.o[LOCAL_PHPRODR] + q] = slot.parallel_velocity_cm_s[s];
            }
        }
        true
    }
    pub(super) fn save(self, k: &Column, n: usize) {
        let Self::Save(slots) = self else { return };
        debug_assert_eq!(slots.len(), n);
        for (z, slot) in slots.iter_mut().enumerate() {
            for s in 0..7 {
                let q = z + s * n;
                slot.ions_cm3[s] = k.m[k.o[LOCAL_PROD] + q];
                slot.ion_temperature_k[s] = k.m[k.o[LOCAL_LOSS] + q];
                slot.parallel_velocity_cm_s[s] = k.m[k.o[LOCAL_PHPRODR] + q];
            }
        }
    }
}

pub(super) fn finish_line(
    k: &Column,
    cells: &mut [Plasma],
    integral: Option<&mut Integrated>,
    c: &Configuration,
) -> Result<f64> {
    let n = cells.len();
    let mut minimum = 1e6_f64;
    if k.m[ARG + 15] != 0. {
        return Err(InvalidState("SAMI3 field solver stopped"));
    }
    for (i, cell) in cells.iter_mut().enumerate() {
        cell.electron_temperature_k = k.m[k.o[TE] + i];
        let mut speed = 1_f64;
        for s in 0..7 {
            let t = i + s * n;
            cell.ions_cm3[s] = k.m[k.o[DENI] + t];
            cell.ion_temperature_k[s] = k.m[k.o[TI] + t];
            let velocity = k.m[k.o[VSI] + t];
            cell.parallel_velocity_cm_s[s] = velocity;
            speed = speed.max(velocity.abs());
        }
        if !cell.valid(c) {
            return Err(InvalidState("invalid SAMI3 field solution"));
        }
        minimum = minimum.min(k.m[k.o[DELS] + i] / speed);
    }
    if let Some(dest) = integral {
        let values = [HIPCP, HIPCPHI, HIHCM, HIDPV, HIDPHIV, HIDPG, HIDPHIG].map(|m| k.m[m]);
        if values.iter().any(|v| !v.is_finite()) {
            return Err(InvalidState("invalid SAMI3 conductance"));
        }
        *dest = Integrated(values);
    }
    Ok(minimum)
}
