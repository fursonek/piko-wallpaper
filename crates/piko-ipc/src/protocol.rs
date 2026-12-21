use std::path::PathBuf;

use piko_core::config::{Clock, General, Playback};
use piko_core::{Config, FitMode, ImportMeta, Rotation, WallpaperEntry};
use serde::{Deserialize, Serialize};

/// Bumped on every incompatible protocol change.
pub const PROTOCOL_VERSION: u32 = 1;

/// A request from a client. Serialized as `{"method": "...", "params": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Request {
    /// Daemon version, playback state and monitors.
    Status,
    /// All installed wallpapers.
    ListWallpapers,
    /// Assign a wallpaper to one monitor, or to every monitor when `monitor` is `None`.
    SetWallpaper {
        wallpaper: String,
        monitor: Option<String>,
    },
    /// Remove the wallpaper from one monitor, or from every monitor when `monitor` is `None`.
    ClearWallpaper {
        monitor: Option<String>,
    },
    /// Import a media file or wallpaper directory into the library.
    Import {
        path: PathBuf,
    },
    /// Import a media file under a given id with known metadata, optionally with a preview
    /// image. Importing an id that is already installed returns the installed wallpaper.
    ImportAs {
        path: PathBuf,
        meta: ImportMeta,
        #[serde(default)]
        preview: Option<PathBuf>,
    },
    /// Delete a wallpaper from the library.
    Remove {
        wallpaper: String,
    },
    /// Pause every wallpaper until [`Request::Resume`].
    Pause,
    Resume,
    GetConfig,
    /// Replace the whole configuration and apply it.
    SetConfig {
        config: Box<Config>,
    },
    /// Replace the general and playback settings, leaving monitor assignments untouched.
    /// Clients that edit settings use this rather than [`Request::SetConfig`], so they cannot
    /// overwrite a wallpaper change made elsewhere in the meantime.
    UpdateSettings {
        general: General,
        playback: Playback,
    },
    /// Set how wallpapers are fitted on one monitor, or on every monitor when `monitor` is
    /// `None`.
    SetFit {
        fit: FitMode,
        monitor: Option<String>,
    },
    /// Replace the settings of the clock drawn over the wallpaper.
    SetClock {
        clock: Clock,
    },
    /// Set one property of a wallpaper, or put it back to its default when `value` is
    /// `None`. The wallpaper picks the change up right away wherever it is shown.
    SetProperty {
        wallpaper: String,
        name: String,
        #[serde(default)]
        value: Option<toml::Value>,
    },
    /// Put every property of a wallpaper back to its default.
    ResetProperties {
        wallpaper: String,
    },
    /// Replace the playlist and schedule settings.
    SetRotation {
        rotation: Rotation,
    },
    /// Move on to the next wallpaper of the playlist now, on every monitor. Works whether or
    /// not the playlist is switched on.
    NextWallpaper,
    /// Stop the daemon.
    Shutdown,
}

/// The daemon's answer. Serialized as `{"result": "...", "data": ...}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result", content = "data", rename_all = "snake_case")]
pub enum Response {
    Ok,
    Status(Status),
    Wallpapers(Vec<WallpaperEntry>),
    Wallpaper(Box<WallpaperEntry>),
    Config(Box<Config>),
    Error { message: String },
}

impl Response {
    pub fn error(err: impl std::fmt::Display) -> Self {
        Self::Error { message: err.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub protocol: u32,
    /// `true` when the user paused playback manually.
    pub paused: bool,
    pub monitors: Vec<MonitorStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorStatus {
    /// Stable monitor id, usable as a key in `Config::monitors`.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale: f32,
    pub primary: bool,
    /// Id of the wallpaper currently shown, if any.
    pub wallpaper: Option<String>,
    /// How wallpapers are fitted on this monitor.
    #[serde(default)]
    pub fit: FitMode,
    pub state: PlaybackState,
    /// Why this monitor shows no wallpaper although it was given one: the wallpaper could not
    /// be shown, or stopped with an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackState {
    Running,
    Throttled,
    Paused,
    /// No wallpaper assigned.
    Idle,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        let json =
            serde_json::to_string(&Request::SetWallpaper { wallpaper: "a".into(), monitor: None })
                .unwrap();
        assert_eq!(json, r#"{"method":"set_wallpaper","params":{"wallpaper":"a","monitor":null}}"#);
        assert_eq!(serde_json::to_string(&Request::Status).unwrap(), r#"{"method":"status"}"#);
        let set = Request::SetProperty {
            wallpaper: "a".into(),
            name: "speed".into(),
            value: Some(toml::Value::Float(1.5)),
        };
        let json = serde_json::to_string(&set).unwrap();
        assert_eq!(
            json,
            r#"{"method":"set_property","params":{"wallpaper":"a","name":"speed","value":1.5}}"#
        );
        assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), set);
        assert_eq!(serde_json::to_string(&Response::Ok).unwrap(), r#"{"result":"ok"}"#);
        assert_eq!(
            serde_json::to_string(&Response::error("x")).unwrap(),
            r#"{"result":"error","data":{"message":"x"}}"#
        );
    }
}
