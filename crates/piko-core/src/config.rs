//! User configuration, persisted as `config.toml`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// What the engine does with a wallpaper when a rule matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    /// Keep running at full speed.
    Run,
    /// Keep running at a reduced frame rate.
    Throttle,
    /// Stop rendering; the last frame stays on screen.
    #[default]
    Pause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FitMode {
    /// Scale to cover the whole monitor, cropping if needed.
    #[default]
    Cover,
    /// Scale to fit inside the monitor, letterboxing if needed.
    Contain,
    /// Stretch to the monitor, ignoring aspect ratio.
    Stretch,
    /// No scaling, centered.
    Center,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// UI language (BCP 47 tag) or `"system"`.
    pub language: String,
    pub autostart: bool,
}

impl Default for General {
    fn default() -> Self {
        Self { language: "system".into(), autostart: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playback {
    /// Frame rate cap for animated wallpapers. `0` means the monitor refresh rate.
    pub fps_limit: u32,
    /// Frame rate used when a rule resolves to [`RuleAction::Throttle`].
    pub throttled_fps: u32,
    /// Audio volume of video wallpapers, `0.0..=1.0`.
    pub volume: f32,
    /// Another application is fullscreen on the wallpaper's monitor.
    pub on_fullscreen: RuleAction,
    /// A maximized window covers the wallpaper's monitor.
    pub on_maximized: RuleAction,
    /// The computer runs on battery power.
    pub on_battery: RuleAction,
    /// Windows battery saver / power saver is active.
    pub on_battery_saver: RuleAction,
    /// The session is locked or the display is off. (Always at least paused.)
    pub on_locked: RuleAction,
    /// The session is a remote desktop session.
    pub on_remote_session: RuleAction,
    /// Executable names (case-insensitive, e.g. `game.exe`) that pause all wallpapers while running.
    pub pause_for_apps: Vec<String>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            fps_limit: 60,
            throttled_fps: 15,
            volume: 0.0,
            on_fullscreen: RuleAction::Pause,
            on_maximized: RuleAction::Pause,
            on_battery: RuleAction::Throttle,
            on_battery_saver: RuleAction::Pause,
            on_locked: RuleAction::Pause,
            on_remote_session: RuleAction::Pause,
            pause_for_apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MonitorConfig {
    /// Id of the assigned wallpaper, if any.
    pub wallpaper: Option<String>,
    pub fit: FitMode,
    /// Values for the wallpaper's declared properties.
    pub properties: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub playback: Playback,
    /// Per-monitor settings keyed by stable monitor id. The key `"*"` is the default for
    /// monitors without their own entry.
    pub monitors: BTreeMap<String, MonitorConfig>,
}

/// Key in [`Config::monitors`] that applies to every monitor without its own entry.
pub const ALL_MONITORS: &str = "*";

impl Config {
    /// Loads the config, falling back to defaults when the file does not exist.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(toml::from_str(&text)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err.into()),
        }
    }

    /// Writes the config atomically (temp file + rename).
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Effective settings for a monitor: its own entry, else the `"*"` entry, else defaults.
    pub fn monitor(&self, id: &str) -> MonitorConfig {
        self.monitors
            .get(id)
            .or_else(|| self.monitors.get(ALL_MONITORS))
            .cloned()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_is_default_and_roundtrips() {
        let config: Config = toml::from_str("").unwrap();
        assert_eq!(config, Config::default());
        let text = toml::to_string_pretty(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);
    }

    #[test]
    fn monitor_falls_back_to_wildcard() {
        let mut config = Config::default();
        config.monitors.insert(
            ALL_MONITORS.into(),
            MonitorConfig { wallpaper: Some("a".into()), ..Default::default() },
        );
        config.monitors.insert(
            "m2".into(),
            MonitorConfig { wallpaper: Some("b".into()), ..Default::default() },
        );
        assert_eq!(config.monitor("m1").wallpaper.as_deref(), Some("a"));
        assert_eq!(config.monitor("m2").wallpaper.as_deref(), Some("b"));
    }
}
