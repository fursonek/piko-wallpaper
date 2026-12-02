//! Piko Wallpaper desktop UI: a thin client of the daemon's IPC protocol.

mod daemon;

use std::path::PathBuf;
use std::sync::Arc;

use piko_core::config::{General, Playback};
use piko_core::{Config, FitMode, WallpaperEntry};
use piko_ipc::{Request, Response, Status};
use serde::Serialize;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, State};

use daemon::Daemon;

type Shared = Arc<Daemon>;
type CmdResult<T> = Result<T, String>;

/// Runs a blocking daemon call off the async runtime.
async fn blocking<T, F>(daemon: &State<'_, Shared>, f: F) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(&Daemon) -> CmdResult<T> + Send + 'static,
{
    let daemon = Arc::clone(daemon.inner());
    tauri::async_runtime::spawn_blocking(move || f(&daemon)).await.map_err(|e| e.to_string())?
}

fn unexpected(response: Response) -> String {
    format!("unexpected response from the engine: {response:?}")
}

fn expect_ok(response: Response) -> CmdResult<()> {
    match response {
        Response::Ok => Ok(()),
        other => Err(unexpected(other)),
    }
}

/// Lets the webview load preview files from a wallpaper directory (asset protocol). The
/// static scope is empty; only directories of installed wallpapers are ever allowed.
fn allow_previews(app: &AppHandle, entry: &WallpaperEntry) {
    if let Err(err) = app.asset_protocol_scope().allow_directory(&entry.dir, true) {
        eprintln!("cannot allow asset access to {}: {err}", entry.dir.display());
    }
}

#[tauri::command]
async fn status(daemon: State<'_, Shared>) -> CmdResult<Status> {
    blocking(&daemon, |d| match d.call(Request::Status)? {
        Response::Status(status) => Ok(status),
        other => Err(unexpected(other)),
    })
    .await
}

#[tauri::command]
async fn list_wallpapers(
    app: AppHandle,
    daemon: State<'_, Shared>,
) -> CmdResult<Vec<WallpaperEntry>> {
    let entries = blocking(&daemon, |d| match d.call(Request::ListWallpapers)? {
        Response::Wallpapers(entries) => Ok(entries),
        other => Err(unexpected(other)),
    })
    .await?;
    for entry in &entries {
        allow_previews(&app, entry);
    }
    Ok(entries)
}

#[tauri::command]
async fn set_wallpaper(
    daemon: State<'_, Shared>,
    wallpaper: String,
    monitor: Option<String>,
) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::SetWallpaper { wallpaper, monitor })?)).await
}

#[tauri::command]
async fn clear_wallpaper(daemon: State<'_, Shared>, monitor: Option<String>) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::ClearWallpaper { monitor })?)).await
}

/// Result of importing one path.
#[derive(Serialize)]
struct ImportOutcome {
    path: PathBuf,
    wallpaper: Option<WallpaperEntry>,
    error: Option<String>,
}

fn import_one(daemon: &Daemon, path: PathBuf) -> ImportOutcome {
    match daemon.call(Request::Import { path: path.clone() }) {
        Ok(Response::Wallpaper(entry)) => {
            ImportOutcome { path, wallpaper: Some(*entry), error: None }
        }
        Ok(Response::Ok) => ImportOutcome { path, wallpaper: None, error: None },
        Ok(other) => ImportOutcome { path, wallpaper: None, error: Some(unexpected(other)) },
        Err(error) => ImportOutcome { path, wallpaper: None, error: Some(error) },
    }
}

#[tauri::command]
async fn import(
    app: AppHandle,
    daemon: State<'_, Shared>,
    paths: Vec<PathBuf>,
) -> CmdResult<Vec<ImportOutcome>> {
    let outcomes = blocking(&daemon, |d| {
        Ok(paths.into_iter().map(|path| import_one(d, path)).collect::<Vec<_>>())
    })
    .await?;
    for entry in outcomes.iter().filter_map(|o| o.wallpaper.as_ref()) {
        allow_previews(&app, entry);
    }
    Ok(outcomes)
}

#[tauri::command]
async fn remove(daemon: State<'_, Shared>, wallpaper: String) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::Remove { wallpaper })?)).await
}

#[tauri::command]
async fn pause(daemon: State<'_, Shared>) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::Pause)?)).await
}

#[tauri::command]
async fn resume(daemon: State<'_, Shared>) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::Resume)?)).await
}

#[tauri::command]
async fn get_config(daemon: State<'_, Shared>) -> CmdResult<Config> {
    blocking(&daemon, |d| match d.call(Request::GetConfig)? {
        Response::Config(config) => Ok(*config),
        other => Err(unexpected(other)),
    })
    .await
}

#[tauri::command]
async fn set_config(daemon: State<'_, Shared>, config: Config) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::SetConfig { config: Box::new(config) })?)).await
}

/// Saves the general and playback settings without touching monitor assignments.
#[tauri::command]
async fn update_settings(
    daemon: State<'_, Shared>,
    general: General,
    playback: Playback,
) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::UpdateSettings { general, playback })?)).await
}

#[tauri::command]
async fn set_fit(
    daemon: State<'_, Shared>,
    fit: FitMode,
    monitor: Option<String>,
) -> CmdResult<()> {
    blocking(&daemon, move |d| expect_ok(d.call(Request::SetFit { fit, monitor })?)).await
}

/// Starts the daemon if it is not running. Returns `true` when it had to be started.
#[tauri::command]
async fn ensure_daemon(daemon: State<'_, Shared>) -> CmdResult<bool> {
    blocking(&daemon, Daemon::ensure_running).await
}

fn focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin: a second launch focuses the existing window and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| focus_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        // The window starts hidden and is shown once the page has loaded, avoiding a flash
        // of an empty, wrongly themed window.
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = webview.window().show();
            }
        })
        .invoke_handler(tauri::generate_handler![
            status,
            list_wallpapers,
            set_wallpaper,
            clear_wallpaper,
            import,
            remove,
            pause,
            resume,
            get_config,
            set_config,
            update_settings,
            set_fit,
            ensure_daemon,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Piko Wallpaper");
}
