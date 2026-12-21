//! The engine: one thread that owns every wallpaper window, renders them and answers IPC.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
use piko_audio::AudioCapture;
use piko_core::config::ALL_MONITORS;
use piko_core::{
    Config, FitMode, Library, Permission, RotationMode, WallpaperEntry, WallpaperKind, paths,
};
use piko_ipc::{MonitorStatus, PROTOCOL_VERSION, PlaybackState, Request, Response, Status};
use piko_platform::{MonitorInfo, Picture, PlatformError, Pump, WallpaperWindow};
use piko_render::{AudioFrame, FrameInput, Gpu, PointerHistory, RenderOutcome, WallpaperSurface};
use piko_rules::geometry::Rect;
use piko_rules::probe::{MonitorArea, ProbeOptions, Prober};
use piko_rules::{Action, Reason, RuleEngine};
use piko_video::{VideoError, VideoOptions, VideoPlayer};
use piko_web::{WebOptions, WebWallpaper};

use crate::Command;
use crate::clock::ClockOverlay;
use crate::tray::{Tray, TrayAction};

/// How often system state (monitors, shell, playback rules) is re-evaluated.
const TICK: Duration = Duration::from_secs(1);
/// Static content is drawn a couple of times after loading to fill every swap chain buffer.
const STATIC_FRAMES: u8 = 2;
/// How often a web wallpaper is told what the sound output is doing.
const WEB_AUDIO_INTERVAL: Duration = Duration::from_millis(33);
/// How long a video or shader stays paused before it is put to rest: a still of its last
/// frame takes its place and its decoder, swap chain and GPU memory are given back. Shorter
/// pauses, such as switching between windows, keep it ready to go on at once.
const REST_AFTER: Duration = Duration::from_secs(10);
/// How long to wait before a wallpaper that stopped or could not be shown is tried again. After
/// the last of these it stays off until the user does something. They are spread out because a
/// shader that hangs the GPU does so on every try, and Windows gives up on a driver that hangs
/// five times in a minute.
const RETRY_AFTER: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(20),
    Duration::from_secs(60),
];
/// A wallpaper that ran this long works: what went wrong before no longer counts against it.
const STEADY_AFTER: Duration = Duration::from_secs(60);
/// Seconds of playback after which a shader starts over from zero. It gets the time as a 32-bit
/// float, whose steps grow to 8 ms within a day and get in the way of smooth motion after that.
const RESTART_AFTER: f64 = 24.0 * 3600.0;
/// The same when it is put to rest where nobody sees it, so most never get to the former.
const RESTART_HIDDEN_AFTER: f64 = 3600.0;

enum Content {
    /// Shader, drawn by us through wgpu.
    Render(WallpaperSurface),
    /// Image, laid out once and left to the compositor; only kept alive.
    Picture { _picture: Picture },
    /// Video, decoded and presented by its own thread; we only tell it to play or pause.
    Video { player: VideoPlayer, playing: bool, fps_limit: u32 },
    /// A page in a webview, which draws itself; we tell it to pause and what it may hear.
    Web { view: WebWallpaper, playing: bool, resting: bool, audio_due: Instant },
    /// A video or shader that was paused for a while and gave back what it held; the window
    /// shows a still of its last frame. A video goes on from `position`.
    Resting { position: Duration },
}

/// The values of a wallpaper's properties as a web page gets them: an object of name to
/// number, boolean or string.
fn web_properties(
    entry: &WallpaperEntry,
    stored: Option<&std::collections::BTreeMap<String, toml::Value>>,
) -> serde_json::Value {
    let values = entry.manifest.properties.iter().map(|(name, property)| {
        let value = property.current(stored.and_then(|values| values.get(name)));
        (name.clone(), serde_json::to_value(value).unwrap_or(serde_json::Value::Null))
    });
    serde_json::Value::Object(values.collect())
}

/// A wallpaper running on one monitor.
struct Active {
    wallpaper: String,
    fit: FitMode,
    /// Declared before the window so it is dropped first: it presents into the window.
    content: Content,
    /// The last frame, shown over the content while it rests and until it has drawn again.
    still: Option<Picture>,
    _window: Arc<WallpaperWindow>,
    /// When it was put on screen.
    since: Instant,
    /// Seconds of playback; stands still while paused. Not `f32`: adding a frame at a time to
    /// one comes to a halt after a day and a half at 240 Hz.
    time: f64,
    /// Clicks and cursor movement, for shaders that react to them.
    pointer: PointerHistory,
    /// The wallpaper asked for the `audio` permission and is handed the spectrum.
    hears: bool,
    last_frame: Option<Instant>,
    /// What the last frame was drawn with, so a still of it can be taken.
    last_input: FrameInput,
    next_due: Instant,
    static_frames_left: u8,
    /// Since when the wallpaper has been paused.
    paused_since: Option<Instant>,
}

struct Slot {
    monitor: MonitorInfo,
    active: Option<Active>,
    state: PlaybackState,
    /// Frame cap decided by the playback rules; `0` means the monitor's refresh rate.
    fps_cap: u32,
    /// Nobody can see the wallpaper: it is covered, or the displays are locked or off.
    hidden: bool,
    /// What went wrong with the wallpaper this monitor was last given.
    failure: Option<Failure>,
}

impl Active {
    /// Puts the clock of a shader back to zero.
    fn restart(&mut self) {
        self.time = 0.0;
        // Clicks and cursor positions are stamped with the old clock.
        self.pointer = PointerHistory::default();
        self.last_input = FrameInput::default();
    }
}

/// A wallpaper that stopped or could not be shown.
struct Failure {
    wallpaper: String,
    fit: FitMode,
    error: String,
    /// How many times in a row.
    count: usize,
    /// When to try again, if at all.
    retry_at: Option<Instant>,
}

impl Slot {
    fn new(monitor: MonitorInfo) -> Self {
        Self {
            monitor,
            active: None,
            state: PlaybackState::Idle,
            fps_cap: 0,
            hidden: false,
            failure: None,
        }
    }

