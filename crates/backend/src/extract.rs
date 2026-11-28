//! Auto-extraction for finished downloads: zip and rar, in-process.
//!
//! Rules that keep the user's data safe:
//!   * Entry names are validated before anything is written. `..`, absolute
//!     paths and drive letters are rejected, never "sanitised".
//!   * The archive is deleted only after EVERY entry extracted successfully.
//!   * Extraction goes into the download's own folder, beside where the
//!     archive landed, so nothing escapes the game's directory.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Code, Error, Result};

/// Progress while extracting: entries done out of total.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractProgress {
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Rar,
}

/// Sniff magic bytes, not the extension: providers rename files freely.
pub fn sniff(path: &Path) -> Option<Kind> {
    let mut head = [0u8; 8];
    let n = File::open(path).ok()?.read(&mut head).ok()?;
    sniff_bytes(&head[..n])
}

fn sniff_bytes(head: &[u8]) -> Option<Kind> {
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        return Some(Kind::Zip);
    }
    if head.starts_with(b"Rar!\x1a\x07") {
        return Some(Kind::Rar);
    }
    None
}

/// A relative, traversal-free entry path, or None to refuse the entry.
fn safe_entry_path(name: &Path) -> Option<PathBuf> {
    let text = name.to_string_lossy();
    // Windows separators and drive letters are never legitimate entry names
    // on the platforms Reka ships; refuse them rather than reinterpret.
    if text.contains('\\') || text.contains(':') {
        return None;
    }
    let mut out = PathBuf::new();
    for comp in name.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None, // ParentDir, RootDir, Prefix: refuse.
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn cancelled_extract(path: &Path) -> Error {
    let mut error = Error::new(Code::Cancelled, "The extraction was cancelled.");
    error.detail = path.display().to_string();
    error.action =
        "Extracted files were kept; the archive was not deleted. Download again to finish.".into();
    error
}

fn archive_error(message: &str, path: &Path, detail: impl std::fmt::Display) -> Error {
    let text = format!("{}: {detail}", path.display());
    let mut error = Error::new(Code::Io, message).with_detail(text.clone());
    // A vanished USB volume surfaces as ENXIO / "Device not configured" in the
    // detail text (sometimes via the zip/rar layer, not an io::Error). Give the
    // same reconnect guidance the diskspace module gives for raw IO failures.
    let lower = text.to_ascii_lowercase();
    if lower.contains("device not configured") || lower.contains("no such device") {
        error.message = "The library drive disconnected during extraction.".into();
        error.action =
            "Reconnect the drive (try a direct port, not a hub), then start the download again."
                .into();
    }
    error
}

/// True for volume 2+ of a split RAR set (`game.part2.rar`). Those are read
/// through the first volume, never extracted on their own.
pub fn is_later_volume(path: &Path) -> bool {
    let archive = unrar::Archive::new(path);
    archive.is_multipart() && archive.first_part() != path
}

/// Extract `archive` into `dest`, then delete the archive. Returns the number
/// of entries written. On any failure the archive is left in place.
pub fn extract_and_remove(
    archive: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    progress: impl Fn(ExtractProgress),
) -> Result<u64> {
    let kind = sniff(archive).ok_or_else(|| {
        let mut error = Error::new(Code::InvalidInput, "This file is not a zip or rar archive.")
            .with_detail(archive.display().to_string());
        error.action = "The file was kept. Open it manually to inspect it.".into();
        error
    })?;
    fs::create_dir_all(dest)
        .map_err(|e| archive_error("Could not create the game folder.", dest, e))?;
    let written = match kind {
        Kind::Zip => extract_zip(archive, dest, cancel, &progress)?,
        Kind::Rar => extract_rar(archive, dest, cancel, &progress)?,
    };
    // Only now is it safe to remove the archive.
    fs::remove_file(archive).map_err(|e| {
        archive_error(
            "Extracted, but the archive could not be deleted.",
            archive,
            e,
        )
    })?;
    Ok(written)
}

fn extract_zip(
    archive: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &impl Fn(ExtractProgress),
) -> Result<u64> {
    let file = File::open(archive)
        .map_err(|e| archive_error("Could not open the archive.", archive, e))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| archive_error("The zip archive could not be read.", archive, e))?;
    let total = zip.len() as u64;
    let mut written = 0u64;
    for i in 0..zip.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_extract(archive));
        }
        let mut entry = zip
            .by_index(i)
            .map_err(|e| archive_error("A zip entry could not be read.", archive, e))?;
        let name = entry
            .name()
            .map(|n| PathBuf::from(n.as_ref()))
            .map_err(|e| archive_error("A zip entry name is not valid text.", archive, e))?;
        let Some(rel) = safe_entry_path(&name) else {
            return Err(archive_error(
                "The archive contains an unsafe path and was not extracted.",
                archive,
                name.display(),
            ));
        };
        let target = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| {
                archive_error("Could not create a folder from the archive.", &target, e)
            })?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    archive_error("Could not create a folder from the archive.", parent, e)
                })?;
            }
            let mut out = File::create(&target)
                .map_err(|e| archive_error("Could not write an extracted file.", &target, e))?;
            io::copy(&mut entry, &mut out)
                .map_err(|e| archive_error("An entry stopped while extracting.", &target, e))?;
            written += 1;
        }
        progress(ExtractProgress {
            done: (i + 1) as u64,
            total,
        });
    }
    Ok(written)
}

