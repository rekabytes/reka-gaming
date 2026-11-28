//! Download a game into the library from the share links in the game index.
//!
//! Each link is a direct file URL or a share page that `resolve` turns into a
//! fresh file URL on every attempt. This crate never opens a window itself:
//! the desktop shell passes in the hidden-webview fallback.

pub(crate) mod providers;
mod resolve;

pub use providers::provider_window_allows;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use serde::Serialize;

use crate::{catalog, diskspace, extract, setup, Code, Error, Result};
use providers::Source;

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

/// One file, start to finish. The tests drive this with a fixture agent.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn transfer(
    agent: &ureq::Agent,
    source: &Source,
    url: url::Url,
    referer: Option<&str>,
    library: &Path,
    title: &str,
    cancel: Arc<AtomicBool>,
    progress: impl Fn(Progress),
) -> Result<Receipt> {
    let mut slot = None;
    let plan = Part {
        remaining: 1,
        count: 1,
        done_before: 0,
    };
    fetch_part(
        agent, source, url, referer, library, title, &mut slot, &plan, &cancel, &progress,
    )?;
    finish(slot, &cancel, &progress)
}

/// Where one part sits in a release, for disk checks and overall progress.
struct Part {
    /// Parts left including this one.
    remaining: u64,
    count: u64,
    /// Bytes already written by earlier parts.
    done_before: u64,
}

/// Fetch one part into the game folder, reserving the folder on the first
/// good response. Returns the bytes written.
#[allow(clippy::too_many_arguments)]
fn fetch_part(
    agent: &ureq::Agent,
    source: &Source,
    mut url: url::Url,
    referer: Option<&str>,
    library: &Path,
    title: &str,
    slot: &mut Option<Destination>,
    plan: &Part,
    cancel: &AtomicBool,
    progress: &impl Fn(Progress),
) -> Result<u64> {
    // The file's own host may hop within itself (a CDN edge redirect), but
    // never to a different site the provider did not hand over.
    let file_host = url.host_str().map(str::to_owned);
    for _ in 0..6 {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let mut request = agent
            .get(url.as_str())
            .header("Accept-Encoding", "identity");
        if let Some(referer) = referer {
            request = request.header("Referer", referer);
        }
        let mut response = request.call().map_err(|_| {
            transfer_error(
                "Could not reach the download provider.",
                "HTTP request failed",
            )
        })?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            url = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .filter(|target| {
                    source.accepts_redirect(target)
                        || (providers::public_https(target)
                            && target.host_str() == file_host.as_deref())
                })
                .ok_or_else(|| {
                    transfer_error("The provider sent an unsupported redirect.", status)
                })?;
            continue;
        }
        if status == 429 {
            return Err(Error::new(
                Code::RateLimited,
                "The download provider is rate limiting requests.",
            ));
        }
        if matches!(status, 401 | 403 | 404 | 410) {
            let mut error =
                transfer_error("The provider no longer accepts this file link.", status);
            error.action = "Try again or copy a fresh download link from the provider page.".into();
            return Err(error);
        }
        if status != 200 {
            return Err(transfer_error(
                &format!("The provider returned HTTP {status}."),
                status,
            ));
        }

        let headers = response.headers();
        if headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .is_some_and(|kind| {
                matches!(
                    kind.trim().to_ascii_lowercase().as_str(),
                    "text/html" | "application/xhtml+xml" | "application/json"
                )
            })
        {
            return Err(transfer_error(
                "The provider returned a page instead of a file.",
                status,
            ));
        }
        let total_bytes: Option<u64> = headers
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok());
        let named = headers
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .and_then(disposition_name);
        let filename = named
            .as_deref()
            .and_then(safe_filename)
            .or_else(|| filename_from_url(&url))
            .unwrap_or_else(|| "download".into());

        // Refuse early when the drive cannot hold the rest of the release
        // plus the extract that follows. Parts of one release are about the
        // same size. Unknown length: skip, the write loop still fails safely
        // with a drive-aware error.
        if let Some(total) = total_bytes {
            let need = total.saturating_mul(plan.remaining + plan.count);
            diskspace::require(library, need, "download and extraction")?;
        }
        let destination = match slot {
            Some(destination) => destination,
            None => slot.insert(Destination::reserve(library, title)?),
        };
        // Overall progress: earlier parts plus this one, with the parts still
        // to come estimated at this part's size.
        let estimate =
            total_bytes.map(|total| plan.done_before + total.saturating_mul(plan.remaining));
        let (_, written) = destination.write(
            &filename,
            response.body_mut().as_reader(),
            total_bytes,
            cancel,
            |p| {
                progress(Progress {
                    bytes_written: plan.done_before + p.bytes_written,
                    total_bytes: estimate,
                    stage: Stage::Download,
                })
            },
        )?;
        return Ok(written);
    }
    Err(transfer_error(
        "The provider redirected the download too many times.",
        "redirect limit",
    ))
}

