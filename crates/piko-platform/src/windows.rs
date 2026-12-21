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

use std::cell::RefCell;
use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::rc::{Rc, Weak};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    Win32WindowHandle, WindowHandle,
};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Foundation::{
    ERROR_SUCCESS, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionSurface, IDCompositionTarget,
    IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerSettingRegisterNotification,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::SystemServices::{GUID_SESSION_DISPLAY_STATUS, PowerMonitorOff};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, w};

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

/// The part of `monitor` not covered by the taskbar and other docked bars, as
/// `(x, y, width, height)` in virtual-desktop physical pixels.
pub fn work_area(monitor: &MonitorInfo) -> (i32, i32, u32, u32) {
    let center =
        POINT { x: monitor.x + monitor.width as i32 / 2, y: monitor.y + monitor.height as i32 / 2 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let found = unsafe {
        GetMonitorInfoW(MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
    };
    let work = info.rcWork;
    if found && work.right > work.left && work.bottom > work.top {
        (work.left, work.top, (work.right - work.left) as u32, (work.bottom - work.top) as u32)
    } else {
        (monitor.x, monitor.y, monitor.width, monitor.height)
    }
}

/// Cursor position in virtual-desktop physical pixels.
/// The mouse pointer as wallpapers see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pointer {
    /// Position in physical pixels of the virtual desktop.
    pub x: i32,
    pub y: i32,
    /// The main button is held and the cursor is over the desktop, not over an app's window.
    pub pressed: bool,
}

/// Minutes since midnight on the user's clock.
pub fn local_minutes() -> u32 {
    let time = unsafe { GetLocalTime() };
    u32::from(time.wHour) * 60 + u32::from(time.wMinute)
}

pub fn pointer() -> Option<Pointer> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    // GetAsyncKeyState reports the physical buttons; left-handed setups swap them.
    let button =
        if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    let held = unsafe { GetAsyncKeyState(i32::from(button.0)) } < 0;
    Some(Pointer { x: point.x, y: point.y, pressed: held && over_desktop(point) })
}

/// `true` when the window under `point` belongs to the desktop: the icons or the wallpaper.
fn over_desktop(point: POINT) -> bool {
    let window = unsafe { WindowFromPoint(point) };
    if window.is_invalid() {
        return false;
    }
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(root, &mut name) }.max(0) as usize;
    let class = String::from_utf16_lossy(&name[..len]);
    class == "Progman" || class == "WorkerW"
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

/// A still picture covering a [`WallpaperWindow`], for image wallpapers. The pixels are
/// handed to the compositor once and cost nothing afterwards: no GPU device, no swap chain
/// and nothing to redraw.
///
/// It is drawn above anything else on the window, such as a swap chain, so it can also hide
/// what happens underneath until that is ready to be seen.
///
/// Must be created and dropped on the thread that created the window, before the window.
pub struct Picture {
    /// Keeps the visual tree attached to the window.
    target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    _surface: IDCompositionSurface,
    /// Dropped last, after everything made from it.
    devices: Rc<CompositionDevices>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture").finish_non_exhaustive()
    }
}

impl Picture {
    /// Shows `pixels` (BGRA, opaque, top row first) on `window`; there must be exactly one
    /// pixel for each pixel of the window.
    pub fn new(window: &WallpaperWindow, pixels: &[u8]) -> Result<Self, PlatformError> {
        let (width, height) = window.size();
        if width == 0 || height == 0 || pixels.len() != width as usize * height as usize * 4 {
            return Err(PlatformError::Os {
                context: "Picture::new",
                message: "pixel buffer does not match the window size".into(),
            });
        }
        let devices = CompositionDevices::shared()
            .map_err(|e| os_error("creating the composition device", e))?;
        let error = |e| os_error("showing the picture", e);
        unsafe {
            let composition = &devices.composition;
            let target = composition.CreateTargetForHwnd(window.hwnd(), true).map_err(error)?;
            let visual = composition.CreateVisual().map_err(error)?;
            // One buffer, unlike a swap chain, which needs two.
            let surface = composition
                .CreateSurface(width, height, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_IGNORE)
                .map_err(error)?;
            let mut offset = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(None, &mut offset).map_err(error)?;
            // The surface may be a region of a larger texture.
            let (left, top) = (offset.x as u32, offset.y as u32);
            let region = D3D11_BOX {
                left,
                top,
                front: 0,
                right: left + width,
                bottom: top + height,
                back: 1,
            };
            devices.context.UpdateSubresource(
                &texture,
                0,
                Some(&region),
                pixels.as_ptr().cast(),
                width * 4,
                0,
            );
            surface.EndDraw().map_err(error)?;
            visual.SetContent(&surface).map_err(error)?;
            target.SetRoot(&visual).map_err(error)?;
            composition.Commit().map_err(error)?;
            Ok(Self { target, _visual: visual, _surface: surface, devices })
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // Take it off the window now, not at the device's next commit.
        unsafe {
            let _ = self.target.SetRoot(None);
            let _ = self.devices.composition.Commit();
        }
    }
}

const OVERLAY_CLASS_NAME: PCWSTR = w!("PikoOverlayWindow");

fn register_overlay_class() -> Result<(), PlatformError> {
    static REGISTER: Once = Once::new();
    let mut result = Ok(());
    REGISTER.call_once(|| unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: OVERLAY_CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            result = Err(os_error("RegisterClassExW", windows::core::Error::from_thread()));
        }
    });
    result
}

