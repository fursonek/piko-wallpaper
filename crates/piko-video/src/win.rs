//! Windows backend: Media Foundation `IMFMediaEngine` (frame-server mode, D3D11 hardware
//! decoding) presenting into a flip-model DXGI swapchain on the caller's window.
//!
//! See the crate documentation for the design and threading model.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use piko_core::FitMode;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, RECT, S_OK};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_9_3,
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS,
    DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR, DXGI_GPU_PREFERENCE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_MWA_NO_ALT_ENTER, DXGI_MWA_NO_WINDOW_CHANGES,
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIAdapter1,
    IDXGIDevice, IDXGIDevice1, IDXGIFactory1, IDXGIFactory2, IDXGIFactory6, IDXGIOutput,
    IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFDXGIDeviceManager, IMFMediaEngine,
    IMFMediaEngineClassFactory, IMFMediaEngineEx, IMFMediaEngineNotify, IMFMediaEngineNotify_Impl,
    MF_ACCESSMODE_READ, MF_FILEFLAGS_NONE, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER,
    MF_MEDIA_ENGINE_ERR_DECODE, MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED, MF_MEDIA_ENGINE_EVENT,
    MF_MEDIA_ENGINE_EVENT_ENDED, MF_MEDIA_ENGINE_EVENT_ERROR,
    MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY, MF_MEDIA_ENGINE_EVENT_FORMATCHANGE,
    MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA, MF_MEDIA_ENGINE_EVENT_PAUSE,
    MF_MEDIA_ENGINE_EVENT_PLAYING, MF_MEDIA_ENGINE_EVENT_RESOURCELOST,
    MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR, MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC,
    MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_MT_MAJOR_TYPE, MF_OPENMODE_FAIL_IF_NOT_EXIST,
    MF_VERSION, MFARGB, MFCreateAttributes, MFCreateDXGIDeviceManager, MFCreateFile,
    MFMediaType_Audio, MFSTARTUP_LITE, MFShutdown, MFStartup, MFVideoNormalizedRect,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsWindow};
use windows::core::{BSTR, HRESULT, HSTRING, Interface, implement, s, w};

use crate::fit;
use crate::{GpuPreference, HResult, VideoError, VideoOptions, VideoStats};

/// `MF_E_TOPO_CODEC_NOT_FOUND`: no decoder for the stream's codec.
const MF_E_TOPO_CODEC_NOT_FOUND: HRESULT = HRESULT(0xC00D_5212_u32 as i32);
/// `MF_E_UNSUPPORTED_BYTESTREAM_TYPE`: unknown container.
const MF_E_UNSUPPORTED_BYTESTREAM_TYPE: HRESULT = HRESULT(0xC00D_36C4_u32 as i32);
/// `MF_E_INVALIDMEDIATYPE`
const MF_E_INVALIDMEDIATYPE: HRESULT = HRESULT(0xC00D_36B4_u32 as i32);
/// `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)` / `ERROR_PATH_NOT_FOUND`
const E_FILE_NOT_FOUND: HRESULT = HRESULT(0x8007_0002_u32 as i32);
const E_PATH_NOT_FOUND: HRESULT = HRESULT(0x8007_0003_u32 as i32);

// ---------------------------------------------------------------------------------------------
// Public-facing player handle
// ---------------------------------------------------------------------------------------------

pub(crate) struct Player {
    tx: Sender<Msg>,
    wake: Arc<Event>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Disconnects once the render thread has released the engine, swapchain and device.
    released: Mutex<Receiver<()>>,
}

impl Player {
    pub(crate) fn open(
        hwnd: isize,
        path: &Path,
        options: VideoOptions,
    ) -> Result<Self, VideoError> {
        let hwnd = HWND(hwnd as *mut c_void);
        // SAFETY: IsWindow accepts any value and only checks it.
        if hwnd.is_invalid() || !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return Err(VideoError::InvalidWindow);
        }
        // Created on the caller's (window-owning) thread, then moved to the render thread.
        let gfx = Graphics::new(hwnd, options.gpu)?;

