use std::path::Path;
use std::sync::Arc;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::audio::AudioFrame;
use crate::pointer::PointerHistory;
use crate::preview::read_back;
use crate::shader_content::{ShaderContent, ShaderParam, ShaderUniforms};
use crate::{Gpu, RenderError};

/// Per-frame inputs for animated content.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameInput {
    /// Seconds of playback since the wallpaper started.
    pub time: f32,
    /// Seconds since the previous frame.
    pub delta: f32,
    /// What the pointer did lately, in surface pixels.
    pub pointer: PointerHistory,
    /// What the computer is playing; all zero for wallpapers that may not hear it.
    pub audio: AudioFrame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderOutcome {
    Presented,
    /// Nothing was drawn (surface occluded or timed out); try again later.
    Skipped,
}

/// Presents a new or resized swap chain gets before it may stand still. Some AMD drivers
/// (seen with D3D12 and Vulkan alike) spin a CPU core at full load for as long as a swap chain
/// that was presented fewer than about 45 times stops presenting; past that it idles.
const SETTLE_PRESENTS: u32 = 64;
/// Settling gives up after this many frames, should presenting keep failing.
const SETTLE_ATTEMPTS: u32 = 4 * SETTLE_PRESENTS;

enum Content {
    /// Solid black.
    Empty,
    Shader(ShaderContent),
}

/// A swap chain on one wallpaper window plus the content drawn into it.
pub struct WallpaperSurface {
    gpu: Arc<Gpu>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    content: Content,
    frame: u32,
    /// Frames presented since the swap chain was last configured.
    presents: u32,
    /// Frames tried since the swap chain was created or resized.
    attempts: u32,
}

impl WallpaperSurface {
    pub fn new<W>(
        gpu: Arc<Gpu>,
        window: Arc<W>,
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let surface =
            gpu.instance.create_surface(window).map_err(|e| RenderError::Surface(e.to_string()))?;
        let caps = surface.get_capabilities(&gpu.adapter);
        // Content is authored in sRGB and written as-is, so pick a non-sRGB format.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| RenderError::Surface("surface is not supported by the GPU".into()))?;
        let mut config = surface
            .get_default_config(&gpu.adapter, width.max(1), height.max(1))
            .ok_or_else(|| RenderError::Surface("surface is not supported by the GPU".into()))?;
        config.format = format;
        // Never block in present: the engine paces frames with its own clock, and the desktop
        // is composited by the system, so there is no tearing either way. A blocking vsync
        // present makes some GPU drivers spin a CPU core while they wait.
        config.present_mode = wgpu::PresentMode::AutoNoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.configure(&gpu.device, &config);
        if gpu.is_lost() {
            return Err(RenderError::DeviceLost);
        }

        Ok(Self {
            gpu,
            surface,
            config,
            content: Content::Empty,
            frame: 0,
            presents: 0,
            attempts: 0,
        })
    }

    /// Applies `config`. The swap chain has to settle again.
    fn configure(&mut self) {
        self.surface.configure(&self.gpu.device, &self.config);
        self.presents = 0;
    }

    /// `true` when the GPU device behind this surface is gone: it stays as it is, and a new one
    /// has to be made.
    pub fn is_lost(&self) -> bool {
        self.gpu.is_lost()
    }

    /// `false` while the swap chain is new or was just resized and wants frames presented
    /// even when the content stands still: keep calling [`render`](Self::render) until it
    /// is settled.
    pub fn is_settled(&self) -> bool {
        self.presents >= SETTLE_PRESENTS || self.attempts >= SETTLE_ATTEMPTS
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) != self.size() {
            self.config.width = width;
            self.config.height = height;
            self.configure();
            self.attempts = 0;
        }
    }

    /// `true` when the content changes over time and needs continuous rendering.
    pub fn is_animated(&self) -> bool {
        matches!(self.content, Content::Shader(_))
    }

    pub fn clear(&mut self) {
        self.content = Content::Empty;
    }

    /// Shows a shader wallpaper from WGSL source defining `piko_main`. `params` are the
    /// values of its properties.
    pub fn set_shader(&mut self, source: &str, params: &[ShaderParam]) -> Result<(), RenderError> {
        self.content =
            Content::Shader(ShaderContent::new(&self.gpu, source, self.config.format, params)?);
        self.frame = 0;
        Ok(())
    }

    pub fn set_shader_file(
        &mut self,
        path: &Path,
        params: &[ShaderParam],
    ) -> Result<(), RenderError> {
        let source = std::fs::read_to_string(path)
            .map_err(|source| RenderError::Io { path: path.to_owned(), source })?;
        self.set_shader(&source, params)
    }

    /// Gives the shader being shown new property values, without restarting it. Returns
    /// `false` when no shader is shown or the params do not match the ones it was built
    /// with.
    pub fn set_shader_params(&mut self, params: &[ShaderParam]) -> bool {
        match &self.content {
            Content::Shader(shader) => shader.set_params(&self.gpu, params),
            _ => false,
        }
    }

    /// Draws and presents one frame. Blocks until the next vertical blank.
    pub fn render(&mut self, input: FrameInput) -> RenderOutcome {
        use wgpu::CurrentSurfaceTexture as Current;
        if self.gpu.is_lost() {
            return RenderOutcome::Skipped;
        }
        self.attempts = self.attempts.saturating_add(1);
        let mut current = self.surface.get_current_texture();
        if matches!(current, Current::Outdated | Current::Lost) {
            self.configure();
            current = self.surface.get_current_texture();
        }
        let frame = match current {
            Current::Success(frame) | Current::Suboptimal(frame) => frame,
            Current::Timeout | Current::Occluded => return RenderOutcome::Skipped,
            Current::Outdated | Current::Lost | Current::Validation => {
                // This is also how a lost device looks from here, and it is only reported to
                // those who poll it.
                let _ = self.gpu.device.poll(wgpu::PollType::Poll);
                return RenderOutcome::Skipped;
            }
        };

        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.draw(&mut encoder, &view, input);
        self.gpu.queue.submit([encoder.finish()]);
        self.gpu.queue.present(frame);
        self.frame = self.frame.wrapping_add(1);
        self.presents = self.presents.saturating_add(1);
        RenderOutcome::Presented
    }

    /// The frame `input` describes, drawn off screen and read back: opaque BGRA, top row
    /// first, one pixel for each pixel of the surface.
    pub fn snapshot(&self, input: FrameInput) -> Result<Vec<u8>, RenderError> {
        let swap_red_and_blue = match self.config.format {
            wgpu::TextureFormat::Bgra8Unorm => false,
            wgpu::TextureFormat::Rgba8Unorm => true,
            other => return Err(RenderError::Surface(format!("cannot read back {other:?}"))),
        };
        let (width, height) = self.size();
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("snapshot"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.draw(&mut encoder, &view, input);
        let mut pixels = read_back(&self.gpu, encoder, &texture)?;
        if swap_red_and_blue {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(pixels)
    }

    /// Records the content's frame into `view`.
    fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        input: FrameInput,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("wallpaper"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let size = self.size();
        match &self.content {
            Content::Empty => {}
            Content::Shader(shader) => {
                shader.draw(
                    &self.gpu,
                    &mut pass,
                    &ShaderUniforms::new(
                        size,
                        input.time,
                        input.delta,
                        self.frame,
                        &input.pointer,
                        &input.audio,
                    ),
                );
            }
        }
    }
}
