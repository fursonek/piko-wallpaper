use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::RenderError;

/// The GPU device shared by all wallpaper surfaces.
///
/// A device can be lost at any time: the driver is updated or reset, or a shader took so long
/// that Windows stopped it. Nothing can be drawn with it from then on; check
/// [`Gpu::is_lost`] and open a new one.
pub struct Gpu {
    lost: Arc<AtomicBool>,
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

        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |reason, message| {
            tracing::warn!("GPU device lost ({reason:?}): {message}");
            flag.store(true, Ordering::Relaxed);
        });
        // The default is to panic. An error that gets here is one nobody expected, so the
        // device is not relied on any more either.
        let flag = lost.clone();
        device.on_uncaptured_error(Arc::new(move |error| {
            if !flag.swap(true, Ordering::Relaxed) {
                tracing::error!("GPU error: {error}");
            }
        }));

        Ok(Arc::new(Self { lost, instance, adapter, device, queue }))
    }

    /// `true` once the device cannot be used any more.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// `true` when this is the software renderer Windows falls back to without a graphics card.
    pub fn is_software(&self) -> bool {
        self.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }

    pub fn adapter_name(&self) -> String {
        self.adapter.get_info().name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ShaderParam, render_shader_preview};

    const SHADER: &str = "fn piko_main(p: vec2f) -> vec4f { return vec4f(1.0, 0.0, 0.0, 1.0); }";
    const NO_PARAMS: &[ShaderParam] = &[];

    #[test]
    fn a_lost_device_is_reported_instead_of_panicking() {
        let Ok(gpu) = Gpu::new(true) else {
            eprintln!("skipped: no GPU");
            return;
        };
        let image = render_shader_preview(&gpu, SHADER, NO_PARAMS, 8, 8, 0.0).unwrap();
        assert_eq!(image.get_pixel(4, 4).0, [255, 0, 0, 255]);
        assert!(!gpu.is_lost());

        gpu.device.destroy();
        assert!(render_shader_preview(&gpu, SHADER, NO_PARAMS, 8, 8, 0.0).is_err());
        assert!(gpu.is_lost());
    }

    #[test]
    fn a_broken_shader_does_not_cost_the_device() {
        let Ok(gpu) = Gpu::new(true) else {
            eprintln!("skipped: no GPU");
            return;
        };
        let broken = "fn piko_main(p: vec2f) -> vec4f { return nothing; }";
        assert!(render_shader_preview(&gpu, broken, NO_PARAMS, 8, 8, 0.0).is_err());
        assert!(!gpu.is_lost());
    }
}
