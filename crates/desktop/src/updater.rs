//! Self-update, copied from Hibiscus (`desktop/src-tauri`, `tauri-plugin-updater`).
//!
//! Each release publishes `latest.json` and signed update files, written by the
//! `sign_updates` job in `.github/workflows/release.yml`. The app reads
//! `https://github.com/rekabytes/reka-gaming/releases/latest/download/latest.json`
//! and installs an update only if its signature matches the public key in
//! `tauri.conf.json` (`plugins.updater.pubkey`).
//!
//! The frontend calls these as commands instead of the `@tauri-apps` JS
//! packages, which this project does not use.

use reka_backend::{Code, Error};
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// A newer version the user can install.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
}

fn failed(message: &str, detail: impl std::fmt::Display) -> Error {
    let mut error = Error::new(Code::Io, message);
    error.action =
        "Check your connection and try again. Reka keeps working on this version.".into();
    error.with_detail(detail.to_string())
}

/// Ask GitHub for a newer release. Ok(None) when this is the latest.
pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, Error> {
    let updater = app
        .updater()
        .map_err(|e| failed("Reka could not check for updates.", e))?;
    let update = updater
        .check()
        .await
        .map_err(|e| failed("Reka could not check for updates.", e))?;
    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
    }))
}

/// Download, verify and install the newer release, then restart into it.
/// Ok(false) when there was nothing to install.
pub async fn install(app: &AppHandle) -> Result<bool, Error> {
    let updater = app
        .updater()
        .map_err(|e| failed("Reka could not start the update.", e))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| failed("Reka could not start the update.", e))?
    else {
        return Ok(false);
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| failed("The update did not install.", e))?;
    app.restart();
}
