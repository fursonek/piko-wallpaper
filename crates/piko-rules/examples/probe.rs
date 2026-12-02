//! Prints the probed system snapshot and the resulting decisions once a second.
//!
//! ```text
//! cargo run -p piko-rules --example probe -- [--count N] [--trace] [--apps a.exe,b.exe]
//! ```
//!
//! `--trace` lists every visible top-level window and how it was counted.

#[cfg(not(windows))]
fn main() {
    eprintln!("the probe is only implemented on Windows");
}

#[cfg(windows)]
fn main() {
    use std::time::{Duration, Instant};

    use piko_core::config::Playback;
    use piko_rules::RuleEngine;
    use piko_rules::probe::{self, ProbeOptions, Verdict};

    // The daemon is per-monitor DPI aware; the probe expects the same.
    // SAFETY: called once at startup before any window work.
    unsafe {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let mut count = u64::MAX;
    let mut trace = false;
    let mut apps = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--count" => count = args.next().and_then(|n| n.parse().ok()).expect("--count N"),
            "--trace" => trace = true,
            "--apps" => {
                apps = args.next().expect("--apps list").split(',').map(str::to_owned).collect()
            }
            other => panic!("unknown argument {other}"),
        }
    }

    let playback = Playback { pause_for_apps: apps, ..Playback::default() };
    let options = ProbeOptions::for_playback(&playback);
    let monitors = probe::monitors();
    println!("monitors:");
    for m in &monitors {
        println!("  {} {:?} ({}x{})", m.id, m.rect, m.rect.width(), m.rect.height());
    }

    // Cost of each part, averaged.
    const RUNS: u32 = 200;
    let bench = |name: &str, f: &mut dyn FnMut()| {
        f();
        let start = Instant::now();
        for _ in 0..RUNS {
            f();
        }
        println!("  {name:<28} {:>8.1} us", start.elapsed().as_secs_f64() * 1e6 / f64::from(RUNS));
    };
    println!("average cost over {RUNS} runs:");
    bench("power_state", &mut || {
        std::hint::black_box(probe::power_state());
    });
    bench("is_remote_session", &mut || {
        std::hint::black_box(probe::is_remote_session());
    });
    bench("is_session_locked", &mut || {
        std::hint::black_box(probe::is_session_locked());
    });
    bench("window_states", &mut || {
        std::hint::black_box(probe::window_states(&monitors, &options));
    });
    bench("running_apps (Toolhelp)", &mut || {
        std::hint::black_box(probe::running_apps(&["game.exe".to_owned()]));
    });
    let no_apps = ProbeOptions { watch_apps: Vec::new(), ..options.clone() };
    bench("snapshot (no watch_apps)", &mut || {
        std::hint::black_box(probe::snapshot(&monitors, &no_apps));
    });
    let mut cached =
        probe::Prober::new(ProbeOptions { watch_apps: vec!["game.exe".into()], ..options.clone() });
    cached.snapshot(&monitors, Instant::now());
    bench("Prober::snapshot (cached apps)", &mut || {
        std::hint::black_box(cached.snapshot(&monitors, Instant::now()));
    });

    let mut prober = probe::Prober::new(options);
    let mut engine = RuleEngine::new(playback);
    let ids: Vec<&str> = monitors.iter().map(|m| m.id.as_str()).collect();
    for tick in 0..count {
        let start = Instant::now();
        let snapshot = prober.snapshot(&monitors, start);
        let cost = start.elapsed();
        let update = engine.update(&snapshot, &ids, Instant::now());
        println!(
            "\n#{tick} probe {:.0} us | locked={} remote={} battery={} saver={} apps={:?}",
            cost.as_secs_f64() * 1e6,
            snapshot.session_locked,
            snapshot.remote_session,
            snapshot.on_battery,
            snapshot.battery_saver,
            snapshot.running_apps,
        );
        for (id, state) in &snapshot.monitors {
            let decision = &update.decisions[id];
            let mark = if update.changed.contains(id) { " (changed)" } else { "" };
            println!(
                "  {id}: fullscreen={} covered={} -> {:?} @ {} fps, reason {:?}{mark}",
                state.fullscreen_app, state.covered, decision.action, decision.fps, decision.reason
            );
        }
        if trace {
            let (_, windows) = probe::window_states_traced(&monitors, prober.options());
            for w in windows {
                let verdict = match &w.verdict {
                    Verdict::Counted { fullscreen, occludes } => {
                        format!("COUNTED fullscreen={fullscreen:?} occludes={occludes:?}")
                    }
                    Verdict::Ignored(why) => format!("ignored: {why}"),
                };
                println!(
                    "    {:#010x} pid {:>6} {:<32} {:?} zoomed={} {:?} | {verdict}",
                    w.hwnd, w.pid, w.class, w.title, w.zoomed, w.rect
                );
            }
        }
        if tick + 1 < count {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}