    /// Notes that `wallpaper` stopped or could not be shown, and plans the next try unless
    /// there is no point in one.
    fn failed(
        &mut self,
        wallpaper: &str,
        fit: FitMode,
        error: &anyhow::Error,
        retry: bool,
        now: Instant,
    ) {
        let before = self
            .failure
            .take()
            .filter(|f| f.wallpaper == wallpaper && f.fit == fit)
            .map_or(0, |f| f.count);
        // Without the shell there is nothing to draw on. That says nothing about the wallpaper,
        // and finding out whether Explorer is back costs nothing.
        let shell_gone = matches!(error.downcast_ref(), Some(PlatformError::ShellNotFound));
        let (count, wait) = match shell_gone {
            true => (before, Some(TICK)),
            false => (before + 1, RETRY_AFTER.get(before).copied().filter(|_| retry)),
        };
        let error = format!("{error:#}");
        match wait {
            Some(_) if shell_gone => tracing::debug!("{}: {error}", self.monitor.id),
            Some(wait) => tracing::error!(
                "{}: cannot show `{wallpaper}`, trying again in {} s: {error}",
                self.monitor.id,
                wait.as_secs()
            ),
            None => tracing::error!(
                "{}: cannot show `{wallpaper}`, giving up: {error}",
                self.monitor.id
            ),
        }
        self.failure = Some(Failure {
            wallpaper: wallpaper.to_owned(),
            fit,
            error,
            count,
            retry_at: wait.map(|wait| now + wait),
        });
    }

    /// `true` while `wallpaper` failed here and it is not time to try it again.
    fn is_waiting(&self, wallpaper: &str, fit: FitMode, now: Instant) -> bool {
        self.failure.as_ref().is_some_and(|f| {
            f.wallpaper == wallpaper && f.fit == fit && f.retry_at.is_none_or(|at| now < at)
        })
    }
}

pub struct Engine {
    config: Config,
    library: Library,
    gpu: Option<Arc<Gpu>>,
    /// `true` once a real graphics card was used, as opposed to Windows' software renderer.
    has_card: bool,
    slots: Vec<Slot>,
    user_paused: bool,
    quit: bool,
    stats: FrameStats,
    rules: RuleEngine,
    prober: Prober,
    tray: Option<Tray>,
    /// Shader wallpapers whose thumbnail could not be rendered; not retried.
    preview_failures: HashSet<String>,
    clock: ClockOverlay,
    /// When the clock next changes; `None` while it is switched off.
    clock_due: Option<Instant>,
    /// When the playlist moves on; `None` until the playlist is running.
    rotation_due: Option<Instant>,
    /// The schedule entry (time and wallpaper) that was last put on the desktop, so a
    /// wallpaper the user picks by hand stays until the next entry begins.
    schedule_applied: Option<(String, String)>,
    /// Listens to the audio output; only while a wallpaper on screen wants to hear it.
    audio: Option<AudioCapture>,
}

/// Frame counters since the last tick, for debug logging.
#[derive(Default)]
struct FrameStats {
    frames: u32,
    render_time: Duration,
}

impl Engine {
    pub fn new() -> anyhow::Result<Self> {
        let data_dir = paths::data_dir();
        std::fs::create_dir_all(&data_dir)
            .with_context(|| format!("cannot create {}", data_dir.display()))?;
        let library = Library::new(paths::wallpapers_dir());
        crate::bundled::install_new(&data_dir, library.root());

        let config = Config::load_or_default(&paths::config_file());

        let mut engine = Self {
            library,
            gpu: None,
            has_card: false,
            slots: Vec::new(),
            user_paused: false,
            quit: false,
            stats: FrameStats::default(),
            rules: RuleEngine::new(config.playback.clone()),
            prober: Prober::new(ProbeOptions::for_playback(&config.playback)),
            config,
            tray: None,
            preview_failures: HashSet::new(),
            clock: ClockOverlay::default(),
            clock_due: None,
            rotation_due: None,
            schedule_applied: None,
            audio: None,
        };
        engine.rebuild_slots();
        Ok(engine)
    }

    pub fn run(mut self, inbox: Receiver<Command>) -> anyhow::Result<()> {
        tracing::info!("engine running, {} monitor(s)", self.slots.len());
        self.tray = Tray::new(&self.config.general.language)
            .inspect_err(|err| tracing::warn!("no tray icon: {err:#}"))
            .ok();
        crate::autostart::apply(self.config.general.autostart);
        let mut next_tick = Instant::now() + TICK;
        loop {
            if piko_platform::pump_messages() == Pump::Quit {
                break;
            }
            while let Ok(command) = inbox.try_recv() {
                let response = self.handle(command.request);
                let _ = command.reply.send(response);
            }
            for action in self.tray.as_ref().map(Tray::poll).unwrap_or_default() {
                match action {
                    TrayAction::Quit => self.quit = true,
                    TrayAction::TogglePause => self.set_paused(!self.user_paused),
                    TrayAction::OpenApp => open_app(),
                    TrayAction::NextWallpaper => {
                        if let Err(err) = self.next_wallpaper() {
                            tracing::warn!("cannot switch wallpaper: {err:#}");
                        }
                    }
                }
            }
            if self.quit {
                break;
            }

            let now = Instant::now();
            if now >= next_tick {
                self.tick();
                next_tick = now + TICK;
            }
            if self.clock_due.is_some_and(|due| now >= due) {
                self.update_clock();
            }
            // Whatever comes first: the next tick or the next change of the clock.
            let wake = self.clock_due.map_or(next_tick, |due| due.min(next_tick));

            match self.render_due(Instant::now()) {
                // Animating: sleep precisely until the next frame (std uses a high-resolution
                // timer), bounded so IPC stays responsive.
                Some(due) => {
                    let wait = due.saturating_duration_since(Instant::now());
                    let until_wake = wake.saturating_duration_since(Instant::now());
                    std::thread::sleep(wait.min(Duration::from_millis(20)).min(until_wake));
                }
                // Idle: block until a message, an IPC command (which posts a wake-up) or the
                // next tick. This is where the daemon spends its time when nothing animates.
                None => {
                    piko_platform::wait_for_messages(wake.saturating_duration_since(Instant::now()))
                }
            }
        }
        Ok(())
    }