        let wake = Arc::new(Event::new()?);
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (released_tx, released_rx) = mpsc::sync_channel::<()>(0);
        let ctx = ThreadContext {
            gfx: SendCell(gfx),
            path: path.to_path_buf(),
            options,
            rx,
            tx: tx.clone(),
            wake: wake.clone(),
            shared: shared.clone(),
            ready: ready_tx,
            released: released_tx,
        };
        let thread = std::thread::Builder::new()
            .name("piko-video".into())
            .spawn(move || render_thread(ctx))
            .map_err(|e| VideoError::Platform {
                context: "starting the render thread",
                message: e.to_string(),
                hresult: HResult::default(),
            })?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                tx,
                wake,
                shared,
                thread: Some(thread),
                released: Mutex::new(released_rx),
            }),
            // The thread releases its resources and then finishes on its own (detached).
            Ok(Err(e)) => {
                let _ = released_rx.recv();
                Err(e)
            }
            Err(_) => {
                let _ = released_rx.recv();
                Err(VideoError::Stopped)
            }
        }
    }

    fn send(&self, msg: Msg) -> Result<(), VideoError> {
        self.tx.send(msg).map_err(|_| VideoError::Stopped)?;
        self.wake.set();
        Ok(())
    }

    pub(crate) fn play(&self) -> Result<(), VideoError> {
        self.send(Msg::Play)
    }

    pub(crate) fn pause(&self) -> Result<(), VideoError> {
        self.send(Msg::Pause)
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        let _ = self.send(Msg::Volume(volume));
    }

    pub(crate) fn set_fit(&self, fit: FitMode) {
        let _ = self.send(Msg::Fit(fit));
    }

    pub(crate) fn resize(&self, width: u32, height: u32) {
        let _ = self.send(Msg::Resize(width, height));
    }

    pub(crate) fn video_size(&self) -> Option<(u32, u32)> {
        *self.shared.video_size.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn take_error(&self) -> Option<VideoError> {
        self.shared.error.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub(crate) fn stats(&self) -> VideoStats {
        VideoStats {
            frames_presented: self.shared.frames.load(Ordering::Relaxed),
            loops: self.shared.loops.load(Ordering::Relaxed),
            playing: self.shared.playing.load(Ordering::Relaxed),
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.send(Msg::Shutdown);
        // Wait until every graphics and media object is released (the window may be destroyed
        // right after this returns). The render thread then only runs the final
        // `MFShutdown`/`CoUninitialize` (MFShutdown alone can take ~200 ms), so it is detached
        // instead of joined.
        let _ = self.released.get_mut().unwrap_or_else(PoisonError::into_inner).recv();
        if let Some(thread) = self.thread.take()
            && thread.is_finished()
            && thread.join().is_err()
        {
            tracing::error!("piko-video render thread panicked");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Shared state and messages
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct Shared {
    error: Mutex<Option<VideoError>>,
    video_size: Mutex<Option<(u32, u32)>>,
    frames: AtomicU64,
    loops: AtomicU64,
    playing: AtomicBool,
}

impl Shared {
    /// Keeps the first error until the caller takes it.
    fn set_error(&self, error: VideoError) {
        tracing::error!("video playback error: {error}");
        let mut slot = self.error.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(error);
        }
    }
}

enum Msg {
    Play,
    Pause,
    Volume(f32),
    Fit(FitMode),
    Resize(u32, u32),
    Engine { event: MF_MEDIA_ENGINE_EVENT, param1: usize, param2: u32 },
    Shutdown,
}

/// Auto-reset Win32 event used to wake the render thread.
struct Event(HANDLE);

// SAFETY: an event handle can be signalled and waited on from any thread.
unsafe impl Send for Event {}
// SAFETY: as above; all operations on the handle are thread-safe kernel calls.
unsafe impl Sync for Event {}

impl Event {
    fn new() -> Result<Self, VideoError> {
        // SAFETY: plain unnamed auto-reset event.
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(|e| platform("creating an event", &e))
    }

    fn set(&self) {
        // SAFETY: the handle is valid for the lifetime of `self`.
        let _ = unsafe { SetEvent(self.0) };
    }

    fn wait(&self, timeout_ms: u32) {
        // SAFETY: the handle is valid for the lifetime of `self`.
        unsafe { WaitForSingleObject(self.0, timeout_ms) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Moves free-threaded D3D11/DXGI objects to the render thread.
struct SendCell<T>(T);

// SAFETY: D3D11 devices and DXGI swapchains are free-threaded. The immediate context is only
// used by the render thread after the move; the creating thread keeps no references.
unsafe impl<T> Send for SendCell<T> {}

// ---------------------------------------------------------------------------------------------
// Media Foundation callback
// ---------------------------------------------------------------------------------------------

/// Receives engine events on Media Foundation threads and forwards the interesting ones to the
/// render thread. It never calls back into the engine (that could deadlock).
#[implement(IMFMediaEngineNotify)]
struct Notify {
    tx: Sender<Msg>,
    wake: Arc<Event>,
}

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> windows::core::Result<()> {
        let event = MF_MEDIA_ENGINE_EVENT(event as i32);
        let forward = matches!(
            event,
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA
                | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE
                | MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY
                | MF_MEDIA_ENGINE_EVENT_ENDED
                | MF_MEDIA_ENGINE_EVENT_ERROR
                | MF_MEDIA_ENGINE_EVENT_RESOURCELOST
                | MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR
                | MF_MEDIA_ENGINE_EVENT_PLAYING
                | MF_MEDIA_ENGINE_EVENT_PAUSE
        );
        if forward && self.tx.send(Msg::Engine { event, param1, param2 }).is_ok() {
            self.wake.set();
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// D3D11 device and swapchain
// ---------------------------------------------------------------------------------------------

struct Graphics {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swapchain: IDXGISwapChain1,
    width: u32,
    height: u32,
}

impl Graphics {
    fn new(hwnd: HWND, preference: GpuPreference) -> Result<Self, VideoError> {
        let device_err =
            |context: &'static str| move |e: windows::core::Error| device_error(context, &e);
        // SAFETY: plain DXGI/D3D11 object creation with valid arguments; out-pointers are local.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(device_err("creating a DXGI factory"))?;
            let adapter = pick_adapter(&factory, hwnd, preference);
            let device = match create_device(adapter.as_ref()) {
                Ok(device) => device,
                Err(e) if adapter.is_some() => {
                    tracing::warn!(
                        "creating a D3D11 video device on the preferred adapter failed ({e}), using the default adapter"
                    );
                    create_device(None).map_err(device_err("creating a D3D11 video device"))?
                }
                Err(e) => return Err(device_err("creating a D3D11 video device")(e)),
            };
            // Media Foundation uses the device from its own threads.
            if let Ok(mt) = device.cast::<ID3D11Multithread>() {
                let _ = mt.SetMultithreadProtected(true);
            }
            let dxgi_device: IDXGIDevice =
                device.cast().map_err(device_err("querying IDXGIDevice"))?;
            if let Ok(dev1) = dxgi_device.cast::<IDXGIDevice1>() {
                let _ = dev1.SetMaximumFrameLatency(1);
            }
            let used_adapter =
                dxgi_device.GetAdapter().map_err(device_err("querying the adapter"))?;
            if let Ok(desc) = used_adapter.GetDesc() {
                tracing::info!("piko-video using GPU: {}", wide_to_string(&desc.Description));
            }
            let factory2: IDXGIFactory2 =
                used_adapter.GetParent().map_err(device_err("querying the DXGI factory"))?;

            let (width, height) = client_size(hwnd);
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                // 0 = use the window size (minimised windows report 0×0).
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let swapchain = factory2
                .CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)
                .map_err(device_err("creating the swapchain"))?;
            let _ = factory2
                .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            let actual = swapchain.GetDesc1().map_err(device_err("querying the swapchain"))?;
            let context =
                device.GetImmediateContext().map_err(device_err("getting the device context"))?;
            Ok(Self { device, context, swapchain, width: actual.Width, height: actual.Height })
        }
    }

    fn resize(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        if (width, height) == (self.width, self.height) || width == 0 || height == 0 {
            return Ok(());
        }
        // SAFETY: no back-buffer references are held between frames.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
            self.swapchain.ResizeBuffers(
                0,
                width,
                height,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Returns a device-lost error if the device has been removed.
    fn device_lost(&self, hr: HRESULT) -> Option<VideoError> {
        // SAFETY: simple query on a valid device.
        let reason = unsafe { self.device.GetDeviceRemovedReason() };
        let removed = matches!(
            hr,
            DXGI_ERROR_DEVICE_REMOVED
                | DXGI_ERROR_DEVICE_RESET
                | DXGI_ERROR_DEVICE_HUNG
                | DXGI_ERROR_DRIVER_INTERNAL_ERROR
        );
        match reason {
            Err(e) => {
                Some(VideoError::DeviceLost { message: e.message(), hresult: HResult(e.code().0) })
            }
            Ok(()) if removed => {
                Some(VideoError::DeviceLost { message: hr.message(), hresult: HResult(hr.0) })
            }
            Ok(()) => None,
        }
    }
}

/// Picks the adapter according to `preference`; `None` means the system default.
///
/// # Safety
/// `factory` must be valid; `hwnd` may be any value.
unsafe fn pick_adapter(
    factory: &IDXGIFactory1,
    hwnd: HWND,
    preference: GpuPreference,
) -> Option<IDXGIAdapter1> {
    let by_preference = |pref: DXGI_GPU_PREFERENCE| -> Option<IDXGIAdapter1> {
        let factory6: IDXGIFactory6 = factory.cast().ok()?;
        // SAFETY: index 0 always exists when there is any adapter.
        unsafe { factory6.EnumAdapterByGpuPreference(0, pref) }.ok()
    };
    match preference {
        GpuPreference::LowPower => by_preference(DXGI_GPU_PREFERENCE_MINIMUM_POWER),
        GpuPreference::HighPerformance => by_preference(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE),
        GpuPreference::Display => {
            // SAFETY: MonitorFromWindow tolerates any handle; enumeration stops at the first error.
            unsafe {
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut i = 0;
                while let Ok(adapter) = factory.EnumAdapters1(i) {
                    i += 1;
                    let software = adapter
                        .GetDesc1()
                        .is_ok_and(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0);
                    if software {
                        continue;
                    }
                    let mut j = 0;
                    while let Ok(output) = adapter.EnumOutputs(j) {
                        j += 1;
                        if output.GetDesc().is_ok_and(|d| d.Monitor == monitor) {
                            return Some(adapter);
                        }
                    }
                }
                None
            }
        }
    }
}

/// # Safety
/// `adapter` must be a valid adapter or `None`.
unsafe fn create_device(adapter: Option<&IDXGIAdapter1>) -> windows::core::Result<ID3D11Device> {
    const LEVELS: [D3D_FEATURE_LEVEL; 5] = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
        D3D_FEATURE_LEVEL_9_3,
    ];
    let adapter: Option<IDXGIAdapter> = adapter.and_then(|a| a.cast().ok());
    let driver = if adapter.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_HARDWARE };
    let mut device = None;
    // SAFETY: valid arguments; `device` outlives the call.
    unsafe {
        D3D11CreateDevice(
            adapter.as_ref(),
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&LEVELS),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    device.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out-pointer.
    if unsafe { GetClientRect(hwnd, &mut rect) }.is_err() {
        return (0, 0);
    }
    ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32)
}

fn wide_to_string(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

// ---------------------------------------------------------------------------------------------
// Frame clock
// ---------------------------------------------------------------------------------------------

type WaitForCompositorClock =
    unsafe extern "system" fn(count: u32, handles: *const HANDLE, timeout_ms: u32) -> u32;

/// Wakes the render thread once per display refresh (or earlier when `wake` is signalled).
enum FrameClock {
    /// `DCompositionWaitForCompositorClock` (Windows 11): waits for the next DWM frame or for
    /// one of our handles, so commands are handled immediately.
    Compositor(WaitForCompositorClock),
    /// Fallback: `IDXGIOutput::WaitForVBlank` (commands wait for at most one refresh).
    VBlank(Option<IDXGIOutput>),
}

impl FrameClock {
    fn new(swapchain: &IDXGISwapChain1) -> Self {
        // Looked up dynamically: the function does not exist on Windows 10, and a static import
        // would stop the whole executable from loading there.
        // SAFETY: loading a system DLL by name from System32 and looking up a symbol whose
        // signature is documented (`DWORD DCompositionWaitForCompositorClock(UINT, const HANDLE*, DWORD)`).
        unsafe {
            if let Ok(module) = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                && let Some(proc) = GetProcAddress(module, s!("DCompositionWaitForCompositorClock"))
            {
                tracing::debug!("frame clock: DWM compositor clock");
                return Self::Compositor(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    WaitForCompositorClock,
                >(proc));
            }
            tracing::debug!("frame clock: output vblank");
            Self::VBlank(swapchain.GetContainingOutput().ok())
        }
    }

    fn wait(&self, wake: &Event) {
        match self {
            Self::Compositor(wait) => {
                // 100 ms timeout: if the compositor stops ticking (display off) we still poll
                // slowly instead of hanging.
                // SAFETY: one valid handle.
                unsafe { wait(1, &wake.0, 100) };
            }
            Self::VBlank(output) => {
                let start = Instant::now();
                if let Some(output) = output {
                    // SAFETY: valid output.
                    let _ = unsafe { output.WaitForVBlank() };
                }
                // WaitForVBlank returns immediately when the display is off; never spin.
                if start.elapsed() < Duration::from_millis(1) {
                    wake.wait(8);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Render thread
// ---------------------------------------------------------------------------------------------

struct ThreadContext {
    gfx: SendCell<Graphics>,
    path: std::path::PathBuf,
    options: VideoOptions,
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    wake: Arc<Event>,
    shared: Arc<Shared>,
    ready: SyncSender<Result<(), VideoError>>,
    released: SyncSender<()>,
}

/// Process-wide Media Foundation state. `MFStartup`/`MFShutdown` are reference counted by the OS
/// too; this layer adds a linger period, because a final `MFShutdown` takes ~200 ms and the next
/// `MFStartup` pays it again when the daemon switches from one video wallpaper to the next.
struct MfState {
    users: usize,
    started: bool,
    generation: u64,
}

static MF_STATE: Mutex<MfState> = Mutex::new(MfState { users: 0, started: false, generation: 0 });

/// How long Media Foundation stays started after the last player is gone.
const MF_LINGER: Duration = Duration::from_secs(5);

fn mf_acquire() -> windows::core::Result<()> {
    let mut state = MF_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if !state.started {
        // SAFETY: paired with the `MFShutdown` in `mf_release`.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE)? };
        state.started = true;
    }
    state.users += 1;
    state.generation += 1;
    Ok(())
}

fn mf_release() {
    let generation = {
        let mut state = MF_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        state.users -= 1;
        if state.users > 0 {
            return;
        }
        state.generation
    };
    std::thread::sleep(MF_LINGER);
    let mut state = MF_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if state.users == 0 && state.started && state.generation == generation {
        // SAFETY: paired with the `MFStartup` in `mf_acquire`; no player uses MF any more.
        let _ = unsafe { MFShutdown() };
        state.started = false;
    }
}

fn render_thread(ctx: ThreadContext) {
    // SAFETY: COM is initialised for this thread only and uninitialised below, after every COM
    // object created on this thread has been released.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED | COINIT_DISABLE_OLE1DDE) };
    let released = ctx.released.clone();
    let ready = ctx.ready.clone();
    match mf_acquire() {
        Err(e) => {
            let _ = ready.send(Err(platform("starting Media Foundation", &e)));
            drop(ctx);
            drop(released);
        }
        // SAFETY: COM and Media Foundation are initialised on this thread.
        Ok(()) => {
            match unsafe { Renderer::new(ctx) } {
                Ok(mut renderer) => {
                    let _ = ready.send(Ok(()));
                    renderer.run();
                    drop(renderer);
                }
                Err(e) => {
                    let _ = ready.send(Err(e));
                }
            }
            // Everything the caller's window depends on is gone: let `Drop` return.
            drop(released);
            mf_release();
        }
    }
    if com.is_ok() {
        // SAFETY: paired with the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
}

struct Renderer {
    gfx: Graphics,
    clock: FrameClock,
    engine: IMFMediaEngine,
    engine_ex: IMFMediaEngineEx,
    _manager: IMFDXGIDeviceManager,
    rx: Receiver<Msg>,
    wake: Arc<Event>,
    shared: Arc<Shared>,
    options: VideoOptions,
    /// Desired state: playing (true) or paused/ended (false).
    playing: bool,
    /// Rendering stopped after a fatal error.
    failed: bool,
    metadata_loaded: bool,
    /// Natural size and display size (pixel aspect ratio applied).
    video_size: Option<(u32, u32)>,
    display_size: Option<(u32, u32)>,
    audio_selected: Option<bool>,
    last_pts: Option<i64>,
    /// The engine has produced at least one frame (the current frame can be redrawn).
    has_frame: bool,
    needs_redraw: bool,
    next_due: Option<Instant>,
    last_present: Option<Instant>,
}

impl Renderer {
    /// # Safety
    /// Must run on a thread with COM and Media Foundation initialised.
    unsafe fn new(ctx: ThreadContext) -> Result<Self, VideoError> {
        let ThreadContext { gfx, path, options, rx, tx, wake, shared, ready: _, released: _ } = ctx;
        let gfx = gfx.0;
        let mf_err = |context: &'static str| move |e: windows::core::Error| platform(context, &e);
        // SAFETY: standard Media Foundation setup with valid, live objects.
        unsafe {
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)
                .map_err(mf_err("creating the DXGI device manager"))?;
            let manager: IMFDXGIDeviceManager = manager.ok_or(VideoError::Stopped)?;
            manager.ResetDevice(&gfx.device, token).map_err(mf_err("binding the D3D11 device"))?;

            let notify: IMFMediaEngineNotify = Notify { tx, wake: wake.clone() }.into();
            let mut attributes: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attributes, 3).map_err(mf_err("creating engine attributes"))?;
            let attributes = attributes.ok_or(VideoError::Stopped)?;
            attributes
                .SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)
                .map_err(mf_err("configuring the engine"))?;
            attributes
                .SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)
                .map_err(mf_err("configuring the engine"))?;
            attributes
                .SetUINT32(
                    &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                    DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
                )
                .map_err(mf_err("configuring the engine"))?;

            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(mf_err("creating the media engine factory"))?;
            let engine = factory
                .CreateInstance(0, &attributes)
                .map_err(mf_err("creating the media engine"))?;
            let engine_ex: IMFMediaEngineEx =
                engine.cast().map_err(mf_err("querying IMFMediaEngineEx"))?;

            let _ = engine.SetAutoPlay(false);
            let _ = engine.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC);
            engine.SetLoop(options.looping).map_err(mf_err("enabling looping"))?;
            let _ = engine.SetVolume(f64::from(options.volume.clamp(0.0, 1.0)));

            let wide_path = HSTRING::from(path.as_os_str());
            let stream = MFCreateFile(
                MF_ACCESSMODE_READ,
                MF_OPENMODE_FAIL_IF_NOT_EXIST,
                MF_FILEFLAGS_NONE,
                &wide_path,
            )
            .map_err(|e| match e.code() {
                E_FILE_NOT_FOUND | E_PATH_NOT_FOUND => VideoError::NotFound(path.clone()),
                _ => platform("opening the video file", &e),
            })?;
            // The URL is only a hint (its extension selects the container parser).
            let url = BSTR::from_wide(&wide_path);
            engine_ex.SetSourceFromByteStream(&stream, &url).map_err(|e| source_error(&e))?;
            engine.Play().map_err(mf_err("starting playback"))?;
            shared.playing.store(true, Ordering::Relaxed);

            let clock = FrameClock::new(&gfx.swapchain);
            Ok(Self {
                gfx,
                clock,
                engine,
                engine_ex,
                _manager: manager,
                rx,
                wake,
                shared,
                options,
                playing: true,
                failed: false,
                metadata_loaded: false,
                video_size: None,
                display_size: None,
                audio_selected: None,
                last_pts: None,
                has_frame: false,
                needs_redraw: false,
                next_due: None,
                last_present: None,
            })
        }
    }

    fn run(&mut self) {
        loop {
            while let Ok(msg) = self.rx.try_recv() {
                if !self.handle(msg) {
                    return;
                }
            }
            if self.failed {
                self.wake.wait(INFINITE);
            } else if self.playing {
                self.clock.wait(&self.wake);
                self.tick();
            } else {
                if self.needs_redraw && self.has_frame {
                    self.present_current();
                }
                // Paused or ended: sleep until a command arrives. No CPU, no GPU.
                self.wake.wait(INFINITE);
            }
        }
    }

    /// Returns `false` on shutdown.
    fn handle(&mut self, msg: Msg) -> bool {
        // SAFETY (all engine calls below): the engine is alive and used from its owner thread.
        match msg {
            Msg::Shutdown => return false,
            Msg::Play if !self.failed => {
                if let Err(e) = unsafe { self.engine.Play() } {
                    self.fail(platform("resuming playback", &e));
                } else {
                    self.playing = true;
                    self.next_due = None;
                    self.shared.playing.store(true, Ordering::Relaxed);
                }
            }
            Msg::Pause if !self.failed => {
                if let Err(e) = unsafe { self.engine.Pause() } {
                    self.fail(platform("pausing playback", &e));
                } else {
                    self.set_stopped();
                }
            }
            Msg::Play | Msg::Pause => {}
            Msg::Volume(volume) => {
                self.options.volume = volume;
                let _ = unsafe { self.engine.SetVolume(f64::from(volume)) };
                self.apply_audio_selection();
            }
            Msg::Fit(fit) => {
                if fit != self.options.fit {
                    self.options.fit = fit;
                    self.needs_redraw = true;
                }
            }
            Msg::Resize(width, height) => match self.gfx.resize(width, height) {
                Ok(()) => self.needs_redraw = true,
                Err(e) => {
                    let error = self
                        .gfx
                        .device_lost(e.code())
                        .unwrap_or_else(|| device_error("resizing the swapchain", &e));
                    self.fail(error);
                }
            },
            Msg::Engine { event, param1, param2 } => self.on_engine_event(event, param1, param2),
        }
        true
    }

    fn on_engine_event(&mut self, event: MF_MEDIA_ENGINE_EVENT, param1: usize, param2: u32) {
        match event {
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                self.metadata_loaded = true;
                self.update_video_size();
                // SAFETY: valid engine.
                let (has_video, has_audio) =
                    unsafe { (self.engine.HasVideo().as_bool(), self.engine.HasAudio().as_bool()) };
                tracing::debug!(?self.video_size, has_video, has_audio, "video metadata loaded");
                if !has_video {
                    self.fail(VideoError::UnsupportedFormat {
                        reason: "the file has no playable video stream".into(),
                        hresult: HResult::default(),
                    });
                    return;
                }
                self.apply_audio_selection();
            }
            MF_MEDIA_ENGINE_EVENT_FORMATCHANGE => {
                self.update_video_size();
                self.needs_redraw = true;
            }
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY => tracing::debug!("first frame ready"),
            MF_MEDIA_ENGINE_EVENT_PLAYING => tracing::debug!("engine playing"),
            MF_MEDIA_ENGINE_EVENT_PAUSE => tracing::debug!("engine paused"),
            MF_MEDIA_ENGINE_EVENT_ENDED => {
                // With looping on, the engine seeks back by itself and keeps playing.
                if !self.options.looping {
                    tracing::debug!("video ended");
                    self.set_stopped();
                }
            }
            MF_MEDIA_ENGINE_EVENT_ERROR => {
                let hr = HRESULT(param2 as i32);
                let error = self.gfx.device_lost(hr).unwrap_or_else(|| engine_error(param1, hr));
                self.fail(error);
            }
            MF_MEDIA_ENGINE_EVENT_RESOURCELOST => {
                let error = self.gfx.device_lost(HRESULT(param2 as i32)).unwrap_or(
                    VideoError::DeviceLost {
                        message: "the media engine lost its resources".into(),
                        hresult: HResult(param2 as i32),
                    },
                );
                self.fail(error);
            }
            MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR => {
                // Typically audio output problems (no audio endpoint); video keeps playing.
                tracing::warn!("stream rendering error: {}", HRESULT(param2 as i32).message());
            }
            _ => {}
        }
    }

    fn update_video_size(&mut self) {
        let (mut w, mut h) = (0u32, 0u32);
        // SAFETY: valid out-pointers.
        if unsafe { self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) }.is_err()
            || w == 0
            || h == 0
        {
            return;
        }
        // Non-square pixels (anamorphic video): fit using the display aspect ratio.
        let (mut ax, mut ay) = (0u32, 0u32);
        // SAFETY: valid out-pointers.
        let display = if unsafe { self.engine.GetVideoAspectRatio(Some(&mut ax), Some(&mut ay)) }
            .is_ok()
            && ax > 0
            && ay > 0
            && u64::from(ax) * u64::from(h) != u64::from(ay) * u64::from(w)
        {
            ((u64::from(h) * u64::from(ax) / u64::from(ay)) as u32, h)
        } else {
            (w, h)
        };
        self.video_size = Some((w, h));
        self.display_size = Some(display);
        *self.shared.video_size.lock().unwrap_or_else(PoisonError::into_inner) = Some((w, h));
    }

    /// Selects audio streams only while the volume is above zero, so a muted wallpaper does
    /// not decode audio at all.
    fn apply_audio_selection(&mut self) {
        if !self.metadata_loaded {
            return;
        }
        let want = self.options.volume > 0.0;
        if self.audio_selected == Some(want) {
            return;
        }
        // SAFETY: valid engine; PROPVARIANTs are cleared after use.
        let result = unsafe {
            (|| -> windows::core::Result<bool> {
                let count = self.engine_ex.GetNumberOfStreams()?;
                let mut changed = false;
                for i in 0..count {
                    let Ok(mut value) = self.engine_ex.GetStreamAttribute(i, &MF_MT_MAJOR_TYPE)
                    else {
                        continue;
                    };
                    let inner = &value.Anonymous.Anonymous;
                    let is_audio = inner.vt == VT_CLSID
                        && !inner.Anonymous.puuid.is_null()
                        && *inner.Anonymous.puuid == MFMediaType_Audio;
                    let _ = PropVariantClear(&mut value);
                    if is_audio {
                        self.engine_ex.SetStreamSelection(i, want)?;
                        changed = true;
                    }
                }
                if changed {
                    self.engine_ex.ApplyStreamSelections()?;
                }
                Ok(changed)
            })()
        };
        match result {
            Ok(changed) => {
                if changed {
                    tracing::debug!(selected = want, "audio stream selection changed");
                }
                self.audio_selected = Some(want);
            }
            Err(e) => tracing::warn!("changing the audio stream selection failed: {e}"),
        }
    }

    fn tick(&mut self) {
        let mut pts = 0i64;
        // Called through the vtable to tell S_OK (new frame) from S_FALSE (no new frame); the
        // generated wrapper maps both to Ok.
        // SAFETY: valid engine and out-pointer.
        let hr = unsafe {
            (Interface::vtable(&self.engine).OnVideoStreamTick)(
                Interface::as_raw(&self.engine),
                &mut pts,
            )
        };
        if hr == S_OK {
            if self.last_pts.is_some_and(|last| pts < last) {
                self.shared.loops.fetch_add(1, Ordering::Relaxed);
                let gap_ms = self.last_present.map(|t| t.elapsed().as_secs_f64() * 1000.0);
                tracing::debug!(pts, ?gap_ms, "video looped");
            }
            self.last_pts = Some(pts);
            self.has_frame = true;
            if self.throttled() && !self.needs_redraw {
                return;
            }
            self.present_current();
        } else if self.needs_redraw && self.has_frame {
            self.present_current();
        }
    }

    /// FPS limit: whether this frame should be skipped.
    fn throttled(&mut self) -> bool {
        if self.options.fps_limit == 0 {
            return false;
        }
        let interval = Duration::from_secs_f64(1.0 / f64::from(self.options.fps_limit));
        let slack = Duration::from_millis(2);
        let now = Instant::now();
        match self.next_due {
            Some(due) if now + slack < due => true,
            Some(due) => {
                let next = due + interval;
                self.next_due = Some(if next + slack < now { now + interval } else { next });
                false
            }
            None => {
                self.next_due = Some(now + interval);
                false
            }
        }
    }

    /// Transfers the engine's current frame into the back buffer and presents it.
    fn present_current(&mut self) {
        let Some(display) = self.display_size else { return };
        let (width, height) = (self.gfx.width, self.gfx.height);
        let rects = fit::compute(display, (width, height), self.options.fit);
        let src = MFVideoNormalizedRect {
            left: rects.src[0],
            top: rects.src[1],
            right: rects.src[2],
            bottom: rects.src[3],
        };
        let dst = RECT {
            left: rects.dst[0],
            top: rects.dst[1],
            right: rects.dst[2],
            bottom: rects.dst[3],
        };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: valid swapchain/engine; the back buffer reference is dropped before Present
        // and before any ResizeBuffers.
        unsafe {
            let back: ID3D11Texture2D = match self.gfx.swapchain.GetBuffer(0) {
                Ok(back) => back,
                Err(e) => {
                    let error = self
                        .gfx
                        .device_lost(e.code())
                        .unwrap_or_else(|| device_error("getting the back buffer", &e));
                    self.fail(error);
                    return;
                }
            };
            if let Err(e) = self.engine.TransferVideoFrame(&back, Some(&src), &dst, Some(&black)) {
                drop(back);
                if let Some(error) = self.gfx.device_lost(e.code()) {
                    self.fail(error);
                } else {
                    // Transient (e.g. no frame decoded yet after a seek); try again next tick.
                    tracing::debug!("TransferVideoFrame failed: {e}");
                }
                return;
            }
            drop(back);
            let hr = self.gfx.swapchain.Present(1, DXGI_PRESENT(0));
            if hr.is_err() {
                let error = self.gfx.device_lost(hr).unwrap_or_else(|| VideoError::Device {
                    context: "presenting a frame",
                    message: hr.message(),
                    hresult: HResult(hr.0),
                });
                self.fail(error);
                return;
            }
        }
        self.needs_redraw = false;
        self.last_present = Some(Instant::now());
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
    }

    fn set_stopped(&mut self) {
        self.playing = false;
        self.shared.playing.store(false, Ordering::Relaxed);
    }

    fn fail(&mut self, error: VideoError) {
        self.failed = true;
        self.set_stopped();
        // SAFETY: valid engine; stop decoding work after a fatal error.
        let _ = unsafe { self.engine.Pause() };
        self.shared.set_error(error);
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: Shutdown releases the engine's resources and its reference to the callback.
        let _ = unsafe { self.engine.Shutdown() };
    }
}

// ---------------------------------------------------------------------------------------------
// Error mapping
// ---------------------------------------------------------------------------------------------

fn platform(context: &'static str, e: &windows::core::Error) -> VideoError {
    VideoError::Platform { context, message: e.message(), hresult: HResult(e.code().0) }
}

fn device_error(context: &'static str, e: &windows::core::Error) -> VideoError {
    VideoError::Device { context, message: e.message(), hresult: HResult(e.code().0) }
}

fn describe(hr: HRESULT) -> String {
    match hr {
        MF_E_TOPO_CODEC_NOT_FOUND => {
            "no decoder is installed for this codec (HEVC, AV1 and VP9 may need the \
                                      video extensions from the Microsoft Store)"
                .into()
        }
        MF_E_UNSUPPORTED_BYTESTREAM_TYPE => "unsupported container format".into(),
        MF_E_INVALIDMEDIATYPE => "unsupported media type".into(),
        _ => hr.message(),
    }
}

fn source_error(e: &windows::core::Error) -> VideoError {
    match e.code() {
        hr @ (MF_E_TOPO_CODEC_NOT_FOUND
        | MF_E_UNSUPPORTED_BYTESTREAM_TYPE
        | MF_E_INVALIDMEDIATYPE) => {
            VideoError::UnsupportedFormat { reason: describe(hr), hresult: HResult(hr.0) }
        }
        _ => platform("opening the video source", e),
    }
}

fn engine_error(code: usize, hr: HRESULT) -> VideoError {
    let hresult = HResult(hr.0);
    let reason = describe(hr);
    match i32::try_from(code).unwrap_or_default() {
        c if c == MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0 => {
            VideoError::UnsupportedFormat { reason, hresult }
        }
        c if c == MF_MEDIA_ENGINE_ERR_DECODE.0 => VideoError::Decode { reason, hresult },
        _ if matches!(hr, MF_E_TOPO_CODEC_NOT_FOUND | MF_E_UNSUPPORTED_BYTESTREAM_TYPE) => {
            VideoError::UnsupportedFormat { reason, hresult }
        }
        _ => VideoError::Platform { context: "playing the video", message: reason, hresult },
    }
}
