//! The signed-in account on disk: `account.json`, owner-only (0600) on unix,
//! written through a temp file so a crash mid-save cannot corrupt it.

use super::Me;
use crate::{Code, Error, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

const FILE: &str = "account.json";

/// What `account.json` holds.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Stored {
    pub(super) access: String,
    pub(super) refresh: String,
    /// Unix seconds when the access token expires.
    pub(super) expires: i64,
    pub(super) me: Me,
    /// Unix seconds when the server last confirmed `me`.
    #[serde(default)]
    pub(super) checked: i64,
    /// The server's message when the admin banned the account. Kept so the
    /// app stays locked offline too.
    #[serde(default)]
    pub(super) banned: Option<String>,
}

pub(super) fn settings_dir() -> Result<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    };
    Ok(base
        .ok_or_else(|| Error::new(Code::Io, "Reka could not find its settings folder."))?
        .join("RekaGaming"))
}

fn file() -> Result<PathBuf> {
    Ok(settings_dir()?.join(FILE))
}

pub(super) fn read() -> Option<Stored> {
    let text = std::fs::read_to_string(file().ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

pub(super) fn write(stored: &Stored) -> Result<()> {
    let path = file()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string(stored).map_err(|e| {
        Error::new(Code::Internal, "Reka could not save the sign-in.").with_detail(e.to_string())
    })?;
    let temp = path.with_extension("json.tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = options.open(&temp)?;
        out.write_all(text.as_bytes())?;
    }
    std::fs::rename(&temp, &path)?;
    Ok(())
}

pub(super) fn forget() {
    if let Ok(path) = file() {
        let _ = std::fs::remove_file(path);
    }
}