    // ---- periodic work -------------------------------------------------------------------

    fn tick(&mut self) {
        let monitors = piko_platform::monitors();
        let layout_changed = monitors.len() != self.slots.len()
            || monitors.iter().zip(&self.slots).any(|(m, s)| *m != s.monitor);
        let window_lost =
            self.slots.iter().any(|s| s.active.as_ref().is_some_and(|a| !a._window.is_alive()));
        if layout_changed || window_lost {
            tracing::info!("display layout or shell changed; rebuilding wallpaper windows");
            self.rebuild_slots();
        }
        self.collect_failures();
        let now = Instant::now();
        let due = |slot: &Slot| {
            slot.failure.as_ref().and_then(|f| f.retry_at).is_some_and(|at| now >= at)
        };
        if self.slots.iter().any(due) {
            self.apply_config();
        }
        self.update_states();
        self.rotate();
        // Also notices a taskbar that moved and overlay windows the shell destroyed.
        if self.config.clock.enabled {
            self.update_clock();
        }

        let stats = std::mem::take(&mut self.stats);
        if stats.frames > 0 {
            tracing::debug!(
                "{} frames, {:.2} ms average in render+present",
                stats.frames,
                stats.render_time.as_secs_f64() * 1000.0 / f64::from(stats.frames)
            );
        }
    }

    /// Takes down wallpapers that stopped by themselves. One that cannot be played is taken out
    /// of the config, so the next start does not try it again. One that lost the graphics
    /// device (a driver update, a driver that was reset) only has to be started again.
    fn collect_failures(&mut self) {
        // One time for all of them, so monitors that lost the same device come back together.
        let now = Instant::now();
        let mut unplayable = Vec::new();
        for slot in &mut self.slots {
            let Some(active) = &slot.active else { continue };
            let (error, lasting) = match &active.content {
                Content::Video { player, .. } => match player.take_error() {
                    Some(err) => {
                        let lasting = matches!(
                            err,
                            VideoError::UnsupportedFormat { .. } | VideoError::Decode { .. }
                        );
                        (anyhow::Error::from(err), lasting)
                    }
                    None => continue,
                },
                Content::Render(surface) if surface.is_lost() => {
                    (piko_render::RenderError::DeviceLost.into(), false)
                }
                _ => continue,
            };
            let Some(active) = slot.active.take() else { continue };
            if active.since.elapsed() >= STEADY_AFTER {
                slot.failure = None;
            }
            slot.failed(&active.wallpaper, active.fit, &error, !lasting, now);
            if lasting {
                unplayable.push((slot.monitor.id.clone(), active.wallpaper));
            }
        }
        if unplayable.is_empty() {
            return;
        }
        for (monitor, wallpaper) in unplayable {
            self.unassign(&monitor, &wallpaper);
        }
        if let Err(err) = self.config.save(&paths::config_file()) {
            tracing::warn!("cannot save config: {err:#}");
        }
    }

    /// Probes the system and decides, per monitor, whether its wallpaper runs, throttles or
    /// pauses. Costs nothing while no wallpaper is shown.
    fn update_states(&mut self) {
        if self.slots.iter().all(|s| s.active.is_none()) {
            for slot in &mut self.slots {
                slot.state = PlaybackState::Idle;
            }
            return;
        }

        let now = Instant::now();
        let areas: Vec<MonitorArea> = self
            .slots
            .iter()
            .map(|s| MonitorArea {
                id: s.monitor.id.clone(),
                rect: Rect::new(
                    s.monitor.x,
                    s.monitor.y,
                    s.monitor.x + s.monitor.width as i32,
                    s.monitor.y + s.monitor.height as i32,
                ),
            })
            .collect();
        let mut snapshot = self.prober.snapshot(&areas, now);
        snapshot.user_paused = self.user_paused;
        snapshot.display_off = piko_platform::displays_off();
        let update = self.rules.update(&snapshot, areas.iter().map(|a| a.id.as_str()), now);

        for slot in &mut self.slots {
            let decision = update.decisions.get(&slot.monitor.id);
            let state = match (&slot.active, decision.map(|d| d.action)) {
                (None, _) => PlaybackState::Idle,
                (Some(_), Some(Action::Pause)) => PlaybackState::Paused,
                (Some(_), Some(Action::Throttle)) => PlaybackState::Throttled,
                (Some(_), _) => PlaybackState::Running,
            };
            if state != slot.state
                && let Some(decision) = decision
            {
                tracing::debug!("{}: {state:?} ({:?})", slot.monitor.id, decision.reason);
            }
            slot.state = state;
            slot.fps_cap = decision.map_or(0, |d| d.fps);
            slot.hidden = decision.is_some_and(|d| {
                matches!(
                    d.reason,
                    Reason::Locked | Reason::DisplayOff | Reason::Fullscreen | Reason::Covered
                )
            });
            if let Some(active) = &mut slot.active {
                active.paused_since = match state {
                    PlaybackState::Paused => active.paused_since.or(Some(now)),
                    _ => None,
                };
            }
        }
        self.rest_and_wake(now);
    }

