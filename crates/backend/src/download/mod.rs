//! Download a game into the library from the share links in the game index.
//!
//! Each link is a direct file URL or a share page that `resolve` turns into a
//! fresh file URL on every attempt. This module never opens a window itself:
//! the desktop shell passes in the hidden-webview fallback.
//!
//! The parts live beside this file. `destination` reserves the game folder and
//! cleans up after a failure, `filename` vets the names a download may take,
//! `transfer` moves the bytes, `providers` and `resolve` work out the links,
//! and `test_support` holds the fake transport the tests share. What stays here
//! is the surface the desktop shell calls: start, report progress, cancel.

pub(crate) mod providers;

mod destination;
mod filename;
mod resolve;
mod transfer;

#[cfg(test)]
mod test_support;

pub use providers::provider_window_allows;

use std::collections::HashMap;
use std::io::{self};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;

use crate::{catalog, diskspace, setup, Code, Error, Result};
use providers::Source;
use transfer::{fetch_part, finish, Part};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub bytes_written: u64,
    pub total_bytes: Option<u64>,
    /// "download" while transferring, "extract" while unpacking an archive.
    pub stage: Stage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Download,
    Extract,
}

#[derive(Debug, Serialize)]
pub struct Receipt {
    pub path: PathBuf,
    /// True when the archive was unpacked and removed after download.
    pub extracted: bool,
}

fn cancelled() -> Error {
    Error::new(Code::Cancelled, "The download was cancelled.")
}

fn transfer_error(message: &str, detail: impl ToString) -> Error {
    let mut error = Error::new(Code::Io, message).with_detail(detail.to_string());
    error.action = "Try again or open the provider's page.".into();
    error
}

fn file_error(message: &str, err: io::Error) -> Error {
    diskspace::drive_error(message, err)
}

/// Per-game cancel flags. The desktop command registers before spawning and
/// `cancel_download` sets the flag; the transfer and extract loops check it
/// between chunks and between archive entries.
static JOBS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();

fn jobs() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Claim the cancel flag for one game. Re-registering replaces the old flag,
/// so a retry after a cancel always starts un-cancelled.
pub fn register(id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    jobs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id.into(), flag.clone());
    flag
}

/// Drop the flag when the worker finishes.
pub fn unregister(id: &str) {
    if let Ok(mut map) = jobs().lock() {
        map.remove(id);
    }
}

/// True when something was running and got told to stop.
pub fn cancel(id: &str) -> bool {
    let map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    match map.get(id) {
        Some(flag) => {
            flag.store(true, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

/// Download one game into the library.
///
/// `browser` gets a share page URL and returns the file URL a real browser
/// was about to download. It runs only when the provider's bot check stops
/// the plain HTTP resolver, once per part at most.
pub fn download(
    id: &str,
    library: &str,
    cancel: Arc<AtomicBool>,
    progress: impl Fn(Progress),
    browser: impl FnMut(&str) -> Result<String>,
) -> Result<Receipt> {
    let (_, game) = catalog::find_raw(id)?;
    let library = setup::check_folder(library)?;
    let parts = sources(&game.download_links)?;
    let receipt = download_file(
        &parts,
        Path::new(&library.path),
        &game.game,
        cancel,
        progress,
        browser,
    )?;
    // Extracted installs record themselves in the library scan. Never fatal:
    // a failed sidecar must not fail a finished download.
    if receipt.extracted {
        crate::installed::record_download(&receipt.path, id, &game.game, game.steam_app_id);
    }
    Ok(receipt)
}

/// The parts to download for one game: its BuzzHeavier or Pixeldrain share
/// links from the game index. `links` is the index entry's `download_links`.
pub(crate) fn sources(links: &serde_json::Value) -> Result<Vec<Source>> {
    providers::index_parts(links).ok_or_else(|| {
        let mut error = Error::new(Code::InvalidInput, "Reka cannot download this game yet.");
        error.action =
            "Its download links are on hosts Reka does not support yet. Pick another game.".into();
        error
    })
}

/// True when `sources` would succeed. Drives the Download button.
pub fn ready(links: &serde_json::Value) -> bool {
    providers::index_parts(links).is_some()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// Download every part of one release into one folder, then extract.
fn download_file(
    parts: &[Source],
    library: &Path,
    title: &str,
    cancel: Arc<AtomicBool>,
    progress: impl Fn(Progress),
    mut browser: impl FnMut(&str) -> Result<String>,
) -> Result<Receipt> {
    let agent = agent();
    let mut slot = None;
    let mut done_before = 0u64;
    for (index, source) in parts.iter().enumerate() {
        // Resolved right before each part, so a link cannot expire while an
        // earlier part is still downloading, and a retry never reuses one.
        let located = resolve::locate(&agent, source, &mut browser)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let plan = Part {
            remaining: (parts.len() - index) as u64,
            count: parts.len() as u64,
            done_before,
        };
        let written = fetch_part(
            &agent,
            source,
            located.url,
            located.referer.as_deref(),
            library,
            title,
            &mut slot,
            &plan,
            &cancel,
            &progress,
        )?;
        done_before += written;
    }
    finish(slot, &cancel, &progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::providers::Source;
    use crate::download::test_support::never;
    use crate::Code;

    #[test]
    fn register_and_cancel_drive_the_flag_per_game() {
        let flag = register("cancel-fixture-game");
        assert!(!flag.load(Ordering::Relaxed));
        assert!(cancel("cancel-fixture-game"));
        assert!(flag.load(Ordering::Relaxed));
        unregister("cancel-fixture-game");
        // An unknown job reports that nothing was running.
        assert!(!cancel("cancel-fixture-game"));
        // Re-registering clears the cancel for a retry.
        let second = register("cancel-fixture-game");
        assert!(!second.load(Ordering::Relaxed));
        unregister("cancel-fixture-game");
    }

    #[test]
    fn games_without_a_supported_link_are_not_ready() {
        let links = serde_json::json!({"gofile": ["https://gofile.io/d/x"]});
        assert!(!ready(&links));
        assert!(matches!(sources(&links), Err(error) if error.code == Code::InvalidInput));
        let links =
            serde_json::json!({"buzzheavier": ["https://bzzhr.to/a", "https://bzzhr.to/b"]});
        assert!(ready(&links));
        assert_eq!(sources(&links).unwrap().len(), 2);
    }

    #[test]
    fn a_page_link_is_rejected_with_a_next_step() {
        let source = Source::parse("https://megadb.net/example").unwrap();
        let library = std::env::temp_dir();
        let err = download_file(
            &[source],
            &library,
            "Fixture",
            never(),
            |_| {},
            |_| panic!("a MegaDB page must not open the BuzzHeavier window"),
        )
        .unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(err.action.contains("Pick another game"), "{}", err.action);
    }
}
