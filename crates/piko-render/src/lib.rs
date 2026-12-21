//! GPU renderer for shader wallpapers, and the layout of image wallpapers.
//!
//! One [`Gpu`] is shared by every monitor; each monitor gets a [`WallpaperSurface`] bound to
//! its window. Images are laid out on the CPU by [`fit_image`] and need no GPU of ours. Video
//! wallpapers do not go through this crate (see `piko-video`).

mod audio;
mod gpu;
mod picture;
mod pointer;
mod preview;
mod shader_content;
mod surface;

pub use audio::AudioFrame;
pub use gpu::Gpu;
pub use picture::fit_image;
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
    #[error("the GPU device was lost")]
    DeviceLost,
    #[error("cannot create surface: {0}")]
    Surface(String),
    #[error("shader error:\n{0}")]
    Shader(String),
    #[error("cannot load image: {0}")]
    Image(String),
    #[error("cannot read {path}: {source}")]
    Io { path: std::path::PathBuf, source: std::io::Error },
}
