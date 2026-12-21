//! The Piko Wallpaper daemon: owns the wallpaper windows, renders them and serves IPC.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod autostart;
mod bundled;
mod clock;
mod engine;
mod tray;

use std::sync::mpsc;

use piko_ipc::{Request, Response};
use piko_platform::Waker;

/// A request from an IPC connection thread, with the channel for the engine's answer.
pub struct Command {
    pub request: Request,
    pub reply: mpsc::Sender<Response>,
}

fn main() -> anyhow::Result<()> {
    // Asked before the log is opened: a new log takes the place of the old one, and that one
    // belongs to the daemon that is running.
    if piko_ipc::Client::connect().is_ok() {
        eprintln!("another Piko Wallpaper daemon is already running");
        return Ok(());
    }
    init_logging();

    piko_platform::init();
    let waker = Waker::for_current_thread();
    let (commands, inbox) = mpsc::channel::<Command>();

    std::thread::Builder::new().name("piko-ipc".into()).spawn(move || {
        let commands = std::sync::Mutex::new(commands);
        let result = piko_ipc::serve(move |request| {
            let (reply, answer) = mpsc::channel();
            let sent = commands.lock().unwrap().send(Command { request, reply }).is_ok();
            waker.wake();
            match sent.then(|| answer.recv().ok()).flatten() {
                Some(response) => response,
                None => Response::error("the engine is shutting down"),
            }
        });
        if let Err(err) = result {
            tracing::error!("IPC server stopped: {err:#}");
            waker.quit();
        }
    })?;

    let result = engine::Engine::new().and_then(|engine| engine.run(inbox));
    match &result {
        Ok(()) => tracing::info!("daemon stopped"),
        Err(err) => tracing::error!("daemon stopped: {err:#}"),
    }
    result
}

fn init_logging() {
    let filter = std::env::var("PIKO_LOG").unwrap_or_else(|_| "info".into());
    let level = filter.parse().unwrap_or(tracing::Level::INFO);
    let builder = tracing_subscriber::fmt().with_max_level(level).with_ansi(false);

    // Release builds have no console: log to a file. The one of the previous run is kept, so
    // what led to a crash can still be read after the engine was started again.
    let file = if cfg!(debug_assertions) { None } else { open_log().ok() };
    match file {
        Some(file) => builder.with_writer(std::sync::Mutex::new(file)).init(),
        None => builder.with_writer(std::io::stderr).init(),
    }

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("{info}");
        default_hook(info);
    }));
}

fn open_log() -> std::io::Result<std::fs::File> {
    let dir = piko_core::paths::log_dir();
    std::fs::create_dir_all(&dir)?;
    let log = dir.join("daemon.log");
    let _ = std::fs::rename(&log, dir.join("daemon.previous.log"));
    std::fs::File::create(log)
}
