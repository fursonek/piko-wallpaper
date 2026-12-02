//! The system state the rules are evaluated against.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Conditions that only concern one monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorState {
    /// Another application is fullscreen on this monitor.
    pub fullscreen_app: bool,
    /// Opaque windows (typically one maximized window) cover the whole work area of this
    /// monitor, so the wallpaper cannot be seen.
    pub covered: bool,
}

/// Everything the rules look at, sampled at one point in time.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemSnapshot {
    /// The user paused playback (tray menu, CLI, hotkey). Always pauses.
    pub user_paused: bool,
    /// The session is locked (or another desktop such as the secure desktop has the input).
    /// Always pauses.
    pub session_locked: bool,
    /// The displays are off. Always pauses.
    pub display_off: bool,
    /// The session is a remote desktop session.
    pub remote_session: bool,
    /// The computer runs on battery power.
    pub on_battery: bool,
    /// Windows battery saver / energy saver is active.
    pub battery_saver: bool,
    /// Running executable file names, lowercase (e.g. `game.exe`). May be limited to the
    /// names the caller cares about.
    pub running_apps: Vec<String>,
    /// Per-monitor conditions keyed by monitor id. A monitor missing here has none.
    pub monitors: BTreeMap<String, MonitorState>,
}

impl SystemSnapshot {
    /// Per-monitor conditions of `monitor_id`, or none if the monitor is unknown.
    pub fn monitor(&self, monitor_id: &str) -> MonitorState {
        self.monitors.get(monitor_id).copied().unwrap_or_default()
    }
}

/// Values that replace probed ones in a snapshot.
///
/// Used by the daemon for state it learns from events rather than polling (`display_off` from
/// `WM_POWERBROADCAST`, `user_paused` from the tray) and for debugging ("pretend we are on
/// battery"). `None` keeps the probed value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Overrides {
    pub user_paused: Option<bool>,
    pub session_locked: Option<bool>,
    pub display_off: Option<bool>,
    pub remote_session: Option<bool>,
    pub on_battery: Option<bool>,
    pub battery_saver: Option<bool>,
}

impl Overrides {
    /// Writes every `Some` field into `snapshot`.
    pub fn apply(&self, snapshot: &mut SystemSnapshot) {
        let fields = [
            (self.user_paused, &mut snapshot.user_paused),
            (self.session_locked, &mut snapshot.session_locked),
            (self.display_off, &mut snapshot.display_off),
            (self.remote_session, &mut snapshot.remote_session),
            (self.on_battery, &mut snapshot.on_battery),
            (self.battery_saver, &mut snapshot.battery_saver),
        ];
        for (value, field) in fields {
            if let Some(value) = value {
                *field = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_monitor_has_no_conditions() {
        let mut snapshot = SystemSnapshot::default();
        snapshot.monitors.insert("a".into(), MonitorState { fullscreen_app: true, covered: true });
        assert_eq!(snapshot.monitor("b"), MonitorState::default());
        assert!(snapshot.monitor("a").fullscreen_app);
    }

    #[test]
    fn overrides_replace_only_set_fields() {
        let mut snapshot =
            SystemSnapshot { on_battery: true, remote_session: true, ..Default::default() };
        Overrides { display_off: Some(true), on_battery: Some(false), ..Default::default() }
            .apply(&mut snapshot);
        assert!(snapshot.display_off);
        assert!(!snapshot.on_battery);
        assert!(snapshot.remote_session);
        assert!(!snapshot.user_paused);
    }

    #[test]
    fn snapshot_serde_roundtrip_and_defaults() {
        let mut snapshot = SystemSnapshot {
            on_battery: true,
            running_apps: vec!["game.exe".into()],
            ..Default::default()
        };
        snapshot
            .monitors
            .insert("m1".into(), MonitorState { fullscreen_app: false, covered: true });
        let json = serde_json::to_string(&snapshot).unwrap();
        assert_eq!(serde_json::from_str::<SystemSnapshot>(&json).unwrap(), snapshot);
        let partial: SystemSnapshot = serde_json::from_str(r#"{"display_off":true}"#).unwrap();
        assert_eq!(partial, SystemSnapshot { display_off: true, ..Default::default() });
    }
}
