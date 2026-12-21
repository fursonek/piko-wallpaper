use std::collections::BTreeMap;

use piko_core::{Manifest, PropertyValue};

use crate::audio::{AudioFrame, BANDS};
use crate::pointer::{CLICKS, PointerHistory, TRAIL};
use crate::{Gpu, RenderError};

/// WGSL prepended to every shader wallpaper. Part of the wallpaper format spec.
pub const SHADER_PRELUDE: &str = "\
struct Piko {
    resolution: vec2f,
    mouse: vec2f,
    time: f32,
    delta: f32,
    frame: u32,
    mouse_down: u32,
    clicks: array<vec4f, 8>,
    trail: array<vec4f, 32>,
    audio: vec4f,
    spectrum: array<vec4f, 16>,
}
@group(0) @binding(0) var<uniform> piko: Piko;
fn piko_band(index: i32) -> f32 { let i = clamp(index, 0, 63); return piko.spectrum[i / 4][i % 4]; }
";

/// A value handed to a shader wallpaper as a field of `piko_props`. Part of the wallpaper
/// format spec: a slider is an `f32`, a switch or a choice a `u32`, a colour a `vec3f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShaderValue {
    Float(f32),
    Uint(u32),
    /// Red, green and blue in `0.0..=1.0`.
    Color([f32; 3]),
}

impl ShaderValue {
    fn wgsl_type(&self) -> &'static str {
        match self {
            Self::Float(_) => "f32",
            Self::Uint(_) => "u32",
            Self::Color(_) => "vec3f",
        }
    }

    /// Alignment and size in a WGSL uniform buffer.
    fn layout(&self) -> (usize, usize) {
        match self {
            Self::Float(_) | Self::Uint(_) => (4, 4),
            Self::Color(_) => (16, 12),
        }
    }
}

/// One field of `piko_props`: a property the wallpaper declared, with its current value.
#[derive(Debug, Clone, PartialEq)]
pub struct ShaderParam {
    pub name: String,
    pub value: ShaderValue,
}

/// The params of a shader wallpaper: its declared properties with the values in `stored`,
/// or their defaults. Text properties have no place in a shader and are left out.
pub fn shader_params(
    manifest: &Manifest,
    stored: Option<&BTreeMap<String, toml::Value>>,
) -> Vec<ShaderParam> {
    let mut params = Vec::new();
    for (name, property) in &manifest.properties {
        let value = match property.resolve(stored.and_then(|values| values.get(name))) {
            PropertyValue::Number(number) => ShaderValue::Float(number as f32),
            PropertyValue::Bool(on) => ShaderValue::Uint(u32::from(on)),
            PropertyValue::Choice(index) => ShaderValue::Uint(index as u32),
            PropertyValue::Color(rgb) => ShaderValue::Color(rgb),
            PropertyValue::Text(_) => continue,
        };
        params.push(ShaderParam { name: name.clone(), value });
    }
    params
}

/// `true` for names that can be a field of `piko_props`.
fn is_field_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The params that become fields, in the order they are laid out.
fn fields(params: &[ShaderParam]) -> impl Iterator<Item = &ShaderParam> {
    params.iter().filter(|param| is_field_name(&param.name))
}

/// WGSL that declares `piko_props`, on one line. Empty when there is nothing to declare.
fn params_declaration(params: &[ShaderParam]) -> String {
    let members: Vec<String> =
        fields(params).map(|p| format!("{}: {}", p.name, p.value.wgsl_type())).collect();
    if members.is_empty() {
        return String::new();
    }
    format!(
        "struct piko_props_t {{ {} }} @group(0) @binding(1) var<uniform> piko_props: piko_props_t; ",
        members.join(", ")
    )
}

/// The bytes of `piko_props`, following WGSL's layout rules for uniform structs.
fn params_bytes(params: &[ShaderParam]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for param in fields(params) {
        let (align, size) = param.value.layout();
        bytes.resize(bytes.len().next_multiple_of(align), 0);
        match param.value {
            ShaderValue::Float(value) => bytes.extend_from_slice(bytemuck::bytes_of(&value)),
            ShaderValue::Uint(value) => bytes.extend_from_slice(bytemuck::bytes_of(&value)),
            ShaderValue::Color(value) => bytes.extend_from_slice(bytemuck::bytes_of(&value)),
        }
        debug_assert_eq!(bytes.len() % 4, size % 4);
    }
    // A struct holding a vec3f is aligned to 16 bytes; rounding up is right for the rest too.
    bytes.resize(bytes.len().next_multiple_of(16), 0);
    bytes
}

/// Names and types of the fields, to tell whether new values fit the compiled shader.
fn params_signature(params: &[ShaderParam]) -> Vec<(String, &'static str)> {
    fields(params).map(|p| (p.name.clone(), p.value.wgsl_type())).collect()
}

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
    // Touch the uniforms so the bindings always exist, even if the author ignores them.
    let keep = piko.frame;
    /*piko_props*/
    return vec4f(piko_main(position.xy).rgb, 1.0);
}
";

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ShaderUniforms {
    pub resolution: [f32; 2],
    pub mouse: [f32; 2],
    pub time: f32,
    pub delta: f32,
    pub frame: u32,
    pub mouse_down: u32,
    pub clicks: [[f32; 4]; CLICKS],
    pub trail: [[f32; 4]; TRAIL],
    pub audio: [f32; 4],
    pub spectrum: [[f32; 4]; BANDS / 4],
}

