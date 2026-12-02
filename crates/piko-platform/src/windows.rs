//! Windows backend.
//!
//! The wallpaper window is made a child of the shell's desktop host so it is drawn above the
//! static wallpaper and below the desktop icons. The technique is undocumented and the window
//! hierarchy differs between Windows versions:
//!
//! * Before Windows 11 24H2: sending `0x052C` to `Progman` makes the shell create a top-level
//!   `WorkerW` behind the one that hosts `SHELLDLL_DefView` (the icons). We parent to that
//!   `WorkerW`.
//! * Windows 11 24H2 and later: `SHELLDLL_DefView` and a `WorkerW` are both children of
//!   `Progman`. We parent to `Progman` and sit between the two in Z order.

use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::sync::Once;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    Win32WindowHandle, WindowHandle,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

use crate::{MonitorInfo, PlatformError};

/// Window class of every wallpaper window. Other components use it to ignore our own windows.
pub const WALLPAPER_WINDOW_CLASS: &str = "PikoWallpaperWindow";
const CLASS_NAME: PCWSTR = w!("PikoWallpaperWindow");

const MONITORINFOF_PRIMARY: u32 = 1;

fn os_error(context: &'static str, err: windows::core::Error) -> PlatformError {
    PlatformError::Os { context, message: err.message() }
}

/// Makes the process per-monitor DPI aware so every coordinate is in physical pixels.
/// Call once, before anything else in this crate.
pub fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

/// Enumerates the connected monitors, primary first.
pub fn monitors() -> Vec<MonitorInfo> {
    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<MonitorInfo>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO) }.as_bool() {
            let rect = info.monitorInfo.rcMonitor;
            let device_len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(0);
            let device = String::from_utf16_lossy(&info.szDevice[..device_len]);

            let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            let refresh_hz = if unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(info.szDevice.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                )
            }
            .as_bool()
                && mode.dmDisplayFrequency > 1
            {
                mode.dmDisplayFrequency
            } else {
                60
            };

            let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
            let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };

            let id = device.trim_start_matches(r"\\.\").to_owned();
            let number = id.trim_start_matches("DISPLAY");
            list.push(MonitorInfo {
                name: format!("Display {number}"),
                id,
                x: rect.left,
                y: rect.top,
                width: (rect.right - rect.left).max(0) as u32,
                height: (rect.bottom - rect.top).max(0) as u32,
                refresh_hz,
                scale: dpi_x as f32 / 96.0,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        true.into()
    }

    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ =
            EnumDisplayMonitors(None, None, Some(callback), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by(|a, b| b.primary.cmp(&a.primary).then_with(|| a.id.cmp(&b.id)));
    list
}

/// Cursor position in virtual-desktop physical pixels.
pub fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok().map(|()| (point.x, point.y))
}

/// Where wallpaper windows get attached in the shell's window tree.
#[derive(Debug, Clone, Copy)]
struct DesktopHost {
    /// Parent for wallpaper windows.
    parent: HWND,
    /// When set, wallpaper windows must be placed directly below this sibling (the icon view).
    below: Option<HWND>,
}

fn find_window_ex(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowExW(parent, after, class, PCWSTR::null()) }.ok().filter(|h| !h.is_invalid())
}

fn find_desktop_host() -> Result<DesktopHost, PlatformError> {
    let progman = unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) }
        .ok()
        .filter(|h| !h.is_invalid())
        .ok_or(PlatformError::ShellNotFound)?;

    // Ask the shell to split the desktop into separate wallpaper and icon layers.
    unsafe {
        let mut result = 0usize;
        SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0xD),
            LPARAM(0x1),
            SMTO_NORMAL,
            1000,
            Some(&mut result),
        );
    }

    // Windows 11 24H2+: the icon view and a wallpaper-layer WorkerW are both children of
    // Progman, with the WorkerW below the icons. Wallpaper windows go inside that WorkerW.
    if find_window_ex(Some(progman), None, w!("SHELLDLL_DefView")).is_some()
        && let Some(worker) = find_window_ex(Some(progman), None, w!("WorkerW"))
    {
        return Ok(DesktopHost { parent: worker, below: None });
    }

    // Older layout: find the top-level window hosting the icon view, then the WorkerW after it.
    unsafe extern "system" fn callback(top: HWND, data: LPARAM) -> BOOL {
        if find_window_ex(Some(top), None, w!("SHELLDLL_DefView")).is_some()
            && let Some(worker) = find_window_ex(None, Some(top), w!("WorkerW"))
        {
            unsafe { *(data.0 as *mut Option<HWND>) = Some(worker) };
            return false.into();
        }
        true.into()
    }
    let mut worker: Option<HWND> = None;
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut worker as *mut _ as isize));
    }
    match worker {
        Some(parent) => Ok(DesktopHost { parent, below: None }),
        // Last resort (e.g. animations disabled on old builds): draw directly on Progman.
        None => Ok(DesktopHost { parent: progman, below: None }),
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // The renderer owns every pixel; never let GDI erase to the class brush.
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn register_class() -> Result<(), PlatformError> {
    static REGISTER: Once = Once::new();
    let mut result = Ok(());
    REGISTER.call_once(|| unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            result = Err(os_error("RegisterClassExW", windows::core::Error::from_thread()));
        }
    });
    result
}

