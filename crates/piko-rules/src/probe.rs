//! Gathers a [`SystemSnapshot`] from Win32 by polling. Cheap enough to call every second.
//!
//! The caller must be per-monitor DPI aware (v2), like the daemon is: window rectangles,
//! DWM frame bounds and monitor rectangles are then all in the same physical pixel space.
//!
//! Not probed, because there is nothing cheap to poll:
//! - `user_paused` is the daemon's own state.
//! - `display_off`: Windows has no clean polling API for the console display state. The daemon
//!   must register for `GUID_CONSOLE_DISPLAY_STATE` (`RegisterPowerSettingNotification`) and
//!   feed the value from `WM_POWERBROADCAST` / `PBT_POWERSETTINGCHANGE`.
//!
//! Both are left `false`; set them on the returned snapshot (or via [`crate::Overrides`]).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL, MONITORINFO, MONITORINFOEXW, MonitorFromRect, MonitorFromWindow,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
    OpenInputDesktop, UOI_NAME,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetLayeredWindowAttributes,
    GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, IsZoomed, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, LWA_COLORKEY,
    SM_REMOTESESSION, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CAPTION, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::core::BOOL;

use crate::evaluate::{app_matches, normalize_app_pattern};
use crate::geometry::{Rect, Region};
use crate::snapshot::{MonitorState, SystemSnapshot};

/// Window class of the daemon's own wallpaper windows.
pub const WALLPAPER_WINDOW_CLASS: &str = "PikoWallpaperWindow";

/// Shell windows that are part of the desktop itself and never hide the wallpaper.
const SHELL_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// Uncovered slivers up to this many pixels wide or tall still count as covered (rounding gaps
/// between snapped windows).
const COVER_TOLERANCE: i32 = 2;

/// A monitor to check, in virtual-screen physical pixels.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MonitorArea {
    /// Monitor id used as the key in [`SystemSnapshot::monitors`].
    pub id: String,
    /// Full monitor rectangle. The work area is looked up from it on every probe.
    pub rect: Rect,
}

/// What to probe and what to ignore.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeOptions {
    /// Window classes (case-insensitive) that never count as fullscreen or covering, in
    /// addition to the shell's. Include [`WALLPAPER_WINDOW_CLASS`] if wallpaper windows can be
    /// top-level windows. Windows of the calling process are always ignored.
    pub ignore_classes: Vec<String>,
    /// Executables to look for, typically `playback.pause_for_apps`. When empty, processes are
    /// not scanned at all and `running_apps` stays empty; otherwise `running_apps` lists only
    /// the running executables that match one of these.
    pub watch_apps: Vec<String>,
}

impl ProbeOptions {
    /// Options for the daemon: ignore wallpaper windows, watch `pause_for_apps`.
    pub fn for_playback(playback: &piko_core::config::Playback) -> Self {
        Self {
            ignore_classes: vec![WALLPAPER_WINDOW_CLASS.to_owned()],
            watch_apps: playback.pause_for_apps.clone(),
        }
    }
}

/// Polls everything that can be polled. See the module docs for what is left `false`.
///
/// With a non-empty `watch_apps` this includes a process scan costing a few milliseconds; use
/// [`Prober`] to rate-limit it.
pub fn snapshot(monitors: &[MonitorArea], options: &ProbeOptions) -> SystemSnapshot {
    let mut snapshot = snapshot_without_apps(monitors, options);
    snapshot.running_apps = running_apps(&options.watch_apps);
    snapshot
}

fn snapshot_without_apps(monitors: &[MonitorArea], options: &ProbeOptions) -> SystemSnapshot {
    let power = power_state();
    SystemSnapshot {
        user_paused: false,
        session_locked: is_session_locked(),
        display_off: false,
        remote_session: is_remote_session(),
        on_battery: power.on_battery,
        battery_saver: power.battery_saver,
        running_apps: Vec::new(),
        monitors: window_states(monitors, options),
    }
}

/// Default for [`Prober::app_scan_interval`].
pub const DEFAULT_APP_SCAN_INTERVAL: Duration = Duration::from_secs(3);

/// [`snapshot`] with a cached process scan.
///
/// Everything except `running_apps` costs well under a millisecond, but a Toolhelp process
/// snapshot costs a few milliseconds with a few hundred processes. `Prober` rescans processes at
/// most every [`app_scan_interval`](Self::app_scan_interval) and reuses the last result in
/// between, so a watched app is noticed within that interval.
#[derive(Debug, Clone)]
pub struct Prober {
    options: ProbeOptions,
    /// Minimum time between process scans.
    pub app_scan_interval: Duration,
    apps: Vec<String>,
    last_scan: Option<Instant>,
}