impl ShaderUniforms {
    pub fn new(
        resolution: (u32, u32),
        time: f32,
        delta: f32,
        frame: u32,
        pointer: &PointerHistory,
        audio: &AudioFrame,
    ) -> Self {
        let mouse = pointer.position().unwrap_or((-1.0, -1.0));
        Self {
            resolution: [resolution.0 as f32, resolution.1 as f32],
            mouse: [mouse.0, mouse.1],
            time,
            delta,
            frame,
            mouse_down: u32::from(pointer.pressed),
            clicks: pointer.clicks,
            trail: pointer.trail,
            audio: audio.levels,
            spectrum: audio.packed(),
        }
    }
}

pub(crate) struct ShaderContent {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    /// The buffer behind `piko_props`, when the wallpaper has properties.
    params: Option<wgpu::Buffer>,
    signature: Vec<(String, &'static str)>,
}

impl ShaderContent {
    /// Compiles the author's WGSL (`fn piko_main(frag_coord: vec2f) -> vec4f`). `params` are
    /// the wallpaper's properties, which the shader reads as `piko_props.<name>`.
    pub fn new(
        gpu: &Gpu,
        source: &str,
        format: wgpu::TextureFormat,
        params: &[ShaderParam],
    ) -> Result<Self, RenderError> {
        let device = &gpu.device;
        // The prelude goes on one line, in front of the author's first line, so the line
        // numbers in compiler errors are the author's own.
        let prelude = SHADER_PRELUDE.replace('\n', " ") + &params_declaration(params);
        let signature = params_signature(params);
        let touch = match signature.first() {
            Some((name, _)) => format!("let keep_props = piko_props.{name};"),
            None => String::new(),
        };
        let postlude = SHADER_POSTLUDE.replace("/*piko_props*/", &touch);
        let full_source = format!("{prelude}{source}\n{postlude}");

        // What wgpu makes of the shader, and what the driver's compiler makes of the result.
        let compiler = device.push_error_scope(wgpu::ErrorFilter::Internal);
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
        let invalid = pollster::block_on(scope.pop());
        if let Some(error) = invalid.or(pollster::block_on(compiler.pop())) {
            return Err(RenderError::Shader(error.to_string()));
        }

        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wallpaper uniforms"),
            size: size_of::<ShaderUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params_buffer = (!signature.is_empty()).then(|| {
            let bytes = params_bytes(params);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("wallpaper properties"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, &bytes);
            buffer
        });
        let mut entries =
            vec![wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }];
        if let Some(buffer) = &params_buffer {
            entries.push(wgpu::BindGroupEntry { binding: 1, resource: buffer.as_entire_binding() });
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wallpaper uniforms"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        if gpu.is_lost() {
            return Err(RenderError::DeviceLost);
        }
        Ok(Self { pipeline, bind_group, uniforms, params: params_buffer, signature })
    }

    /// Replaces the values of `piko_props`. Returns `false`, changing nothing, when the
    /// params are not the ones the shader was compiled with; it then has to be rebuilt.
    pub fn set_params(&self, gpu: &Gpu, params: &[ShaderParam]) -> bool {
        if params_signature(params) != self.signature {
            return false;
        }
        if let Some(buffer) = &self.params {
            gpu.queue.write_buffer(buffer, 0, &params_bytes(params));
        }
        true
    }

    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, uniforms: &ShaderUniforms) {
        gpu.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(name: &str, value: ShaderValue) -> ShaderParam {
        ShaderParam { name: name.to_owned(), value }
    }

    #[test]
    fn props_follow_the_wgsl_uniform_layout() {
        let params = [
            param("speed", ShaderValue::Float(2.0)),
            param("tint", ShaderValue::Color([0.25, 0.5, 1.0])),
            param("rain", ShaderValue::Uint(1)),
            param("glow", ShaderValue::Color([1.0, 1.0, 1.0])),
        ];
        let bytes = params_bytes(&params);
        let float = |at: usize| f32::from_ne_bytes(bytes[at..at + 4].try_into().unwrap());
        // speed at 0, tint aligned to 16, rain in the slot after tint's 12 bytes, glow at 32.
        assert_eq!(bytes.len(), 48);
        assert_eq!(float(0), 2.0);
        assert_eq!((float(16), float(20), float(24)), (0.25, 0.5, 1.0));
        assert_eq!(u32::from_ne_bytes(bytes[28..32].try_into().unwrap()), 1);
        assert_eq!(float(32), 1.0);
    }

    #[test]
    fn names_that_are_not_identifiers_are_left_out() {
        let params = [
            param("Speed", ShaderValue::Float(1.0)),
            param("2fast", ShaderValue::Float(1.0)),
            param("line_width", ShaderValue::Float(1.0)),
        ];
        assert_eq!(params_signature(&params), vec![("line_width".to_owned(), "f32")]);
        assert!(params_declaration(&params).contains("{ line_width: f32 }"));
        assert_eq!(params_declaration(&[]), "");
        assert_eq!(params_bytes(&params).len(), 16);
    }
}
