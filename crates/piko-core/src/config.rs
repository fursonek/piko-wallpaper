//! User configuration, persisted as `config.toml`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Manifest, Rotation};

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

impl Playback {
    /// Brings values a client may have sent, or a hand-edited file may hold, back into range.
    pub fn sanitized(mut self) -> Self {
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 1.0) } else { 0.0 };
        self.fps_limit = self.fps_limit.min(MAX_FPS);
        // Zero would mean "no limit" further down, the opposite of what throttling is for.
        self.throttled_fps = self.throttled_fps.clamp(1, MAX_FPS);
        for app in &mut self.pause_for_apps {
            *app = app.trim().to_owned();
        }
        self.pause_for_apps.retain(|app| !app.is_empty());
        self
    }
}

/// Highest frame rate that can be asked for.
const MAX_FPS: u32 = 1000;

/// Where the clock sits on the monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ClockPosition {
    TopLeft,
    #[default]
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// Typeface of the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClockStyle {
    /// Semibold sans-serif.
    #[default]
    Modern,
    /// Light sans-serif.
    Thin,
    Serif,
    Mono,
}

/// How the date under the time is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClockDate {
    /// "Thursday, 3 December".
    #[default]
    Long,
    /// "Thu, 3 Dec".
    Short,
    /// The short date of the regional settings, e.g. "03.12.2026".
    Numeric,
    /// [`Clock::date_pattern`].
    Custom,
}

/// 12 or 24 hour time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ClockHours {
    /// Whatever the user's regional settings say.
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "24")]
    H24,
    #[serde(rename = "12")]
    H12,
}

/// Which monitors show the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClockMonitors {
    All,
    #[default]
    Primary,
}

/// A clock drawn over the wallpaper, behind the desktop icons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    pub enabled: bool,
    pub position: ClockPosition,
    /// Moves the clock away from `position`, in percent of the monitor: right and down.
    pub offset_x: f32,
    pub offset_y: f32,
    /// The typeface used while `font` is empty, and the weights while `weight` is `0`.
    pub style: ClockStyle,
    /// Family name of an installed font; empty for the one of `style`.
    pub font: String,
    /// `100..=900`, or `0` for the weight of `style`.
    pub weight: u16,
    pub italic: bool,
    /// `1.0` is the regular size; `0.3..=3.0`. Also reads the old `"small"`/`"medium"`/`"large"`.
    #[serde(deserialize_with = "clock_size")]
    pub size: f32,
    /// Extra space between the characters of the time, in ems; `-0.05..=0.4`.
    pub spacing: f32,
    /// `#rrggbb`.
    pub color: String,
    /// Strength of the drop shadow, `0.0..=1.0`.
    pub shadow: f32,
    /// Opacity of a dark rounded panel behind the clock, `0.0..=0.9`.
    pub backdrop: f32,
    pub hours: ClockHours,
    pub seconds: bool,
    /// Show the date next to the time.
    pub date: bool,
    pub date_format: ClockDate,
    /// A Windows date picture such as `dddd, d MMMM yyyy`, for [`ClockDate::Custom`].
    pub date_pattern: String,
    /// Size of the date relative to its regular size, `0.5..=3.0`.
    pub date_size: f32,
    /// `#rrggbb`; empty for the colour of the time.
    pub date_color: String,
    pub date_above: bool,
    pub date_uppercase: bool,
    /// `0.2..=1.0`.
    pub opacity: f32,
    pub monitors: ClockMonitors,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            enabled: false,
            position: ClockPosition::default(),
            offset_x: 0.0,
            offset_y: 0.0,
            style: ClockStyle::default(),
            font: String::new(),
            weight: 0,
            italic: false,
            size: 1.0,
            spacing: 0.0,
            color: "#ffffff".into(),
            shadow: 0.5,
            backdrop: 0.0,
            hours: ClockHours::default(),
            seconds: false,
            date: true,
            date_format: ClockDate::default(),
            date_pattern: String::new(),
            date_size: 1.0,
            date_color: String::new(),
            date_above: false,
            date_uppercase: false,
            opacity: 1.0,
            monitors: ClockMonitors::default(),
        }
    }
}

fn clock_size<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Size {
        Scale(f32),
        Name(String),
    }
    Ok(match Size::deserialize(deserializer)? {
        Size::Scale(scale) => scale,
        Size::Name(name) => match name.as_str() {
            "small" => 0.7,
            "large" => 1.45,
            _ => 1.0,
        },
    })
}