impl Prober {
    pub fn new(options: ProbeOptions) -> Self {
        Self {
            options,
            app_scan_interval: DEFAULT_APP_SCAN_INTERVAL,
            apps: Vec::new(),
            last_scan: None,
        }
    }

    pub fn options(&self) -> &ProbeOptions {
        &self.options
    }

    /// Replaces the options; the next snapshot rescans processes if `watch_apps` changed.
    pub fn set_options(&mut self, options: ProbeOptions) {
        if options.watch_apps != self.options.watch_apps {
            self.apps.clear();
            self.last_scan = None;
        }
        self.options = options;
    }

    pub fn snapshot(&mut self, monitors: &[MonitorArea], now: Instant) -> SystemSnapshot {
        let mut snapshot = snapshot_without_apps(monitors, &self.options);
        if !self.options.watch_apps.is_empty() {
            let due = self
                .last_scan
                .is_none_or(|last| now.saturating_duration_since(last) >= self.app_scan_interval);
            if due {
                self.apps = running_apps(&self.options.watch_apps);
                self.last_scan = Some(now);
            }
            snapshot.running_apps = self.apps.clone();
        }
        snapshot
    }
}

/// Power source state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PowerState {
    pub on_battery: bool,
    pub battery_saver: bool,
}

/// `GetSystemPowerStatus`: on battery when the AC line is offline (unknown counts as AC);
/// battery/energy saver from `SystemStatusFlag`.
pub fn power_state() -> PowerState {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid out pointer.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return PowerState::default();
    }
    PowerState { on_battery: status.ACLineStatus == 0, battery_saver: status.SystemStatusFlag == 1 }
}

/// `GetSystemMetrics(SM_REMOTESESSION)`.
pub fn is_remote_session() -> bool {
    // SAFETY: plain query.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

/// Whether the user's desktop is not the one receiving input.
///
/// Method: open the input desktop and check that it is `Default`. When the session is locked
/// (or the UAC secure desktop or a secure screen saver is up) the input desktop is `Winlogon` /
/// `Screen-saver`, which a normal user process cannot even open, so the call fails. It also
/// fails when the session is disconnected from the console (fast user switching, closed RDP).
/// In all of these cases nobody can see the wallpaper, so reporting "locked" is right.
///
/// Chosen over `WTSQuerySessionInformation(WTSSessionInfoEx)` because it needs no extra DLL or
/// RPC to the session manager, costs a few microseconds, has no historical flag inversion
/// (Windows 7 reported the lock flag inverted) and also covers the secure desktop and
/// disconnected sessions. No window or message loop is needed, unlike `WTSRegisterSessionNotification`.
pub fn is_session_locked() -> bool {
    // SAFETY: the handle is closed below; the buffer outlives the call.
    unsafe {
        let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS)
        else {
            return true;
        };
        let mut name = [0u16; 64];
        let ok = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast::<c_void>()),
            size_of_val(&name) as u32,
            None,
        )
        .is_ok();
        let _ = CloseDesktop(desktop);
        !ok || !wide_eq_ignore_case(&name, "Default")
    }
}

/// Running executables (lowercase) that match one of `watch` (same matching as
/// `pause_for_apps`). Uses a Toolhelp process snapshot.
pub fn running_apps(watch: &[String]) -> Vec<String> {
    let patterns: Vec<String> = watch.iter().filter_map(|p| normalize_app_pattern(p)).collect();
    if patterns.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    // SAFETY: the snapshot handle is closed by the guard; the entry has dwSize set.
    unsafe {
        let Ok(handle) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let _guard = HandleGuard(handle);
        let mut entry =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(handle, &mut entry).is_ok();
        while more {
            let name = String::from_utf16_lossy(until_nul(&entry.szExeFile)).to_lowercase();
            if patterns.iter().any(|p| app_matches(&name, p)) && !found.contains(&name) {
                found.push(name);
            }
            more = Process32NextW(handle, &mut entry).is_ok();
        }
    }
    found.sort();
    found
}

