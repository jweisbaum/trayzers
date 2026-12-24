//! Portable fallback independent of the CubeCL runtime. The committed WGSL
//! is generated from the slice bodies in kernels.rs by its export test.
use super::{device::Setup, dispatch::*};
use std::{
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt},
    Buffer, BufferUsages as Usage,
};

const SOURCES: [&str; 8] = [
    include_str!("wgsl/geographic.wgsl"),
    include_str!("wgsl/sector.wgsl"),
    include_str!("wgsl/vertical.wgsl"),
    include_str!("wgsl/latitude.wgsl"),
    include_str!("wgsl/height.wgsl"),
    include_str!("wgsl/longitude.wgsl"),
    include_str!("wgsl/field_sources.wgsl"),
    include_str!("wgsl/ion_sweeps.wgsl"),
];

struct FilterBindings {
    buffers: [Buffer; 3],
    group: wgpu::BindGroup,
}

pub(super) struct Direct {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Vec<wgpu::ComputePipeline>,
    encoder: Option<wgpu::CommandEncoder>,
    // Three axes, each with two ping-pong directions. Keep the group and
    // its metadata until the scratch buffers or geometry change.
    filters: [[Option<FilterBindings>; 2]; 3],
    readback: Arc<Mutex<Vec<Buffer>>>,
    error: Arc<Mutex<Option<String>>>,
}
impl Direct {
    pub(super) fn new(setup: Setup) -> GpuResult<Self> {
        let device = setup.device;
        let error = Arc::new(Mutex::new(None));
        let lost = error.clone();
        device.set_device_lost_callback(move |_, reason| {
            *lost.lock().unwrap() = Some(format!("device lost ({reason})"));
        });
        let uncaptured = error.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            *uncaptured.lock().unwrap() = Some(e.to_string());
        }));
        let mut direct = Self {
            device,
            queue: setup.queue,
            pipelines: Vec::new(),
            encoder: None,
            filters: Default::default(),
            readback: Default::default(),
            error,
        };
        direct.compile_through(5)?;
        Ok(direct)
    }
    // Profile-only users should not pay for or depend on the field kernels.
    fn compile_through(&mut self, index: usize) -> GpuResult<()> {
        while self.pipelines.len() <= index {
            let source = SOURCES[self.pipelines.len()];
            let device = &self.device;
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("SAMI3 generated output kernel"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("SAMI3 portable output"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
            self.check()?;
            self.pipelines.push(pipeline);
        }
        Ok(())
    }
    fn data(&self, contents: &[u8]) -> Buffer {
        self.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("SAMI3 input"),
            contents,
            usage: Usage::STORAGE,
        })
    }
    fn bind(
        &mut self,
        index: usize,
        input: &Buffer,
        ids: &Buffer,
        weights: Option<&Buffer>,
        out: &Buffer,
    ) -> GpuResult<wgpu::BindGroup> {
        let pipeline = &self.pipelines[index];
        if weights.is_none() {
            for old in self.filters[index - 3].iter().flatten() {
                if &old.buffers[0] == input && &old.buffers[1] == ids && &old.buffers[2] == out {
                    return Ok(old.group.clone());
                }
            }
        }
        // CubeCL 0.11.4 slice metadata consists of one length per binding,
        // padded to four u32 values. All our buffers have four-byte elements.
        let mut buffers = vec![input, ids];
        buffers.extend(weights);
        buffers.push(out);
        let mut lengths = [0u32; 4];
        for (i, b) in buffers.iter().enumerate() {
            lengths[i] = (b.size() / 4) as u32;
        }
        let info = self.indices(&lengths);
        buffers.push(&info);
        let entries: Vec<_> = buffers
            .into_iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SAMI3 output bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        self.check()?;
        if weights.is_none() {
            let groups = &mut self.filters[index - 3];
            groups.swap(0, 1);
            groups[0] = Some(FilterBindings {
                buffers: [input.clone(), ids.clone(), out.clone()],
                group: group.clone(),
            });
        }
        Ok(group)
    }
    fn check(&self) -> GpuResult<()> {
        match self.error.lock().unwrap().take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
impl Driver for Direct {
    type Buffer = Buffer;
    fn indices(&self, data: &[u32]) -> Buffer {
        self.data(bytemuck::cast_slice(data))
    }
    fn values(&self, data: &[f32]) -> Buffer {
        self.data(bytemuck::cast_slice(data))
    }
    fn empty(&self, n: usize) -> Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SAMI3 result"),
            size: n as u64 * 4,
            usage: Usage::STORAGE | Usage::COPY_SRC,
            mapped_at_creation: false,
        })
    }
    fn launch(
        &mut self,
        op: Op,
        threads: usize,
        input: &Buffer,
        ids: &Buffer,
        weights: Option<&Buffer>,
        out: &Buffer,
    ) -> GpuResult<()> {
        self.check()?;
        let index = match op {
            Op::Geographic => 0,
            Op::Sector => 1,
            Op::Vertical => 2,
            Op::Smooth(a) => 3 + a as usize,
            Op::FieldSources => 6,
            Op::IonSweeps => 7,
        };
        self.compile_through(index)?;
        let group = self.bind(index, input, ids, weights, out)?;
        let pipeline = &self.pipelines[index];
        let encoder = self
            .encoder
            .get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
        let mut pass = encoder.begin_compute_pass(&Default::default());
        let (x, y) = groups(threads);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(x, y, 1);
        Ok(())
    }
    fn begin_read(&mut self, buffer: &Buffer, n: usize) -> GpuResult<Readback> {
        self.check()?;
        let size = n as u64 * 4;
        let pool = self.readback.clone();
        let staging = {
            let mut slots = pool.lock().unwrap();
            slots
                .iter()
                .enumerate()
                .filter(|(_, b)| b.size() >= size)
                .min_by_key(|(_, b)| b.size())
                .map(|(i, _)| i)
                .map(|i| slots.swap_remove(i))
        }
        .unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("SAMI3 readback"),
                size,
                usage: Usage::COPY_DST | Usage::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let mut encoder = self.encoder.take().ok_or("missing wgpu commands")?;
        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
        let submission = self.queue.submit([encoder.finish()]);
        self.check()?;
        let slice = staging.slice(..size);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let device = self.device.clone();
        let error = self.error.clone();
        Ok(Box::new(move || {
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(Duration::from_secs(15)),
                })
                .map_err(|err| format!("wgpu poll failed ({err:?})"))?;
            rx.recv_timeout(Duration::from_secs(3))
                .map_err(|e| e.to_string())?
                .map_err(|e| format!("wgpu readback failed ({e})"))?;
            if let Some(e) = error.lock().unwrap().as_ref() {
                return Err(e.clone());
            }
            let slice = staging.slice(..size);
            let values = bytemuck::try_cast_slice::<u8, f32>(
                &slice.get_mapped_range().map_err(|e| e.to_string())?,
            )
            .map_err(|e| format!("invalid wgpu buffer ({e})"))?
            .to_vec();
            staging.unmap();
            let mut slots = pool.lock().unwrap();
            if slots.len() < super::fields::IN_FLIGHT {
                slots.push(staging);
            } else if let Some(small) = slots.iter_mut().min_by_key(|b| b.size()) {
                // Retire tiny startup probe buffers in favour of field tiles.
                if small.size() < staging.size() {
                    *small = staging;
                }
            }
            Ok(values)
        }))
    }
}