/// The devices every overlay window and picture of a thread shares.
struct CompositionDevices {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    composition: IDCompositionDevice,
}

impl CompositionDevices {
    /// The devices of the calling thread, created on first use and released with the last
    /// overlay window or picture.
    fn shared() -> windows::core::Result<Rc<Self>> {
        thread_local! {
            static SHARED: RefCell<Weak<CompositionDevices>> = const { RefCell::new(Weak::new()) };
        }
        SHARED.with(|shared| {
            if let Some(devices) = shared.borrow().upgrade() {
                return Ok(devices);
            }
            let devices = Rc::new(unsafe {
                let mut device = None;
                let mut context = None;
                // The software rasterizer: overlays and pictures are updated rarely and drawn
                // by the compositor, and a hardware device would load the GPU driver with its
                // threads and memory just to hold a few bitmaps.
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )?;
                let device: ID3D11Device = device.ok_or_else(windows::core::Error::empty)?;
                let context = context.ok_or_else(windows::core::Error::empty)?;
                let composition = DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)?;
                Self { device, context, composition }
            });
            *shared.borrow_mut() = Rc::downgrade(&devices);
            Ok(devices)
        })
    }
}

/// The graphics objects behind an [`OverlayWindow`]: a composition visual bound to the
/// window, fed by a swap chain with an alpha channel.
struct OverlayGraphics {
    devices: Rc<CompositionDevices>,
    /// Keeps the visual tree attached to the window.
    _target: IDCompositionTarget,
    visual: IDCompositionVisual,
    swap_chain: Option<(IDXGISwapChain1, u32, u32)>,
}

impl OverlayGraphics {
    fn new(hwnd: HWND) -> windows::core::Result<Self> {
        let devices = CompositionDevices::shared()?;
        unsafe {
            let target = devices.composition.CreateTargetForHwnd(hwnd, true)?;
            let visual = devices.composition.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Self { devices, _target: target, visual, swap_chain: None })
        }
    }

    fn present(&mut self, width: u32, height: u32, pixels: &[u8]) -> windows::core::Result<()> {
        unsafe {
            if !matches!(&self.swap_chain, Some((_, w, h)) if (*w, *h) == (width, height)) {
                let dxgi_device: IDXGIDevice = self.devices.device.cast()?;
                let factory: IDXGIFactory2 = dxgi_device.GetAdapter()?.GetParent()?;
                let description = DXGI_SWAP_CHAIN_DESC1 {
                    Width: width,
                    Height: height,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                };
                let swap_chain = factory.CreateSwapChainForComposition(
                    &self.devices.device,
                    &description,
                    None,
                )?;
                self.visual.SetContent(&swap_chain)?;
                self.swap_chain = Some((swap_chain, width, height));
            }
            let (swap_chain, ..) = self.swap_chain.as_ref().expect("just created");
            let buffer: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            self.devices.context.UpdateSubresource(
                &buffer,
                0,
                None,
                pixels.as_ptr().cast(),
                width * 4,
                0,
            );
            swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
            self.devices.composition.Commit()
        }
    }
}

/// A small see-through window drawn above the wallpaper windows and below the desktop icons,
/// showing a bitmap with per-pixel transparency (the clock).
///
/// The shell's wallpaper layer does not draw layered child windows, so the bitmap is shown
/// through DirectComposition, which blends it over whatever is beneath.
///
/// Must be created and dropped on a thread that pumps messages (see [`pump_messages`]).
pub struct OverlayWindow {
    hwnd: isize,
    /// Released before the window is destroyed.
    graphics: Option<OverlayGraphics>,
}

