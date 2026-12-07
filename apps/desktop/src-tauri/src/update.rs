//! Updates of the app itself.
//!
//! The newest published release on GitHub carries a small `latest.json` naming its version,
//! its installer and the installer's signature. The installer is only run when the signature
//! matches the public key built into this app, so a tampered download is refused.

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    /// The version that is running now.
    pub current: String,
}

/// Looks for a newer version. `None` when this one is the newest.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|err| err.to_string())?;
    let update = updater.check().await.map_err(|err| err.to_string())?;
    Ok(update.map(|update| UpdateInfo { version: update.version, current: update.current_version }))
}

/// Downloads the newest version, checks its signature and hands over to its installer, which
/// stops the engine, replaces the files and starts the app again.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|err| err.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "this is already the newest version".to_owned())?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(|err| err.to_string())?;
    app.restart()
}
