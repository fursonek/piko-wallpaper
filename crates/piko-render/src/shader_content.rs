use crate::{Gpu, RenderError};

/// WGSL prepended to every shader wallpaper. Part of the wallpaper format spec.
pub const SHADER_PRELUDE: &str = "\
struct Piko {
    resolution: vec2f,
    mouse: vec2f,
    time: f32,
    delta: f32,
    frame: u32,
}
@group(0) @binding(0) var<uniform> piko: Piko;
";

/// Appended after the author's code: the vertex stage and the real fragment entry point.
const SHADER_POSTLUDE: &str = "
@vertex
fn piko_vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    // One oversized triangle covering the whole viewport.
    let xy = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn piko_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {
    // Touch the uniform so the binding always exists, even if the author ignores it.
    let keep = piko.frame;
    return vec4f(piko_main(position.xy).rgb, 1.0);
}
";

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ShaderUniforms {
    pub resolution: [f32; 2],
    pub mouse: [f32; 2],
    pub time: f32,
    pub delta: f32,
    pub frame: u32,
    pub _pad: u32,
}

pub(crate) struct ShaderContent {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
}

impl ShaderContent {
    /// Compiles the author's WGSL (`fn piko_main(frag_coord: vec2f) -> vec4f`).
    pub fn new(gpu: &Gpu, source: &str, format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        let device = &gpu.device;
        // The prelude goes on one line, in front of the author's first line, so the line
        // numbers in compiler errors are the author's own.
        let prelude = SHADER_PRELUDE.replace('\n', " ");
        let full_source = format!("{prelude}{source}\n{SHADER_POSTLUDE}");

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wallpaper shader"),
            source: wgpu::ShaderSource::Wgsl(full_source.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wallpaper shader"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("piko_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("piko_fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(RenderError::Shader(error.to_string()));
        }

        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wallpaper uniforms"),
            size: size_of::<ShaderUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wallpaper uniforms"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        Ok(Self { pipeline, bind_group, uniforms })
    }

    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, uniforms: &ShaderUniforms) {
        gpu.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
