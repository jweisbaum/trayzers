//! On-demand SAMI3 diagnostics. Each reader holds a single reusable TRANSPRT
//! workspace. No diagnostic arrays are retained in the integration state.
use super::{column::*, field::Step, physics::Band, transport::Electric, *};

/// The velocity responsible for a COURANT constraint. Ion indices are zero-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Parallel(usize),
    Vexbs,
    Vexbp,
    Vexbh,
}

/// Diagnostic of the cell restricting the current step size. `index` addresses
/// both [Sami3::positions] and [Sami3::plasma]. The velocity retains its sign.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CourantLimiter {
    pub index: usize,
    pub motion: Motion,
    pub length_cm: f64,
    pub velocity_cm_s: f64,
    /// The reference limit includes a factor of 1.5 and a 1 cm/s speed floor.
    pub seconds: f64,
}

impl Sami3 {
    /// Find the limiting cell from the current parallel velocities and face
    /// drifts. They are unchanged by the subsequent density/temperature update,
    /// so this reproduces [StepInfo::courant_seconds] after a successful step.
    /// This optional reduction does an additional pass over the full mesh.
    /// Ties use the lowest flat index. Returns None if the original 10⁶ s
    /// sentinel sets the bound instead of a cell.
    pub fn courant_limiter(&self, pool: &ThreadPool) -> Option<CourantLimiter> {
        let m = &self.grid.mesh;
        let c = self.configuration();
        let plane = c.plane();
        let n = c.points_per_line();
        pool.install(|| {
            self.plasma
                .par_chunks_exact(plane)
                .zip(self.drift.par_chunks_exact(plane))
                .enumerate()
                .filter_map(|(k, (plasma, drift))| {
                    let mut best = None;
                    let mut limit = 1e6;
                    for (q, (cell, v)) in plasma.iter().zip(drift).enumerate() {
                        let z = q + q / n;
                        let mut test = |motion, length_cm, velocity_cm_s: f64| {
                            let t = length_cm / velocity_cm_s.abs().max(1.);
                            if t < limit {
                                limit = t;
                                best = Some(CourantLimiter {
                                    index: k * plane + q,
                                    motion,
                                    length_cm,
                                    velocity_cm_s,
                                    seconds: 1.5 * t,
                                });
                            }
                        };
                        let speeds = &cell.parallel_velocity_cm_s;
                        let mut ion = 0;
                        for j in 1..7 {
                            if speeds[j].abs() > speeds[ion].abs() {
                                ion = j;
                            }
                        }
                        test(Motion::Parallel(ion), m.at(mesh::DELS, q), speeds[ion]);
                        test(Motion::Vexbs, m.at(mesh::XDELS, q), v.s);
                        test(Motion::Vexbp, m.at(mesh::XDELP, z), v.p);
                        test(Motion::Vexbh, m.at(mesh::XDELH, z), v.h);
                    }
                    best
                })
                .min_by(|a, b| a.seconds.total_cmp(&b.seconds).then(a.index.cmp(&b.index)))
        })
    }
}

/// CURRENT_JP_JPHI in Gaussian cgs units. Uses the potential gradients on
/// the staggered grid before drift scaling, velocity clipping or attenuation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Current {
    pub ep_statvolt_cm: f64,
    pub ephi_statvolt_cm: f64,
    pub jp_statamp_cm2: f64,
    pub jphi_statamp_cm2: f64,
}

/// Local sigma values in the code's cgs units. The last two include an
/// additional factor of inverse ion gyrofrequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conductivity {
    pub parallel: f64,
    pub pedersen: f64,
    pub hall: f64,
    pub sigmapic: f64,
    pub sigmahic: f64,
}

/// Line integrals in the native SAMI3 order and normalization.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conductance {
    pub hipcp: f64,
    pub hipcphi: f64,
    pub hihcm: f64,
    pub hidpv: f64,
    pub hidphiv: f64,
    pub hidpg: f64,
    pub hidphig: f64,
    pub hipc: f64,
    pub hihc: f64,
    pub hidv: f64,
}

