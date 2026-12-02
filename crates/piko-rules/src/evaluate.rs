//! The pure rule evaluation: config + snapshot → decision for one monitor.

use piko_core::config::{Playback, RuleAction};
use serde::{Deserialize, Serialize};

use crate::snapshot::SystemSnapshot;

/// What a wallpaper does. Ordered by restrictiveness: `Run < Throttle < Pause`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Render at the normal frame cap.
    #[default]
    Run,
    /// Render at the throttled frame cap.
    Throttle,
    /// Render nothing; the last frame stays on screen.
    Pause,
}

impl From<RuleAction> for Action {
    fn from(action: RuleAction) -> Self {
        match action {
            RuleAction::Run => Self::Run,
            RuleAction::Throttle => Self::Throttle,
            RuleAction::Pause => Self::Pause,
        }
    }
}

/// The rule that produced a [`Decision`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// No rule restricts playback.
    #[default]
    None,
    UserPaused,
    Locked,
    DisplayOff,
    RemoteSession,
    Fullscreen,
    Covered,
    Battery,
    BatterySaver,
    /// An executable from `pause_for_apps` is running (lowercase file name).
    App(String),
}

/// What one monitor's wallpaper should do.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Decision {
    pub action: Action,
    /// Effective frame cap. `0` while running means "monitor refresh rate"; always `0` while
    /// paused; never `0` while throttled.
    pub fps: u32,
    /// The winning rule; [`Reason::None`] when running unrestricted.
    pub reason: Reason,
}

impl Decision {
    /// Builds a decision with the frame cap `playback` implies for `action`.
    pub fn new(playback: &Playback, action: Action, reason: Reason) -> Self {
        Self { action, fps: fps_for(playback, action), reason }
    }
}

/// Frame cap for `action`.
///
/// Throttling never raises the frame rate above `fps_limit` and never yields `0` (which would
/// read as "refresh rate", the opposite of throttling).
fn fps_for(playback: &Playback, action: Action) -> u32 {
    match action {
        Action::Run => playback.fps_limit,
        Action::Throttle => {
            let throttled = playback.throttled_fps.max(1);
            if playback.fps_limit == 0 { throttled } else { throttled.min(playback.fps_limit) }
        }
        Action::Pause => 0,
    }
}

/// Decides what the wallpaper on `monitor_id` should do.
///
/// The most restrictive matching rule wins (`Pause > Throttle > Run`). Among rules with the
/// same action the first one in this order is reported: user pause, locked, display off,
/// remote session, `pause_for_apps`, fullscreen app, covered, battery saver, battery.
///
/// `user_paused`, `session_locked` and `display_off` always pause. Fullscreen/covered only look
/// at `monitor_id`; an unknown monitor id has no per-monitor conditions.
pub fn evaluate(playback: &Playback, snapshot: &SystemSnapshot, monitor_id: &str) -> Decision {
    let mut action = Action::Run;
    let mut reason = Reason::None;
    let mut consider = |rule: Action, why: Reason| {
        // Strictly greater: on a tie the earlier rule keeps the reason.
        if rule > action {
            action = rule;
            reason = why;
        }
    };

    if snapshot.user_paused {
        consider(Action::Pause, Reason::UserPaused);
    }
    if snapshot.session_locked {
        consider(Action::Pause.max(playback.on_locked.into()), Reason::Locked);
    }
    if snapshot.display_off {
        consider(Action::Pause.max(playback.on_locked.into()), Reason::DisplayOff);
    }
    if snapshot.remote_session {
        consider(playback.on_remote_session.into(), Reason::RemoteSession);
    }
    if let Some(app) = matching_app(&playback.pause_for_apps, &snapshot.running_apps) {
        consider(Action::Pause, Reason::App(app));
    }
    let monitor = snapshot.monitor(monitor_id);
    if monitor.fullscreen_app {
        consider(playback.on_fullscreen.into(), Reason::Fullscreen);
    }
    if monitor.covered {
        consider(playback.on_maximized.into(), Reason::Covered);
    }
    if snapshot.battery_saver {
        consider(playback.on_battery_saver.into(), Reason::BatterySaver);
    }
    if snapshot.on_battery {
        consider(playback.on_battery.into(), Reason::Battery);
    }

    Decision::new(playback, action, reason)
}

