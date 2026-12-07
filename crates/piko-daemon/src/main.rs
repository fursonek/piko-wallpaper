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
    init_logging();
    if piko_ipc::Client::connect().is_ok() {
        tracing::warn!("another Piko Wallpaper daemon is already running; exiting");
        return Ok(());
    }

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

    let result = engine::Engine::new()?.run(inbox);
    tracing::info!("daemon stopped");
    result
}

fn init_logging() {
    let filter = std::env::var("PIKO_LOG").unwrap_or_else(|_| "info".into());
    let level = filter.parse().unwrap_or(tracing::Level::INFO);
    let builder = tracing_subscriber::fmt().with_max_level(level).with_ansi(false);

    // Release builds have no console: log to a file that is truncated on every start.
    let log_dir = piko_core::paths::log_dir();
    let file = std::fs::create_dir_all(&log_dir)
        .and_then(|()| std::fs::File::create(log_dir.join("daemon.log")));
    match file {
        Ok(file) if !cfg!(debug_assertions) => {
            builder.with_writer(std::sync::Mutex::new(file)).init()
        }
        _ => builder.with_writer(std::io::stderr).init(),
    }
}
