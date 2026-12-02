use std::path::Path;

use piko_core::FitMode;

use crate::{Gpu, RenderError};

const IMAGE_SHADER: &str = "
struct Fit {
    // Maps viewport UV (0..1) to image UV: uv_image = (uv - 0.5) * scale + 0.5
    scale: vec2f,
    _pad: vec2f,
}
@group(0) @binding(0) var<uniform> fit: Fit;
@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var image_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> VertexOutput {
    let xy = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOutput;
    out.position = vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(xy.x, 1.0 - xy.y);
    return out;
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4f {
    let uv = (in.uv - 0.5) * fit.scale + 0.5;
    let color = textureSample(image, image_sampler, uv);
    let inside = all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0));
    return vec4f(select(vec3f(0.0), color.rgb, inside), 1.0);
}
";

pub(crate) struct ImageContent {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    fit_buffer: wgpu::Buffer,
    /// Size of the original image; the fit is computed from it, not from the texture size.
    image_size: (u32, u32),
    fit: FitMode,
}

impl ImageContent {
    pub fn new(
        gpu: &Gpu,
        path: &Path,
        fit: FitMode,
        format: wgpu::TextureFormat,
        surface_size: (u32, u32),
    ) -> Result<Self, RenderError> {
        let decoded = image::ImageReader::open(path)
            .map_err(|source| RenderError::Io { path: path.to_owned(), source })?
            .with_guessed_format()
            .map_err(|source| RenderError::Io { path: path.to_owned(), source })?
            .decode()
            .map_err(|e| RenderError::Image(e.to_string()))?;
        let image_size = (decoded.width(), decoded.height());

        // Never keep more pixels in VRAM than the monitor can show: downscale on the CPU with
        // a high-quality filter. This also avoids aliasing without needing mipmaps.
        let max_dimension = gpu.device.limits().max_texture_dimension_2d;
        let (max_w, max_h) = match fit {
            FitMode::Center => (max_dimension, max_dimension),
            _ => {
                // Cover may need the image larger than the surface along one axis.
                let scale = cover_scale(image_size, surface_size).min(1.0);
                (
                    ((image_size.0 as f32 * scale).ceil() as u32).clamp(1, max_dimension),
                    ((image_size.1 as f32 * scale).ceil() as u32).clamp(1, max_dimension),
                )
            }
        };
        let pixels = if decoded.width() > max_w || decoded.height() > max_h {
            decoded.resize(max_w, max_h, image::imageops::FilterType::CatmullRom).into_rgba8()
        } else {
            decoded.into_rgba8()
        };
        let (width, height) = pixels.dimensions();

        let device = &gpu.device;
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wallpaper image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Values stay sRGB-encoded end to end; the surface format is non-sRGB too.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("wallpaper image"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("image"),
            source: wgpu::ShaderSource::Wgsl(IMAGE_SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("image"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let fit_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("image fit"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: fit_buffer.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        Ok(Self { pipeline, bind_group, fit_buffer, image_size, fit })
    }

    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, surface_size: (u32, u32)) {
        let scale = uv_scale(self.fit, self.image_size, surface_size);
        gpu.queue.write_buffer(
            &self.fit_buffer,
            0,
            bytemuck::cast_slice(&[scale[0], scale[1], 0.0, 0.0]),
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Factor by which the image must be scaled to cover the surface.
fn cover_scale(image: (u32, u32), surface: (u32, u32)) -> f32 {
    let sx = surface.0 as f32 / image.0.max(1) as f32;
    let sy = surface.1 as f32 / image.1.max(1) as f32;
    sx.max(sy)
}

/// Scale applied to centered viewport UVs to obtain image UVs for a fit mode.
pub(crate) fn uv_scale(fit: FitMode, image: (u32, u32), surface: (u32, u32)) -> [f32; 2] {
    let (iw, ih) = (image.0.max(1) as f32, image.1.max(1) as f32);
    let (sw, sh) = (surface.0.max(1) as f32, surface.1.max(1) as f32);
    let (sx, sy) = (sw / iw, sh / ih);
    // Displayed image size in surface pixels is (iw * k_x, ih * k_y).
    let (kx, ky) = match fit {
        FitMode::Cover => (sx.max(sy), sx.max(sy)),
        FitMode::Contain => (sx.min(sy), sx.min(sy)),
        FitMode::Stretch => (sx, sy),
        FitMode::Center => (1.0, 1.0),
    };
    [sw / (iw * kx), sh / (ih * ky)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_modes() {
        // 4:3 image on a 16:9 surface.
        let (image, surface) = ((400, 300), (1600, 900));
        assert_eq!(uv_scale(FitMode::Stretch, image, surface), [1.0, 1.0]);
        // Cover: width fills, height is cropped (visible UV range < 1).
        assert_eq!(uv_scale(FitMode::Cover, image, surface), [1.0, 0.75]);
        // Contain: height fills, width is letterboxed (UV range > 1).
        let contain = uv_scale(FitMode::Contain, image, surface);
        assert!((contain[0] - 4.0 / 3.0).abs() < 1e-6 && contain[1] == 1.0);
        assert_eq!(uv_scale(FitMode::Center, image, surface), [4.0, 3.0]);
    }
}