/// Per-ion quantities use the SAMI3 order H+, O+, NO+, O2+, He+, N2+, N+.
/// For the collision matrices, the first index selects the incident ion and
/// the second selects its collision partner. Inactive ions have zero rates.
#[derive(Debug, Clone, PartialEq)]
pub struct CellDiagnostics {
    pub position: Position,
    pub plasma: Plasma,
    pub neutral_cm3: [f64; 7],
    pub neutral_temperature_k: f64,
    /// Geographic east, north, up.
    pub wind_cm_s: [f64; 3],
    /// VNQ, VNP, VNPHI after projection into the magnetic basis.
    pub projected_wind_cm_s: [f64; 3],
    /// VEXBP, VEXBS, VEXBH from the most recent potential update.
    pub drift_cm_s: [f64; 3],
    /// GS, GP and GPHI in the local Apex basis.
    pub gravity_cm_s2: [f64; 3],
    pub magnetic_field_gauss: f64,
    pub cosine_zenith: f64,
    pub conductivity: Conductivity,
    /// No potential exists before the first accepted step.
    pub current: Option<Current>,
    pub nuen_s: f64,
    pub nuei_s: f64,
    pub nuin_s: [[f64; 7]; 7],
    pub nuij_s: [[f64; 7]; 7],
    pub nuin_total_s: [f64; 7],
    pub collision_total_s: [f64; 7],
    pub sumvsi_cm_s2: [f64; 7],
    /// VSID on the right-hand side of each parallel momentum equation.
    pub parallel_forcing_cm_s2: [f64; 7],
    pub photoionization_s: [f64; 7],
    pub chemical_production_cm3_s: [f64; 7],
    pub chemical_loss_cm3_s: [f64; 7],
    /// Original LOSS_TOT is recombination only.
    pub recombination_loss_s: [f64; 7],
    /// Production and effective first-order loss passed to DENSOLV2.
    pub production_cm3_s: [f64; 7],
    pub loss_s: [f64; 7],
    pub hardy_production_cm3_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineDiagnostics {
    pub epoch: Epoch,
    pub shell: usize,
    pub longitude: usize,
    pub potential_age_seconds: Option<f64>,
    pub integrated: Conductance,
    pub cells: Vec<CellDiagnostics>,
}

pub struct Diagnostics<'a> {
    model: &'a Sami3,
    pass: Step<'a>,
    kernel: Column,
    bands: Vec<Band>,
    electric: Option<Electric<'a>>,
}

impl Sami3 {
    /// Recompute instantaneous rates and conductivities from the current
    /// plasma and interpolated atmosphere without advancing the clock. The
    /// last applied drivers, precipitation and electric potential are held.
    /// Supply the photon spectrum for the snapshot (EUVAC or FISM).
    pub fn diagnostics<'a>(&'a self, source: SolarEuv<'a>) -> Result<Diagnostics<'a>> {
        if let SolarEuv::Fism(values) = source {
            crate::fism::Spectrum::new(values)?;
        }
        let pass = Step {
            grid: &self.grid,
            epoch: self.epoch,
            dt: self.next_step,
            drivers: self.drivers,
            source,
            drift: &self.drift,
            before: &self.before,
            after: &self.after,
            fraction: (self.background_age / 900.).min(1.),
            precipitation: &self.precipitation,
        };
        let kernel = pass.kernel(Column::new(self.grid.config.points_per_line(), 1, 1));
        let bands = kernel.bands();
        let electric = (!self.phi.is_empty()).then(|| Electric::new(&self.grid, &self.phi));
        Ok(Diagnostics {
            model: self,
            pass,
            kernel,
            bands,
            electric,
        })
    }
}