fn extract_rar(
    archive: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &impl Fn(ExtractProgress),
) -> Result<u64> {
    // Count entries first so progress has a real total.
    let total = {
        let listing = unrar::Archive::new(archive)
            .open_for_listing()
            .map_err(|e| {
                archive_error(
                    "The rar archive could not be opened.",
                    archive,
                    format!("{e:?}"),
                )
            })?;
        let mut n = 0u64;
        for entry in listing {
            entry.map_err(|e| {
                archive_error("A rar entry could not be read.", archive, format!("{e:?}"))
            })?;
            n += 1;
        }
        n
    };
    let mut cursor = unrar::Archive::new(archive)
        .open_for_processing()
        .map_err(|e| {
            archive_error(
                "The rar archive could not be opened.",
                archive,
                format!("{e:?}"),
            )
        })?;
    let mut written = 0u64;
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_extract(archive));
        }
        let header = cursor.read_header().map_err(|e| {
            archive_error("A rar entry could not be read.", archive, format!("{e:?}"))
        })?;
        let Some(entry) = header else { break };
        let name = entry.entry().filename.clone();
        let Some(rel) = safe_entry_path(&name) else {
            return Err(archive_error(
                "The archive contains an unsafe path and was not extracted.",
                archive,
                name.display(),
            ));
        };
        let target = dest.join(&rel);
        cursor = if entry.entry().is_directory() {
            fs::create_dir_all(&target).map_err(|e| {
                archive_error("Could not create a folder from the archive.", &target, e)
            })?;
            entry.skip().map_err(|e| {
                archive_error(
                    "A rar entry could not be skipped.",
                    archive,
                    format!("{e:?}"),
                )
            })?
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    archive_error("Could not create a folder from the archive.", parent, e)
                })?;
            }
            let next = entry.extract_to(&target).map_err(|e| {
                archive_error(
                    "An entry stopped while extracting.",
                    &target,
                    format!("{e:?}"),
                )
            })?;
            written += 1;
            next
        };
        done += 1;
        progress(ExtractProgress {
            done: done.min(total),
            total,
        });
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn never() -> std::sync::atomic::AtomicBool {
        std::sync::atomic::AtomicBool::new(false)
    }

    #[test]
    fn a_cancelled_flag_stops_before_any_entry_is_written() {
        let dir = tmp_dir("cancel");
        let archive = dir.join("game.zip");
        make_zip(
            &archive,
            &[("Game/data.bin", b"hello"), ("Game/more.bin", b"more")],
        );
        let dest = dir.join("out");
        let cancel = std::sync::atomic::AtomicBool::new(true);
        let err = extract_and_remove(&archive, &dest, &cancel, |_| {}).unwrap_err();
        assert_eq!(err.code, Code::Cancelled);
        assert!(!err.action.is_empty());
        assert!(archive.exists(), "a cancelled extract keeps the archive");
        assert!(
            !dest.join("Game/data.bin").exists(),
            "nothing may be written"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reka-extract-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = File::create(path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts = zip::write::FileOptions::<()>::default();
        for (name, data) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn only_later_rar_volumes_are_skipped() {
        for later in [
            "/x/game.part2.rar",
            "/x/game.part02.rar",
            "/x/game.part10.rar",
        ] {
            assert!(is_later_volume(Path::new(later)), "{later}");
        }
        for first in [
            "/x/game.part1.rar",
            "/x/game.part01.rar",
            "/x/game.rar",
            "/x/game.zip",
        ] {
            assert!(!is_later_volume(Path::new(first)), "{first}");
        }
    }

    #[test]
    fn sniff_uses_magic_bytes_not_extension() {
        assert_eq!(sniff_bytes(b"PK\x03\x04rest"), Some(Kind::Zip));
        assert_eq!(sniff_bytes(b"Rar!\x1a\x07\x01\x00"), Some(Kind::Rar));
        assert_eq!(sniff_bytes(b"Rar!\x1a\x07\x00"), Some(Kind::Rar));
        assert_eq!(sniff_bytes(b"not an archive"), None);
        assert_eq!(sniff_bytes(b""), None);
    }

    #[test]
    fn unsafe_entry_paths_are_refused() {
        for bad in ["../evil.txt", "/etc/passwd", "a/../../b", "C:\\x"] {
            assert!(
                safe_entry_path(Path::new(bad)).is_none(),
                "{bad} must be refused"
            );
        }
        assert_eq!(
            safe_entry_path(Path::new("Game/data.bin")).unwrap(),
            PathBuf::from("Game/data.bin")
        );
        assert_eq!(
            safe_entry_path(Path::new("./ok.txt")).unwrap(),
            PathBuf::from("ok.txt")
        );
        assert!(safe_entry_path(Path::new("")).is_none());
    }

    #[test]
    fn zip_extracts_then_deletes_the_archive() {
        let dir = tmp_dir("zip-ok");
        let archive = dir.join("game.zip");
        make_zip(&archive, &[("Game/", b""), ("Game/data.bin", b"hello")]);
        let dest = dir.join("out");
        let last = std::cell::Cell::new(ExtractProgress { done: 0, total: 0 });
        let written = extract_and_remove(&archive, &dest, &never(), |p| last.set(p)).unwrap();
        assert_eq!(written, 1);
        assert_eq!(last.get().done, 2);
        assert_eq!(last.get().total, 2);
        assert_eq!(fs::read(dest.join("Game/data.bin")).unwrap(), b"hello");
        assert!(!archive.exists(), "archive must be deleted after success");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_traversal_zip_is_refused_and_the_archive_is_kept() {
        let dir = tmp_dir("zip-evil");
        let archive = dir.join("evil.zip");
        make_zip(&archive, &[("../escape.txt", b"bad")]);
        let dest = dir.join("out");
        let err = extract_and_remove(&archive, &dest, &never(), |_| {}).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(archive.exists(), "archive must survive a failed extraction");
        assert!(
            !dir.join("escape.txt").exists(),
            "nothing may escape the folder"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_non_archive_is_rejected_and_kept() {
        let dir = tmp_dir("not-archive");
        let file = dir.join("game.rar"); // wrong magic on purpose
        fs::write(&file, b"this is not really a rar").unwrap();
        let err = extract_and_remove(&file, &dir.join("out"), &never(), |_| {}).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(file.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