    /// Puts wallpapers that have been paused for a while to rest, and wakes the ones that
    /// play again.
    fn rest_and_wake(&mut self, now: Instant) {
        let mut changed = false;
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            let Some(active) = &mut slot.active else { continue };
            let paused = slot.state == PlaybackState::Paused;
            let rests = active.paused_since.is_some_and(|since| now - since >= REST_AFTER);
            match &mut active.content {
                Content::Resting { .. } if !paused => {
                    self.wake(index);
                    changed = true;
                }
                Content::Video { .. } | Content::Render(_) if rests => {
                    changed |= self.rest(index, now);
                }
                // A page cannot be closed and opened again where it was, so it stays.
                Content::Web { view, resting, .. } if *resting != rests => {
                    view.set_resting(rests);
                    *resting = rests;
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.update_resources();
        }
    }

    /// Replaces a paused video or shader with a still of its last frame. Returns `false` when
    /// that cannot be done now; it is tried again after another while.
    fn rest(&mut self, index: usize, now: Instant) -> bool {
        let slot = &mut self.slots[index];
        let Some(active) = &mut slot.active else { return false };
        if slot.hidden && active.time >= RESTART_HIDDEN_AFTER {
            active.restart();
        }
        let taken = match &active.content {
            Content::Video { player, .. } => player
                .snapshot()
                .map(|pixels| (pixels, player.stats().position))
                .map_err(anyhow::Error::from),
            Content::Render(surface) => surface
                .snapshot(active.last_input)
                .map(|pixels| (pixels, Duration::ZERO))
                .map_err(anyhow::Error::from),
            _ => return false,
        };
        let still = taken
            .and_then(|(pixels, position)| Ok((Picture::new(&active._window, &pixels)?, position)));
        match still {
            Ok((still, position)) => {
                // The still goes on top first, so the content can go without a gap.
                active.still = Some(still);
                active.content = Content::Resting { position };
                tracing::info!("{}: `{}` rests", slot.monitor.id, active.wallpaper);
                true
            }
            Err(err) => {
                tracing::debug!("{}: cannot rest yet: {err:#}", slot.monitor.id);
                active.paused_since = Some(now);
                false
            }
        }
    }

    /// Starts a resting wallpaper again where it stopped. Its still stays on top until the
    /// content has drawn a frame.
    fn wake(&mut self, index: usize) {
        let Some(active) = &self.slots[index].active else { return };
        let Content::Resting { position } = active.content else { return };
        let monitor = self.slots[index].monitor.id.clone();
        let (wallpaper, fit, window) =
            (active.wallpaper.clone(), active.fit, active._window.clone());
        let content = self
            .library
            .get(&wallpaper)
            .with_context(|| format!("`{wallpaper}` is not in the library"))
            .and_then(|entry| self.start_content(&entry, &window, fit, position));
        match content {
            Ok(content) => {
                let active = self.slots[index].active.as_mut().expect("checked above");
                active.content = content;
                active.last_frame = None;
                active.next_due = Instant::now();
                active.static_frames_left = STATIC_FRAMES;
                tracing::info!("{monitor}: `{wallpaper}` wakes");
            }
            Err(err) => {
                self.slots[index].active = None;
                self.slots[index].failed(&wallpaper, fit, &err, true, Instant::now());
            }
        }
    }

    /// Changes the wallpaper when the playlist or the schedule says it is time.
    fn rotate(&mut self) {
        let mode = self.config.rotation.mode;
        if mode != RotationMode::Playlist {
            self.rotation_due = None;
        }
        if mode != RotationMode::Schedule {
            self.schedule_applied = None;
        }
        // Not while everything is paused: loading a wallpaper behind a fullscreen game costs
        // the game frames. The change happens once the desktop is back.
        let watching = self.slots.iter().any(|slot| {
            slot.active.is_none()
                || matches!(slot.state, PlaybackState::Running | PlaybackState::Throttled)
        });
        if !watching || self.slots.is_empty() {
            return;
        }
        match mode {
            RotationMode::Off => {}
            RotationMode::Playlist => {
                let now = Instant::now();
                match self.rotation_due {
                    None => self.rotation_due = Some(now + self.config.rotation.interval()),
                    Some(due) if now >= due => {
                        if let Err(err) = self.next_wallpaper() {
                            tracing::debug!("playlist: {err:#}");
                        }
                    }
                    Some(_) => {}
                }
            }
            RotationMode::Schedule => {
                let minutes = piko_platform::local_minutes();
                let Some(entry) = self.config.rotation.scheduled(minutes).cloned() else { return };
                let key = (entry.at, entry.wallpaper);
                if self.schedule_applied.as_ref() == Some(&key) {
                    return;
                }
                if self.shown().as_deref() != Some(key.1.as_str())
                    && let Err(err) = self.set_wallpaper(&key.1, None)
                {
                    tracing::warn!("schedule: cannot show `{}`: {err:#}", key.1);
                }
                self.schedule_applied = Some(key);
            }
        }
    }

    /// The wallpaper on the first monitor that shows one.
    fn shown(&self) -> Option<String> {
        self.slots.iter().find_map(|slot| slot.active.as_ref().map(|a| a.wallpaper.clone()))
    }

    /// Shows the wallpaper that follows the current one in the playlist, on every monitor.
    fn next_wallpaper(&mut self) -> anyhow::Result<()> {
        self.rotation_due = Some(Instant::now() + self.config.rotation.interval());
        let available: Vec<String> = self
            .library
            .scan()
            .into_iter()
            .filter(|entry| {
                matches!(
                    entry.manifest.kind,
                    WallpaperKind::Shader
                        | WallpaperKind::Image
                        | WallpaperKind::Video
                        | WallpaperKind::Web
                )
            })
            .map(|entry| entry.id().to_owned())
            .collect();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos() as u64);
        // A wallpaper that fails to load is skipped, so one broken file does not stop the
        // playlist.
        let mut current = self.shown();
        for attempt in 0..available.len() as u64 {
            let Some(next) = self.config.rotation.next(
                current.as_deref(),
                &available,
                seed.wrapping_add(attempt),
            ) else {
                break;
            };
            match self.set_wallpaper(&next, None) {
                Ok(()) => return Ok(()),
                Err(err) => tracing::warn!("playlist: skipping `{next}`: {err:#}"),
            }
            current = Some(next);
        }
        bail!("there is no other wallpaper to switch to")
    }

    fn rebuild_slots(&mut self) {
        // Drop every window first: after an Explorer restart the old parents are gone.
        self.clock.reset();
        self.slots = piko_platform::monitors().into_iter().map(Slot::new).collect();
        self.apply_config();
    }

    /// Redraws the clock if it changed and schedules its next update.
    fn update_clock(&mut self) {
        let monitors: Vec<MonitorInfo> = self.slots.iter().map(|s| s.monitor.clone()).collect();
        self.clock_due =
            self.clock.update(&self.config.clock, &monitors).map(|wait| Instant::now() + wait);
    }