/// First running app (lowercased) that matches a `pause_for_apps` pattern.
///
/// Patterns are case-insensitive and may be a full path (only the file name counts) or omit
/// the `.exe` extension (`game` matches `game.exe`).
fn matching_app(patterns: &[String], running: &[String]) -> Option<String> {
    if patterns.is_empty() || running.is_empty() {
        return None;
    }
    let running: Vec<String> = running.iter().map(|app| app.to_lowercase()).collect();
    patterns.iter().find_map(|pattern| {
        let pattern = normalize_app_pattern(pattern)?;
        running.iter().find(|app| app_matches(app, &pattern)).cloned()
    })
}

/// Lowercased file name of a `pause_for_apps` entry; `None` if it names nothing.
pub(crate) fn normalize_app_pattern(pattern: &str) -> Option<String> {
    let name = pattern.trim().rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    (!name.is_empty()).then_some(name)
}

/// `app` (lowercase exe name) matches a normalized pattern, with or without `.exe`.
pub(crate) fn app_matches(app: &str, pattern: &str) -> bool {
    app == pattern || app.strip_suffix(".exe") == Some(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::MonitorState;

    fn playback() -> Playback {
        Playback::default()
    }

    fn with_monitor(id: &str, state: MonitorState) -> SystemSnapshot {
        let mut snapshot = SystemSnapshot::default();
        snapshot.monitors.insert(id.into(), state);
        snapshot
    }

    fn all_run() -> Playback {
        Playback {
            on_fullscreen: RuleAction::Run,
            on_maximized: RuleAction::Run,
            on_battery: RuleAction::Run,
            on_battery_saver: RuleAction::Run,
            on_locked: RuleAction::Run,
            on_remote_session: RuleAction::Run,
            ..Playback::default()
        }
    }

    #[test]
    fn idle_system_runs_at_fps_limit() {
        let d = evaluate(&playback(), &SystemSnapshot::default(), "m1");
        assert_eq!(d, Decision { action: Action::Run, fps: 60, reason: Reason::None });
    }

    #[test]
    fn fps_limit_zero_means_refresh_rate_and_stays_zero() {
        let pb = Playback { fps_limit: 0, ..playback() };
        assert_eq!(evaluate(&pb, &SystemSnapshot::default(), "m1").fps, 0);
    }

    #[test]
    fn throttle_uses_throttled_fps() {
        let snapshot = SystemSnapshot { on_battery: true, ..Default::default() };
        let d = evaluate(&playback(), &snapshot, "m1");
        assert_eq!(d, Decision { action: Action::Throttle, fps: 15, reason: Reason::Battery });
    }

    #[test]
    fn throttle_never_exceeds_fps_limit_and_is_never_zero() {
        let snapshot = SystemSnapshot { on_battery: true, ..Default::default() };
        let pb = Playback { fps_limit: 10, throttled_fps: 30, ..playback() };
        assert_eq!(evaluate(&pb, &snapshot, "m1").fps, 10);
        let pb = Playback { fps_limit: 0, throttled_fps: 30, ..playback() };
        assert_eq!(evaluate(&pb, &snapshot, "m1").fps, 30);
        let pb = Playback { fps_limit: 60, throttled_fps: 0, ..playback() };
        assert_eq!(evaluate(&pb, &snapshot, "m1").fps, 1);
    }

    #[test]
    fn pause_has_zero_fps() {
        let snapshot = SystemSnapshot { user_paused: true, ..Default::default() };
        let d = evaluate(&playback(), &snapshot, "m1");
        assert_eq!(d, Decision { action: Action::Pause, fps: 0, reason: Reason::UserPaused });
    }

    #[test]
    fn user_pause_locked_and_display_off_always_pause() {
        let pb = all_run();
        for (snapshot, reason) in [
            (SystemSnapshot { user_paused: true, ..Default::default() }, Reason::UserPaused),
            (SystemSnapshot { session_locked: true, ..Default::default() }, Reason::Locked),
            (SystemSnapshot { display_off: true, ..Default::default() }, Reason::DisplayOff),
        ] {
            let d = evaluate(&pb, &snapshot, "m1");
            assert_eq!(d.action, Action::Pause, "{reason:?}");
            assert_eq!(d.reason, reason);
        }
    }

    #[test]
    fn configurable_rules_follow_config() {
        type Case = (fn(&mut Playback, RuleAction), SystemSnapshot, Reason);
        let cases: [Case; 5] = [
            (
                |p, a| p.on_remote_session = a,
                SystemSnapshot { remote_session: true, ..Default::default() },
                Reason::RemoteSession,
            ),
            (
                |p, a| p.on_battery = a,
                SystemSnapshot { on_battery: true, ..Default::default() },
                Reason::Battery,
            ),
            (
                |p, a| p.on_battery_saver = a,
                SystemSnapshot { battery_saver: true, ..Default::default() },
                Reason::BatterySaver,
            ),
            (
                |p, a| p.on_fullscreen = a,
                with_monitor("m1", MonitorState { fullscreen_app: true, covered: false }),
                Reason::Fullscreen,
            ),
            (
                |p, a| p.on_maximized = a,
                with_monitor("m1", MonitorState { fullscreen_app: false, covered: true }),
                Reason::Covered,
            ),
        ];
        for (set, snapshot, reason) in cases {
            for (rule, action) in [
                (RuleAction::Run, Action::Run),
                (RuleAction::Throttle, Action::Throttle),
                (RuleAction::Pause, Action::Pause),
            ] {
                let mut pb = all_run();
                set(&mut pb, rule);
                let d = evaluate(&pb, &snapshot, "m1");
                assert_eq!(d.action, action, "{reason:?} with {rule:?}");
                let expected = if action == Action::Run { Reason::None } else { reason.clone() };
                assert_eq!(d.reason, expected);
                assert_eq!(d.fps, [60, 15, 0][action as usize]);
            }
        }
    }

    #[test]
    fn most_restrictive_rule_wins() {
        // Battery throttles, a covered monitor pauses: pause wins.
        let mut snapshot =
            with_monitor("m1", MonitorState { fullscreen_app: false, covered: true });
        snapshot.on_battery = true;
        let d = evaluate(&playback(), &snapshot, "m1");
        assert_eq!((d.action, d.reason), (Action::Pause, Reason::Covered));

        // Battery throttles even though the covered rule is configured to run.
        let pb = Playback { on_maximized: RuleAction::Run, ..playback() };
        let d = evaluate(&pb, &snapshot, "m1");
        assert_eq!((d.action, d.reason), (Action::Throttle, Reason::Battery));
    }

    #[test]
    fn ties_report_the_highest_priority_reason() {
        let mut snapshot = SystemSnapshot {
            user_paused: true,
            session_locked: true,
            display_off: true,
            remote_session: true,
            on_battery: true,
            battery_saver: true,
            running_apps: vec!["game.exe".into()],
            monitors: Default::default(),
        };
        snapshot.monitors.insert("m1".into(), MonitorState { fullscreen_app: true, covered: true });
        let pb = Playback {
            on_battery: RuleAction::Pause,
            pause_for_apps: vec!["game.exe".into()],
            ..playback()
        };
        let order = [
            Reason::UserPaused,
            Reason::Locked,
            Reason::DisplayOff,
            Reason::RemoteSession,
            Reason::App("game.exe".into()),
            Reason::Fullscreen,
            Reason::Covered,
            Reason::BatterySaver,
            Reason::Battery,
        ];
        for expected in order {
            let d = evaluate(&pb, &snapshot, "m1");
            assert_eq!(d.action, Action::Pause);
            assert_eq!(d.reason, expected);
            // Remove the winning condition and check the next one takes over.
            match expected {
                Reason::UserPaused => snapshot.user_paused = false,
                Reason::Locked => snapshot.session_locked = false,
                Reason::DisplayOff => snapshot.display_off = false,
                Reason::RemoteSession => snapshot.remote_session = false,
                Reason::App(_) => snapshot.running_apps.clear(),
                Reason::Fullscreen => {
                    snapshot.monitors.get_mut("m1").unwrap().fullscreen_app = false
                }
                Reason::Covered => snapshot.monitors.get_mut("m1").unwrap().covered = false,
                Reason::BatterySaver => snapshot.battery_saver = false,
                Reason::Battery => snapshot.on_battery = false,
                Reason::None => unreachable!(),
            }
        }
        assert_eq!(evaluate(&pb, &snapshot, "m1").reason, Reason::None);
    }

    #[test]
    fn per_monitor_conditions_apply_only_to_their_monitor() {
        let mut snapshot =
            with_monitor("left", MonitorState { fullscreen_app: true, covered: false });
        snapshot
            .monitors
            .insert("right".into(), MonitorState { fullscreen_app: false, covered: true });
        let pb = Playback { on_maximized: RuleAction::Throttle, ..playback() };
        assert_eq!(evaluate(&pb, &snapshot, "left").reason, Reason::Fullscreen);
        assert_eq!(evaluate(&pb, &snapshot, "left").action, Action::Pause);
        assert_eq!(evaluate(&pb, &snapshot, "right").action, Action::Throttle);
        assert_eq!(evaluate(&pb, &snapshot, "right").reason, Reason::Covered);
        assert_eq!(evaluate(&pb, &snapshot, "unknown").action, Action::Run);
    }

    #[test]
    fn global_conditions_apply_to_every_monitor() {
        let snapshot =
            SystemSnapshot { remote_session: true, ..with_monitor("a", MonitorState::default()) };
        for id in ["a", "b", ""] {
            assert_eq!(evaluate(&playback(), &snapshot, id).reason, Reason::RemoteSession);
        }
    }

    #[test]
    fn pause_for_apps_matches_case_insensitively() {
        let pb = Playback { pause_for_apps: vec!["Game.EXE".into()], ..all_run() };
        let snapshot = SystemSnapshot {
            running_apps: vec!["explorer.exe".into(), "game.exe".into()],
            ..Default::default()
        };
        let d = evaluate(&pb, &snapshot, "m1");
        assert_eq!(
            d,
            Decision { action: Action::Pause, fps: 0, reason: Reason::App("game.exe".into()) }
        );

        // Running names that were not lowercased by the caller still match.
        let snapshot =
            SystemSnapshot { running_apps: vec!["GAME.exe".into()], ..Default::default() };
        assert_eq!(evaluate(&pb, &snapshot, "m1").reason, Reason::App("game.exe".into()));
    }

    #[test]
    fn pause_for_apps_accepts_paths_and_missing_extension() {
        let snapshot =
            SystemSnapshot { running_apps: vec!["game.exe".into()], ..Default::default() };
        for pattern in [r"C:\Games\Game.exe", "D:/games/game.exe", "game", " GAME "] {
            let pb = Playback { pause_for_apps: vec![pattern.into()], ..playback() };
            assert_eq!(evaluate(&pb, &snapshot, "m1").action, Action::Pause, "{pattern}");
        }
        for pattern in ["gam", "game.ex", "other.exe", "", "C:\\"] {
            let pb = Playback { pause_for_apps: vec![pattern.into()], ..playback() };
            assert_eq!(evaluate(&pb, &snapshot, "m1").action, Action::Run, "{pattern:?}");
        }
    }

    #[test]
    fn pause_for_apps_reports_first_configured_match() {
        let pb = Playback { pause_for_apps: vec!["b.exe".into(), "a.exe".into()], ..playback() };
        let snapshot = SystemSnapshot {
            running_apps: vec!["a.exe".into(), "b.exe".into()],
            ..Default::default()
        };
        assert_eq!(evaluate(&pb, &snapshot, "m1").reason, Reason::App("b.exe".into()));
    }

    #[test]
    fn action_order_is_restrictiveness() {
        assert!(Action::Run < Action::Throttle && Action::Throttle < Action::Pause);
        assert_eq!(Action::from(RuleAction::Throttle), Action::Throttle);
    }

    #[test]
    fn decision_serializes_readably() {
        let d = Decision { action: Action::Pause, fps: 0, reason: Reason::App("game.exe".into()) };
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(json, r#"{"action":"pause","fps":0,"reason":{"app":"game.exe"}}"#);
        assert_eq!(serde_json::from_str::<Decision>(&json).unwrap(), d);
        let d = Decision { action: Action::Run, fps: 60, reason: Reason::None };
        assert_eq!(
            serde_json::to_string(&d).unwrap(),
            r#"{"action":"run","fps":60,"reason":"none"}"#
        );
    }
}