/// All monitors, with their GDI device name (`\\.\DISPLAY1`) as id.
pub fn monitors() -> Vec<MonitorArea> {
    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        // SAFETY: `data` is the `Vec` passed below, alive for the whole enumeration.
        let list = unsafe { &mut *(data.0 as *mut Vec<MonitorArea>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: cbSize announces the extended struct.
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            list.push(MonitorArea {
                id: String::from_utf16_lossy(until_nul(&info.szDevice)),
                rect: to_rect(info.monitorInfo.rcMonitor),
            });
        }
        BOOL(1)
    }
    let mut list = Vec::new();
    // SAFETY: the callback only touches `list`.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(&mut list as *mut Vec<MonitorArea> as isize),
        );
    }
    list
}

/// Per-monitor `fullscreen_app` / `covered` from the visible top-level windows.
pub fn window_states(
    monitors: &[MonitorArea],
    options: &ProbeOptions,
) -> BTreeMap<String, MonitorState> {
    Scan::run(monitors, options, false).0
}

/// Like [`window_states`], but also explains every visible, non-minimized top-level window.
/// Slower (reads titles); meant for diagnostics.
pub fn window_states_traced(
    monitors: &[MonitorArea],
    options: &ProbeOptions,
) -> (BTreeMap<String, MonitorState>, Vec<WindowTrace>) {
    Scan::run(monitors, options, true)
}

/// Diagnostic record of one window seen by [`window_states_traced`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowTrace {
    pub hwnd: usize,
    pub class: String,
    pub title: String,
    pub pid: u32,
    /// Visible bounds (DWM extended frame bounds, else the window rect).
    pub rect: Rect,
    pub zoomed: bool,
    pub verdict: Verdict,
}

/// How a window was counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Counted as an opaque window: fullscreen on `fullscreen`, occluding part of the work area
    /// of `occludes`.
    Counted { fullscreen: Vec<String>, occludes: Vec<String> },
    /// Not counted, with the reason.
    Ignored(String),
}

struct Monitor<'a> {
    id: &'a str,
    rect: Rect,
    handle: HMONITOR,
    /// Part of the work area not yet hidden by an opaque window.
    uncovered: Region,
    fullscreen: bool,
    maximized: bool,
}

struct Scan<'a> {
    monitors: Vec<Monitor<'a>>,
    ignore: &'a [String],
    own_pid: u32,
    trace: Option<Vec<WindowTrace>>,
}

