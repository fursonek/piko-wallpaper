//! Offscreen rendering of shader wallpapers, used to generate library thumbnails.

use image::RgbaImage;

use crate::shader_content::{ShaderContent, ShaderParam, ShaderUniforms};
use crate::{AudioFrame, Gpu, PointerHistory, RenderError};

/// Renders one frame of a shader wallpaper at `time` seconds into an image.
pub fn render_shader_preview(
    gpu: &Gpu,
    source: &str,
    params: &[ShaderParam],
    width: u32,
    height: u32,
    time: f32,
) -> Result<RgbaImage, RenderError> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let shader = ShaderContent::new(gpu, source, format, params)?;
    let device = &gpu.device;

    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shader preview"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());

    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shader preview"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        shader.draw(
            gpu,
            &mut pass,
            &ShaderUniforms::new(
                (width, height),
                time,
                1.0 / 60.0,
                0,
                &PointerHistory::sample(width as f32, height as f32, time),
                &AudioFrame::sample(time),
            ),
        );
    }
    let pixels = read_back(gpu, encoder, &texture)?;
    RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| RenderError::Image("preview has an unexpected size".into()))
}

/// Finishes `encoder` with a copy of `texture` (four bytes per pixel) to memory and waits for
/// it. Returns the pixels with rows tightly packed and alpha set to opaque: the alpha
/// wallpapers write is not meaningful.
pub(crate) fn read_back(
    gpu: &Gpu,
    mut encoder: wgpu::CommandEncoder,
    texture: &wgpu::Texture,
) -> Result<Vec<u8>, RenderError> {
    let device = &gpu.device;
    let size = texture.size();
    let (width, height) = (size.width, size.height);
    // Rows in a copy buffer must be padded to the device's row alignment.
    let row_bytes = width * 4;
    let padded_row = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(padded_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(height),
            },
        },
        size,
    );
    gpu.queue.submit([encoder.finish()]);

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| RenderError::Device(e.to_string()))?;
    receiver
        .recv()
        .map_err(|e| RenderError::Device(e.to_string()))?
        .map_err(|e| RenderError::Device(e.to_string()))?;

    let mapped =
        buffer.slice(..).get_mapped_range().map_err(|e| RenderError::Device(e.to_string()))?;
    let mut pixels = Vec::with_capacity((row_bytes * height) as usize);
    for row in mapped.chunks(padded_row as usize) {
        pixels.extend_from_slice(&row[..row_bytes as usize]);
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    Ok(pixels)
}