    /// Makes every monitor show what the config says. A wallpaper that cannot be shown is
    /// tried again later, see [`RETRY_AFTER`].
    fn apply_config(&mut self) {
        let now = Instant::now();
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            let wanted = self.config.monitor(&slot.monitor.id);
            let Some(id) = wanted.wallpaper else {
                slot.active = None;
                slot.failure.iter_mut().for_each(|f| f.retry_at = None);
                continue;
            };
            let current = slot.active.as_ref().map(|a| (a.wallpaper.as_str(), a.fit));
            if current == Some((id.as_str(), wanted.fit)) || slot.is_waiting(&id, wanted.fit, now) {
                continue;
            }
            let result = match self.library.get(&id) {
                Some(entry) => self.load(index, &entry, wanted.fit),
                None => {
                    slot.active = None;
                    Err(anyhow!("`{id}` is not in the library"))
                }
            };
            if let Err(err) = result {
                self.slots[index].failed(&id, wanted.fit, &err, true, now);
            }
        }
        self.update_resources();
        self.update_states();
        // New wallpaper windows are created on top of their siblings; the clock goes above.
        self.update_clock();
        self.clock.raise();
    }

    /// Gives back what no wallpaper on screen uses, and starts what one needs.
    fn update_resources(&mut self) {
        // With no shader left running on any monitor, give the GPU device back: it is the
        // largest thing the daemon holds, and the rest need none of it.
        let rendering = self
            .slots
            .iter()
            .any(|s| matches!(&s.active, Some(a) if matches!(a.content, Content::Render(_))));
        if !rendering {
            self.gpu = None;
        }
        // The same for the audio capture: it runs only while someone awake listens.
        let rests = |content: &Content| {
            matches!(content, Content::Resting { .. } | Content::Web { resting: true, .. })
        };
        let listening = self
            .slots
            .iter()
            .any(|s| s.active.as_ref().is_some_and(|a| a.hears && !rests(&a.content)));
        if !listening {
            self.audio = None;
        } else if self.audio.is_none() {
            self.audio = Some(AudioCapture::start());
        }
    }

    fn gpu(&mut self) -> anyhow::Result<Arc<Gpu>> {
        if let Some(gpu) = self.gpu.take() {
            if !gpu.is_lost() {
                return Ok(self.gpu.insert(gpu).clone());
            }
            // Windows hands out the same broken device again for as long as somebody has it.
            drop(gpu);
            self.collect_failures();
        }
        let gpu = Gpu::new(true)?;
        // While a driver is being replaced only the software renderer is there. It would keep
        // the processor busy long after the graphics card is back.
        if gpu.is_software() && self.has_card {
            bail!("the graphics card is not available");
        }
        self.has_card |= !gpu.is_software();
        Ok(self.gpu.insert(gpu).clone())
    }

    /// Loads a wallpaper onto one monitor. On failure the monitor keeps what it had.
    fn load(&mut self, index: usize, entry: &WallpaperEntry, fit: FitMode) -> anyhow::Result<()> {
        if entry.manifest.kind == WallpaperKind::Scene {
            bail!("scene wallpapers are not supported yet");
        }
        let monitor = self.slots[index].monitor.clone();
        let window = Arc::new(WallpaperWindow::new(&monitor)?);
        let content = self.start_content(entry, &window, fit, Duration::ZERO)?;

        // It counts as a failure again only if it stops soon; see `collect_failures`.
        self.slots[index].failure.iter_mut().for_each(|f| f.retry_at = None);
        // Replacing `active` drops the previous window only now, so there is no gap.
        self.slots[index].active = Some(Active {
            wallpaper: entry.id().to_owned(),
            fit,
            _window: window,
            content,
            still: None,
            since: Instant::now(),
            time: 0.0,
            pointer: PointerHistory::default(),
            hears: matches!(entry.manifest.kind, WallpaperKind::Shader | WallpaperKind::Web)
                && entry.manifest.permissions.contains(&Permission::Audio),
            last_frame: None,
            last_input: FrameInput::default(),
            next_due: Instant::now(),
            static_frames_left: STATIC_FRAMES,
            paused_since: None,
        });
        tracing::info!("{}: showing `{}`", monitor.id, entry.id());
        Ok(())
    }

    /// Starts showing `entry` on `window`. A video starts at `start`, unless it already
    /// plays on another monitor.
    fn start_content(
        &mut self,
        entry: &WallpaperEntry,
        window: &Arc<WallpaperWindow>,
        fit: FitMode,
        start: Duration,
    ) -> anyhow::Result<Content> {
        let path = entry.entry_path();
        let (width, height) = window.size();
        Ok(match entry.manifest.kind {
            WallpaperKind::Scene => bail!("scene wallpapers are not supported yet"),
            WallpaperKind::Video => {
                let options = VideoOptions {
                    looping: true,
                    volume: self.config.playback.volume,
                    fit,
                    fps_limit: self.config.playback.fps_limit,
                    start,
                    ..Default::default()
                };
                let player = VideoPlayer::open(window.raw_handle(), &path, options)?;
                Content::Video { player, playing: true, fps_limit: options.fps_limit }
            }
            WallpaperKind::Web => {
                let options = WebOptions {
                    root: entry.dir.clone(),
                    entry: entry.manifest.entry.clone(),
                    width,
                    height,
                    network: entry.manifest.permissions.contains(&Permission::Network),
                    data_dir: paths::data_dir().join("webview"),
                    properties: web_properties(entry, self.config.properties.get(entry.id())),
                };
                let view = WebWallpaper::open(&**window, options)?;
                Content::Web { view, playing: true, resting: false, audio_due: Instant::now() }
            }
            WallpaperKind::Image => {
                let pixels = piko_render::fit_image(&path, fit, (width, height))?;
                Content::Picture { _picture: Picture::new(window, &pixels)? }
            }
            WallpaperKind::Shader => {
                let gpu = self.gpu()?;
                let mut surface = WallpaperSurface::new(gpu, window.clone(), width, height)?;
                let stored = self.config.properties.get(entry.id());
                let params = piko_render::shader_params(&entry.manifest, stored);
                surface.set_shader_file(&path, &params)?;
                Content::Render(surface)
            }
        })
    }

    // ---- rendering -----------------------------------------------------------------------

    /// Renders every monitor whose next frame is due. Returns when the next frame is due, or
    /// `None` when nothing needs continuous rendering.
    fn render_due(&mut self, now: Instant) -> Option<Instant> {
        let mut cursor = None;
        let audio = self.audio.as_ref().map(|capture| {
            let spectrum = capture.spectrum();
            AudioFrame {
                levels: [spectrum.level, spectrum.bass, spectrum.mid, spectrum.treble],
                bands: spectrum.bands,
            }
        });
        let mut next: Option<Instant> = None;

        for slot in &mut self.slots {
            let Some(active) = &mut slot.active else { continue };
            let playing = matches!(slot.state, PlaybackState::Running | PlaybackState::Throttled);
            if active.time >= RESTART_AFTER {
                active.restart();
            }
            let surface = match &mut active.content {
                Content::Render(surface) => surface,
                // Stay on screen by themselves.
                Content::Picture { .. } | Content::Resting { .. } => continue,
                Content::Video { player, playing: was_playing, fps_limit } => {
                    // The player paces itself; just keep it in step with the playback state.
                    if *was_playing != playing {
                        let result = if playing { player.play() } else { player.pause() };
                        if let Err(err) = result {
                            tracing::warn!("{}: video player: {err}", slot.monitor.id);
                        }
                        *was_playing = playing;
                    }
                    if playing && *fps_limit != slot.fps_cap {
                        player.set_fps_limit(slot.fps_cap);
                        *fps_limit = slot.fps_cap;
                    }
                    // Woken from rest: the still goes once the video is on screen.
                    if active.still.is_some() {
                        if player.stats().frames_presented > 0 {
                            active.still = None;
                        } else {
                            let soon = now + Duration::from_millis(10);
                            next = Some(next.map_or(soon, |n| n.min(soon)));
                        }
                    }
                    continue;
                }
                Content::Web { view, playing: was_playing, audio_due, .. } => {
                    if *was_playing != playing {
                        view.set_playing(playing);
                        *was_playing = playing;
                    }
                    // The page draws by itself; all it needs from us is the sound.
                    if let Some(audio) = audio.filter(|_| active.hears && playing) {
                        if now >= *audio_due {
                            view.set_audio(audio.levels, &audio.bands);
                            *audio_due = now + WEB_AUDIO_INTERVAL;
                        }
                        next = Some(next.map_or(*audio_due, |n| n.min(*audio_due)));
                    }
                    continue;
                }
            };

            let animated = surface.is_animated() && playing;
            if !animated && active.static_frames_left == 0 && surface.is_settled() {
                // Paused or static: keep the last presented frame, forget the frame clock.
                active.last_frame = None;
                continue;
            }

            if now >= active.next_due {
                // Content standing still is drawn again at the same time.
                let delta = active
                    .last_frame
                    .filter(|_| animated)
                    .map_or(0.0, |last| (now - last).as_secs_f32().min(0.25));
                active.time += f64::from(delta);
                let time = active.time as f32;
                active.last_frame = animated.then_some(now);

                let pointer =
                    animated.then(|| *cursor.get_or_insert_with(piko_platform::pointer)).flatten();
                let position =
                    pointer.map(|p| ((p.x - slot.monitor.x) as f32, (p.y - slot.monitor.y) as f32));
                active.pointer.record(time, position, pointer.is_some_and(|p| p.pressed));
                let started = Instant::now();
                active.last_input = FrameInput {
                    time,
                    delta,
                    pointer: active.pointer,
                    audio: audio.filter(|_| active.hears).unwrap_or_default(),
                };
                if surface.render(active.last_input) == RenderOutcome::Presented {
                    // Woken from rest: the shader is on screen again.
                    active.still = None;
                }
                self.stats.frames += 1;
                self.stats.render_time += started.elapsed();
                active.static_frames_left = active.static_frames_left.saturating_sub(1);

                // Frames are paced by our own clock, never by blocking in present: the cap is
                // the configured limit or the monitor's refresh rate, whichever is lower.
                let fps = match slot.fps_cap {
                    0 => slot.monitor.refresh_hz,
                    limit => limit.min(slot.monitor.refresh_hz),
                };
                let interval = Duration::from_secs_f64(1.0 / f64::from(fps.max(1)));
                active.next_due = (active.next_due + interval).max(now);
            }
            if animated || active.static_frames_left > 0 || !surface.is_settled() {
                next = Some(next.map_or(active.next_due, |n| n.min(active.next_due)));
            }
        }
        next
    }

    // ---- IPC -----------------------------------------------------------------------------

    fn handle(&mut self, request: Request) -> Response {
        match self.try_handle(request) {
            Ok(response) => response,
            Err(err) => Response::error(format!("{err:#}")),
        }
    }

    fn try_handle(&mut self, request: Request) -> anyhow::Result<Response> {
        Ok(match request {
            Request::Status => Response::Status(self.status()),
            Request::ListWallpapers => {
                self.ensure_previews();
                Response::Wallpapers(self.library.scan())
            }
            Request::SetWallpaper { wallpaper, monitor } => {
                self.set_wallpaper(&wallpaper, monitor.as_deref())?;
                // A wallpaper picked by hand gets its full turn before the playlist moves on.
                self.rotation_due = None;
                Response::Ok
            }
            Request::ClearWallpaper { monitor } => {
                self.assign(monitor.as_deref(), None)?;
                let cleared =
                    |slot: &&mut Slot| monitor.as_ref().is_none_or(|m| *m == slot.monitor.id);
                self.slots.iter_mut().filter(cleared).for_each(|slot| slot.failure = None);
                self.save_and_apply()?;
                Response::Ok
            }
            Request::Import { path } => {
                let entry = self.library.import(&path)?;
                self.imported(&entry, path.is_dir());
                Response::Wallpaper(Box::new(entry))
            }
            Request::ImportAs { path, meta, preview } => {
                let entry = self.library.import_as(&path, meta, preview.as_deref())?;
                self.imported(&entry, false);
                Response::Wallpaper(Box::new(entry))
            }
            Request::Remove { wallpaper } => {
                self.wallpaper(&wallpaper)?;
                for monitor in self.config.monitors.values_mut() {
                    if monitor.wallpaper.as_deref() == Some(wallpaper.as_str()) {
                        monitor.wallpaper = None;
                    }
                }
                self.config.properties.remove(&wallpaper);
                self.config.rotation.forget(&wallpaper);
                self.save_and_apply()?;
                self.library.remove(&wallpaper)?;
                Response::Ok
            }
            Request::Pause => {
                self.set_paused(true);
                Response::Ok
            }
            Request::Resume => {
                self.set_paused(false);
                Response::Ok
            }
            Request::GetConfig => Response::Config(Box::new(self.config.clone())),
            Request::SetConfig { config } => {
                self.config = config.sanitized();
                self.slots.iter_mut().for_each(|slot| slot.failure = None);
                self.save_and_apply()?;
                Response::Ok
            }
            Request::UpdateSettings { general, playback } => {
                self.config.general = general;
                self.config.playback = playback.sanitized();
                self.save_and_apply()?;
                Response::Ok
            }
            Request::SetFit { fit, monitor } => {
                self.set_fit(monitor.as_deref(), fit)?;
                self.save_and_apply()?;
                Response::Ok
            }
            Request::SetClock { clock } => {
                self.config.clock = clock.sanitized();
                self.save_and_apply()?;
                Response::Ok
            }
            Request::SetProperty { wallpaper, name, value } => {
                let entry = self.wallpaper(&wallpaper)?;
                self.config.set_property(&entry.manifest, &name, value.as_ref())?;
                self.save_properties(&entry)?;
                Response::Ok
            }
            Request::ResetProperties { wallpaper } => {
                let entry = self.wallpaper(&wallpaper)?;
                self.config.properties.remove(entry.id());
                self.save_properties(&entry)?;
                Response::Ok
            }
            Request::SetRotation { rotation } => {
                self.config.rotation = rotation.sanitized();
                self.rotation_due = None;
                self.schedule_applied = None;
                self.save_and_apply()?;
                self.rotate();
                Response::Ok
            }
            Request::NextWallpaper => {
                self.next_wallpaper()?;
                Response::Ok
            }
            Request::Shutdown => {
                self.quit = true;
                Response::Ok
            }
        })
    }

    /// Forgets what went wrong with an older version of a wallpaper that was just imported.
    /// `replaced` says its files may have changed: it is then started again where it is shown.
    fn imported(&mut self, entry: &WallpaperEntry, replaced: bool) {
        self.preview_failures.remove(entry.id());
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            if slot.failure.as_ref().is_some_and(|f| f.wallpaper == entry.id()) {
                slot.failure = None;
            }
            let shown = slot.active.as_ref().filter(|a| a.wallpaper == entry.id()).map(|a| a.fit);
            if let Some(fit) = shown.filter(|_| replaced)
                && let Err(err) = self.load(index, entry, fit)
            {
                tracing::warn!("cannot show the new version of `{}`: {err:#}", entry.id());
            }
        }
        self.apply_config();
    }

    /// Renders a thumbnail for every shader wallpaper that has none and records it in the
    /// manifest. Runs when a client lists the library, so an idle daemon never pays for it.
    fn ensure_previews(&mut self) {
        const PREVIEW_FILE: &str = "preview.png";
        let mut rendered = false;
        for mut entry in self.library.scan() {
            if entry.manifest.kind != WallpaperKind::Shader
                || entry.manifest.preview.is_some()
                || self.preview_failures.contains(entry.id())
            {
                continue;
            }
            rendered = true;
            let result = (|| -> anyhow::Result<()> {
                let gpu = self.gpu()?;
                let source = std::fs::read_to_string(entry.entry_path())?;
                // A few seconds in, so shaders that fade in are past their intro.
                // Thumbnails show the wallpaper as it ships, whatever the user changed.
                let params = piko_render::shader_params(&entry.manifest, None);
                let image =
                    piko_render::render_shader_preview(&gpu, &source, &params, 640, 400, 6.0)?;
                image.save(entry.dir.join(PREVIEW_FILE))?;
                entry.manifest.preview = Some(PREVIEW_FILE.to_owned());
                std::fs::write(
                    entry.dir.join(piko_core::manifest::MANIFEST_FILE),
                    entry.manifest.to_toml(),
                )?;
                Ok(())
            })();
            if let Err(err) = result {
                tracing::warn!("no preview for `{}`: {err:#}", entry.id());
                self.preview_failures.insert(entry.id().to_owned());
            }
        }
        if rendered {
            // The GPU device may have been opened just for this.
            self.update_resources();
        }
    }

    fn wallpaper(&self, id: &str) -> anyhow::Result<WallpaperEntry> {
        self.library.get(id).with_context(|| format!("unknown wallpaper `{id}`"))
    }

    /// Saves changed property values and hands them to the wallpaper where it is shown.
    fn save_properties(&mut self, entry: &WallpaperEntry) -> anyhow::Result<()> {
        self.config.save(&paths::config_file()).context("cannot save config")?;
        if entry.manifest.kind == WallpaperKind::Web {
            let properties = web_properties(entry, self.config.properties.get(entry.id()));
            for slot in &self.slots {
                if let Some(Active { wallpaper, content: Content::Web { view, .. }, .. }) =
                    &slot.active
                    && wallpaper == entry.id()
                {
                    view.set_properties(&properties);
                }
            }
            return Ok(());
        }
        if entry.manifest.kind != WallpaperKind::Shader {
            return Ok(());
        }
        let params =
            piko_render::shader_params(&entry.manifest, self.config.properties.get(entry.id()));
        for index in 0..self.slots.len() {
            let Some(active) = &mut self.slots[index].active else { continue };
            if active.wallpaper != entry.id() {
                continue;
            }
            let updated = match &mut active.content {
                Content::Render(surface) => surface.set_shader_params(&params),
                Content::Picture { .. }
                | Content::Resting { .. }
                | Content::Video { .. }
                | Content::Web { .. } => false,
            };
            if updated {
                // Draw again even while paused, so the change shows.
                active.static_frames_left = STATIC_FRAMES;
                active.next_due = Instant::now();
            } else {
                // Resting, or the manifest on disk declares other properties than the
                // running shader was built with; start it again.
                let fit = active.fit;
                if let Err(err) = self.load(index, entry, fit) {
                    tracing::warn!("cannot reload `{}`: {err:#}", entry.id());
                }
            }
        }
        Ok(())
    }

    fn set_wallpaper(&mut self, wallpaper: &str, monitor: Option<&str>) -> anyhow::Result<()> {
        let entry = self
            .library
            .get(wallpaper)
            .with_context(|| format!("unknown wallpaper `{wallpaper}`"))?;
        let previous = self.config.clone();
        self.assign(monitor, Some(wallpaper))?;

        // Load eagerly so the client gets the real error (bad shader, missing file, ...).
        for index in 0..self.slots.len() {
            let id = self.slots[index].monitor.id.clone();
            if monitor.is_some_and(|m| m != id) {
                continue;
            }
            self.slots[index].failure = None;
            let fit = self.config.monitor(&id).fit;
            if let Err(err) = self.load(index, &entry, fit) {
                self.config = previous;
                self.apply_config();
                return Err(err);
            }
        }
        self.save_and_apply()
    }

    /// Updates the config assignment for one monitor, or for all of them.
    fn assign(&mut self, monitor: Option<&str>, wallpaper: Option<&str>) -> anyhow::Result<()> {
        let wallpaper = wallpaper.map(str::to_owned);
        match monitor {
            Some(id) => {
                if !self.slots.iter().any(|s| s.monitor.id == id) {
                    bail!("unknown monitor `{id}`");
                }
                // Start from the effective settings so a wildcard fit mode is kept.
                let mut settings = self.config.monitor(id);
                settings.wallpaper = wallpaper;
                self.config.monitors.insert(id.to_owned(), settings);
            }
            None => {
                for settings in self.config.monitors.values_mut() {
                    settings.wallpaper = wallpaper.clone();
                }
                self.config.monitors.entry(ALL_MONITORS.to_owned()).or_default().wallpaper =
                    wallpaper;
            }
        }
        Ok(())
    }

    fn set_paused(&mut self, paused: bool) {
        self.user_paused = paused;
        if let Some(tray) = &self.tray {
            tray.set_paused(paused);
        }
        self.update_states();
    }

    /// Removes a wallpaper assignment from one monitor in the config, whether it came from the
    /// monitor's own entry or from the entry shared by all monitors.
    fn unassign(&mut self, monitor: &str, wallpaper: &str) {
        let mut settings = self.config.monitor(monitor);
        if settings.wallpaper.as_deref() == Some(wallpaper) {
            settings.wallpaper = None;
            self.config.monitors.insert(monitor.to_owned(), settings);
        }
        // Once no monitor is left on the shared entry, it would only bring the wallpaper back
        // on the next one that is plugged in.
        let shared_is_used =
            self.slots.iter().any(|s| !self.config.monitors.contains_key(&s.monitor.id));
        if !shared_is_used
            && let Some(shared) = self.config.monitors.get_mut(ALL_MONITORS)
            && shared.wallpaper.as_deref() == Some(wallpaper)
        {
            shared.wallpaper = None;
        }
    }

    /// Updates the fit mode for one monitor, or for all of them.
    fn set_fit(&mut self, monitor: Option<&str>, fit: FitMode) -> anyhow::Result<()> {
        match monitor {
            Some(id) => {
                if !self.slots.iter().any(|s| s.monitor.id == id) {
                    bail!("unknown monitor `{id}`");
                }
                let mut settings = self.config.monitor(id);
                settings.fit = fit;
                self.config.monitors.insert(id.to_owned(), settings);
            }
            None => {
                for settings in self.config.monitors.values_mut() {
                    settings.fit = fit;
                }
                self.config.monitors.entry(ALL_MONITORS.to_owned()).or_default().fit = fit;
            }
        }
        Ok(())
    }

    fn save_and_apply(&mut self) -> anyhow::Result<()> {
        self.config.save(&paths::config_file()).context("cannot save config")?;
        crate::autostart::apply(self.config.general.autostart);
        for slot in &self.slots {
            if let Some(Active { content: Content::Video { player, .. }, .. }) = &slot.active {
                player.set_volume(self.config.playback.volume);
            }
        }
        self.rules.set_playback(self.config.playback.clone());
        self.prober.set_options(ProbeOptions::for_playback(&self.config.playback));
        if let Some(tray) = &self.tray {
            tray.set_language(&self.config.general.language);
        }
        self.apply_config();
        Ok(())
    }

    fn status(&self) -> Status {
        Status {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol: PROTOCOL_VERSION,
            paused: self.user_paused,
            monitors: self
                .slots
                .iter()
                .map(|slot| MonitorStatus {
                    id: slot.monitor.id.clone(),
                    name: slot.monitor.name.clone(),
                    x: slot.monitor.x,
                    y: slot.monitor.y,
                    width: slot.monitor.width,
                    height: slot.monitor.height,
                    refresh_hz: slot.monitor.refresh_hz,
                    scale: slot.monitor.scale,
                    primary: slot.monitor.primary,
                    wallpaper: slot.active.as_ref().map(|a| a.wallpaper.clone()),
                    fit: self.config.monitor(&slot.monitor.id).fit,
                    state: slot.state,
                    error: slot
                        .failure
                        .as_ref()
                        .filter(|_| slot.active.is_none())
                        .map(|f| f.error.clone()),
                })
                .collect(),
        }
    }
}

/// Launches the desktop app, which lives next to the daemon executable.
fn open_app() {
    let app = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?.to_owned();
        ["piko-wallpaper.exe", "piko-wallpaper", "Piko Wallpaper.exe"]
            .iter()
            .map(|name| dir.join(name))
            .find(|path| path.is_file())
    });
    match app {
        Some(path) => {
            if let Err(err) = std::process::Command::new(&path).spawn() {
                tracing::error!("cannot start {}: {err}", path.display());
            }
        }
        None => tracing::warn!("the desktop app was not found next to the daemon"),
    }
}
