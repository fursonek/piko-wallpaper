//! Windows backend: Media Foundation `IMFMediaEngine` (frame-server mode, D3D11 hardware
//! decoding) presenting into flip-model DXGI swapchains on the callers' windows.
//!
//! See the crate documentation for the design and threading model.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use piko_core::FitMode;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, RECT, S_OK};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_9_3,
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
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
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
    SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsWindow};
use windows::core::{BSTR, HRESULT, HSTRING, Interface, PCWSTR, implement, s, w};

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

/// One window showing a video. Every window that shows the same file on the same GPU is an
/// output of one [`Source`], which decodes the file once for all of them.
pub(crate) struct Player {
    source: Arc<Source>,
    id: u64,
    output: Arc<OutputShared>,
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
        // SAFETY: plain DXGI factory creation and adapter enumeration.
        let adapter = unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(|e| device_error("creating a DXGI factory", &e))?;
            pick_adapter(&factory, hwnd, options.gpu)
        };
        let key = SourceKey {
            path: path.to_path_buf(),
            looping: options.looping,
            adapter: adapter.as_ref().map_or(0, adapter_luid),
        };
        let source = {
            let mut sources = SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
            sources.retain(|(_, source)| source.strong_count() > 0);
            let running = sources
                .iter()
                .filter(|(k, _)| *k == key)
                .filter_map(|(_, source)| source.upgrade())
                .find(|source| !source.shared.failed.load(Ordering::Relaxed));
            match running {
                Some(source) => source,
                None => {
                    let source = Arc::new(Source::start(adapter.as_ref(), path, options)?);
                    sources.push((key, Arc::downgrade(&source)));
                    source
                }
            }
        };
        let (id, output) = source.attach(hwnd, options)?;
        Ok(Self { source, id, output })
    }

    pub(crate) fn play(&self) -> Result<(), VideoError> {
        self.source.send(Msg::Play(self.id))
    }

    pub(crate) fn pause(&self) -> Result<(), VideoError> {
        self.source.send(Msg::Pause(self.id))
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        let _ = self.source.send(Msg::Volume(volume));
    }

    pub(crate) fn set_fit(&self, fit: FitMode) {
        let _ = self.source.send(Msg::Fit(self.id, fit));
    }

    pub(crate) fn set_fps_limit(&self, fps: u32) {
        let _ = self.source.send(Msg::FpsLimit(self.id, fps));
    }

    pub(crate) fn resize(&self, width: u32, height: u32) {
        let _ = self.source.send(Msg::Resize(self.id, width, height));
    }

    pub(crate) fn video_size(&self) -> Option<(u32, u32)> {
        *self.source.shared.video_size.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The source's error, handed to each of its windows once.
    pub(crate) fn take_error(&self) -> Option<VideoError> {
        if self.output.error_taken.load(Ordering::Relaxed) {
            return None;
        }
        let error = self.source.shared.error.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if error.is_some() {
            self.output.error_taken.store(true, Ordering::Relaxed);
        }
        error
    }

    pub(crate) fn stats(&self) -> VideoStats {
        VideoStats {
            frames_presented: self.output.frames.load(Ordering::Relaxed),
            loops: self.source.shared.loops.load(Ordering::Relaxed),
            playing: self.output.playing.load(Ordering::Relaxed),
            position: Duration::from_nanos(
                self.source.shared.position.load(Ordering::Relaxed).saturating_mul(100),
            ),
        }
    }

    pub(crate) fn snapshot(&self) -> Result<Vec<u8>, VideoError> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.source.send(Msg::Snapshot(self.id, reply))?;
        answer.recv().map_err(|_| VideoError::Stopped)?
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Wait until the swapchain on this window is released: the window may be destroyed
        // right after this returns. Dropping `source` afterwards stops the decoder when this
        // was its last window.
        let (done, detached) = mpsc::sync_channel(1);
        if self.source.send(Msg::Detach(self.id, done)).is_ok() {
            let _ = detached.recv();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Sources: one decoder per file and GPU
// ---------------------------------------------------------------------------------------------

/// What makes two windows able to share a decoder.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceKey {
    path: PathBuf,
    looping: bool,
    /// LUID of the preferred adapter, `0` for the system default.
    adapter: i64,
}

/// Sources that are running, so a second window with the same file joins the first one.
static SOURCES: Mutex<Vec<(SourceKey, Weak<Source>)>> = Mutex::new(Vec::new());

/// A decoder and its render thread, shared by every window that shows the file.
struct Source {
    tx: Sender<Msg>,
    wake: Arc<Event>,
    shared: Arc<Shared>,
    /// For creating swapchains on the threads that own the windows.
    device: SharedDevice,
    next_id: AtomicU64,
    thread: Option<JoinHandle<()>>,
    /// Disconnects once the render thread has released the engine, swapchains and device.
    released: Mutex<Receiver<()>>,
}

impl Source {
    fn start(
        adapter: Option<&IDXGIAdapter1>,
        path: &Path,
        options: VideoOptions,
    ) -> Result<Self, VideoError> {
        // SAFETY: plain device creation with a valid (or no) adapter.
        let device = unsafe { create_video_device(adapter)? };
        let wake = Arc::new(Event::new()?);
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (released_tx, released_rx) = mpsc::sync_channel::<()>(0);
        let ctx = ThreadContext {
            device: SendCell(device.clone()),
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
                device: SharedDevice(device),
                next_id: AtomicU64::new(0),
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

    /// Adds `hwnd` as an output. Creates its swapchain here, on the thread that owns the
    /// window, which is the thread DXGI expects.
    fn attach(
        &self,
        hwnd: HWND,
        options: VideoOptions,
    ) -> Result<(u64, Arc<OutputShared>), VideoError> {
        // SAFETY: the device is alive and `hwnd` was checked by the caller.
        let (swapchain, width, height) = unsafe { create_swapchain(&self.device.0, hwnd)? };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let shared = Arc::new(OutputShared::default());
        let output = NewOutput {
            id,
            swapchain: SendCell(swapchain),
            width,
            height,
            fit: options.fit,
            fps_limit: options.fps_limit,
            volume: options.volume,
            shared: shared.clone(),
        };
        let (done, attached) = mpsc::sync_channel(1);
        self.send(Msg::Attach(Box::new(output), done))?;
        attached.recv().map_err(|_| VideoError::Stopped)?;
        Ok((id, shared))
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.send(Msg::Shutdown);
        // Wait until every graphics and media object is released. The render thread then only
        // runs the final `MFShutdown`/`CoUninitialize` (MFShutdown alone can take ~200 ms), so
        // it is detached instead of joined.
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
    /// Set together with `error`; a failed source takes no new windows.
    failed: AtomicBool,
    video_size: Mutex<Option<(u32, u32)>>,
    loops: AtomicU64,
    /// Timestamp of the last frame decoded, in 100 ns units.
    position: AtomicU64,
}

impl Shared {
    /// Keeps the first error.
    fn set_error(&self, error: VideoError) {
        tracing::error!("video playback error: {error}");
        let mut slot = self.error.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(error);
        }
        self.failed.store(true, Ordering::Relaxed);
    }
}

/// What a window's handle can read about its output.
#[derive(Default)]
struct OutputShared {
    frames: AtomicU64,
    playing: AtomicBool,
    error_taken: AtomicBool,
}

/// A window to add to a source, with the swapchain already created for it.
struct NewOutput {
    id: u64,
    swapchain: SendCell<IDXGISwapChain1>,
    width: u32,
    height: u32,
    fit: FitMode,
    fps_limit: u32,
    volume: f32,
    shared: Arc<OutputShared>,
}

enum Msg {
    /// Answered once the output is in place.
    Attach(Box<NewOutput>, SyncSender<()>),
    /// Answered once the output's swapchain is released.
    Detach(u64, SyncSender<()>),
    Play(u64),
    Pause(u64),
    Volume(f32),
    Fit(u64, FitMode),
    FpsLimit(u64, u32),
    Resize(u64, u32, u32),
    Snapshot(u64, SyncSender<Result<Vec<u8>, VideoError>>),
    Engine {
        event: MF_MEDIA_ENGINE_EVENT,
        param1: usize,
        param2: u32,
    },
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

/// A one-shot timer that keeps its time: plain waits round up to the system tick, which can be
/// 15.6 ms, more than half a frame.
struct Timer(HANDLE);

impl Timer {
    /// `None` before Windows 10 1803, which has no high-resolution timers.
    fn new() -> Option<Self> {
        // SAFETY: an unnamed timer with default security.
        unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .ok()
        .map(Self)
    }

    /// Sleeps for `duration`, or until `wake` is signalled.
    fn sleep(&self, duration: Duration, wake: &Event) {
        // Negative: relative, in 100 ns units.
        let due = -i64::try_from(duration.as_nanos() / 100).unwrap_or(i64::MAX);
        // SAFETY: both handles are valid for the duration of the call.
        unsafe {
            if SetWaitableTimer(self.0, &due, 0, None, None, false).is_ok() {
                WaitForMultipleObjects(&[wake.0, self.0], false, INFINITE);
            }
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Moves free-threaded D3D11/DXGI objects to the render thread.
struct SendCell<T>(T);

// SAFETY: D3D11 devices and DXGI swapchains are free-threaded. The immediate context is only
// used by the render thread; the creating thread keeps no references to what it hands over.
unsafe impl<T> Send for SendCell<T> {}

/// The device of a source, used from the threads that own its windows to create swapchains.
struct SharedDevice(ID3D11Device);

// SAFETY: `ID3D11Device` is free-threaded; other threads only create swapchains with it and
// never touch the immediate context.
unsafe impl Send for SharedDevice {}
// SAFETY: as above.
unsafe impl Sync for SharedDevice {}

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
// D3D11 device and swapchains
// ---------------------------------------------------------------------------------------------

/// Creates the decoding device on `adapter`, or on the default adapter when that fails.
///
/// # Safety
/// `adapter` must be a valid adapter or `None`.
unsafe fn create_video_device(adapter: Option<&IDXGIAdapter1>) -> Result<ID3D11Device, VideoError> {
    let device_err =
        |context: &'static str| move |e: windows::core::Error| device_error(context, &e);
    // SAFETY: plain D3D11/DXGI calls on objects created here.
    unsafe {
        let device = match create_device(adapter) {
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
        let dxgi_device: IDXGIDevice = device.cast().map_err(device_err("querying IDXGIDevice"))?;
        if let Ok(dev1) = dxgi_device.cast::<IDXGIDevice1>() {
            let _ = dev1.SetMaximumFrameLatency(1);
        }
        if let Ok(desc) = dxgi_device.GetAdapter().and_then(|adapter| adapter.GetDesc()) {
            tracing::info!("piko-video using GPU: {}", wide_to_string(&desc.Description));
        }
        Ok(device)
    }
}

/// Creates a flip-model swapchain on `hwnd`, the size of its client area. Returns it with the
/// size it got.
///
/// # Safety
/// `device` must be valid; `hwnd` must be a window.
unsafe fn create_swapchain(
    device: &ID3D11Device,
    hwnd: HWND,
) -> Result<(IDXGISwapChain1, u32, u32), VideoError> {
    let device_err =
        |context: &'static str| move |e: windows::core::Error| device_error(context, &e);
    // SAFETY: plain DXGI object creation with valid arguments.
    unsafe {
        let dxgi_device: IDXGIDevice = device.cast().map_err(device_err("querying IDXGIDevice"))?;
        let adapter = dxgi_device.GetAdapter().map_err(device_err("querying the adapter"))?;
        let factory: IDXGIFactory2 =
            adapter.GetParent().map_err(device_err("querying the DXGI factory"))?;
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
        let swapchain = factory
            .CreateSwapChainForHwnd(device, hwnd, &desc, None, None)
            .map_err(device_err("creating the swapchain"))?;
        let _ =
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
        let actual = swapchain.GetDesc1().map_err(device_err("querying the swapchain"))?;
        Ok((swapchain, actual.Width, actual.Height))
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

/// The adapter's LUID as one number.
fn adapter_luid(adapter: &IDXGIAdapter1) -> i64 {
    // SAFETY: simple query on a valid adapter.
    unsafe { adapter.GetDesc1() }
        .map_or(0, |d| (i64::from(d.AdapterLuid.HighPart) << 32) | i64::from(d.AdapterLuid.LowPart))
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
    /// Fallback: `IDXGIOutput::WaitForVBlank` of the first window's monitor (commands wait for
    /// at most one refresh).
    VBlank(Option<IDXGIOutput>),
}

impl FrameClock {
    fn new() -> Self {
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
        }
        tracing::debug!("frame clock: output vblank");
        Self::VBlank(None)
    }

    /// Gives the vblank fallback an output to wait on, if it has none yet.
    fn adopt(&mut self, swapchain: &IDXGISwapChain1) {
        if let Self::VBlank(output @ None) = self {
            // SAFETY: valid swapchain.
            *output = unsafe { swapchain.GetContainingOutput() }.ok();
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
    device: SendCell<ID3D11Device>,
    path: PathBuf,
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
            // Everything the callers' windows depend on is gone: let `Drop` return.
            drop(released);
            mf_release();
        }
    }
    if com.is_ok() {
        // SAFETY: paired with the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
}

/// A window the source presents into.
struct Output {
    id: u64,
    swapchain: IDXGISwapChain1,
    /// The window's client area.
    window: (u32, u32),
    /// The swapchain's buffers, which the compositor stretches over the window: smaller than
    /// it when the video is scaled up (see [`fit::buffer_size`]).
    width: u32,
    height: u32,
    fit: FitMode,
    fps_limit: u32,
    /// Wanted by its window: playing, or paused with its last frame on screen.
    playing: bool,
    /// Draw the current frame again, also while paused (new window, new size or fit mode).
    needs_redraw: bool,
    next_due: Option<Instant>,
    shared: Arc<OutputShared>,
}

impl Output {
    /// The shortest time between two frames the FPS limit allows.
    fn min_interval(&self) -> Duration {
        match self.fps_limit {
            0 => Duration::ZERO,
            fps => Duration::from_secs_f64(1.0 / f64::from(fps)),
        }
    }

    /// FPS limit: whether this frame should be skipped.
    fn throttled(&mut self) -> bool {
        if self.fps_limit == 0 {
            return false;
        }
        let interval = self.min_interval();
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

    fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.shared.playing.store(playing, Ordering::Relaxed);
    }
}

struct Renderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    outputs: Vec<Output>,
    clock: FrameClock,
    /// Sleeps until shortly before the next frame, so the thread does not wake on every
    /// refresh of a high refresh rate monitor; `None` where unavailable.
    timer: Option<Timer>,
    engine: IMFMediaEngine,
    engine_ex: IMFMediaEngineEx,
    _manager: IMFDXGIDeviceManager,
    rx: Receiver<Msg>,
    wake: Arc<Event>,
    shared: Arc<Shared>,
    looping: bool,
    volume: f32,
    /// Where to seek once the file is open.
    start: Duration,
    /// The engine is playing: at least one output wants frames.
    playing: bool,
    /// Rendering stopped after a fatal error.
    failed: bool,
    metadata_loaded: bool,
    /// Natural size and display size (pixel aspect ratio applied).
    video_size: Option<(u32, u32)>,
    display_size: Option<(u32, u32)>,
    audio_selected: Option<bool>,
    last_pts: Option<i64>,
    /// Time between the last two frames of the video.
    frame_interval: Option<Duration>,
    /// When the last new frame was picked up.
    last_frame_at: Option<Instant>,
    /// The engine has produced at least one frame (the current frame can be redrawn).
    has_frame: bool,
}

impl Renderer {
    /// # Safety
    /// Must run on a thread with COM and Media Foundation initialised.
    unsafe fn new(ctx: ThreadContext) -> Result<Self, VideoError> {
        let ThreadContext { device, path, options, rx, tx, wake, shared, ready: _, released: _ } =
            ctx;
        let device = device.0;
        let mf_err = |context: &'static str| move |e: windows::core::Error| platform(context, &e);
        // SAFETY: standard Media Foundation setup with valid, live objects.
        unsafe {
            let context = device
                .GetImmediateContext()
                .map_err(|e| device_error("getting the device context", &e))?;
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)
                .map_err(mf_err("creating the DXGI device manager"))?;
            let manager: IMFDXGIDeviceManager = manager.ok_or(VideoError::Stopped)?;
            manager.ResetDevice(&device, token).map_err(mf_err("binding the D3D11 device"))?;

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

            // Playback starts when the first window is attached.
            let _ = engine.SetAutoPlay(false);
            let _ = engine.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC);
            engine.SetLoop(options.looping).map_err(mf_err("enabling looping"))?;
            let volume = options.volume.clamp(0.0, 1.0);
            let _ = engine.SetVolume(f64::from(volume));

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

            Ok(Self {
                device,
                context,
                outputs: Vec::new(),
                clock: FrameClock::new(),
                timer: Timer::new(),
                engine,
                engine_ex,
                _manager: manager,
                rx,
                wake,
                shared,
                looping: options.looping,
                volume,
                start: options.start,
                playing: false,
                failed: false,
                metadata_loaded: false,
                video_size: None,
                display_size: None,
                audio_selected: None,
                last_pts: None,
                frame_interval: None,
                last_frame_at: None,
                has_frame: false,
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
                if let (Some(timer), Some(rest)) = (&self.timer, self.until_next_frame()) {
                    timer.sleep(rest, &self.wake);
                    continue;
                }
                self.clock.wait(&self.wake);
                self.tick();
            } else {
                self.redraw_pending();
                // Paused or ended: sleep until a command arrives. No CPU, no GPU.
                self.wake.wait(INFINITE);
            }
        }
    }

    /// How long nothing can be due: until shortly before the next frame of the video, or of
    /// the FPS limit when that is slower. `None` when the frame clock should be watched now.
    fn until_next_frame(&self) -> Option<Duration> {
        if self.outputs.iter().any(|o| o.needs_redraw) {
            return None;
        }
        let last = self.last_frame_at?;
        let pace = self.outputs.iter().filter(|o| o.playing).map(Output::min_interval).min()?;
        let interval = self.frame_interval?.max(pace);
        // Wake a little early and let the frame clock pick the refresh to present on.
        let margin = (interval / 4).min(Duration::from_millis(8));
        let rest = (last + interval - margin).checked_duration_since(Instant::now())?;
        (rest >= Duration::from_millis(1)).then_some(rest)
    }

    /// Returns `false` on shutdown.
    fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Shutdown => return false,
            Msg::Attach(output, done) => {
                self.attach(*output);
                let _ = done.send(());
            }
            Msg::Detach(id, done) => {
                self.detach(id);
                let _ = done.send(());
            }
            Msg::Play(id) => {
                if let Some(output) = self.outputs.iter_mut().find(|o| o.id == id)
                    && !self.failed
                {
                    output.set_playing(true);
                    output.next_due = None;
                }
                self.update_engine();
            }
            Msg::Pause(id) => {
                if let Some(output) = self.outputs.iter_mut().find(|o| o.id == id) {
                    output.set_playing(false);
                }
                self.update_engine();
            }
            Msg::Volume(volume) => self.set_volume(volume),
            Msg::Fit(id, fit) => {
                if let Some(index) = self.outputs.iter().position(|o| o.id == id)
                    && self.outputs[index].fit != fit
                {
                    self.outputs[index].fit = fit;
                    self.outputs[index].needs_redraw = true;
                    self.size_buffers(index);
                }
            }
            Msg::FpsLimit(id, fps) => {
                if let Some(output) = self.outputs.iter_mut().find(|o| o.id == id) {
                    output.fps_limit = fps;
                    output.next_due = None;
                }
            }
            Msg::Resize(id, width, height) => self.resize(id, width, height),
            Msg::Snapshot(id, reply) => {
                let _ = reply.send(self.snapshot(id));
            }
            Msg::Engine { event, param1, param2 } => self.on_engine_event(event, param1, param2),
        }
        true
    }

    fn attach(&mut self, new: NewOutput) {
        let NewOutput { id, swapchain, width, height, fit, fps_limit, volume, shared } = new;
        let swapchain = swapchain.0;
        self.clock.adopt(&swapchain);
        let mut output = Output {
            id,
            swapchain,
            window: (width, height),
            width,
            height,
            fit,
            fps_limit,
            playing: false,
            needs_redraw: true,
            next_due: None,
            shared,
        };
        output.set_playing(!self.failed);
        self.outputs.push(output);
        self.size_buffers(self.outputs.len() - 1);
        self.set_volume(volume);
        self.update_engine();
    }

    fn detach(&mut self, id: u64) {
        self.outputs.retain(|o| o.id != id);
        // Nothing may keep the removed back buffers bound.
        // SAFETY: valid context, used from its owner thread.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
        self.update_engine();
    }

    fn resize(&mut self, id: u64, width: u32, height: u32) {
        let Some(index) = self.outputs.iter().position(|o| o.id == id) else { return };
        self.outputs[index].window = (width, height);
        self.size_buffers(index);
    }

    /// Gives an output's swapchain the buffer size its window, fit mode and video call for.
    fn size_buffers(&mut self, index: usize) {
        let output = &mut self.outputs[index];
        let (width, height) = match self.display_size {
            Some(video) => fit::buffer_size(video, output.window, output.fit),
            None => output.window,
        };
        if (width, height) == (output.width, output.height) || width == 0 || height == 0 {
            return;
        }
        // SAFETY: no back-buffer references are held between frames.
        let result = unsafe {
            self.context.ClearState();
            self.context.Flush();
            output.swapchain.ResizeBuffers(
                0,
                width,
                height,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )
        };
        match result {
            Ok(()) => {
                output.width = width;
                output.height = height;
                output.needs_redraw = true;
            }
            Err(e) => {
                let error = self
                    .device_lost(e.code())
                    .unwrap_or_else(|| device_error("resizing the swapchain", &e));
                self.fail(error);
            }
        }
    }

    /// Plays the engine while any output wants frames, pauses it otherwise.
    fn update_engine(&mut self) {
        if self.failed {
            return;
        }
        let wanted = self.outputs.iter().any(|o| o.playing);
        if wanted == self.playing {
            return;
        }
        // SAFETY: the engine is alive and used from its owner thread.
        let result = unsafe { if wanted { self.engine.Play() } else { self.engine.Pause() } };
        match result {
            Ok(()) => {
                self.playing = wanted;
                self.last_frame_at = None;
            }
            Err(e) => {
                let context = if wanted { "resuming playback" } else { "pausing playback" };
                self.fail(platform(context, &e));
            }
        }
    }

    fn set_volume(&mut self, volume: f32) {
        if volume == self.volume {
            return;
        }
        self.volume = volume;
        // SAFETY: valid engine.
        let _ = unsafe { self.engine.SetVolume(f64::from(volume)) };
        self.apply_audio_selection();
    }

    fn on_engine_event(&mut self, event: MF_MEDIA_ENGINE_EVENT, param1: usize, param2: u32) {
        match event {
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                self.metadata_loaded = true;
                self.update_video_size();
                for index in 0..self.outputs.len() {
                    self.size_buffers(index);
                }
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
                // Any seek leaves the decoder holding ~10% more video memory, so only when asked.
                if !self.start.is_zero() {
                    // SAFETY: valid engine.
                    if let Err(e) = unsafe { self.engine.SetCurrentTime(self.start.as_secs_f64()) }
                    {
                        tracing::debug!("cannot start at {:?}: {e}", self.start);
                    }
                }
            }
            MF_MEDIA_ENGINE_EVENT_FORMATCHANGE => {
                self.update_video_size();
                for index in 0..self.outputs.len() {
                    self.outputs[index].needs_redraw = true;
                    self.size_buffers(index);
                }
            }
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY => tracing::debug!("first frame ready"),
            MF_MEDIA_ENGINE_EVENT_PLAYING => tracing::debug!("engine playing"),
            MF_MEDIA_ENGINE_EVENT_PAUSE => tracing::debug!("engine paused"),
            MF_MEDIA_ENGINE_EVENT_ENDED => {
                // With looping on, the engine seeks back by itself and keeps playing.
                if !self.looping {
                    tracing::debug!("video ended");
                    self.set_stopped();
                }
            }
            MF_MEDIA_ENGINE_EVENT_ERROR => {
                let hr = HRESULT(param2 as i32);
                let error = self.device_lost(hr).unwrap_or_else(|| engine_error(param1, hr));
                self.fail(error);
            }
            MF_MEDIA_ENGINE_EVENT_RESOURCELOST => {
                let error =
                    self.device_lost(HRESULT(param2 as i32)).unwrap_or(VideoError::DeviceLost {
                        message: "the media engine lost its resources".into(),
                        hresult: HResult(param2 as i32),
                    });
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
        let want = self.volume > 0.0;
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
        let fresh = hr == S_OK;
        if fresh {
            match self.last_pts {
                Some(last) if pts < last => {
                    self.shared.loops.fetch_add(1, Ordering::Relaxed);
                    let gap_ms = self.last_frame_at.map(|t| t.elapsed().as_secs_f64() * 1000.0);
                    tracing::debug!(pts, ?gap_ms, "video looped");
                }
                Some(last) if pts > last => {
                    // PTS count 100 ns. A step longer than this is a stall, not the frame rate.
                    let step = Duration::from_nanos((pts - last) as u64 * 100);
                    if step <= Duration::from_millis(250) {
                        self.frame_interval = Some(step);
                    }
                }
                _ => {}
            }
            self.last_pts = Some(pts);
            self.shared.position.store(pts.max(0) as u64, Ordering::Relaxed);
            self.last_frame_at = Some(Instant::now());
            self.has_frame = true;
        }
        if !self.has_frame {
            return;
        }
        for index in 0..self.outputs.len() {
            if self.failed {
                return;
            }
            let output = &mut self.outputs[index];
            if output.needs_redraw || (fresh && output.playing && !output.throttled()) {
                self.present(index);
            }
        }
    }

    /// Draws the current frame into outputs that need it while the engine is paused.
    fn redraw_pending(&mut self) {
        if !self.has_frame {
            return;
        }
        for index in 0..self.outputs.len() {
            if self.failed {
                return;
            }
            if self.outputs[index].needs_redraw {
                self.present(index);
            }
        }
    }

    /// The current frame as `id`'s window shows it, read back from the GPU.
    fn snapshot(&self, id: u64) -> Result<Vec<u8>, VideoError> {
        let output = self.outputs.iter().find(|o| o.id == id).ok_or(VideoError::Stopped)?;
        let display = self.display_size.filter(|_| self.has_frame).ok_or(VideoError::NoFrame)?;
        let (width, height) = output.window;
        let rects = fit::compute(display, (width, height), output.fit);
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
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let error = |e: windows::core::Error| device_error("copying the current frame", &e);
        // SAFETY: valid device, context and engine, used from their owner thread; the mapped
        // memory is read within its pitch and released before returning.
        unsafe {
            let mut target = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut target)).map_err(error)?;
            let target = target.ok_or(VideoError::Stopped)?;
            self.engine
                .TransferVideoFrame(&target, Some(&src), &dst, Some(&black))
                .map_err(error)?;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut staging)).map_err(error)?;
            let staging = staging.ok_or(VideoError::Stopped)?;
            self.context.CopyResource(&staging, &target);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).map_err(error)?;
            let row = width as usize * 4;
            let mut pixels = Vec::with_capacity(row * height as usize);
            for y in 0..height as usize {
                let line = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(line, row));
            }
            self.context.Unmap(&staging, 0);
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
            Ok(pixels)
        }
    }

    /// Transfers the engine's current frame into an output's back buffer and presents it.
    fn present(&mut self, index: usize) {
        let Some(display) = self.display_size else { return };
        let output = &self.outputs[index];
        let rects = fit::compute(display, (output.width, output.height), output.fit);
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
        let failure = unsafe {
            match output.swapchain.GetBuffer::<ID3D11Texture2D>(0) {
                Err(e) => Some(
                    self.device_lost(e.code())
                        .unwrap_or_else(|| device_error("getting the back buffer", &e)),
                ),
                Ok(back) => {
                    let transferred =
                        self.engine.TransferVideoFrame(&back, Some(&src), &dst, Some(&black));
                    drop(back);
                    match transferred {
                        // Transient (e.g. no frame decoded yet after a seek); try again later.
                        Err(e) => match self.device_lost(e.code()) {
                            Some(error) => Some(error),
                            None => {
                                tracing::debug!("TransferVideoFrame failed: {e}");
                                return;
                            }
                        },
                        Ok(()) => {
                            let hr = output.swapchain.Present(1, DXGI_PRESENT(0));
                            hr.is_err().then(|| {
                                self.device_lost(hr).unwrap_or_else(|| VideoError::Device {
                                    context: "presenting a frame",
                                    message: hr.message(),
                                    hresult: HResult(hr.0),
                                })
                            })
                        }
                    }
                }
            }
        };
        if let Some(error) = failure {
            self.fail(error);
            return;
        }
        let output = &mut self.outputs[index];
        output.needs_redraw = false;
        output.shared.frames.fetch_add(1, Ordering::Relaxed);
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

    fn set_stopped(&mut self) {
        self.playing = false;
        for output in &mut self.outputs {
            output.set_playing(false);
        }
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
