//! GPU renderer for shader and image wallpapers.
//!
//! One [`Gpu`] is shared by every monitor; each monitor gets a [`WallpaperSurface`] bound to
//! its window. Video wallpapers do not go through this crate (see `piko-video`).

mod audio;
mod gpu;
mod image_content;
mod pointer;
mod preview;
mod shader_content;
mod surface;

pub use audio::AudioFrame;
pub use gpu::Gpu;
pub use pointer::PointerHistory;
pub use preview::render_shader_preview;
pub use shader_content::{SHADER_PRELUDE, ShaderParam, ShaderValue, shader_params};
pub use surface::{FrameInput, RenderOutcome, WallpaperSurface};

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("no compatible GPU adapter found")]
    NoAdapter,
    #[error("cannot create GPU device: {0}")]
    Device(String),
    #[error("cannot create surface: {0}")]
    Surface(String),
    #[error("shader error:\n{0}")]
    Shader(String),
    #[error("cannot load image: {0}")]
    Image(String),
    #[error("cannot read {path}: {source}")]
    Io { path: std::path::PathBuf, source: std::io::Error },
}
