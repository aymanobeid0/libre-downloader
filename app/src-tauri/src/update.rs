//! Updates from GitHub Releases (`latest.json`, signed with the project's key).
//! The installer replaces `ld-daemon.exe` too, so the service is stopped first;
//! unfinished downloads continue when it starts again.

use std::time::Duration;

use ld_protocol::config::DataDir;
use ld_protocol::local;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    current: String,
    notes: Option<String>,
}

#[derive(Serialize, Clone)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A newer version, if there is one.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = match app.updater().map_err(text)?.check().await {
        Ok(u) => u,
        // No feed answered with a valid file (e.g. a release still building):
        // nothing newer to install, so say "up to date" rather than fail.
        Err(tauri_plugin_updater::Error::ReleaseNotFound) => None,
        Err(e) => return Err(text(e)),
    };
    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
    }))
}

/// Download the update (progress as `update-progress` events), stop the
/// service, install, and restart.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let Some(update) = app.updater().map_err(text)?.check().await.map_err(text)? else {
        return Ok(());
    };
    let mut downloaded = 0u64;
    let emitter = app.clone();
    let bytes = update
        .download(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = emitter.emit("update-progress", UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(text)?;
    tauri::async_runtime::spawn_blocking(|| {
        DataDir::default_location().and_then(|d| local::stop_daemon_and_wait(&d, Duration::from_secs(15)))
    })
    .await
    .map_err(text)?
    .map_err(|e| format!("{e:#}"))?;
    // On Windows this starts the installer and ends this process.
    update.install(bytes).map_err(text)?;
    app.restart();
}
