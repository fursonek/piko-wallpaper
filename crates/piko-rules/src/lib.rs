//! Playback rules for Piko Wallpaper.
//!
//! The daemon polls the system about once a second, builds a [`SystemSnapshot`] and asks this
//! crate what each monitor's wallpaper should do:
//!
//! - [`evaluate`] is a pure function: config + snapshot + monitor id → [`Decision`].
//! - [`RuleEngine`] wraps it with hysteresis so wallpapers do not flap when windows are
//!   maximized/restored quickly: more restrictive states apply at once, less restrictive ones
//!   only after they have been stable for a short delay.
//! - [`probe`] (Windows only) gathers a real [`SystemSnapshot`] from Win32.
//!
//! Everything except [`probe`] is platform independent.

mod engine;
mod evaluate;
pub mod geometry;
#[cfg(windows)]
pub mod probe;
mod snapshot;

pub use engine::{DEFAULT_DELAY, RuleEngine, Update};
pub use evaluate::{Action, Decision, Reason, evaluate};
pub use snapshot::{MonitorState, Overrides, SystemSnapshot};
