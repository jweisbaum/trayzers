//! Batch link budgets independently of ray propagation. Even a CPU-only
//! solver can score its results on the GPU. Keep each receiver's noise.
use super::super::{build_engine, GpuBatches, Profile};
use super::engine::{Cell, Path};
use super::Settings;
use hf_raytracers::{Control, Engine, Medium, Reading, Service};

// Radio work per item is much cheaper than integration of a ray.
const MIN_LINKS: usize = 256;

pub(super) struct Radio<'a> {
    engine: Engine<'a>,
    ctl: Control,
    profile: Profile,
}

#[derive(Default)]
pub(super) struct Scores {
    pub primary: Option<Reading>,
    pub reverse: Option<f64>,
    pub multipath: f64,
}

fn secondary(path: &Path) -> Option<f64> {
    path.second_dbm1.filter(|v| *v >= path.dbm1 - 10.)
}

impl<'a> Radio<'a> {
    #[cfg(test)]
    pub fn new(field: &'a dyn Medium, mhz: f64, ctl: &Control) -> Result<Self, String> {
        Self::for_run(field, mhz, ctl, &Profile::default())
    }

    pub fn for_run(
        field: &'a dyn Medium,
        mhz: f64,
        ctl: &Control,
        profile: &Profile,
    ) -> Result<Self, String> {
        // Scoring depends on frequency and service only. Share the engine
        // across methods without packing or uploading the density grid.
        let settings = hf_raytracers::Settings {
            mhz,
            ..Default::default()
        };
        Ok(Self {
            engine: build_engine(field, settings, None, profile.backend)?
                .with_gpu_threshold(MIN_LINKS),
            profile: profile.clone(),
            ctl: ctl.clone(),
        })
    }

    pub fn mhz(&self) -> f64 {
        self.engine.settings().mhz
    }

    fn batches(&self) -> GpuBatches {
        GpuBatches::from_stats(&self.engine.acceleration_stats())
    }

    /// Only operating carriers need reverse and delayed-path readings.
    /// Bound temporary storage even for the largest supported maps.
    pub fn score(
        &self,
        cfg: &Settings,
        mut cells: Vec<Cell>,
        noises: &[f64],
        home_noise: Option<f64>,
        mut visit: impl FnMut(usize, Cell, Scores),
    ) -> Result<GpuBatches, String> {
        let service = cfg.service();
        let reverse = Service {
            watts: cfg.reverse_w,
            ..service.clone()
        };
        let mhz = self.mhz();
        let goal = cfg.goal();
        let before = self.batches();
        let threshold = if self.profile.backend == hf_raytracers::Backend::Gpu {
            1
        } else {
            MIN_LINKS
        };
        let mut host = false;
        let gain = 10. * service.watts.log10();
        let floor = -174. + 10. * service.bandwidth_hz.log10();
        let max_readings_per_cell = if home_noise.is_some() { 2 } else { 1 };
        let rows = hf_raytracers::BatchResources::current().radio_rows();
        let width = (rows / max_readings_per_cell).max(1);
        for (chunk, group) in cells.chunks_mut(width).enumerate() {
            if self.ctl.cancelled() {
                return Err("Raytrace cancelled.".into());
            }
            let base = chunk * width;
            let mut links = Vec::new();
            let mut inbound = Vec::new();
            // An operating carrier can contribute two forward readings
            // per cell. Apply the dispatch threshold to the actual links.
            if group.len() * max_readings_per_cell >= threshold {
                for (i, cell) in group.iter().enumerate() {
                    if let Some(path) = &cell.best {
                        links.push((path.dbm1, noises[base + i]));
                        if home_noise.is_some() {
                            inbound.push(path.dbm1);
                            if let Some(dbm) = secondary(path) {
                                links.push((dbm, noises[base + i]));
                            }
                        }
                    }
                }
            }
            let mut out = if links.len() >= threshold {
                self.engine
                    .readings_with_noise(&service, &links, &self.ctl)
                    .map_err(|e| e.to_string())?
            } else {
                Vec::new()
            }
            .into_iter();
            let mut back = if inbound.len() >= threshold {
                self.engine
                    .readings(&reverse, &inbound, home_noise, &self.ctl)
                    .map_err(|e| e.to_string())?
            } else {
                Vec::new()
            }
            .into_iter();
            for (offset, cell) in group.iter_mut().enumerate() {
                let i = base + offset;
                let mut scores = Scores::default();
                if let Some(path) = &cell.best {
                    let noise = noises[i];
                    host |= out.len() == 0 || (home_noise.is_some() && back.len() == 0);
                    let mut read = |level| {
                        out.next()
                            .unwrap_or_else(|| service.reading(level, mhz, Some(noise)))
                    };
                    let mut primary = read(path.dbm1);
                    // Keep frequency ranking in double precision and recheck
                    // marginal reliability decisions at the user's target.
                    primary.snr_db = path.dbm1 + gain - (floor + noise);
                    if (primary.reliability - goal).abs() < 1e-5 {
                        host = true;
                        primary = service.reading(path.dbm1, mhz, Some(noise));
                    }
                    scores.primary = Some(primary);
                    if let Some(home) = home_noise {
                        scores.reverse = Some(
                            back.next()
                                .unwrap_or_else(|| reverse.reading(path.dbm1, mhz, Some(home)))
                                .reliability,
                        );
                        if let Some(dbm) = secondary(path) {
                            scores.multipath = read(dbm).reliability;
                        }
                    }
                }
                visit(i, std::mem::take(cell), scores);
            }
        }
        let stats = self.engine.acceleration_stats();
        let batches = GpuBatches::from_stats(&stats).since(before);
        self.profile
            .scored(host || stats.cpu_scoring, batches.label().is_some());
        Ok(batches)
    }
}