impl std::fmt::Debug for OverlayWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayWindow").field("hwnd", &self.hwnd).finish_non_exhaustive()
    }
}

impl OverlayWindow {
    /// Creates the window, hidden until the first [`OverlayWindow::present`].
    pub fn new() -> Result<Self, PlatformError> {
        init();
        register_overlay_class()?;
        let host = find_desktop_host()?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                OVERLAY_CLASS_NAME,
                w!("Piko Wallpaper overlay"),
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
        let mut window = Self { hwnd: hwnd.0 as isize, graphics: None };
        window.graphics =
            Some(OverlayGraphics::new(hwnd).map_err(|e| os_error("DirectComposition", e))?);
        Ok(window)
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut c_void)
    }

    /// Shows `pixels` (premultiplied BGRA, top row first, `width * height * 4` bytes) with
    /// their top-left corner at `(x, y)` in virtual-desktop physical pixels, above every
    /// wallpaper window. `opacity` scales the whole bitmap.
    pub fn present(
        &mut self,
        (x, y): (i32, i32),
        (width, height): (u32, u32),
        pixels: &[u8],
        opacity: u8,
    ) -> Result<(), PlatformError> {
        let len = width as usize * height as usize * 4;
        if len == 0 || pixels.len() != len {
            return Err(PlatformError::Os {
                context: "OverlayWindow::present",
                message: "pixel buffer does not match the size".into(),
            });
        }
        unsafe {
            let parent = GetParent(self.hwnd()).map_err(|e| os_error("GetParent", e))?;
            let mut origin = POINT { x, y };
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(parent, &mut origin);
            SetWindowPos(
                self.hwnd(),
                Some(HWND_TOP),
                origin.x,
                origin.y,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .map_err(|e| os_error("SetWindowPos", e))?;
        }
        let faded: Vec<u8>;
        let pixels = if opacity == u8::MAX {
            pixels
        } else {
            // Premultiplied pixels fade by scaling every channel.
            let factor = u16::from(opacity);
            faded = pixels.iter().map(|&c| ((u16::from(c) * factor + 127) / 255) as u8).collect();
            &faded
        };
        self.graphics
            .as_mut()
            .expect("set in new")
            .present(width, height, pixels)
            .map_err(|e| os_error("presenting the overlay", e))
    }

    /// Puts the window back above its siblings, after a wallpaper window was created.
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd(),
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }

    /// `false` once the shell destroyed the window (e.g. Explorer restarted).
    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(Some(self.hwnd())) }.as_bool()
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        self.graphics = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd());
        }
    }
}

/// The language Windows itself is shown in, as a BCP 47 tag such as `pl-PL`. Empty when it is
/// not known.
pub fn ui_language() -> String {
    let mut name = [0u16; 85];
    let len = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage().into(), Some(&mut name), 0) };
    // The length counts the terminating zero.
    String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize])
}

/// `true` while Windows has switched the displays off, as it does when nobody uses the computer
/// for a while. The first call starts listening for it.
pub fn displays_off() -> bool {
    static OFF: AtomicBool = AtomicBool::new(false);
    static LISTEN: Once = Once::new();

    /// Called by Windows on a thread of its own, once right away and then on every change.
    unsafe extern "system" fn changed(_: *const c_void, event: u32, setting: *const c_void) -> u32 {
        if event == PBT_POWERSETTINGCHANGE && !setting.is_null() {
            // SAFETY: for this event `setting` points to a `POWERBROADCAST_SETTING`, whose data
            // is a `MONITOR_DISPLAY_STATE` for the one setting we listen to.
            let state = unsafe {
                let setting = setting.cast::<POWERBROADCAST_SETTING>();
                (&raw const (*setting).Data).cast::<i32>().read_unaligned()
            };
            OFF.store(state == PowerMonitorOff.0, Ordering::Relaxed);
        }
        ERROR_SUCCESS.0
    }

    LISTEN.call_once(|| {
        let mut parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: std::ptr::null_mut(),
        };
        let mut registration = std::ptr::null_mut();
        // SAFETY: the parameters are only read during the call. The registration is kept for as
        // long as the process runs, and so is the callback.
        let _ = unsafe {
            PowerSettingRegisterNotification(
                &GUID_SESSION_DISPLAY_STATUS,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw mut parameters).cast()),
                &mut registration,
            )
        };
    });
    OFF.load(Ordering::Relaxed)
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
