//! Video wallpaper playback for Piko Wallpaper.
//!
//! [`VideoPlayer`] renders a (looping) video file straight into a window that the caller owns.
//! Pure video never goes through wgpu: frames are decoded by the operating system's hardware
//! decoder and presented directly into a swapchain on the window.
//!
//! # Windows backend
//!
//! * **Decoding**: Media Foundation `IMFMediaEngine` in *frame-server mode*, with a DXGI device
//!   manager so decoding runs on the GPU (DXVA / D3D11 video decoder). Audio streams are
//!   deselected entirely while the volume is 0, so a muted wallpaper does not decode audio.
//! * **Presentation**: a flip-model (`DXGI_SWAP_EFFECT_FLIP_DISCARD`) swapchain on the caller's
//!   window. Each new frame is copied and scaled by `IMFMediaEngine::TransferVideoFrame`
//!   (video processor blit, YUV→RGB on the GPU) straight into the back buffer, then presented
//!   with vsync. Frames are only presented when the engine reports a *new* frame, so a 30 fps
//!   video costs 30 presents per second regardless of the monitor refresh rate. Where the
//!   video is scaled up, the buffers stay at the video's resolution and the compositor
//!   stretches them over the window: a 1080p video on a 1440p monitor needs 1080p buffers.
//! * **Sharing**: windows that show the same file on the same GPU share one engine, device and
//!   render thread. The file is decoded once and each new frame is transferred into every
//!   window's swapchain, so the same video on three monitors costs one decoder, plays in sync
//!   and, with sound on, is heard once.
//! * **Pacing**: a dedicated render thread sleeps on a high-resolution timer until shortly
//!   before the next frame is due, then waits on the DWM compositor clock
//!   (`DCompositionWaitForCompositorClock`, Windows 11) or, when that is not available, on the
//!   output's vblank, and calls `IMFMediaEngine::OnVideoStreamTick`. A 30 fps video on a
//!   240 Hz monitor wakes the thread a few times per frame instead of eight.
//! * **Pause**: each window pauses on its own; the last frame stays on screen because the
//!   flip-model swapchain keeps showing the last presented buffer. Once every window of a file
//!   is paused, the engine is paused and the render thread blocks on an event with no timeout,
//!   so it uses no CPU or GPU.
//! * **Looping**: the engine's own loop flag. No frame is presented until the first frame after
//!   the loop point is ready, so there is never a black frame; at worst the last frame is held
//!   for one extra frame interval.
//! * **GPU choice** ([`GpuPreference`]): by default the adapter that drives the monitor the window
//!   is on. Decoding on the GPU that scans out the monitor avoids a cross-adapter copy per
//!   frame; on hybrid laptops the internal panel is driven by the integrated GPU, so this
//!   picks the low-power GPU automatically where it matters.
//!
//! # Threading model
//!
//! * [`VideoPlayer`] is `Send + Sync`. Every method is a cheap message to the player's render
//!   thread (plus reads of shared state) and never blocks on decoding or presentation, except
//!   [`VideoPlayer::open`] (creates the device and swapchain and waits for the engine: ~30–70 ms;
//!   the first frame follows ~200 ms later, asynchronously; joining a file that is already
//!   playing only creates the swapchain) and `Drop` (waits until the window's swapchain, and
//!   with the file's last window the engine and device, are released: ~2–15 ms).
//! * [`VideoPlayer::open`] must be called on the thread that owns the window (it creates the
//!   swapchain for the window there, which is the thread DXGI expects). All other methods can be
//!   called from any thread.
//! * Each file being played has one render thread, shared by its players. That thread
//!   initialises COM (multithreaded apartment) for itself, so the caller's COM state does not
//!   matter. Media Foundation is started through a process-wide reference count (`MFStartup` on
//!   first use); after the last player is dropped it stays started for 5 s before `MFShutdown`
//!   (which alone takes ~200 ms), so switching from one video wallpaper to the next does not
//!   pay for a shutdown and restart. That tail runs on the old, detached render thread after
//!   `Drop` has returned. Media Foundation callbacks arrive on Media Foundation work-queue
//!   threads and are only forwarded to the render thread.
//! * The window must outlive the player: drop the player before destroying the window.
//!
//! # Errors
//!
//! Errors known at open time (missing file, no usable GPU, invalid window) are returned by
//! [`VideoPlayer::open`]. Errors found while playing (unsupported codec, decode errors, device
//! removal) are stored and returned by [`VideoPlayer::take_error`] of every player of the file;
//! after such an error they stop rendering and the caller should drop them and, if
//! appropriate, open new ones (which start a new decoder).

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use piko_core::FitMode;

pub mod fit;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as imp;

// Also compiled into Windows test builds so the fallback stays type-checked.
#[cfg(any(not(windows), test))]
#[cfg_attr(windows, allow(dead_code))]
mod unsupported;
#[cfg(not(windows))]
use unsupported as imp;

/// Which GPU decodes and presents the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GpuPreference {
    /// The adapter driving the monitor that contains the window (no cross-adapter copies).
    /// Falls back to the system default adapter.
    #[default]
    Display,
    /// The lowest-power adapter (usually the integrated GPU). If it does not drive the monitor,
    /// Windows copies each presented frame across adapters.
    LowPower,
    /// The highest-performance adapter (usually the discrete GPU).
    HighPerformance,
}

