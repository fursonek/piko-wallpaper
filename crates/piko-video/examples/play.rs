//! Plays a video into a plain Win32 window, for manual testing and measurements.
//!
//! ```text
//! cargo run -p piko-video --example play -- <file> [--fit cover|contain|stretch|center]
//!     [--seconds N] [--volume 0..1] [--fps N] [--gpu display|low|high] [--size WxH]
//!     [--pause-test] [--no-loop] [--reopen N] [--screenshots DIR]
//! ```
//!
//! Plays for `--seconds` (default 10) and prints frame/loop counts and process CPU usage.
//! `--pause-test` then pauses for 5 s (measuring CPU and checking that no frames are presented),
//! resizes the window and switches to `contain` while paused (one redraw expected), and resumes
//! for 3 s. `--screenshots DIR` captures the window's screen area as BMP files at each step.

#[cfg(not(windows))]
fn main() {
    eprintln!("the play example only runs on Windows");
}

#[cfg(windows)]
fn main() {
    win::main();
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use piko_video::{FitMode, GpuPreference, VideoOptions, VideoPlayer, VideoStats};
    use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, ClientToScreen,
        CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::Win32::System::WindowsProgramming::QueryProcessCycleTime;
    use windows::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
        DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, IDC_ARROW, LoadCursorW, MSG,
        PostQuitMessage, RegisterClassW, SWP_NOMOVE, SWP_NOZORDER, SetTimer, SetWindowPos,
        TranslateMessage, WM_DESTROY, WM_SIZE, WM_TIMER, WNDCLASSW, WS_EX_TOPMOST,
        WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows::core::{HSTRING, w};

    thread_local! {
        static PLAYER: RefCell<Option<VideoPlayer>> = const { RefCell::new(None) };
    }

    struct Args {
        file: PathBuf,
        options: VideoOptions,
        seconds: f64,
        size: (i32, i32),
        pause_test: bool,
        reopen: u32,
        screenshots: Option<PathBuf>,
    }

    fn parse_args() -> Args {
        let mut it = std::env::args().skip(1);
        let mut args = Args {
            file: PathBuf::new(),
            options: VideoOptions::default(),
            seconds: 10.0,
            size: (1280, 720),
            pause_test: false,
            reopen: 0,
            screenshots: None,
        };
        let usage = || -> ! {
            eprintln!(
                "usage: play <file> [--fit cover|contain|stretch|center] [--seconds N] [--volume V] [--fps N] \
                 [--gpu display|low|high] [--size WxH] [--pause-test] [--no-loop] [--reopen N] [--screenshots DIR]"
            );
            std::process::exit(2)
        };
        while let Some(arg) = it.next() {
            let mut value = || it.next().unwrap_or_else(|| usage());
            match arg.as_str() {
                "--fit" => {
                    args.options.fit = match value().as_str() {
                        "cover" => FitMode::Cover,
                        "contain" => FitMode::Contain,
                        "stretch" => FitMode::Stretch,
                        "center" => FitMode::Center,
                        _ => usage(),
                    }
                }
                "--seconds" => args.seconds = value().parse().unwrap_or_else(|_| usage()),
                "--volume" => args.options.volume = value().parse().unwrap_or_else(|_| usage()),
                "--fps" => args.options.fps_limit = value().parse().unwrap_or_else(|_| usage()),
                "--gpu" => {
                    args.options.gpu = match value().as_str() {
                        "display" => GpuPreference::Display,
                        "low" => GpuPreference::LowPower,
                        "high" => GpuPreference::HighPerformance,
                        _ => usage(),
                    }
                }
                "--size" => {
                    let v = value();
                    let (w, h) = v.split_once('x').unwrap_or_else(|| usage());
                    args.size = (
                        w.parse().unwrap_or_else(|_| usage()),
                        h.parse().unwrap_or_else(|_| usage()),
                    );
                }
                "--pause-test" => args.pause_test = true,
                "--no-loop" => args.options.looping = false,
                "--reopen" => args.reopen = value().parse().unwrap_or_else(|_| usage()),
                "--screenshots" => args.screenshots = Some(PathBuf::from(value())),
                s if s.starts_with("--") => usage(),
                _ => args.file = PathBuf::from(arg),
            }
        }
        if args.file.as_os_str().is_empty() {
            usage();
        }
        args
    }

    /// Process CPU time (user + kernel).
    fn cpu_time() -> Duration {
        let (mut c, mut e, mut k, mut u) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: valid out-pointers; pseudo handle of the current process.
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }
            .expect("GetProcessTimes");
        let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        Duration::from_nanos((ticks(k) + ticks(u)) * 100)
    }

    /// Process CPU cycles (cycle-accurate, unlike the tick-sampled `GetProcessTimes`, which
    /// misses short bursts such as one wake-up per frame).
    fn cpu_cycles() -> u64 {
        let mut cycles = 0;
        // SAFETY: valid out-pointer.
        unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) }
            .expect("QueryProcessCycleTime");
        cycles
    }

    /// Time-stamp-counter frequency (the unit of the cycle counts), measured once.
    fn tsc_hz() -> f64 {
        static HZ: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        *HZ.get_or_init(|| {
            // SAFETY: rdtsc has no preconditions on x86_64.
            let t0 = (Instant::now(), unsafe { core::arch::x86_64::_rdtsc() });
            std::thread::sleep(Duration::from_millis(250));
            // SAFETY: as above.
            let t1 = (Instant::now(), unsafe { core::arch::x86_64::_rdtsc() });
            (t1.1 - t0.1) as f64 / (t1.0 - t0.0).as_secs_f64()
        })
    }

    #[derive(Clone, Copy)]
    struct Sample {
        at: Instant,
        cpu: Duration,
        cycles: u64,
        stats: VideoStats,
    }

    fn sample() -> Sample {
        Sample {
            at: Instant::now(),
            cpu: cpu_time(),
            cycles: cpu_cycles(),
            stats: with_player(|p| p.stats()).unwrap_or_default(),
        }
    }

    fn report(label: &str, a: Sample, b: Sample) {
        let wall = (b.at - a.at).as_secs_f64();
        let cpu = (b.cycles - a.cycles) as f64 / tsc_hz();
        let sampled = (b.cpu - a.cpu).as_secs_f64();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let frames = b.stats.frames_presented - a.stats.frames_presented;
        println!(
            "[{label}] {wall:.2}s: frames={frames} ({:.1} fps), loops={}, cpu={:.2}% of one core ({:.3}% of all {cores} threads; tick-sampled {:.2}%)",
            frames as f64 / wall,
            b.stats.loops - a.stats.loops,
            cpu / wall * 100.0,
            cpu / wall * 100.0 / cores,
            sampled / wall * 100.0,
        );
    }

    fn with_player<R>(f: impl FnOnce(&VideoPlayer) -> R) -> Option<R> {
        PLAYER.with(|p| p.try_borrow().ok().and_then(|p| p.as_ref().map(f)))
    }

    fn client_size(hwnd: HWND) -> (u32, u32) {
        let mut r = RECT::default();
        // SAFETY: valid out-pointer.
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        ((r.right - r.left) as u32, (r.bottom - r.top) as u32)
    }

    fn set_client_size(hwnd: HWND, w: i32, h: i32) {
        let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
        // SAFETY: plain window calls with valid arguments.
        unsafe {
            let _ = AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, false, WS_EX_TOPMOST);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOMOVE | SWP_NOZORDER,
            );
        }
    }

    /// Captures the window's client area from the screen (what is actually displayed).
    fn screenshot(hwnd: HWND, path: &Path) {
        let (w, h) = client_size(hwnd);
        let (w, h) = (w as i32, h as i32);
        let mut origin = POINT::default();
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // SAFETY: standard GDI capture; all objects are released below.
        unsafe {
            let _ = ClientToScreen(hwnd, &mut origin);
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp.into());
            let _ = BitBlt(mem, 0, 0, w, h, Some(screen), origin.x, origin.y, SRCCOPY | CAPTUREBLT);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
        }
        // Average brightness, a quick "not black" check.
        let mean = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum::<u64>() as f64
            / (f64::from(w) * f64::from(h) * 3.0);
        let mut file = Vec::with_capacity(54 + pixels.len());
        let size = 54 + pixels.len() as u32;
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&size.to_le_bytes());
        file.extend_from_slice(&0u32.to_le_bytes());
        file.extend_from_slice(&54u32.to_le_bytes());
        file.extend_from_slice(&40u32.to_le_bytes());
        file.extend_from_slice(&w.to_le_bytes());
        file.extend_from_slice(&(-h).to_le_bytes());
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&32u16.to_le_bytes());
        file.extend_from_slice(&[0u8; 24]);
        file.extend_from_slice(&pixels);
        std::fs::write(path, file).expect("writing screenshot");
        println!("screenshot {} ({w}x{h}, mean brightness {mean:.1}/255)", path.display());
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_SIZE => {
                let (w, h) = ((lparam.0 & 0xFFFF) as u32, ((lparam.0 >> 16) & 0xFFFF) as u32);
                with_player(|p| p.resize(w, h));
                LRESULT(0)
            }
            WM_DESTROY => {
                // SAFETY: trivial.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            // SAFETY: default handling.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Step {
        Playing,
        Paused,
        ResizedWhilePaused,
        Resumed,
        Done,
    }

    pub fn main() {
        tracing_subscriber::fmt()
            .with_env_filter(
                std::env::var("RUST_LOG").unwrap_or_else(|_| "piko_video=debug".into()),
            )
            .init();
        let args = parse_args();
        tsc_hz();
        if let Some(dir) = &args.screenshots {
            std::fs::create_dir_all(dir).expect("creating the screenshot directory");
        }

        // SAFETY: standard window creation on this thread.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).expect("GetModuleHandleW");
            let class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("PikoVideoPlay"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let mut r = RECT { left: 0, top: 0, right: args.size.0, bottom: args.size.1 };
            let _ = AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, false, WS_EX_TOPMOST);
            CreateWindowExW(
                WS_EX_TOPMOST,
                w!("PikoVideoPlay"),
                &HSTRING::from(format!("piko-video: {}", args.file.display())),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                r.right - r.left,
                r.bottom - r.top,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .expect("CreateWindowExW")
        };

        // Open/drop cycles (as the daemon does when switching wallpapers).
        for i in 0..args.reopen {
            let t = Instant::now();
            let player =
                VideoPlayer::open(hwnd.0 as isize, &args.file, args.options).expect("open");
            let open_ms = t.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(Duration::from_millis(400));
            let frames = player.stats().frames_presented;
            let t = Instant::now();
            drop(player);
            println!(
                "reopen {i}: open {open_ms:.1} ms, frames after 400 ms {frames}, drop {:.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
        }

        let opened = Instant::now();
        let player = match VideoPlayer::open(hwnd.0 as isize, &args.file, args.options) {
            Ok(player) => player,
            Err(e) => {
                eprintln!("open failed: {e}");
                // SAFETY: our window.
                let _ = unsafe { DestroyWindow(hwnd) };
                std::process::exit(1);
            }
        };
        println!("opened in {:.1} ms", opened.elapsed().as_secs_f64() * 1000.0);
        PLAYER.with(|p| *p.borrow_mut() = Some(player));
        // SAFETY: 100 ms script timer on our window.
        unsafe { SetTimer(Some(hwnd), 1, 100, None) };

        let start = Instant::now();
        let mut step = Step::Playing;
        let mut step_started = start;
        let mut marks: Vec<(&'static str, Sample)> = Vec::new();
        let mut first_frame_logged = false;
        let mut msg = MSG::default();
        // SAFETY: standard message loop.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            if msg.message == WM_TIMER {
                let now = Instant::now();
                let t = (now - step_started).as_secs_f64();
                if let Some(Some(error)) = with_player(|p| p.take_error()) {
                    println!("playback error: {error}");
                    step = Step::Done;
                }
                if !first_frame_logged
                    && with_player(|p| p.stats().frames_presented).unwrap_or(0) > 0
                {
                    first_frame_logged = true;
                    println!(
                        "first frame within {:.0} ms of open, video size {:?}",
                        (now - opened).as_secs_f64() * 1000.0,
                        with_player(|p| p.video_size()).flatten()
                    );
                }
                let shot = |name: &str| {
                    if let Some(dir) = &args.screenshots {
                        screenshot(hwnd, &dir.join(name));
                    }
                };
                let mark =
                    |marks: &mut Vec<(&'static str, Sample)>, name| marks.push((name, sample()));
                let find = |marks: &Vec<(&'static str, Sample)>, name| {
                    marks.iter().find(|m| m.0 == name).map(|m| m.1)
                };
                match step {
                    Step::Playing => {
                        if t >= 1.0 && find(&marks, "play_start").is_none() {
                            mark(&mut marks, "play_start");
                        }
                        if t >= 1.5 && find(&marks, "shot_play").is_none() {
                            mark(&mut marks, "shot_play");
                            shot("1_playing.bmp");
                        }
                        if t >= args.seconds {
                            mark(&mut marks, "play_end");
                            report(
                                "playing",
                                find(&marks, "play_start").unwrap(),
                                find(&marks, "play_end").unwrap(),
                            );
                            if args.pause_test {
                                with_player(|p| p.pause()).unwrap().expect("pause");
                                step = Step::Paused;
                                step_started = now;
                            } else {
                                step = Step::Done;
                            }
                        }
                    }
                    Step::Paused => {
                        if t >= 0.5 && find(&marks, "pause_start").is_none() {
                            mark(&mut marks, "pause_start");
                        }
                        if t >= 5.5 {
                            mark(&mut marks, "pause_end");
                            report(
                                "paused",
                                find(&marks, "pause_start").unwrap(),
                                find(&marks, "pause_end").unwrap(),
                            );
                            shot("2_paused.bmp");
                            set_client_size(hwnd, 960, 720);
                            with_player(|p| p.set_fit(FitMode::Contain));
                            step = Step::ResizedWhilePaused;
                            step_started = now;
                        }
                    }
                    Step::ResizedWhilePaused => {
                        if t >= 1.0 {
                            mark(&mut marks, "resized");
                            let before = find(&marks, "pause_end").unwrap();
                            let after = find(&marks, "resized").unwrap();
                            println!(
                                "[paused+resize+contain] client={:?}, frames presented while paused after resize: {}",
                                client_size(hwnd),
                                after.stats.frames_presented - before.stats.frames_presented
                            );
                            shot("3_paused_resized_contain.bmp");
                            with_player(|p| p.play()).unwrap().expect("play");
                            step = Step::Resumed;
                            step_started = now;
                        }
                    }
                    Step::Resumed => {
                        if t >= 0.5 && find(&marks, "resume_start").is_none() {
                            mark(&mut marks, "resume_start");
                        }
                        if t >= 3.5 {
                            mark(&mut marks, "resume_end");
                            report(
                                "resumed",
                                find(&marks, "resume_start").unwrap(),
                                find(&marks, "resume_end").unwrap(),
                            );
                            shot("4_resumed.bmp");
                            step = Step::Done;
                        }
                    }
                    Step::Done => {}
                }
                if step == Step::Done {
                    let total = with_player(|p| p.stats()).unwrap_or_default();
                    println!("total: {total:?}, elapsed {:.1}s", start.elapsed().as_secs_f64());
                    // Drop the player before the window goes away.
                    let dropped = Instant::now();
                    PLAYER.with(|p| p.borrow_mut().take());
                    println!(
                        "player dropped in {:.1} ms",
                        dropped.elapsed().as_secs_f64() * 1000.0
                    );
                    // SAFETY: our window.
                    let _ = unsafe { DestroyWindow(hwnd) };
                }
                continue;
            }
            // SAFETY: standard message dispatch.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