impl Diagnostics<'_> {
    /// Zero-based magnetic shell and longitude indices. Along-field points
    /// follow the same south-to-north order as Sami3::plasma().
    pub fn line(&mut self, shell: usize, longitude: usize) -> Result<LineDiagnostics> {
        let m = self.model;
        let c = m.configuration();
        if shell >= c.field_lines || longitude >= c.longitudes {
            return Err(InvalidState("diagnostic line outside SAMI3 grid"));
        }
        let line = shell + c.field_lines * longitude;
        let n = c.points_per_line();
        let k = &mut self.kernel;
        let night = self.pass.prepare(k, line, &m.plasma);
        k.transprt(1., 1., night, &self.bands, true, true, field::Rates::Direct);
        if k.m[ARG + 15] != 0. {
            return Err(InvalidState("SAMI3 diagnostic solver stopped"));
        }
        k.pairs::<true>(n, k.o[LOCAL_NUINT], k.o[LOCAL_SUMNUJ]);
        let integrated = Conductance {
            hipcp: k.m[HIPCP],
            hipcphi: k.m[HIPCPHI],
            hihcm: k.m[HIHCM],
            hidpv: k.m[HIDPV],
            hidphiv: k.m[HIDPHIV],
            hidpg: k.m[HIDPG],
            hidphig: k.m[HIDPHIG],
            hipc: k.m[HIPC],
            hihc: k.m[HIHC],
            hidv: k.m[HIDV],
        };
        let mut cells = Vec::with_capacity(n);
        for i in 0..n {
            let id = line * n + i;
            let q = shell * n + i;
            let at = |key: usize| k.m[k.o[key] + i];
            let rates = |key: usize| {
                std::array::from_fn(|s| {
                    if c.active_ions[s] {
                        k.m[k.o[key] + i + s * n]
                    } else {
                        0.
                    }
                })
            };
            let matrix = |key: usize| {
                std::array::from_fn(|s| {
                    std::array::from_fn(|t| {
                        if c.active_ions[s] && (key == LOCAL_NUIN || c.active_ions[t]) {
                            k.m[k.o[key] + i + (s + 7 * t) * n]
                        } else {
                            0.
                        }
                    })
                })
            };
            let magnetic_field_gauss = 0.31 * at(BMS);
            let pedersen = at(SIGMAP);
            let hall = at(SIGMAH);
            let conductivity = Conductivity {
                parallel: at(SIGMA0),
                pedersen,
                hall,
                sigmapic: at(SIGMAPIC),
                sigmahic: at(SIGMAHIC),
            };
            let current = self.electric.as_ref().map(|electric| {
                let ep = electric.ep(q, shell, longitude);
                let ephi = electric.ephi(q, shell, longitude);
                let b = magnetic_field_gauss / 3e10;
                let p = ep + b * at(VNPHI);
                let h = ephi - b * at(VNP);
                Current {
                    ep_statvolt_cm: ep,
                    ephi_statvolt_cm: ephi,
                    jp_statamp_cm2: pedersen * p - hall * h,
                    jphi_statamp_cm2: pedersen * h + hall * p,
                }
            });
            let v = m.drift[id];
            cells.push(CellDiagnostics {
                position: m.positions()[id],
                plasma: m.plasma[id],
                neutral_cm3: std::array::from_fn(|s| k.m[k.o[DENN] + i + n * s]),
                neutral_temperature_k: at(TN),
                wind_cm_s: [at(U), at(V), at(W)],
                projected_wind_cm_s: [at(VNQ), at(VNP), at(VNPHI)],
                drift_cm_s: [v.p, v.s, v.h],
                gravity_cm_s2: [at(GS), at(GP), at(GPHI)],
                magnetic_field_gauss,
                cosine_zenith: at(CX),
                conductivity,
                current,
                nuen_s: at(LOCAL_NUEN),
                nuei_s: at(LOCAL_NUEI),
                nuin_s: matrix(LOCAL_NUIN),
                nuij_s: matrix(LOCAL_NUIJ),
                nuin_total_s: rates(NUIN_TOT),
                collision_total_s: rates(LOCAL_SUMNUJ),
                sumvsi_cm_s2: rates(SUMVSI),
                parallel_forcing_cm_s2: rates(VSID),
                photoionization_s: rates(LOCAL_PHPRODR),
                chemical_production_cm3_s: rates(LOCAL_CHPROD),
                chemical_loss_cm3_s: rates(LOCAL_CHLOSS),
                recombination_loss_s: rates(LOSS_TOT),
                production_cm3_s: rates(LOCAL_PROD),
                loss_s: rates(LOCAL_LOSS),
                hardy_production_cm3_s: c.hardy_scale * (at(TPN) + at(TPS)),
            });
        }
        Ok(LineDiagnostics {
            epoch: m.epoch,
            shell,
            longitude,
            potential_age_seconds: m.potential_age_seconds(),
            integrated,
            cells,
        })
    }
}