impl<'a> Scan<'a> {
    fn run(
        areas: &'a [MonitorArea],
        options: &'a ProbeOptions,
        trace: bool,
    ) -> (BTreeMap<String, MonitorState>, Vec<WindowTrace>) {
        let monitors = areas
            .iter()
            .map(|area| {
                let rect = to_win_rect(area.rect);
                // SAFETY: valid pointers; a stale rect simply yields a null monitor.
                let handle = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
                let mut work = area.rect;
                if !handle.is_invalid() {
                    let mut info = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    // SAFETY: cbSize is set.
                    if unsafe { GetMonitorInfoW(handle, &mut info) }.as_bool() {
                        work = to_rect(info.rcWork).intersection(&area.rect);
                    }
                }
                Monitor {
                    id: &area.id,
                    rect: area.rect,
                    handle,
                    uncovered: Region::new(work),
                    fullscreen: false,
                    maximized: false,
                }
            })
            .collect();
        let mut scan = Scan {
            monitors,
            ignore: &options.ignore_classes,
            own_pid: std::process::id(),
            trace: trace.then(Vec::new),
        };
        if !scan.monitors.is_empty() {
            unsafe extern "system" fn callback(hwnd: HWND, data: LPARAM) -> BOOL {
                // SAFETY: `data` is the `Scan` below, alive for the whole enumeration.
                let scan = unsafe { &mut *(data.0 as *mut Scan<'_>) };
                scan.visit(hwnd);
                BOOL(1)
            }
            // SAFETY: EnumWindows is synchronous; `scan` outlives it.
            unsafe {
                let _ = EnumWindows(Some(callback), LPARAM(&mut scan as *mut Scan<'_> as isize));
            }
        }
        let states = scan
            .monitors
            .iter()
            .map(|m| {
                let covered = m.maximized || m.uncovered.is_covered(COVER_TOLERANCE);
                (m.id.to_owned(), MonitorState { fullscreen_app: m.fullscreen, covered })
            })
            .collect();
        (states, scan.trace.unwrap_or_default())
    }

    /// Classifies one top-level window. Cheap checks run first so that most windows cost only
    /// a couple of user32 reads.
    fn visit(&mut self, hwnd: HWND) {
        // SAFETY: all calls are queries on a window handle that may already be gone; they then
        // fail harmlessly.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return;
            }
            let ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
            let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
            let mut win_rect = RECT::default();
            if GetWindowRect(hwnd, &mut win_rect).is_err() {
                return;
            }
            let win_rect = to_rect(win_rect);

            let cheap_reject = if win_rect.is_empty() {
                Some("zero size")
            } else if !self.monitors.iter().any(|m| m.rect.intersects(&win_rect)) {
                Some("off-screen")
            } else if ex.contains(WS_EX_TOOLWINDOW) {
                Some("tool window")
            } else {
                not_opaque(hwnd, ex)
            };
            if let Some(why) = cheap_reject {
                return self.record(hwnd, win_rect, false, Verdict::Ignored(why.into()));
            }

            let class = class_name(hwnd);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let reject = if SHELL_CLASSES.contains(&class.as_str()) {
                Some("shell window".to_owned())
            } else if self.ignore.iter().any(|c| c.eq_ignore_ascii_case(&class)) {
                Some("ignored class".to_owned())
            } else if pid == self.own_pid {
                Some("own process".to_owned())
            } else if is_cloaked(hwnd) {
                Some("cloaked".to_owned())
            } else {
                None
            };
            if let Some(why) = reject {
                return self.record(hwnd, win_rect, false, Verdict::Ignored(why));
            }

            let frame = frame_bounds(hwnd).unwrap_or(win_rect);
            let zoomed = IsZoomed(hwnd).as_bool();
            let home = if zoomed {
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
            } else {
                HMONITOR::default()
            };
            // A maximized window with a caption is "maximized", not fullscreen, even when the
            // taskbar auto-hides and the window fills the whole monitor.
            let can_be_fullscreen = !(zoomed && style.contains(WS_CAPTION));
            let (mut fullscreen, mut occludes) = (Vec::new(), Vec::new());
            for m in &mut self.monitors {
                if !frame.intersects(&m.rect) {
                    continue;
                }
                if can_be_fullscreen && frame.contains(&m.rect) {
                    m.fullscreen = true;
                    fullscreen.push(m.id.to_owned());
                } else {
                    m.uncovered.subtract(frame);
                    m.maximized |= zoomed && m.handle == home;
                    occludes.push(m.id.to_owned());
                }
            }
            if self.trace.is_some() {
                self.push_trace(
                    hwnd,
                    class,
                    pid,
                    frame,
                    zoomed,
                    Verdict::Counted { fullscreen, occludes },
                );
            }
        }
    }

    fn record(&mut self, hwnd: HWND, rect: Rect, zoomed: bool, verdict: Verdict) {
        if self.trace.is_some() {
            let mut pid = 0;
            // SAFETY: query only.
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            self.push_trace(hwnd, class_name(hwnd), pid, rect, zoomed, verdict);
        }
    }

    fn push_trace(
        &mut self,
        hwnd: HWND,
        class: String,
        pid: u32,
        rect: Rect,
        zoomed: bool,
        verdict: Verdict,
    ) {
        let Some(trace) = &mut self.trace else { return };
        let mut buf = [0u16; 128];
        // SAFETY: reads the window's internal text; does not send messages to other processes.
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
        trace.push(WindowTrace {
            hwnd: hwnd.0 as usize,
            class,
            title: String::from_utf16_lossy(&buf[..len.min(buf.len())]),
            pid,
            rect,
            zoomed,
            verdict,
        });
    }
}

/// Why a window cannot hide what is behind it, if so: click-through overlays (GPU/FPS overlays
/// use `WS_EX_LAYERED | WS_EX_TRANSPARENT`), translucent or color-keyed layered windows, and
/// layered windows with per-pixel alpha (`UpdateLayeredWindow`, for which
/// `GetLayeredWindowAttributes` fails).
fn not_opaque(hwnd: HWND, ex: WINDOW_EX_STYLE) -> Option<&'static str> {
    if !ex.contains(WS_EX_LAYERED) {
        return None;
    }
    if ex.contains(WS_EX_TRANSPARENT) {
        return Some("click-through overlay");
    }
    let mut alpha = 255u8;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    // SAFETY: valid out pointers.
    if unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)) }
        .is_err()
    {
        return Some("per-pixel alpha layered window");
    }
    if flags.0 & LWA_COLORKEY.0 != 0 {
        Some("color-keyed layered window")
    } else if flags.0 & LWA_ALPHA.0 != 0 && alpha < 255 {
        Some("translucent layered window")
    } else {
        None
    }
}