/// Parses `#rrggbb` (or `#rgb`) into red, green and blue.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&hex[range], 16).ok();
    match hex.len() {
        6 => Some([channel(0..2)?, channel(2..4)?, channel(4..6)?]),
        3 => {
            let wide = |i: usize| channel(i..i + 1).map(|v| v * 17);
            Some([wide(0)?, wide(1)?, wide(2)?])
        }
        _ => None,
    }
}

impl Clock {
    /// Brings values a client may have sent out of range back into it.
    pub fn sanitized(mut self) -> Self {
        let within = |value: f32, min: f32, max: f32, fallback: f32| {
            if value.is_finite() { value.clamp(min, max) } else { fallback }
        };
        self.opacity = within(self.opacity, 0.2, 1.0, 1.0);
        self.size = within(self.size, 0.3, 3.0, 1.0);
        self.spacing = within(self.spacing, -0.05, 0.4, 0.0);
        self.shadow = within(self.shadow, 0.0, 1.0, 0.5);
        self.backdrop = within(self.backdrop, 0.0, 0.9, 0.0);
        self.date_size = within(self.date_size, 0.5, 3.0, 1.0);
        self.offset_x = within(self.offset_x, -50.0, 50.0, 0.0);
        self.offset_y = within(self.offset_y, -50.0, 50.0, 0.0);
        if self.weight != 0 {
            self.weight = self.weight.clamp(100, 900);
        }
        if parse_color(&self.color).is_none() {
            self.color = "#ffffff".into();
        }
        if parse_color(&self.date_color).is_none() {
            self.date_color.clear();
        }
        self.font = self.font.trim().chars().filter(|c| !c.is_control()).take(64).collect();
        self.date_pattern =
            self.date_pattern.chars().filter(|c| !c.is_control()).take(80).collect();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MonitorConfig {
    /// Id of the assigned wallpaper, if any.
    pub wallpaper: Option<String>,
    pub fit: FitMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub playback: Playback,
    pub clock: Clock,
    /// Changing the wallpaper on a timer or by time of day.
    pub rotation: Rotation,
    /// Per-monitor settings keyed by stable monitor id. The key `"*"` is the default for
    /// monitors without their own entry.
    pub monitors: BTreeMap<String, MonitorConfig>,
    /// What the user chose for the properties of each wallpaper, keyed by wallpaper id and
    /// then by property name. A wallpaper has one set of values, whichever monitor shows it.
    pub properties: BTreeMap<String, BTreeMap<String, toml::Value>>,
}

/// Key in [`Config::monitors`] that applies to every monitor without its own entry.
pub const ALL_MONITORS: &str = "*";

impl Config {
    /// Loads the config, falling back to defaults when the file does not exist.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(toml::from_str::<Self>(&text)?.sanitized()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err.into()),
        }
    }

    /// Loads the config or, when the file cannot be read as one, starts over with the
    /// defaults. The unusable file is kept next to it as `config.invalid.toml`, because the
    /// next save replaces it.
    pub fn load_or_default(path: &Path) -> Self {
        Self::load(path).unwrap_or_else(|err| {
            let copy = path.with_extension("invalid.toml");
            match std::fs::copy(path, &copy) {
                Ok(_) => tracing::error!(
                    "config is invalid, using defaults; the file is kept as {}: {err:#}",
                    copy.display()
                ),
                Err(copy_err) => tracing::error!(
                    "config is invalid, using defaults: {err:#} (and it cannot be kept: {copy_err})"
                ),
            }
            Self::default()
        })
    }