/// A window covering one monitor, placed behind the desktop icons.
///
/// Must be created and dropped on a thread that pumps messages (see [`pump_messages`]).
#[derive(Debug)]
pub struct WallpaperWindow {
    hwnd: isize,
    width: u32,
    height: u32,
}

impl WallpaperWindow {
    pub fn new(monitor: &MonitorInfo) -> Result<Self, PlatformError> {
        init();
        register_class()?;
        let host = find_desktop_host()?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("Piko Wallpaper"),
                WS_CHILD,
                0,
                0,
                1,
                1,
                Some(host.parent),
                None,
                Some(GetModuleHandleW(None).unwrap_or_default().into()),
                None,
            )
        }
        .map_err(|e| os_error("CreateWindowExW", e))?;

        let mut window = Self { hwnd: hwnd.0 as isize, width: 0, height: 0 };
        window.place(monitor, host)?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
        Ok(window)
    }

    /// Re-attaches the window to the shell and moves it onto `monitor`. Call after display
    /// changes or an Explorer restart.
    pub fn reposition(&mut self, monitor: &MonitorInfo) -> Result<(), PlatformError> {
        let host = find_desktop_host()?;
        unsafe {
            if GetParent(self.hwnd()).ok() != Some(host.parent) {
                SetParent(self.hwnd(), Some(host.parent)).map_err(|e| os_error("SetParent", e))?;
            }
        }
        self.place(monitor, host)
    }

    fn place(&mut self, monitor: &MonitorInfo, host: DesktopHost) -> Result<(), PlatformError> {
        // Child coordinates are relative to the parent's client area, whose origin is the
        // top-left of the virtual desktop.
        let mut origin = POINT { x: monitor.x, y: monitor.y };
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(host.parent, &mut origin);
            let (after, flags) = match host.below {
                Some(sibling) => (Some(sibling), SWP_NOACTIVATE),
                None => (None, SWP_NOACTIVATE | SWP_NOZORDER),
            };
            SetWindowPos(
                self.hwnd(),
                after,
                origin.x,
                origin.y,
                monitor.width as i32,
                monitor.height as i32,
                flags,
            )
            .map_err(|e| os_error("SetWindowPos", e))?;
        }
        self.width = monitor.width;
        self.height = monitor.height;
        Ok(())
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut c_void)
    }

    /// The raw `HWND` as an integer.
    pub fn raw_handle(&self) -> isize {
        self.hwnd
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// `false` once the shell destroyed the window (e.g. Explorer restarted).
    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(Some(self.hwnd())) }.as_bool()
    }
}

impl Drop for WallpaperWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd());
        }
    }
}

// SAFETY: the handle is a plain integer; Win32 window handles may be used from any thread for
// the operations the renderer performs (creating a swap chain and presenting).
unsafe impl Send for WallpaperWindow {}
unsafe impl Sync for WallpaperWindow {}

impl HasWindowHandle for WallpaperWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = NonZeroIsize::new(self.hwnd).ok_or(HandleError::Unavailable)?;
        let handle = Win32WindowHandle::new(hwnd);
        // SAFETY: the window lives as long as `self`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

impl HasDisplayHandle for WallpaperWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}

/// Outcome of [`pump_messages`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pump {
    Continue,
    /// `WM_QUIT` was received.
    Quit,
}

/// Dispatches every pending message of the calling thread without blocking.
pub fn pump_messages() -> Pump {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            if message.message == WM_QUIT {
                return Pump::Quit;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Pump::Continue
}

/// Blocks until a message arrives for the calling thread or `timeout` elapses.
pub fn wait_for_messages(timeout: std::time::Duration) {
    let millis = timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
    unsafe {
        MsgWaitForMultipleObjects(None, false, millis, QS_ALLINPUT);
    }
}

/// A handle that lets other threads wake the thread that called [`Waker::for_current_thread`]
/// out of [`wait_for_messages`].
#[derive(Debug, Clone, Copy)]
pub struct Waker {
    thread_id: u32,
}

impl Waker {
    pub fn for_current_thread() -> Self {
        Self { thread_id: unsafe { windows::Win32::System::Threading::GetCurrentThreadId() } }
    }

    pub fn wake(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }

    /// Makes [`pump_messages`] on the target thread return [`Pump::Quit`].
    pub fn quit(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Debug helper: describes the shell's desktop window tree.
pub fn describe_desktop() -> String {
    fn class_of(hwnd: HWND) -> String {
        let mut buffer = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
        String::from_utf16_lossy(&buffer[..len])
    }
    fn describe(hwnd: HWND, depth: usize, out: &mut String) {
        let mut rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(hwnd, &mut rect);
        }
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        out.push_str(&format!(
            "{:indent$}{} {:?} [{},{} {}x{}] visible={visible} ex=0x{ex_style:x}\n",
            "",
            class_of(hwnd),
            hwnd.0,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            indent = depth * 2,
        ));
        let mut child = None;
        while let Some(next) = find_window_ex(Some(hwnd), child, PCWSTR::null()) {
            if depth < 2 {
                describe(next, depth + 1, out);
            }
            child = Some(next);
        }
    }

    let mut out = String::new();
    let mut top = None;
    while let Some(next) = find_window_ex(None, top, PCWSTR::null()) {
        let class = class_of(next);
        if class == "Progman" || class == "WorkerW" {
            describe(next, 0, &mut out);
        }
        top = Some(next);
    }
    out
}
