//! What the computer is playing, turned into a few numbers a wallpaper can move to.
//!
//! [`AudioCapture`] listens to the default output device (never to a microphone) on its own
//! thread and keeps a [`Spectrum`] up to date. Samples are analysed and thrown away; nothing
//! is stored or sent anywhere. While nothing plays, every value settles at zero.
//!
//! # Windows backend
//!
//! WASAPI in loopback mode on the default render endpoint, in shared mode with the mix
//! format, polled every few milliseconds. When the default device changes or goes away the
//! stream is opened again.

mod analyze;
#[cfg(windows)]
mod win;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub use analyze::{Analyzer, BANDS};

/// Loudness per frequency band and a few sums of it, each `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spectrum {
    /// Overall loudness.
    pub level: f32,
    /// Below 250 Hz.
    pub bass: f32,
    /// 250 Hz to 2 kHz.
    pub mid: f32,
    /// Above 2 kHz.
    pub treble: f32,
    /// From 40 Hz to 16 kHz, evenly spaced in pitch.
    pub bands: [f32; BANDS],
}

impl Default for Spectrum {
    fn default() -> Self {
        Self { level: 0.0, bass: 0.0, mid: 0.0, treble: 0.0, bands: [0.0; BANDS] }
    }
}

/// A running capture of the system's audio output. Dropping it stops the thread.
pub struct AudioCapture {
    shared: Arc<Mutex<Spectrum>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl AudioCapture {
    /// Starts listening. Never fails: without a device, or on a system without a backend,
    /// the spectrum simply stays at zero.
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(Spectrum::default()));
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(windows)]
        let thread = {
            let (shared, stop) = (shared.clone(), stop.clone());
            std::thread::Builder::new()
                .name("piko-audio".into())
                .spawn(move || win::run(&shared, &stop))
                .inspect_err(|err| tracing::warn!("cannot start the audio thread: {err}"))
                .ok()
        };
        #[cfg(not(windows))]
        let thread = None;
        Self { shared, stop, thread }
    }

    /// The spectrum right now.
    pub fn spectrum(&self) -> Spectrum {
        *self.shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
