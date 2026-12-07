//! Core types shared by every Piko Wallpaper component.

pub mod config;
pub mod library;
pub mod manifest;
pub mod paths;
pub mod properties;
pub mod rotation;

pub use config::{Config, FitMode, MonitorConfig, RuleAction};
pub use library::{ImportMeta, Library, WallpaperEntry};
pub use manifest::{Manifest, Permission, Property, WallpaperKind};
pub use properties::PropertyValue;
pub use rotation::{Rotation, RotationMode, ScheduleEntry};