/// Cloaked windows are "visible" but not shown: hidden UWP frames, windows on other virtual
/// desktops, suspended Store apps.
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: the out buffer matches the attribute size.
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    ok.is_ok() && cloaked != 0
}

/// Visible window bounds without the invisible resize borders Windows 10+ adds around
/// framed windows (a maximized window's `GetWindowRect` overhangs its monitor by ~8 px).
fn frame_bounds(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: the out buffer matches the attribute size.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()
    .map(|()| to_rect(rect))
    .filter(|r| !r.is_empty())
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the buffer length is passed via the slice.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..len.min(buf.len())])
}

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn until_nul(wide: &[u16]) -> &[u16] {
    &wide[..wide.iter().position(|&c| c == 0).unwrap_or(wide.len())]
}

fn wide_eq_ignore_case(wide: &[u16], text: &str) -> bool {
    String::from_utf16_lossy(until_nul(wide)).eq_ignore_ascii_case(text)
}

fn to_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

fn to_win_rect(r: Rect) -> RECT {
    RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These run against the real desktop, so they only check invariants that hold on any
    // machine, not specific window states.

    #[test]
    fn monitors_are_listed_with_ids_and_sizes() {
        let list = monitors();
        // CI agents without a display may have none; when there are some, they are sane.
        for m in &list {
            assert!(m.id.starts_with(r"\\.\"), "{m:?}");
            assert!(!m.rect.is_empty(), "{m:?}");
        }
    }

    #[test]
    fn snapshot_has_an_entry_per_monitor() {
        let list = monitors();
        let snapshot = snapshot(&list, &ProbeOptions::default());
        assert_eq!(snapshot.monitors.len(), list.len());
        assert!(snapshot.running_apps.is_empty(), "no scan without watch_apps");
        assert!(!snapshot.display_off && !snapshot.user_paused);
    }

    #[test]
    fn unknown_monitor_rect_is_handled() {
        let fake = MonitorArea {
            id: "nowhere".into(),
            rect: Rect::new(-100_000, -100_000, -99_000, -99_000),
        };
        let states = window_states(&[fake], &ProbeOptions::default());
        assert_eq!(states["nowhere"], MonitorState::default());
    }

    #[test]
    fn finds_own_process_by_name() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_uppercase();
        let found = running_apps(&[name.clone(), "definitely-not-running-xyz.exe".into()]);
        assert_eq!(found, vec![name.to_lowercase()]);
        let stem = exe.file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(running_apps(&[stem]).len(), 1, "pattern without .exe");
        assert!(running_apps(&[]).is_empty());
    }

    #[test]
    fn trace_never_counts_ignored_windows() {
        let list = monitors();
        let (_, trace) = window_states_traced(&list, &ProbeOptions::default());
        for window in trace {
            if let Verdict::Counted { .. } = window.verdict {
                assert!(!SHELL_CLASSES.contains(&window.class.as_str()), "{window:?}");
                assert_ne!(window.pid, std::process::id());
            }
        }
    }

    #[test]
    fn prober_rate_limits_the_process_scan() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_lowercase();
        let mut prober =
            Prober::new(ProbeOptions { watch_apps: vec![name.clone()], ..Default::default() });
        let t0 = Instant::now();
        assert_eq!(prober.snapshot(&[], t0).running_apps, vec![name.clone()]);
        let scanned = prober.last_scan;
        assert_eq!(
            prober.snapshot(&[], t0 + Duration::from_secs(1)).running_apps,
            vec![name.clone()]
        );
        assert_eq!(prober.last_scan, scanned, "cached within the interval");
        prober.snapshot(&[], t0 + DEFAULT_APP_SCAN_INTERVAL);
        assert_eq!(prober.last_scan, Some(t0 + DEFAULT_APP_SCAN_INTERVAL));

        prober.set_options(ProbeOptions::default());
        assert!(prober.snapshot(&[], t0 + DEFAULT_APP_SCAN_INTERVAL).running_apps.is_empty());
    }

    #[test]
    fn desktop_name_compare() {
        let name: Vec<u16> = "default\0junk".encode_utf16().collect();
        assert!(wide_eq_ignore_case(&name, "Default"));
        assert!(!wide_eq_ignore_case(&name, "Winlogon"));
    }
}
