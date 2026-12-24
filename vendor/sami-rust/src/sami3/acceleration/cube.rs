//! Checked CubeCL launches on its automatic wgpu compiler.
use super::{device::Setup, dispatch::*, kernels::*};
use cubecl::{
    prelude::*,
    std::tensor::TensorHandle,
    wgpu::{try_init_device, RuntimeOptions, WgpuSetup},
};

use std::sync::{Arc, Mutex, OnceLock};

// Each imported device gets a process-wide CubeCL registration and its
// own background services. Lease one per active worker, keyed by the
// adapter and runtime options. Never shut down device-wide services that
// could belong to a different runtime in the same process.
static IDLE: Mutex<Vec<Cube>> = Mutex::new(Vec::new());

pub(super) struct Cube {
    client: Client,
    error: Arc<OnceLock<String>>,
    adapter: ::wgpu::AdapterInfo,
    tasks_max: usize,
}
impl Cube {
    pub(super) fn new(setup: Setup) -> GpuResult<Self> {
        Self::acquire(setup, &IDLE)
    }
    fn acquire(setup: Setup, idle: &Mutex<Vec<Self>>) -> GpuResult<Self> {
        let options = RuntimeOptions::try_default().map_err(|e| e.to_string())?;
        let tasks_max = options.tasks_max;
        let adapter = setup.adapter.get_info();
        {
            let mut idle = idle.lock().unwrap();
            if let Some(i) = idle.iter().position(|c| {
                c.adapter == adapter && c.tasks_max == tasks_max && c.error.get().is_none()
            }) {
                // The worker always repeats both known-answer checks.
                return Ok(idle.swap_remove(i));
            }
        }
        let raw_device = setup.device.clone();
        let backend = adapter.backend;
        let setup = WgpuSetup {
            instance: setup.instance,
            adapter: setup.adapter,
            device: setup.device,
            queue: setup.queue,
            backend,
        };
        let device = try_init_device(setup, options).map_err(|e| e.to_string())?;
        let client = cubecl::Device::Wgpu(device).client();
        // Keep CubeCL's device-lost callback. Report validation and
        // allocation errors to the caller instead of panicking in a
        // driver callback or accepting a zero-filled result.
        let error = Arc::new(OnceLock::new());
        let reported = error.clone();
        raw_device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let _ = reported.set(e.to_string());
        }));
        Ok(Self {
            client,
            error,
            adapter,
            tasks_max,
        })
    }
    fn release(self, idle: &Mutex<Vec<Self>>) {
        // The pipeline has dropped its buffers. Reclaim the memory pool
        // on the device thread before making this registration available.
        if self.client.memory_cleanup().is_ok() && self.error.get().is_none() {
            idle.lock().unwrap().push(self);
        }
    }
    fn check(&self) -> GpuResult<()> {
        match self.error.get() {
            None => Ok(()),
            Some(e) => Err(e.clone()),
        }
    }
    fn upload<T: CubeElement>(&self, data: &[T]) -> TensorHandle {
        let h = self.client.create_from_slice(T::as_bytes(data));
        TensorHandle::new_contiguous([data.len()], h, T::cube_type())
    }
}
impl Driver for Cube {
    type Buffer = TensorHandle;
    fn recycle(self) {
        self.release(&IDLE);
    }
    fn indices(&self, data: &[u32]) -> Self::Buffer {
        self.upload(data)
    }
    fn values(&self, data: &[f32]) -> Self::Buffer {
        self.upload(data)
    }
    fn empty(&self, n: usize) -> Self::Buffer {
        TensorHandle::new_contiguous([n], self.client.empty(n * 4), f32::cube_type())
    }
    fn launch(
        &mut self,
        op: Op,
        threads: usize,
        input: &Self::Buffer,
        ids: &Self::Buffer,
        weights: Option<&Self::Buffer>,
        out: &Self::Buffer,
    ) -> GpuResult<()> {
        self.check()?;
        let (x, y) = groups(threads);
        let count = CubeCount::new_2d(x, y);
        let dim = CubeDim::new_1d(WIDTH as u32);
        let input = input.clone().into_arg();
        let ids = ids.clone().into_arg();
        let out = out.clone().into_arg();
        let coef = || weights.expect("coefficient binding").clone().into_arg();
        match op {
            Op::Geographic | Op::Sector => gather_kernel::launch(
                &self.client,
                count,
                dim,
                input,
                ids,
                coef(),
                out,
                matches!(op, Op::Sector),
            ),
            Op::Smooth(axis) => {
                smooth_kernel::launch(&self.client, count, dim, input, ids, out, axis)
            }
            Op::FieldSources | Op::IonSweeps => field_kernel::launch(
                &self.client,
                count,
                dim,
                input,
                ids,
                coef(),
                out,
                matches!(op, Op::IonSweeps),
            ),
            Op::Vertical => {
                vertical_kernel::launch(&self.client, count, dim, input, ids, coef(), out)
            }
        }
        Ok(())
    }
    fn begin_read(&mut self, buffer: &Self::Buffer, n: usize) -> GpuResult<Readback> {
        let handle = buffer.handle.clone();
        let skip = handle
            .size_in_used()
            .checked_sub(n as u64 * 4)
            .ok_or("CubeCL read exceeds allocation")?;
        let handle = if skip == 0 {
            handle
        } else {
            handle.offset_end(skip)
        };
        // Queue the read on the launch thread's CubeCL stream before
        // reusing this output allocation. Only wait on the reader thread.
        use futures_lite::future::{block_on, poll_once};
        let client = self.client.clone();
        let mut read = Box::pin(async move { client.read_async(vec![handle]).await });
        let ready = block_on(poll_once(read.as_mut()));
        let error = self.error.clone();
        Ok(Box::new(move || {
            let mut reply = ready
                .unwrap_or_else(|| block_on(read))
                .map_err(|e| format!("CubeCL readback failed ({e:?})"))?;
            if let Some(e) = error.get() {
                return Err(e.clone());
            }
            let bytes = reply.pop().ok_or("missing CubeCL readback")?;
            if bytes.len() != n * 4 {
                return Err("incomplete CubeCL readback".into());
            }
            Ok(f32::from_bytes(&bytes).to_vec())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sami3::acceleration::device;

    #[test]
    fn reuses_only_healthy_registrations_after_buffers_are_released() {
        let idle = Mutex::new(Vec::new());
        let open = || device::open().and_then(|s| Cube::acquire(s, &idle));
        let mut cube = match open() {
            Ok(c) => c,
            Err(e) => {
                assert!(std::env::var_os("SAMI3_REQUIRE_GPU").is_none(), "{e}");
                return;
            }
        };
        let tag = cube.error.clone();
        let values = cube.values(&[1., 2., 3.]);
        assert_eq!(cube.read(&values, 3).unwrap(), [1., 2., 3.]);
        drop(values);
        cube.release(&idle);
        assert_eq!(idle.lock().unwrap().len(), 1);
        // A different worker owns this registration for the next run.
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut next = open().unwrap();
                assert!(Arc::ptr_eq(&next.error, &tag));
                assert!(idle.lock().unwrap().is_empty());
                let data = next.values(&[4., 5., 6.]);
                assert_eq!(next.read(&data, 3).unwrap(), [4., 5., 6.]);
                drop(data);
                next.error.set("device error".into()).unwrap();
                next.release(&idle);
            });
        });
        assert!(idle.lock().unwrap().is_empty());
    }
}
