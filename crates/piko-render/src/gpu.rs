use std::sync::Arc;

use crate::RenderError;

/// The GPU device shared by all wallpaper surfaces.
pub struct Gpu {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
}

impl Gpu {
    /// Opens a device. With `low_power` the integrated GPU is preferred, which is the right
    /// default for a wallpaper: it leaves the discrete GPU to games and saves power.
    pub fn new(low_power: bool) -> Result<Arc<Self>, RenderError> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends =
            if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::PRIMARY };
        let instance = wgpu::Instance::new(descriptor);

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: if low_power {
                wgpu::PowerPreference::LowPower
            } else {
                wgpu::PowerPreference::HighPerformance
            },
            ..Default::default()
        }))
        .map_err(|_| RenderError::NoAdapter)?;

        let info = adapter.get_info();
        tracing::info!("GPU: {} ({:?}, {:?})", info.name, info.device_type, info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("piko"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| RenderError::Device(e.to_string()))?;

        Ok(Arc::new(Self { instance, adapter, device, queue }))
    }

    pub fn adapter_name(&self) -> String {
        self.adapter.get_info().name
    }
}
