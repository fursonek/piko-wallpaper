//! Stateful wrapper around [`evaluate`] with hysteresis.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use piko_core::config::Playback;

use crate::evaluate::{Decision, Reason, evaluate};
use crate::snapshot::SystemSnapshot;

/// Default time a less restrictive result must stay stable before it applies.
pub const DEFAULT_DELAY: Duration = Duration::from_millis(750);

/// Result of [`RuleEngine::update`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Update {
    /// Applied decision of every monitor passed to `update`.
    pub decisions: BTreeMap<String, Decision>,
    /// Monitors whose applied decision changed in this update (including new monitors), in
    /// id order.
    pub changed: Vec<String>,
}

#[derive(Debug, Clone)]
struct Track {
    /// The decision currently in effect.
    current: Decision,
    /// A less restrictive result waiting to become stable.
    pending: Option<Pending>,
}

#[derive(Debug, Clone)]
struct Pending {
    decision: Decision,
    since: Instant,
}

/// Per-monitor decisions with hysteresis, so wallpapers do not flap.
///
/// - A **more restrictive** result (higher [`Action`](crate::Action)) applies immediately, and
///   so does a different result with the same action (new reason or frame cap).
/// - A **less restrictive** result applies only once it has been the result, with the same
///   action, for [`delay`](Self::delay). If the result returns to the current decision or
///   switches to another action in the meantime, the wait starts over.
/// - Exceptions that apply immediately because they are deliberate, not flapping: leaving a
///   [`Reason::UserPaused`] pause, and the first update after [`set_playback`](Self::set_playback).
///
/// Time is injected into [`update`](Self::update), so the engine is deterministic and does not
/// schedule anything itself; use [`next_deadline`](Self::next_deadline) to poll again early.
#[derive(Debug, Clone)]
pub struct RuleEngine {
    playback: Playback,
    delay: Duration,
    monitors: BTreeMap<String, Track>,
    apply_immediately: bool,
}

impl RuleEngine {
    /// Engine with the [`DEFAULT_DELAY`].
    pub fn new(playback: Playback) -> Self {
        Self::with_delay(playback, DEFAULT_DELAY)
    }

    pub fn with_delay(playback: Playback, delay: Duration) -> Self {
        Self { playback, delay, monitors: BTreeMap::new(), apply_immediately: false }
    }

    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    /// Replaces the config. The next [`update`](Self::update) applies every result immediately,
    /// since a config change is deliberate.
    pub fn set_playback(&mut self, playback: Playback) {
        self.playback = playback;
        self.apply_immediately = true;
    }

    pub fn delay(&self) -> Duration {
        self.delay
    }

    pub fn set_delay(&mut self, delay: Duration) {
        self.delay = delay;
    }

    /// Decision currently in effect for `monitor_id`, if it was part of the last update.
    pub fn decision(&self, monitor_id: &str) -> Option<&Decision> {
        self.monitors.get(monitor_id).map(|track| &track.current)
    }

    /// Earliest instant at which a pending, less restrictive result would apply if it stays
    /// stable. `None` when nothing is pending.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.monitors
            .values()
            .filter_map(|track| track.pending.as_ref())
            .map(|pending| pending.since + self.delay)
            .min()
    }

    /// Evaluates `snapshot` for every monitor in `monitors` at time `now`.
    ///
    /// Monitors seen for the first time get their result immediately; monitors missing from
    /// `monitors` are forgotten.
    pub fn update<I, S>(&mut self, snapshot: &SystemSnapshot, monitors: I, now: Instant) -> Update
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut seen = BTreeMap::new();
        let mut changed = Vec::new();
        for id in monitors {
            let id = id.as_ref();
            if seen.contains_key(id) {
                continue;
            }
            let target = evaluate(&self.playback, snapshot, id);
            let applied = match self.monitors.get_mut(id) {
                None => {
                    self.monitors.insert(id.to_owned(), Track { current: target, pending: None });
                    true
                }
                Some(track) => step(track, target, now, self.delay, self.apply_immediately),
            };
            if applied {
                changed.push(id.to_owned());
            }
            seen.insert(id.to_owned(), self.monitors[id].current.clone());
        }
        self.monitors.retain(|id, _| seen.contains_key(id));
        self.apply_immediately = false;
        changed.sort();
        Update { decisions: seen, changed }
    }
}

/// Advances one monitor; returns whether its current decision changed.
fn step(track: &mut Track, target: Decision, now: Instant, delay: Duration, force: bool) -> bool {
    if target == track.current {
        track.pending = None;
        return false;
    }
    let immediate = force
        || target.action >= track.current.action
        || track.current.reason == Reason::UserPaused;
    let since = match &track.pending {
        Some(pending) if !immediate && pending.decision.action == target.action => pending.since,
        _ => now,
    };
    if immediate || now.saturating_duration_since(since) >= delay {
        track.current = target;
        track.pending = None;
        true
    } else {
        track.pending = Some(Pending { decision: target, since });
        false
    }
}

#[cfg(test)]
mod tests {
    use piko_core::config::RuleAction;

    use super::*;
    use crate::evaluate::Action;
    use crate::snapshot::MonitorState;

