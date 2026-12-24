//! Select a native compute adapter without a window or display surface.
use super::dispatch::GpuResult;
use futures_lite::future::block_on;
use wgpu::{Backends, DeviceType};

pub(super) struct Setup {
    #[cfg(feature = "gpu")]
    pub instance: wgpu::Instance,
    #[cfg(feature = "gpu")]
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
}

pub(super) fn open() -> GpuResult<Setup> {
    let supported = if cfg!(target_os = "macos") {
        Backends::METAL
    } else if cfg!(target_os = "windows") {
        Backends::DX12 | Backends::VULKAN
    } else {
        Backends::VULKAN
    };
    let backends = Backends::from_env().unwrap_or(supported) & supported;
    if backends.is_empty() {
        return Err("no supported native wgpu backend selected".into());
    }
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);
    let filter = std::env::var("WGPU_ADAPTER_NAME")
        .unwrap_or_default()
        .to_lowercase();
    let mut adapters = block_on(instance.enumerate_adapters(backends));
    adapters.retain(|a| {
        let info = a.get_info();
        matches!(
            info.device_type,
            DeviceType::DiscreteGpu | DeviceType::IntegratedGpu
        ) && info.name.to_lowercase().contains(&filter)
    });
    adapters.sort_by_key(|a| {
        let info = a.get_info();
        (
            info.device_type != DeviceType::DiscreteGpu,
            info.backend != wgpu::Backend::Vulkan,
        )
    });
    let mut error = "no matching hardware compute adapter".to_string();
    for adapter in adapters {
        let info = adapter.get_info();
        let name = format!("{} ({:?})", info.name, info.backend);
        let limits = adapter.limits();
        if limits.max_compute_workgroup_size_x < 64
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_storage_buffers_per_shader_stage < 5
            || limits.max_compute_workgroups_per_dimension < 65535
            || limits.max_storage_buffer_binding_size < 128 << 20
            || limits.max_buffer_size < 128 << 20
        {
            error = format!("{name} does not meet the compute limits");
            continue;
        }
        let desc = wgpu::DeviceDescriptor {
            label: Some("SAMI3 output"),
            required_limits: limits,
            ..Default::default()
        };
        match block_on(adapter.request_device(&desc)) {
            Ok((device, queue)) => {
                return Ok(Setup {
                    #[cfg(feature = "gpu")]
                    instance,
                    #[cfg(feature = "gpu")]
                    adapter,
                    device,
                    queue,
                    name,
                })
            }
            Err(e) => error = format!("{name} could not open device ({e})"),
        }
    }
    Err(error)
}