/// Playback options for [`VideoPlayer::open`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoOptions {
    /// Restart from the beginning when the end is reached.
    pub looping: bool,
    /// Audio volume in `0.0..=1.0`. `0.0` mutes the video and also stops decoding its audio.
    pub volume: f32,
    /// How the video is fitted into the window.
    pub fit: FitMode,
    /// Maximum presented frames per second, `0` = the video's native frame rate.
    ///
    /// This limits presentation (GPU copy and composition work), not decoding.
    pub fps_limit: u32,
    /// Which GPU to use.
    pub gpu: GpuPreference,
    /// Where playback starts. Ignored when another window is already playing the file: the
    /// new window joins it where it is.
    pub start: Duration,
}

impl Default for VideoOptions {
    fn default() -> Self {
        Self {
            looping: true,
            volume: 0.0,
            fit: FitMode::Cover,
            fps_limit: 0,
            gpu: GpuPreference::Display,
            start: Duration::ZERO,
        }
    }
}

/// Playback counters, mainly for diagnostics and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoStats {
    /// Frames presented to the window since the player was opened (including redraws after
    /// resizing or changing the fit mode).
    pub frames_presented: u64,
    /// How many times playback wrapped around to the beginning.
    pub loops: u64,
    /// Whether the player is currently playing (not paused, not ended, not failed).
    pub playing: bool,
    /// Time in the video of the last frame decoded.
    pub position: Duration,
}

/// Errors reported by [`VideoPlayer`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VideoError {
    #[error("video playback is not supported on this platform")]
    UnsupportedPlatform,
    #[error("video file not found: {}", .0.display())]
    NotFound(PathBuf),
    #[error("invalid window handle")]
    InvalidWindow,
    #[error("unsupported video format or codec ({hresult}): {reason}")]
    UnsupportedFormat { reason: String, hresult: HResult },
    #[error("video decoding failed ({hresult}): {reason}")]
    Decode { reason: String, hresult: HResult },
    #[error("graphics device error while {context} ({hresult}): {message}")]
    Device { context: &'static str, message: String, hresult: HResult },
    #[error("graphics device lost ({hresult}): {message}; recreate the player")]
    DeviceLost { message: String, hresult: HResult },
    #[error("media playback error while {context} ({hresult}): {message}")]
    Platform { context: &'static str, message: String, hresult: HResult },
    #[error("the video player's render thread has stopped")]
    Stopped,
    #[error("no video frame has been decoded yet")]
    NoFrame,
}

/// A Windows `HRESULT` (or `0` on other platforms), printed as hex.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HResult(pub i32);

impl fmt::Debug for HResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for HResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HRESULT 0x{:08X}", self.0 as u32)
    }
}

/// A video wallpaper player presenting into a window owned by the caller.
///
/// See the [crate documentation](crate) for the threading model. Dropping the player stops
/// playback and releases the engine, swapchain and device before returning; the window keeps
/// showing the last presented frame until something else draws into it.
pub struct VideoPlayer {
    inner: imp::Player,
}

impl VideoPlayer {
    /// Opens `path` and starts playing it into the client area of `hwnd`.
    ///
    /// `hwnd` is a raw Win32 window handle owned by the caller (`HWND` as `isize`). Call this
    /// on the thread that owns the window. The swapchain is sized to the window's current
    /// client area; call [`VideoPlayer::resize`] when that changes.
    pub fn open(hwnd: isize, path: &Path, options: VideoOptions) -> Result<Self, VideoError> {
        if !path.is_file() {
            return Err(VideoError::NotFound(path.to_path_buf()));
        }
        Ok(Self { inner: imp::Player::open(hwnd, path, options)? })
    }

    /// Resumes playback (or restarts it if a non-looping video has ended).
    pub fn play(&self) -> Result<(), VideoError> {
        self.inner.play()
    }

    /// Pauses playback. The last frame stays on screen and the player stops using CPU and GPU.
    pub fn pause(&self) -> Result<(), VideoError> {
        self.inner.pause()
    }

    /// Sets the audio volume (`0.0..=1.0`, clamped). `0.0` mutes and stops audio decoding.
    pub fn set_volume(&self, volume: f32) {
        self.inner.set_volume(volume.clamp(0.0, 1.0));
    }

    /// Changes the fit mode. Takes effect immediately, also while paused.
    pub fn set_fit(&self, fit: FitMode) {
        self.inner.set_fit(fit);
    }

    /// Changes [`VideoOptions::fps_limit`]; `0` lifts the limit.
    pub fn set_fps_limit(&self, fps: u32) {
        self.inner.set_fps_limit(fps);
    }

    /// Tells the player that the window's client area is now `width` × `height` pixels.
    /// The current frame is redrawn at the new size, also while paused.
    pub fn resize(&self, width: u32, height: u32) {
        self.inner.resize(width, height);
    }

    /// The video's natural size in pixels, once its metadata has been loaded.
    pub fn video_size(&self) -> Option<(u32, u32)> {
        self.inner.video_size()
    }

    /// Takes the first asynchronous playback error, if any (unsupported codec, device loss…).
    pub fn take_error(&self) -> Option<VideoError> {
        self.inner.take_error()
    }

    /// Playback counters.
    pub fn stats(&self) -> VideoStats {
        self.inner.stats()
    }

    /// The frame on screen as the window shows it (fitted, with black borders): opaque BGRA,
    /// top row first, one pixel for each pixel of the window. Blocks until the GPU has copied
    /// it, a few milliseconds.
    pub fn snapshot(&self) -> Result<Vec<u8>, VideoError> {
        self.inner.snapshot()
    }
}

impl fmt::Debug for VideoPlayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoPlayer")
            .field("video_size", &self.video_size())
            .field("stats", &self.stats())
            .finish()
    }
}

#[allow(dead_code)]
fn assert_send_sync() {
    fn check<T: Send + Sync>() {}
    check::<VideoPlayer>();
}