/// Keep the downloaded files and unpack any archives into the game folder.
/// A split RAR set is extracted once, from its first volume. Archives are
/// deleted only after everything extracted cleanly.
fn finish(
    slot: Option<Destination>,
    cancel: &AtomicBool,
    progress: &impl Fn(Progress),
) -> Result<Receipt> {
    let mut destination =
        slot.ok_or_else(|| Error::new(Code::Internal, "The download finished without a file."))?;
    // From here on the files are kept, even if extraction fails.
    destination.finished = true;
    let folder = destination.folder.clone();
    let files = std::mem::take(&mut destination.files);
    let archives: Vec<&PathBuf> = files
        .iter()
        .filter(|f| extract::sniff(f).is_some())
        .collect();
    if archives.is_empty() {
        let path = match files.as_slice() {
            [only] => only.clone(),
            _ => folder,
        };
        return Ok(Receipt {
            path,
            extracted: false,
        });
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    // Every archive stays on disk until all of them extracted, so the volume
    // must hold another copy of them plus the margin.
    let archive_bytes: u64 = archives
        .iter()
        .map(|f| fs::metadata(f).map(|m| m.len()).unwrap_or(0))
        .sum();
    diskspace::require(&folder, archive_bytes, "extraction")?;
    for archive in archives.iter().filter(|f| !extract::is_later_volume(f)) {
        extract::extract_and_remove(archive, &folder, cancel, |p| {
            progress(Progress {
                bytes_written: p.done,
                total_bytes: Some(p.total),
                stage: Stage::Extract,
            })
        })?;
    }
    // The later volumes of a split set were read through the first one.
    for archive in &archives {
        match fs::remove_file(archive) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                return Err(file_error(
                    "Extracted, but an archive part could not be deleted.",
                    err,
                ))
            }
            _ => {}
        }
    }
    Ok(Receipt {
        path: folder,
        extracted: true,
    })
}

fn disposition_name(value: &str) -> Option<String> {
    let mut plain = None;
    let mut quoted = false;
    let mut escaped = false;
    let params = value.split(|c| {
        if escaped {
            escaped = false;
        } else if quoted && c == '\\' {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        }
        c == ';' && !quoted
    });
    for param in params.skip(1) {
        let Some((key, value)) = param.trim().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.trim().eq_ignore_ascii_case("filename*") {
            if let Some((charset, rest)) = value.split_once('\'') {
                if charset.eq_ignore_ascii_case("utf-8") {
                    if let Some((_, name)) = rest.split_once('\'') {
                        if let Ok(name) = percent_decode_str(name).decode_utf8() {
                            return Some(name.into_owned());
                        }
                    }
                }
            }
        } else if key.trim().eq_ignore_ascii_case("filename") {
            plain = Some(value.to_owned());
        }
    }
    plain
}

fn filename_from_url(url: &url::Url) -> Option<String> {
    let name = url.path_segments()?.next_back()?;
    safe_filename(&percent_decode_str(name).decode_utf8_lossy())
}

