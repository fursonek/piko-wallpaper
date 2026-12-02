//! Desktop integration: monitor enumeration and windows that live behind the desktop icons.
//!
//! Only Windows is implemented so far; Wayland, X11 and macOS backends will expose the same API.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::windows::*;

/// A connected display, in physical pixels of the virtual desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    /// Stable-ish id (the display device name on Windows, e.g. `DISPLAY1`).
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale: f32,
    pub primary: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("the desktop shell window was not found (is explorer.exe running?)")]
    ShellNotFound,
    #[error("{context}: {message}")]
    Os { context: &'static str, message: String },
}