    const M: &str = "m1";

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn covered(on: bool) -> SystemSnapshot {
        let mut snapshot = SystemSnapshot::default();
        snapshot.monitors.insert(M.into(), MonitorState { fullscreen_app: false, covered: on });
        snapshot
    }

    fn action(update: &Update, id: &str) -> Action {
        update.decisions[id].action
    }

    #[test]
    fn first_update_applies_immediately() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        let update = engine.update(&covered(true), [M, "m2"], t0);
        assert_eq!(update.changed, vec![M.to_owned(), "m2".to_owned()]);
        assert_eq!(action(&update, M), Action::Pause);
        assert_eq!(action(&update, "m2"), Action::Run);
        assert_eq!(engine.decision(M).unwrap().reason, Reason::Covered);
    }

    #[test]
    fn unchanged_result_reports_no_change() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(false), [M], t0);
        let update = engine.update(&covered(false), [M], t0 + ms(1000));
        assert!(update.changed.is_empty());
        assert_eq!(action(&update, M), Action::Run);
    }

    #[test]
    fn more_restrictive_applies_immediately() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(false), [M], t0);
        let update = engine.update(&covered(true), [M], t0 + ms(1));
        assert_eq!(update.changed, vec![M.to_owned()]);
        assert_eq!(action(&update, M), Action::Pause);

        // Run -> Throttle is more restrictive too.
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&SystemSnapshot::default(), [M], t0);
        let battery = SystemSnapshot { on_battery: true, ..Default::default() };
        let update = engine.update(&battery, [M], t0 + ms(1));
        assert_eq!(
            update.decisions[M],
            Decision { action: Action::Throttle, fps: 15, reason: Reason::Battery }
        );
    }

    #[test]
    fn less_restrictive_waits_for_the_delay() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(true), [M], t0);

        let t1 = t0 + ms(5000);
        let update = engine.update(&covered(false), [M], t1);
        assert!(update.changed.is_empty());
        assert_eq!(action(&update, M), Action::Pause);
        assert_eq!(engine.next_deadline(), Some(t1 + DEFAULT_DELAY));

        let update = engine.update(&covered(false), [M], t1 + ms(749));
        assert!(update.changed.is_empty());
        assert_eq!(action(&update, M), Action::Pause);

        let update = engine.update(&covered(false), [M], t1 + ms(750));
        assert_eq!(update.changed, vec![M.to_owned()]);
        assert_eq!(
            update.decisions[M],
            Decision { action: Action::Run, fps: 60, reason: Reason::None }
        );
        assert_eq!(engine.next_deadline(), None);
    }

    #[test]
    fn flapping_restarts_the_wait() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(true), [M], t0);
        engine.update(&covered(false), [M], t0 + ms(100));
        // Back to covered before the delay: stays paused, pending dropped.
        let update = engine.update(&covered(true), [M], t0 + ms(400));
        assert!(update.changed.is_empty());
        assert_eq!(engine.next_deadline(), None);
        // Uncovered again: the wait starts over from here.
        engine.update(&covered(false), [M], t0 + ms(500));
        let update = engine.update(&covered(false), [M], t0 + ms(1000));
        assert_eq!(action(&update, M), Action::Pause, "only 500 ms stable");
        let update = engine.update(&covered(false), [M], t0 + ms(1250));
        assert_eq!(action(&update, M), Action::Run);
        assert_eq!(update.changed, vec![M.to_owned()]);
    }

    #[test]
    fn switching_pending_action_restarts_the_wait() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        let mut paused_on_battery = covered(true);
        paused_on_battery.on_battery = true;
        engine.update(&paused_on_battery, [M], t0);

        // Uncovered but on battery: Throttle is pending.
        let mut throttled = covered(false);
        throttled.on_battery = true;
        engine.update(&throttled, [M], t0 + ms(100));
        // Plugged in before Throttle became stable: Run is pending now, from t0 + 500.
        engine.update(&covered(false), [M], t0 + ms(500));
        let update = engine.update(&covered(false), [M], t0 + ms(900));
        assert_eq!(action(&update, M), Action::Pause);
        let update = engine.update(&covered(false), [M], t0 + ms(1250));
        assert_eq!(action(&update, M), Action::Run);
    }

    #[test]
    fn same_pending_action_keeps_the_timer_and_applies_latest_reason() {
        let t0 = Instant::now();
        let pb = Playback { on_battery_saver: RuleAction::Throttle, ..Playback::default() };
        let mut engine = RuleEngine::new(pb);
        engine.update(&covered(true), [M], t0);

        let mut battery = covered(false);
        battery.on_battery = true;
        engine.update(&battery, [M], t0 + ms(100));
        let mut saver = covered(false);
        saver.battery_saver = true;
        engine.update(&saver, [M], t0 + ms(500));
        let update = engine.update(&saver, [M], t0 + ms(850));
        assert_eq!(update.changed, vec![M.to_owned()]);
        assert_eq!(update.decisions[M].action, Action::Throttle);
        assert_eq!(update.decisions[M].reason, Reason::BatterySaver);
    }

    #[test]
    fn same_action_with_new_reason_applies_immediately() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        let mut fullscreen = SystemSnapshot::default();
        fullscreen.monitors.insert(M.into(), MonitorState { fullscreen_app: true, covered: false });
        engine.update(&fullscreen, [M], t0);
        let update = engine.update(&covered(true), [M], t0 + ms(1));
        assert_eq!(update.changed, vec![M.to_owned()]);
        assert_eq!(update.decisions[M].reason, Reason::Covered);
    }

    #[test]
    fn leaving_user_pause_is_immediate() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        let paused = SystemSnapshot { user_paused: true, ..Default::default() };
        engine.update(&paused, [M], t0);
        let update = engine.update(&SystemSnapshot::default(), [M], t0 + ms(1));
        assert_eq!(action(&update, M), Action::Run);
        assert_eq!(update.changed, vec![M.to_owned()]);
    }

    #[test]
    fn leaving_lock_is_delayed() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&SystemSnapshot { session_locked: true, ..Default::default() }, [M], t0);
        let update = engine.update(&SystemSnapshot::default(), [M], t0 + ms(1));
        assert_eq!(action(&update, M), Action::Pause);
    }

    #[test]
    fn config_change_applies_on_next_update_only() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(true), [M], t0);
        engine.set_playback(Playback { on_maximized: RuleAction::Run, ..Playback::default() });
        let update = engine.update(&covered(true), [M], t0 + ms(1));
        assert_eq!(action(&update, M), Action::Run);
        assert_eq!(update.changed, vec![M.to_owned()]);

        // Afterwards hysteresis is back.
        engine.set_playback(Playback::default());
        engine.update(&covered(true), [M], t0 + ms(2));
        engine.set_delay(ms(100));
        let update = engine.update(&covered(false), [M], t0 + ms(3));
        assert_eq!(action(&update, M), Action::Pause);
    }

    #[test]
    fn fps_change_from_config_is_reported() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&SystemSnapshot::default(), [M], t0);
        engine.set_playback(Playback { fps_limit: 144, ..Playback::default() });
        let update = engine.update(&SystemSnapshot::default(), [M], t0 + ms(1));
        assert_eq!(update.decisions[M].fps, 144);
        assert_eq!(update.changed, vec![M.to_owned()]);
    }

    #[test]
    fn zero_delay_applies_everything_immediately() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::with_delay(Playback::default(), Duration::ZERO);
        engine.update(&covered(true), [M], t0);
        let update = engine.update(&covered(false), [M], t0);
        assert_eq!(action(&update, M), Action::Run);
    }

    #[test]
    fn monitors_are_independent() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        let mut both = SystemSnapshot::default();
        both.monitors.insert("a".into(), MonitorState { fullscreen_app: false, covered: true });
        both.monitors.insert("b".into(), MonitorState { fullscreen_app: false, covered: true });
        engine.update(&both, ["a", "b"], t0);

        // "a" uncovered at 100 ms, "b" covered still; then "b" uncovered at 500 ms.
        let mut a_free = both.clone();
        a_free.monitors.get_mut("a").unwrap().covered = false;
        engine.update(&a_free, ["a", "b"], t0 + ms(100));
        let none = SystemSnapshot::default();
        engine.update(&none, ["a", "b"], t0 + ms(500));
        assert_eq!(engine.next_deadline(), Some(t0 + ms(850)));

        let update = engine.update(&none, ["a", "b"], t0 + ms(850));
        assert_eq!(update.changed, vec!["a".to_owned()]);
        assert_eq!(action(&update, "a"), Action::Run);
        assert_eq!(action(&update, "b"), Action::Pause);
        assert_eq!(engine.next_deadline(), Some(t0 + ms(1250)));

        let update = engine.update(&none, ["a", "b"], t0 + ms(1250));
        assert_eq!(update.changed, vec!["b".to_owned()]);
    }

    #[test]
    fn monitors_come_and_go() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(true), [M, "m2"], t0);
        let update = engine.update(&covered(true), [M], t0 + ms(1));
        assert!(update.changed.is_empty());
        assert_eq!(update.decisions.len(), 1);
        assert!(engine.decision("m2").is_none());

        // A returning monitor counts as new and gets its result at once.
        let update = engine.update(&covered(true), ["m2".to_owned(), M.to_owned()], t0 + ms(2));
        assert_eq!(update.changed, vec!["m2".to_owned()]);
    }

    #[test]
    fn duplicate_monitor_ids_are_evaluated_once() {
        let t0 = Instant::now();
        let mut engine = RuleEngine::new(Playback::default());
        let update = engine.update(&covered(true), [M, M], t0);
        assert_eq!(update.changed, vec![M.to_owned()]);
        assert_eq!(update.decisions.len(), 1);
    }

    #[test]
    fn time_going_backwards_does_not_panic_or_apply() {
        let t0 = Instant::now() + ms(10_000);
        let mut engine = RuleEngine::new(Playback::default());
        engine.update(&covered(true), [M], t0);
        engine.update(&covered(false), [M], t0);
        let update = engine.update(&covered(false), [M], t0 - ms(5000));
        assert_eq!(action(&update, M), Action::Pause);
    }
}