fn safe_filename(name: &str) -> Option<String> {
    let name = name.trim().trim_end_matches('.');
    if name.is_empty()
        || name.starts_with('.')
        || name.len() > 180
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return None;
    }
    let stem = name.split('.').next()?.trim_end().to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(suffix.as_bytes(), [b'0'..=b'9']) || matches!(suffix, "¹" | "²" | "³")
        });
    (!reserved).then(|| name.to_owned())
}

/// The game folder a download writes into. Until `finished` is set, dropping
/// it removes everything it wrote, so a failed or cancelled download leaves
/// nothing behind.
struct Destination {
    folder: PathBuf,
    /// Files committed so far, in download order.
    files: Vec<PathBuf>,
    finished: bool,
}

impl Destination {
    fn partial_path(&self) -> PathBuf {
        self.folder.join(".reka.part")
    }

    fn reserve(library: &Path, title: &str) -> Result<Self> {
        let downloads = library.join("Downloads");
        fs::create_dir_all(&downloads)
            .map_err(|err| file_error("Could not create the Downloads folder.", err))?;
        let title = title
            .chars()
            .take(36)
            .map(|c| {
                if c.is_control() || "/\\:*?\"<>|".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect::<String>();
        let title = safe_filename(&title).unwrap_or_else(|| "Game download".into());
        let mut attempt = 1;
        loop {
            let folder = downloads.join(if attempt == 1 {
                title.clone()
            } else {
                format!("{title} ({attempt})")
            });
            match fs::create_dir(&folder) {
                Ok(()) => {
                    return Ok(Self {
                        folder,
                        files: Vec::new(),
                        finished: false,
                    })
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
                Err(err) => {
                    return Err(file_error(
                        "Could not create a folder for this download.",
                        err,
                    ))
                }
            }
        }
    }

    /// Stream one file into the folder. Returns its path and size.
    fn write(
        &mut self,
        name: &str,
        mut reader: impl Read,
        total_bytes: Option<u64>,
        cancel: &AtomicBool,
        progress: impl Fn(Progress),
    ) -> Result<(PathBuf, u64)> {
        if self
            .files
            .iter()
            .any(|f| f.file_name().is_some_and(|n| n == name))
        {
            return Err(transfer_error(
                "Two parts of this download have the same file name.",
                name,
            ));
        }
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .open(self.partial_path())
            .map_err(|err| file_error("Could not start writing the download.", err))?;
        let mut bytes_written = 0;
        let mut buffer = [0u8; 64 * 1024];
        progress(Progress {
            bytes_written,
            total_bytes,
            stage: Stage::Download,
        });
        let mut last_update = Instant::now();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(cancelled());
            }
            let read = reader.read(&mut buffer).map_err(|err| {
                transfer_error("The connection stopped during the download.", err)
            })?;
            if read == 0 {
                break;
            }
            bytes_written += read as u64;
            if total_bytes.is_some_and(|total| bytes_written > total) {
                return Err(transfer_error(
                    "The downloaded size did not match the provider's response.",
                    bytes_written,
                ));
            }
            file.write_all(&buffer[..read])
                .map_err(|err| file_error("Could not write the game file.", err))?;
            if last_update.elapsed() >= Duration::from_millis(250) {
                progress(Progress {
                    bytes_written,
                    total_bytes,
                    stage: Stage::Download,
                });
                last_update = Instant::now();
            }
        }
        if bytes_written == 0 || total_bytes.is_some_and(|total| total != bytes_written) {
            return Err(transfer_error(
                "The provider returned an empty or incomplete file.",
                bytes_written,
            ));
        }
        file.sync_all()
            .map_err(|err| file_error("Could not save the game file.", err))?;
        drop(file);
        let path = self.commit(name)?;
        progress(Progress {
            bytes_written,
            total_bytes,
            stage: Stage::Download,
        });
        Ok((path, bytes_written))
    }

    fn commit(&mut self, name: &str) -> Result<PathBuf> {
        let path = self.folder.join(name);
        fs::rename(self.partial_path(), &path)
            .map_err(|err| file_error("Could not finish saving the game file.", err))?;
        self.files.push(path.clone());
        Ok(path)
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_file(self.partial_path());
            for file in &self.files {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(&self.folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use ureq::unversioned::resolver::DefaultResolver;
    use ureq::unversioned::transport::{
        Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
    };

    #[derive(Debug)]
    struct Fixture(&'static [u8]);

    impl Connector for Fixture {
        type Out = FixtureTransport;

        fn connect(
            &self,
            _: &ConnectionDetails,
            _: Option<()>,
        ) -> std::result::Result<Option<Self::Out>, ureq::Error> {
            Ok(Some(FixtureTransport {
                body: self.0,
                buffers: LazyBuffers::new(1024, 1024),
            }))
        }
    }

    #[derive(Debug)]
    struct FixtureTransport {
        body: &'static [u8],
        buffers: LazyBuffers,
    }

    impl Transport for FixtureTransport {
        fn buffers(&mut self) -> &mut dyn Buffers {
            &mut self.buffers
        }

        fn transmit_output(
            &mut self,
            _: usize,
            _: NextTimeout,
        ) -> std::result::Result<(), ureq::Error> {
            Ok(())
        }

        fn await_input(&mut self, _: NextTimeout) -> std::result::Result<bool, ureq::Error> {
            let receive = self.buffers.input_append_buf();
            let size = receive.len().min(self.body.len());
            receive[..size].copy_from_slice(&self.body[..size]);
            self.body = &self.body[size..];
            self.buffers.input_appended(size);
            Ok(size != 0)
        }

        fn is_open(&mut self) -> bool {
            !self.body.is_empty()
        }
    }

    #[test]
    fn the_http_transfer_saves_binary_data_and_rejects_a_provider_page() {
        let library = std::env::temp_dir().join(format!("reka-http-test-{}", std::process::id()));
        fs::create_dir(&library).unwrap();
        let source = Source::parse("https://pixeldrain.com/u/fixture").unwrap();
        let url = url::Url::parse("http://127.0.0.1/api/file/fixture").unwrap();
        let config = || {
            ureq::Agent::config_builder()
                .proxy(None)
                .max_redirects(0)
                .build()
        };
        let agent = ureq::Agent::with_parts(config(), Fixture(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: 5\r\nContent-Disposition: attachment; filename=fixture.zip\r\n\r\nbytes"
        ), DefaultResolver::default());
        let receipt = transfer(
            &agent,
            &source,
            url.clone(),
            None,
            &library,
            "Fixture",
            never(),
            |_| {},
        )
        .unwrap();
        assert_eq!(receipt.path.file_name().unwrap(), "fixture.zip");
        assert_eq!(fs::read(receipt.path).unwrap(), b"bytes");

        let agent = ureq::Agent::with_parts(config(), Fixture(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 6\r\n\r\n<html>"
        ), DefaultResolver::default());
        let error = transfer(
            &agent,
            &source,
            url,
            None,
            &library,
            "Page",
            never(),
            |_| {},
        )
        .unwrap_err();
        assert!(error.message.contains("a page instead of a file"));
        assert!(!library.join("Downloads").join("Page").exists());
        fs::remove_dir_all(library).unwrap();
    }

    #[test]
    fn a_real_zip_download_extracts_and_removes_the_archive() {
        // Build a genuine zip in memory, serve it through the fixture transport,
        // and check the receipt points at the extracted folder, archive gone.
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::FileOptions::<()>::default();
            w.start_file("game/readme.txt", opts).unwrap();
            std::io::Write::write_all(&mut w, b"hello game").unwrap();
            w.finish().unwrap();
        }
        let zip_bytes = buf.into_inner();
        let response = Box::leak(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=game.zip\r\n\r\n",
                zip_bytes.len()
            )
            .into_bytes()
            .into_boxed_slice(),
        );
        // Fixture needs &'static [u8]; combine headers + body.
        let mut full: Vec<u8> = response.to_vec();
        full.extend_from_slice(&zip_bytes);
        let full: &'static [u8] = Box::leak(full.into_boxed_slice());

        let library = std::env::temp_dir().join(format!("reka-zip-flow-{}", std::process::id()));
        fs::create_dir_all(&library).unwrap();
        let source = Source::parse("https://pixeldrain.com/u/fixture").unwrap();
        let url = url::Url::parse("http://127.0.0.1/api/file/fixture").unwrap();
        let agent = ureq::Agent::with_parts(
            ureq::Agent::config_builder()
                .proxy(None)
                .max_redirects(0)
                .build(),
            Fixture(full),
            DefaultResolver::default(),
        );
        let saw_extract = Cell::new(false);
        let receipt = transfer(
            &agent,
            &source,
            url,
            None,
            &library,
            "Zip Flow",
            never(),
            |p| {
                if p.stage == Stage::Extract {
                    saw_extract.set(true);
                }
            },
        )
        .unwrap();
        assert!(receipt.extracted);
        assert!(saw_extract.get());
        assert_eq!(
            fs::read(receipt.path.join("game").join("readme.txt")).unwrap(),
            b"hello game"
        );
        assert!(
            !receipt.path.join("game.zip").exists(),
            "archive must be deleted"
        );
        fs::remove_dir_all(library).unwrap();
    }

    #[test]
    fn an_oversized_content_length_is_refused_before_any_folder_is_created() {
        let library = std::env::temp_dir().join(format!("reka-space-test-{}", std::process::id()));
        fs::create_dir_all(&library).unwrap();
        let source = Source::parse("https://pixeldrain.com/u/fixture").unwrap();
        let url = url::Url::parse("http://127.0.0.1/api/file/fixture").unwrap();
        // 100 TB: no dev volume can hold it. The check must fire before
        // Destination::reserve, so no Downloads folder appears.
        let agent = ureq::Agent::with_parts(
            ureq::Agent::config_builder().proxy(None).max_redirects(0).build(),
            Fixture(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 109951162777600\r\n\r\n"),
            DefaultResolver::default(),
        );
        let err = transfer(
            &agent,
            &source,
            url,
            None,
            &library,
            "Huge",
            never(),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(
            err.message.contains("Not enough free space"),
            "{}",
            err.message
        );
        assert!(err.action.contains("another drive"));
        assert!(
            !library.join("Downloads").exists(),
            "nothing may be reserved"
        );
        let _ = fs::remove_dir_all(&library);
    }

    fn never() -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(false))
    }

    #[test]
    fn a_cancelled_flag_stops_the_transfer_and_deletes_the_partial_file() {
        let library = std::env::temp_dir().join(format!("reka-cancel-{}", std::process::id()));
        fs::create_dir_all(&library).unwrap();
        let source = Source::parse("https://pixeldrain.com/u/fixture").unwrap();
        let url = url::Url::parse("http://127.0.0.1/api/file/fixture").unwrap();
        let cancel = Arc::new(AtomicBool::new(true));
        let agent = ureq::Agent::with_parts(
            ureq::Agent::config_builder().proxy(None).max_redirects(0).build(),
            Fixture(
                b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Disposition: attachment; filename=game.bin\r\n\r\nbytes",
            ),
            DefaultResolver::default(),
        );
        let err = transfer(
            &agent,
            &source,
            url,
            None,
            &library,
            "Cancel",
            cancel,
            |_| {},
        )
        .unwrap_err();
        assert_eq!(err.code, Code::Cancelled);
        assert!(!err.action.is_empty());
        let folder = library.join("Downloads").join("Cancel");
        assert!(
            !folder.join(".reka.part").exists(),
            "the partial file must be gone"
        );
        assert!(!folder.exists(), "the reserved folder must be gone");
        let _ = fs::remove_dir_all(&library);
    }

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
    fn validates_provider_filename_and_preserves_archive_names() {
        assert_eq!(
            disposition_name("attachment; filename=\"Game; Part 1.rar\"").as_deref(),
            Some("Game; Part 1.rar"),
        );
        assert_eq!(
            disposition_name("attachment; filename=fallback.zip; filename*=UTF-8''Game%20Name.zip")
                .as_deref(),
            Some("Game Name.zip"),
        );
        for name in [
            "../game.zip",
            "x\\game.zip",
            "CON.zip",
            "LPT1.bin",
            ".reka.part",
            "game:stream",
        ] {
            assert_eq!(safe_filename(name), None);
        }
    }

    #[test]
    fn publishes_complete_files_and_cleans_up_incomplete_transfers() {
        let library =
            std::env::temp_dir().join(format!("reka-transfer-test-{}", std::process::id()));
        fs::create_dir(&library).unwrap();
        let snapshot = Cell::new(0);
        let mut first = Destination::reserve(&library, "Game").unwrap();
        let mut unfinished = Destination::reserve(&library, "Game").unwrap();
        let unfinished_dir = unfinished.folder.clone();
        let (file, size) = first
            .write(
                "game.zip",
                &b"valid"[..],
                Some(5),
                &AtomicBool::new(false),
                |progress| {
                    snapshot.set(progress.bytes_written);
                },
            )
            .unwrap();
        first.finished = true;
        drop(first);
        assert_eq!(size, 5);
        assert_eq!(fs::read(&file).unwrap(), b"valid");
        assert_eq!(snapshot.get(), 5);
        assert!(!file.with_file_name(".reka.part").exists());
        assert!(unfinished
            .write(
                "game.zip",
                &b"truncated"[..],
                Some(20),
                &AtomicBool::new(false),
                |_| {}
            )
            .is_err());
        drop(unfinished);
        assert!(!unfinished_dir.exists());
        assert_eq!(fs::read(&file).unwrap(), b"valid");
        fs::remove_dir_all(library).unwrap();
    }

    #[test]
    fn parts_share_one_folder_and_a_failure_removes_all_of_them() {
        let library = std::env::temp_dir().join(format!("reka-parts-{}", std::process::id()));
        fs::create_dir_all(&library).unwrap();
        let never = AtomicBool::new(false);

        let mut parts = Destination::reserve(&library, "Split").unwrap();
        let folder = parts.folder.clone();
        parts
            .write("game.part1.bin", &b"one"[..], Some(3), &never, |_| {})
            .unwrap();
        let error = parts
            .write("game.part1.bin", &b"two"[..], Some(3), &never, |_| {})
            .unwrap_err();
        assert!(error.message.contains("same file name"));
        parts
            .write("game.part2.bin", &b"two"[..], Some(3), &never, |_| {})
            .unwrap();
        // Two plain files: kept as they are, and the receipt names the folder.
        let receipt = finish(Some(parts), &never, &|_| {}).unwrap();
        assert_eq!(receipt.path, folder);
        assert!(!receipt.extracted);
        assert_eq!(fs::read(folder.join("game.part2.bin")).unwrap(), b"two");

        let mut failed = Destination::reserve(&library, "Broken").unwrap();
        let broken = failed.folder.clone();
        failed
            .write("a.bin", &b"one"[..], Some(3), &never, |_| {})
            .unwrap();
        assert!(failed
            .write("b.bin", &b"tw"[..], Some(3), &never, |_| {})
            .is_err());
        drop(failed);
        assert!(!broken.exists(), "a failed release leaves no parts behind");
        fs::remove_dir_all(library).unwrap();
    }

    #[test]
    fn cancel_stops_a_file_between_chunks() {
        let library = std::env::temp_dir().join(format!("reka-midcancel-{}", std::process::id()));
        fs::create_dir_all(&library).unwrap();
        let mut destination = Destination::reserve(&library, "Mid").unwrap();
        let folder = destination.folder.clone();
        let error = destination
            .write(
                "big.bin",
                &b"data"[..],
                Some(4),
                &AtomicBool::new(true),
                |_| {},
            )
            .unwrap_err();
        assert_eq!(error.code, Code::Cancelled);
        drop(destination);
        assert!(!folder.exists());
        fs::remove_dir_all(library).unwrap();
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