    /// Brings every value back into the range the engine can work with.
    pub fn sanitized(mut self) -> Self {
        self.playback = self.playback.sanitized();
        self.clock = self.clock.sanitized();
        self.rotation = self.rotation.sanitized();
        self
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

    /// Stores the value a user chose for a property of a wallpaper, or forgets it when
    /// `value` is `None` so the property is back at its default. Fails when the wallpaper has
    /// no such property or the value does not fit its declaration.
    pub fn set_property(
        &mut self,
        manifest: &Manifest,
        name: &str,
        value: Option<&toml::Value>,
    ) -> anyhow::Result<()> {
        let id = manifest.id.as_str();
        let Some(property) = manifest.properties.get(name) else {
            anyhow::bail!("wallpaper `{id}` has no property `{name}`");
        };
        match value {
            Some(value) => {
                let Some(value) = property.accept(value) else {
                    anyhow::bail!("`{value}` is not a valid value for `{name}`");
                };
                self.properties.entry(id.to_owned()).or_default().insert(name.to_owned(), value);
            }
            None => {
                if let Some(values) = self.properties.get_mut(id) {
                    values.remove(name);
                    if values.is_empty() {
                        self.properties.remove(id);
                    }
                }
            }
        }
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
    fn clock_uses_readable_names() {
        let config: Config =
            toml::from_str("[clock]\nenabled = true\nposition = \"bottom-right\"\nhours = \"12\"")
                .unwrap();
        assert!(config.clock.enabled);
        assert_eq!(config.clock.position, ClockPosition::BottomRight);
        assert_eq!(config.clock.hours, ClockHours::H12);
        assert!(config.clock.date);
        assert_eq!(Clock { opacity: 7.0, ..Default::default() }.sanitized().opacity, 1.0);
    }

    #[test]
    fn clock_reads_old_sizes_and_repairs_bad_values() {
        let config: Config = toml::from_str("[clock]\nsize = \"large\"").unwrap();
        assert_eq!(config.clock.size, 1.45);
        let config: Config = toml::from_str("[clock]\nsize = 2.0\nfont = \"Bahnschrift\"").unwrap();
        assert_eq!((config.clock.size, config.clock.font.as_str()), (2.0, "Bahnschrift"));

        let clock = Clock {
            size: f32::NAN,
            weight: 5000,
            color: "red".into(),
            date_color: "#12".into(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!((clock.size, clock.weight), (1.0, 900));
        assert_eq!((clock.color.as_str(), clock.date_color.as_str()), ("#ffffff", ""));
        assert_eq!(parse_color("#1e90ff"), Some([0x1e, 0x90, 0xff]));
        assert_eq!(parse_color("#fff"), Some([255, 255, 255]));
        assert_eq!(parse_color("#żółć"), None);
        assert_eq!(parse_color("#+1+2+3"), None);
    }

    #[test]
    fn playback_is_brought_back_into_range() {
        let text = "[playback]\nvolume = nan\nthrottled_fps = 0\nfps_limit = 4000000000\n\
                    pause_for_apps = [\" game.exe \", \"\"]";
        let playback = toml::from_str::<Config>(text).unwrap().sanitized().playback;
        assert_eq!((playback.volume, playback.throttled_fps, playback.fps_limit), (0.0, 1, 1000));
        assert_eq!(playback.pause_for_apps, ["game.exe"]);
        assert_eq!(Config::default().sanitized(), Config::default());
    }

    #[test]
    fn a_broken_file_is_kept_when_starting_over() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "[general\nlanguage = ").unwrap();

        let config = Config::load_or_default(&path);
        assert_eq!(config, Config::default());
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);
        let kept = std::fs::read_to_string(tmp.path().join("config.invalid.toml")).unwrap();
        assert_eq!(kept, "[general\nlanguage = ");
    }

    #[test]
    fn properties_are_kept_per_wallpaper() {
        let text = r##"
[monitors."*"]
wallpaper = "piko.rain"
properties = {}

[properties."piko.rain"]
speed = 1.5
tint = "#88aaff"
"##;
        let config: Config = toml::from_str(text).unwrap();
        // The per-monitor table of 0.1 is ignored.
        assert_eq!(config.monitor("any").wallpaper.as_deref(), Some("piko.rain"));
        assert_eq!(config.properties["piko.rain"]["speed"], toml::Value::Float(1.5));
        let saved = toml::to_string_pretty(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&saved).unwrap(), config);
    }

    #[test]
    fn set_property_checks_the_value() {
        let manifest: Manifest = toml::from_str(
            r#"
spec = 1
id = "test.rain"
name = "Rain"
type = "shader"
entry = "main.wgsl"

[properties.speed]
type = "slider"
label = "Speed"
min = 0.0
max = 2.0
default = 1.0
"#,
        )
        .unwrap();
        let mut config = Config::default();

        config.set_property(&manifest, "speed", Some(&toml::Value::Integer(2))).unwrap();
        assert_eq!(config.properties["test.rain"]["speed"].as_float(), Some(2.0));
        assert!(config.set_property(&manifest, "speed", Some(&"fast".into())).is_err());
        assert!(config.set_property(&manifest, "colour", Some(&toml::Value::Float(1.0))).is_err());
        assert_eq!(config.properties["test.rain"].len(), 1);

        // Forgetting the last value leaves no empty table behind.
        config.set_property(&manifest, "speed", None).unwrap();
        assert!(config.properties.is_empty());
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
