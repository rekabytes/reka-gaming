//! Moving the bytes.
//!
//! One part at a time into the folder `destination` reserved, after
//! `filename` approved the name. The read loop gives up on a cancel flag, on a
//! body longer than the announced `Content-Length`, or on a reply that turns out
//! to be a provider's HTML page rather than the file. `finish` then renames the
//! parts and unpacks them if they are an archive.

use super::destination::Destination;
use super::filename::disposition_name;
use super::filename::filename_from_url;
use super::filename::safe_filename;
use super::providers;
use super::providers::Source;
use super::{cancelled, file_error, transfer_error, Progress, Receipt, Stage};
use crate::{diskspace, extract, Code, Error, Result};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
use std::sync::Arc;

/// Where one part sits in a release, for disk checks and overall progress.
pub(super) struct Part {
    /// Parts left including this one.
    pub(super) remaining: u64,
    pub(super) count: u64,
    /// Bytes already written by earlier parts.
    pub(super) done_before: u64,
}

/// Fetch one part into the game folder, reserving the folder on the first
/// good response. Returns the bytes written.
#[allow(clippy::too_many_arguments)]
pub(super) fn fetch_part(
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
pub(super) fn finish(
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

/// One file, start to finish. The tests drive this with a fixture agent.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn transfer(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::providers::Source;
    use crate::download::test_support::never;
    use crate::download::test_support::Fixture;
    use crate::Code;
    use std::cell::Cell;
    use std::fs;
    use std::sync::atomic::AtomicBool;
    use ureq::unversioned::resolver::DefaultResolver;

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
    fn a_real_7z_download_extracts_so_the_library_can_play_it() {
        // A 7z used to be saved as-is with extracted:false, which hid Play in
        // the Library. Serve a genuine one and require the same outcome as zip.
        let scratch = std::env::temp_dir().join(format!("reka-7z-src-{}.7z", std::process::id()));
        {
            let mut w = sevenz_rust2::ArchiveWriter::create(&scratch).unwrap();
            w.push_archive_entry(
                sevenz_rust2::ArchiveEntry::new_file("game/game.exe"),
                Some(&b"seven zip game"[..]),
            )
            .unwrap();
            w.finish().unwrap();
        }
        let body = fs::read(&scratch).unwrap();
        fs::remove_file(&scratch).unwrap();
        let mut full = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-7z-compressed\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=game.7z\r\n\r\n",
            body.len()
        )
        .into_bytes();
        full.extend_from_slice(&body);
        let full: &'static [u8] = Box::leak(full.into_boxed_slice());

        let library = std::env::temp_dir().join(format!("reka-7z-flow-{}", std::process::id()));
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
        let receipt = transfer(
            &agent,
            &source,
            url,
            None,
            &library,
            "Seven Flow",
            never(),
            |_| {},
        )
        .unwrap();
        assert!(receipt.extracted, "a 7z must count as installed");
        assert_eq!(
            fs::read(receipt.path.join("game").join("game.exe")).unwrap(),
            b"seven zip game"
        );
        assert!(
            !receipt.path.join("game.7z").exists(),
            "archive must be deleted"
        );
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
}
