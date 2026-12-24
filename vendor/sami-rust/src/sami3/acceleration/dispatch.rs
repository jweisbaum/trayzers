//! Shared dispatch, buffer ownership, preflight checks and startup probes.
//! A worker owns one device. Only immutable host inputs cross its channel.
use super::{fields, Backend};
#[cfg(test)]
mod tests;
use std::{
    sync::{mpsc, Arc, Weak},
    time::Duration,
};

pub(super) type GpuResult<T> = std::result::Result<T, String>;
pub(super) const WIDTH: usize = 64;
const TIMEOUT: Duration = Duration::from_secs(30);
// WebGPU's portable storage-buffer binding limit, in f32 or u32 words.
pub(super) const WORDS: usize = (128 << 20) / 4;

#[derive(Debug)]
pub(in crate::sami3) struct Tables {
    pub ids: Vec<u32>,
    pub weights: Vec<f32>,
    pub sector: bool,
    // First missing height per geographic profile, or the number of
    // heights if complete. Host-only metadata for independent TEC checks.
    pub first_gap: Vec<u32>,
}
#[derive(Debug)]
pub(super) struct Reduction {
    pub args: Vec<u32>,
    pub dz: Vec<f32>,
}

#[derive(Clone)]
pub(super) struct Job {
    pub plasma: Arc<Vec<f32>>,
    pub tables: Arc<Tables>,
    pub passes: usize,
    pub reduction: Option<Arc<Reduction>>,
}
impl Job {
    fn len(&self) -> usize {
        self.tables.weights.len() / 4
    }
    fn output_len(&self) -> usize {
        if let Some(r) = &self.reduction {
            (self.len() / r.dz.len()) * (r.args.len() - 4)
        } else {
            self.len()
        }
    }
    fn preflight(&self) -> GpuResult<()> {
        let t = &self.tables;
        let n = self.len();
        if n == 0
            || self.plasma.is_empty()
            || t.weights.len() != n * 4
            || self.passes > 100
            || (t.sector && t.ids.len() != 5 + n)
            || (t.sector
                && (t.ids[0] < 3
                    || t.ids[1] < 2
                    || t.ids[2] < 2
                    || t.ids[3] == 0
                    || t.ids[4] != 0
                    || t.ids[..3]
                        .iter()
                        .try_fold(1usize, |v, &s| v.checked_mul(s as usize))
                        != Some(n)))
            || (!t.sector && (self.passes != 0 || t.ids.len() != 1 + 7 * n || t.ids[0] != 0))
        {
            return Err("invalid GPU plan".into());
        }
        if let Some(r) = &self.reduction {
            if t.sector
                || r.dz.is_empty()
                || !n.is_multiple_of(r.dz.len())
                || r.args.len() < 5
                || r.args[0] as usize != r.dz.len()
                || r.args[1] as usize != r.args.len() - 5
                || r.args[2] > r.args[3]
                || r.args[3] > r.args[0]
                || r.args[4] > 1
                || r.args[5..].iter().any(|&top| top == 0 || top >= r.args[0])
                || r.args[5..].windows(2).any(|pair| pair[0] >= pair[1])
                || r.args.len() > WORDS
                || r.dz.len() > WORDS
            {
                return Err("invalid GPU reduction".into());
            }
        }
        // Plans can exceed a binding. Each uploaded tile is bounded
        // separately. The density and result planes must still fit.
        if self.plasma.len() > WORDS || n > WORDS || self.output_len() > WORDS {
            return Err("GPU buffer exceeds the portable binding limit".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Op {
    Geographic,
    Sector,
    Smooth(u32),
    FieldSources,
    IonSweeps,
    Vertical,
}
/// Stay within the minimum portable workgroup count on both axes.
pub(super) fn groups(n: usize) -> (u32, u32) {
    let count = n.div_ceil(WIDTH);
    let rows = count.div_ceil(65535);
    (count.div_ceil(rows) as u32, rows as u32)
}

// Submission and copy are ordered on the device queue. Only the wait and
// conversion move to the completion thread, never the device command encoder.
pub(super) type Readback = Box<dyn FnOnce() -> GpuResult<Vec<f32>> + Send>;

pub(super) trait Driver {
    type Buffer: Clone;
    // Called only after all resources from an accepted run have been dropped.
    fn recycle(self)
    where
        Self: Sized,
    {
    }
    fn indices(&self, data: &[u32]) -> Self::Buffer;
    fn values(&self, data: &[f32]) -> Self::Buffer;
    fn empty(&self, n: usize) -> Self::Buffer;
    fn launch(
        &mut self,
        op: Op,
        threads: usize,
        input: &Self::Buffer,
        ids: &Self::Buffer,
        weights: Option<&Self::Buffer>,
        out: &Self::Buffer,
    ) -> GpuResult<()>;
    fn begin_read(&mut self, buffer: &Self::Buffer, n: usize) -> GpuResult<Readback>;
    fn read(&mut self, buffer: &Self::Buffer, n: usize) -> GpuResult<Vec<f32>> {
        self.begin_read(buffer, n)?()
    }
}

struct Cached<T, B> {
    source: Weak<T>,
    buffer: B,
}
impl<T, B: Clone> Cached<T, B> {
    fn get(slot: &mut Option<Self>, item: &Arc<T>, make: impl FnOnce() -> B) -> B {
        let source = Arc::downgrade(item);
        if let Some(entry) = slot {
            if entry.source.ptr_eq(&source) {
                return entry.buffer.clone();
            }
        }
        let buffer = make();
        *slot = Some(Self {
            source,
            buffer: buffer.clone(),
        });
        buffer
    }
}

struct Tile<B> {
    count: usize,
    ids: B,
    weights: B,
}

type Resident<B> = Cached<Tables, Arc<[Tile<B>]>>;

impl Tables {
    // Each tile writes to its own interval of the complete output buffer.
    // All the gathers precede filtering or TEC, so a split may occur inside
    // a sector or profile without changing the halo or prefix semantics.
    fn upload<D: Driver>(&self, driver: &D, limit: usize) -> Arc<[Tile<D::Buffer>]> {
        let (header, stride) = if self.sector { (4, 1) } else { (0, 7) };
        let points = (limit / 4).min((limit - header - 1) / stride);
        let mut tiles = Vec::new();
        for (tile, weights) in self.weights.chunks(4 * points).enumerate() {
            let base = tile * points;
            let count = weights.len() / 4;
            let ids = if tile == 0 {
                // The common one-tile plan needs no extra full-size copy.
                driver.indices(&self.ids[..header + 1 + count * stride])
            } else {
                let start = header + 1 + base * stride;
                let mut ids = Vec::with_capacity(header + 1 + count * stride);
                ids.extend_from_slice(&self.ids[..header]);
                ids.push(base as u32);
                ids.extend_from_slice(&self.ids[start..start + count * stride]);
                driver.indices(&ids)
            };
            tiles.push(Tile {
                count,
                ids,
                weights: driver.values(weights),
            });
        }
        tiles.into()
    }
}

struct Pipeline<D: Driver, const TABLE_LIMIT: usize> {
    driver: D,
    density: Option<Cached<Vec<f32>, D::Buffer>>,
    // Two geographic methods and one sector geometry can stay resident.
    tables: [Option<Resident<D::Buffer>>; 3],
    scratch: [Option<(usize, D::Buffer)>; 2],
    field_table: Option<(Arc<FieldTable>, D::Buffer, D::Buffer)>,
}
// Owned by the worker even if the caller times out. All four bindings
// are limited to a single portable storage allocation.
#[derive(PartialEq)]
pub(super) struct FieldTable {
    pub ids: Vec<u32>,
    pub coeff: Vec<f32>,
}
pub(super) struct FieldJob {
    pub input: Vec<f32>,
    pub table: Arc<FieldTable>,
}

impl FieldJob {
    fn output_len(&self) -> usize {
        self.input.len() / fields::INPUT * fields::RESULT
    }

    fn dimensions(&self) -> GpuResult<(usize, usize)> {
        let cells = self.input.len() / fields::INPUT;
        let ids = &self.table.ids;
        let weights = self.table.coeff.len();
        if cells == 0
            || cells > fields::TILE_CELLS
            || self.input.len() != cells * fields::INPUT
            || ids.len() != 65
            || ids[63] < 3
            || !cells.is_multiple_of(ids[63] as usize)
            || ids[64] > 8
            || ids[..63].iter().any(|&s| s >= 7)
            || !(59..=WORDS).contains(&weights)
            || !(weights - 59).is_multiple_of(9)
        {
            return Err("invalid field dispatch shape".into());
        }
        Ok((cells, cells / ids[63] as usize))
    }
}

trait Execute {
    fn field(&mut self, job: FieldJob) -> GpuResult<Readback>;
    fn run(&mut self, job: &Job) -> GpuResult<Vec<f32>>;
    fn clear(&mut self);
    fn recycle(self: Box<Self>);
}
impl<D: Driver, const TABLE_LIMIT: usize> Pipeline<D, TABLE_LIMIT> {
    fn new(driver: D) -> Self {
        Self {
            driver,
            density: None,
            tables: [None, None, None],
            scratch: [None, None],
            field_table: None,
        }
    }
    fn workspace(&mut self, slot: usize, n: usize) -> D::Buffer {
        if let Some((len, buffer)) = &self.scratch[slot] {
            if *len == n {
                return buffer.clone();
            }
        }
        let buffer = self.driver.empty(n);
        self.scratch[slot] = Some((n, buffer.clone()));
        buffer
    }
}
impl<D: Driver, const TABLE_LIMIT: usize> Execute for Pipeline<D, TABLE_LIMIT> {
    fn field(&mut self, job: FieldJob) -> GpuResult<Readback> {
        let (cells, lines) = job.dimensions()?;
        let input = self.driver.values(&job.input);
        let equations = self.workspace(0, fields::EQUATIONS * cells);
        let dst = self.workspace(1, (fields::RESULT + fields::SCRATCH) * cells);
        // The spectrum, timestep, smoothing and chemistry are uniform within
        // a solve. A retry can change dt even with the same incoming plasma.
        if self
            .field_table
            .as_ref()
            .is_none_or(|(table, _, _)| **table != *job.table)
        {
            self.field_table = Some((
                job.table.clone(),
                self.driver.indices(&job.table.ids),
                self.driver.values(&job.table.coeff),
            ));
        }
        let (_, ids, weights) = self.field_table.as_ref().unwrap();
        self.driver.launch(
            Op::FieldSources,
            cells,
            &input,
            ids,
            Some(weights),
            &equations,
        )?;
        self.driver.launch(
            Op::IonSweeps,
            lines * 7,
            &equations,
            ids,
            Some(weights),
            &dst,
        )?;
        // The two trailing Thomas planes are device-only scratch.
        self.driver.begin_read(&dst, job.output_len())
    }
    fn clear(&mut self) {
        self.density = None;
        self.tables = [None, None, None];
        self.field_table = None;
        self.scratch = [None, None];
    }
    fn recycle(self: Box<Self>) {
        let Self {
            driver,
            density,
            tables,
            scratch,
            field_table,
        } = *self;
        drop((density, tables, scratch, field_table));
        driver.recycle();
    }

    fn run(&mut self, job: &Job) -> GpuResult<Vec<f32>> {
        job.preflight()?;
        let n = job.len();
        let t = &job.tables;
        let plasma = Cached::get(&mut self.density, &job.plasma, || {
            self.driver.values(&job.plasma)
        });
        if !t.sector {
            let same = self.tables[1]
                .as_ref()
                .is_some_and(|v| v.source.ptr_eq(&Arc::downgrade(t)));
            let miss = self.tables[0]
                .as_ref()
                .is_some_and(|v| !v.source.ptr_eq(&Arc::downgrade(t)));
            if same || miss {
                self.tables.swap(0, 1);
            }
        }
        let slot = if t.sector { 2 } else { 0 };
        let tiles = Cached::get(&mut self.tables[slot], t, || {
            t.upload(&self.driver, TABLE_LIMIT)
        });
        let mut a = self.workspace(0, n);
        let op = if t.sector { Op::Sector } else { Op::Geographic };
        for tile in tiles.iter() {
            self.driver
                .launch(op, tile.count, &plasma, &tile.ids, Some(&tile.weights), &a)?;
        }
        if job.passes > 0 {
            let mut b = self.workspace(1, n);
            for _ in 0..job.passes {
                for axis in 0..3 {
                    self.driver
                        .launch(Op::Smooth(axis), n, &a, &tiles[0].ids, None, &b)?;
                    std::mem::swap(&mut a, &mut b);
                }
            }
        }
        if let Some(r) = &job.reduction {
            let args = self.driver.indices(&r.args);
            let dz = self.driver.values(&r.dz);
            let dst = self.workspace(1, job.output_len());
            self.driver
                .launch(Op::Vertical, n / r.dz.len(), &a, &args, Some(&dz), &dst)?;
            a = dst;
        }
        let values = self.driver.read(&a, job.output_len())?;
        // The host validates values and masks during parallel assembly.
        if values.len() != job.output_len() {
            return Err("invalid GPU readback".into());
        }
        Ok(values)
    }
}

enum Message {
    Field(FieldJob, mpsc::Sender<GpuResult<Vec<f32>>>),
    Run(Job, mpsc::Sender<GpuResult<Vec<f32>>>),
    Clear,
    Recycle,
}
pub(super) struct Worker {
    tx: mpsc::Sender<Message>,
    pub name: String,
    reusable: bool,
}
impl Drop for Worker {
    fn drop(&mut self) {
        if self.reusable && !std::thread::panicking() {
            let _ = self.tx.send(Message::Recycle);
        }
    }
}
fn receive<T>(rx: mpsc::Receiver<GpuResult<T>>) -> GpuResult<T> {
    rx.recv_timeout(TIMEOUT).map_err(|err| match err {
        mpsc::RecvTimeoutError::Timeout => "GPU operation timed out".to_string(),
        mpsc::RecvTimeoutError::Disconnected => "GPU worker stopped before readback".to_string(),
    })?
}
pub(super) struct FieldReply {
    rx: mpsc::Receiver<GpuResult<Vec<f32>>>,
    len: usize,
}
impl FieldReply {
    pub(super) fn wait(self) -> GpuResult<Vec<f32>> {
        let values = receive(self.rx)?;
        if values.len() != self.len {
            return Err("incomplete field readback".into());
        }
        Ok(values)
    }
}
impl Worker {
    pub(super) fn start(backend: Backend) -> GpuResult<Self> {
        let (tx, rx) = mpsc::channel::<Message>();
        let (started, ready) = mpsc::channel();
        std::thread::Builder::new()
            .name("SAMI3 compute device".into())
            .spawn(move || {
                let init = connect(backend).and_then(|(mut device, name)| {
                    probe(device.as_mut())?;
                    Ok((device, name))
                });
                let mut device = match init {
                    Ok((d, name)) => {
                        if started.send(Ok(name)).is_err() {
                            return;
                        }
                        d
                    }
                    Err(e) => {
                        let _ = started.send(Err(e));
                        return;
                    }
                };
                // At most IN_FLIGHT jobs can exist because each holds a
                // distinct borrowed host tile until validation completes.
                type Pending = (Readback, mpsc::Sender<GpuResult<Vec<f32>>>);
                let (submit, completions) = mpsc::sync_channel::<Pending>(fields::IN_FLIGHT);
                let mut reader = Some(completions);
                for message in rx {
                    let (reply, result) = match message {
                        Message::Run(job, reply) => (reply, device.run(&job)),
                        Message::Field(job, reply) => {
                            if let Some(rx) = reader.take() {
                                let spawned = std::thread::Builder::new()
                                    .name("SAMI3 readback".into())
                                    .spawn(move || {
                                        for (wait, reply) in rx {
                                            let result = wait();
                                            let failed = result.is_err();
                                            if reply.send(result).is_err() || failed {
                                                break;
                                            }
                                        }
                                    });
                                if let Err(e) = spawned {
                                    let _ = reply.send(Err(e.to_string()));
                                    break;
                                }
                            }
                            match device.field(job) {
                                Ok(wait) => {
                                    if submit.send((wait, reply)).is_err() {
                                        break;
                                    }
                                    continue;
                                }
                                Err(e) => (reply, Err(e)),
                            }
                        }
                        Message::Clear => {
                            device.clear();
                            continue;
                        }
                        Message::Recycle => {
                            device.recycle();
                            return;
                        }
                    };
                    let failed = result.is_err();
                    if reply.send(result).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            tx,
            name: receive(ready)?,
            reusable: true,
        })
    }

    pub(super) fn run(&mut self, job: &Job) -> GpuResult<Vec<f32>> {
        // Include host validation in deciding whether the GPU is healthy.
        // A timeout or a bad mask must never return it to the idle pool.
        self.reusable = false;
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Message::Run(job.clone(), tx))
            .map_err(|_| "GPU worker unavailable".to_string())?;
        let values = receive(rx)?;
        if values.len() != job.output_len() {
            return Err("incomplete GPU response".into());
        }
        Ok(values)
    }

    pub(super) fn submit_field(&mut self, job: FieldJob) -> GpuResult<FieldReply> {
        self.reusable = false;
        let len = job.output_len();
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Message::Field(job, tx))
            .map_err(|_| "GPU field worker unavailable".to_string())?;
        Ok(FieldReply { rx, len })
    }
    pub(super) fn clear(&self) {
        let _ = self.tx.send(Message::Clear);
    }
    pub(super) fn accept(&mut self) {
        self.reusable = true;
    }
}

fn connect(backend: Backend) -> GpuResult<(Box<dyn Execute>, String)> {
    let setup = super::device::open()?;
    let name = setup.name.clone();
    let device: Box<dyn Execute> = match backend {
        #[cfg(feature = "gpu")]
        Backend::CubeCl => Box::new(Pipeline::<_, WORDS>::new(super::cube::Cube::new(setup)?)),
        Backend::Wgpu => Box::new(Pipeline::<_, WORDS>::new(super::direct::Direct::new(
            setup,
        )?)),
        _ => return Err("unavailable GPU backend".into()),
    };
    Ok((device, name))
}

fn probe(engine: &mut dyn Execute) -> GpuResult<()> {
    // A non-workgroup-aligned reduction with a gap in the second column.
    let mut ids = vec![0u32];
    for i in 0..6 {
        ids.extend_from_slice(&[0, 0, i, i, i, i, u32::from(i != 4)]);
    }
    let mut job = Job {
        plasma: Arc::new(vec![1., 4., 2., 1., 4., 2.]),
        tables: Arc::new(Tables {
            sector: false,
            ids,
            weights: vec![0.; 24],
            first_gap: vec![3, 1],
        }),
        passes: 0,
        reduction: Some(Arc::new(Reduction {
            args: vec![3, 1, 0, 3, 1, 2],
            dz: vec![0., 10., 10.],
        })),
    };
    let result = engine.run(&job)?;
    if !result[0].is_finite() || (result[0] - 5.5e-6).abs() > 1e-10 || result[1..] != [1., -1., -1.]
    {
        return Err(format!("GPU vertical probe failed {result:?}"));
    }
    job.reduction = None;
    job.passes = 1;
    job.tables = Arc::new(Tables {
        sector: true,
        ids: [vec![3, 2, 2, 2, 0], vec![1; 12]].concat(),
        weights: vec![1.; 48],
        first_gap: Vec::new(),
    });
    let result = engine.run(&job)?;
    if result != [2.; 12] {
        return Err(format!("GPU sector probe failed {result:?}"));
    }
    Ok(())
}
