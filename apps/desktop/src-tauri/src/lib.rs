//! Piko Wallpaper desktop UI: a thin client of the daemon's IPC protocol.

mod daemon;
pub mod online;
mod update;

use std::path::PathBuf;
use std::sync::Arc;

use piko_core::Rotation;
use piko_core::config::{Clock, General, Playback};
use piko_core::{Config, FitMode, WallpaperEntry};
use piko_ipc::{Request, Response, Status};
use serde::Serialize;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, State};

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

#[tauri::command]
async fn set_clock(daemon: State<'_, Shared>, clock: Clock) -> CmdResult<()> {
    blocking(&daemon, move |d| expect_ok(d.call(Request::SetClock { clock })?)).await
}

#[tauri::command]
async fn set_rotation(daemon: State<'_, Shared>, rotation: Rotation) -> CmdResult<()> {
    blocking(&daemon, move |d| expect_ok(d.call(Request::SetRotation { rotation })?)).await
}

/// Moves on to the next wallpaper of the playlist.
#[tauri::command]
async fn next_wallpaper(daemon: State<'_, Shared>) -> CmdResult<()> {
    blocking(&daemon, |d| expect_ok(d.call(Request::NextWallpaper)?)).await
}

/// Sets one property of a wallpaper; no value puts it back to its default.
#[tauri::command]
async fn set_property(
    daemon: State<'_, Shared>,
    wallpaper: String,
    name: String,
    value: Option<toml::Value>,
) -> CmdResult<()> {
    blocking(&daemon, move |d| {
        expect_ok(d.call(Request::SetProperty { wallpaper, name, value })?)
    })
    .await
}

#[tauri::command]
async fn reset_properties(daemon: State<'_, Shared>, wallpaper: String) -> CmdResult<()> {
    blocking(&daemon, move |d| expect_ok(d.call(Request::ResetProperties { wallpaper })?)).await
}

/// Installed fonts the clock can be drawn in.
#[tauri::command]
async fn list_fonts() -> CmdResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(piko_clock::font_families)
        .await
        .map_err(|err| err.to_string())?
        .map_err(|err| err.to_string())
}

/// Searches one source of wallpapers.
#[tauri::command]
async fn online_search(
    app: AppHandle,
    http: State<'_, Arc<online::Http>>,
    query: online::Query,
) -> CmdResult<online::Page> {
    let http = Arc::clone(http.inner());
    let page = tauri::async_runtime::spawn_blocking(move || online::search(&http, &query))
        .await
        .map_err(|e| e.to_string())??;
    if page.items.iter().any(|item| item.thumb_is_file) {
        // Thumbnails of on-disk sources are shown straight from their folders.
        for dir in online::thumbnail_dirs() {
            let _ = app.asset_protocol_scope().allow_directory(dir, true);
        }
    }
    Ok(page)
}

/// Progress of a download, sent to the webview as the `online-progress` event.
#[derive(Clone, Serialize)]
struct DownloadProgress<'a> {
    id: &'a str,
    received: u64,
    total: Option<u64>,
}

/// Downloads a search result (or reads it from disk) and adds it to the library.
#[tauri::command]
async fn online_add(
    app: AppHandle,
    daemon: State<'_, Shared>,
    http: State<'_, Arc<online::Http>>,
    item: online::Item,
    variant: usize,
) -> CmdResult<WallpaperEntry> {
    let http = Arc::clone(http.inner());
    let daemon = Arc::clone(daemon.inner());
    let emitter = app.clone();
    let entry = tauri::async_runtime::spawn_blocking(move || -> CmdResult<WallpaperEntry> {
        let downloads = piko_core::paths::data_dir().join("downloads");
        let mut last = std::time::Instant::now();
        let mut report = |received: u64, total: Option<u64>| {
            // A few updates a second are plenty for a progress bar.
            let done = total == Some(received);
            if done || last.elapsed() >= std::time::Duration::from_millis(120) {
                last = std::time::Instant::now();
                let progress = DownloadProgress { id: &item.wallpaper_id, received, total };
                let _ = emitter.emit("online-progress", progress);
            }
        };
        let fetched = online::fetch(&http, &item, variant, &downloads, &mut report)?;
        let response = daemon.call(Request::ImportAs {
            path: fetched.file.clone(),
            meta: fetched.meta,
            preview: fetched.preview.clone(),
        });
        for file in &fetched.temporary {
            let _ = std::fs::remove_file(file);
        }
        match response? {
            Response::Wallpaper(entry) => Ok(*entry),
            other => Err(unexpected(other)),
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    allow_previews(&app, &entry);
    Ok(entry)
}

/// Opens a web page in the user's browser. Only plain `https` addresses are accepted, so the
/// webview cannot use this to start programs or open local files.
#[tauri::command]
fn open_external(url: String) -> CmdResult<()> {
    let plain = url.starts_with("https://")
        && url.len() < 2048
        && url.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '`' | '\\' | '^'));
    if !plain {
        return Err(format!("refusing to open `{url}`"));
    }
    // The address is passed as one argument to the URL handler; no shell is involved.
    #[cfg(windows)]
    let mut command = {
        let mut command = std::process::Command::new("rundll32.exe");
        command.args(["url.dll,FileProtocolHandler", &url]);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(&url);
        command
    };
    command.spawn().map(drop).map_err(|e| e.to_string())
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Shared::default())
        .manage(Arc::new(online::Http::default()))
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
            set_clock,
            set_rotation,
            next_wallpaper,
            set_property,
            reset_properties,
            list_fonts,
            online_search,
            online_add,
            open_external,
            ensure_daemon,
            update::check_update,
            update::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Piko Wallpaper");
}
