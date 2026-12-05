//! Auto-extraction for finished downloads: zip, rar and 7z, in-process.
//!
//! Entry handling follows Ascendara's downloader
//! (`binaries/AscendaraDownloader/src/util.rs` `clean_member_name` and
//! `member_path`, and `archive.rs`):
//!   * `\` and `/` both separate folders. A name is refused if it is empty,
//!     absolute, has a drive letter, or has a part that is empty, `.`, `..`,
//!     ends in a space or a dot, holds a control character or `:<>"|?*`, or is
//!     a Windows device name (CON, PRN, AUX, NUL, COM1-9, LPT1-9...).
//!   * Nothing is written through a symlink or reparse point in the folder.
//!   * Folders, links, RAR parts continued from an earlier volume, `.url`
//!     shortcuts and `_CommonRedist` are skipped.
//!   * RAR and 7z archives open with SteamRIP's password, `steamrip.com`.
//!   * Each extracted RAR or 7z file must be its stated size.
//!
//! Rules that keep the user's data safe:
//!   * The archive is deleted only after EVERY entry extracted successfully.
//!   * Extraction goes into the download's own folder, beside where the
//!     archive landed, so nothing escapes the game's directory.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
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
    SevenZ,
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
    if head.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return Some(Kind::SevenZ);
    }
    None
}

/// The password SteamRIP puts on its archives. Ascendara opens every RAR
/// with it; an archive without a password ignores it. Reka does the same for
/// 7z.
pub const PASSWORD: &str = "steamrip.com";

const RESERVED: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// Normalize an archive member name to forward slashes and refuse anything
/// that could escape the destination or that Windows cannot create.
/// Ported from Ascendara's `clean_member_name`.
fn clean_member_name(name: &str) -> Option<String> {
    let normalized = name.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    for part in trimmed.split('/') {
        let base = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let device = RESERVED.contains(&base.as_str())
            || ((base.starts_with("COM") || base.starts_with("LPT"))
                && base.len() == 4
                && base.as_bytes()[3].is_ascii_digit()
                && base.as_bytes()[3] != b'0');
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(' ')
            || part.ends_with('.')
            || part
                .chars()
                .any(|c| (c as u32) < 32 || ":<>\"|?*".contains(c))
            || device
        {
            return None;
        }
    }
    Some(trimmed.to_string())
}

/// Join a cleaned member name onto `root`, refusing to write through a
/// symlink or reparse point inside it. Ported from Ascendara's `member_path`.
fn member_path(root: &Path, clean: &str, archive: &Path) -> Result<PathBuf> {
    let mut target = root.to_path_buf();
    for part in clean.split('/') {
        target.push(part);
    }
    let mut current = target.clone();
    while current != root && current.starts_with(root) {
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() || is_reparse_point(&meta) {
                return Err(archive_error(
                    "The archive would write through a link and was not extracted.",
                    archive,
                    current.display(),
                ));
            }
        }
        if !current.pop() {
            break;
        }
    }
    Ok(target)
}

#[cfg(windows)]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_meta: &fs::Metadata) -> bool {
    false
}

/// Files left out of every game, as Ascendara does: web shortcuts and the
/// shared redistributables folder (Reka installs runtimes itself).
fn wanted_member(name: &str) -> bool {
    let lower = name.to_lowercase();
    !lower.ends_with(".url") && !lower.contains("_commonredist")
}

/// RAR stores Unix modes for archives made on Unix and Windows attributes
/// otherwise. From Ascendara's `rar_link`.
fn rar_link(attributes: u32) -> bool {
    if attributes & 0xF000 == 0xA000 && attributes & 0x8000 != 0 {
        return true;
    }
    attributes & 0x8000 == 0 && attributes & 0x400 != 0
}

/// 7z keeps Windows attributes in the low 16 bits. When bit 0x8000 is set,
/// the high 16 bits carry a Unix mode. A reparse point or a Unix symlink is a
/// link either way.
fn seven_z_link(attributes: u32) -> bool {
    let reparse_point = attributes & 0x400 != 0;
    let unix_link = attributes & 0x8000 != 0 && (attributes >> 16) & 0xF000 == 0xA000;
    reparse_point || unix_link
}

fn unsafe_name(archive: &Path, name: &str) -> Error {
    archive_error(
        "The archive contains an unsafe path and was not extracted.",
        archive,
        name,
    )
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
        let mut error = Error::new(
            Code::InvalidInput,
            "This file is not a zip, rar or 7z archive.",
        )
        .with_detail(archive.display().to_string());
        error.action = "The file was kept. Open it manually to inspect it.".into();
        error
    })?;
    fs::create_dir_all(dest)
        .map_err(|e| archive_error("Could not create the game folder.", dest, e))?;
    let written = match kind {
        Kind::Zip => extract_zip(archive, dest, cancel, &progress)?,
        Kind::Rar => extract_rar(archive, dest, cancel, &progress)?,
        Kind::SevenZ => extract_7z(archive, dest, cancel, &progress)?,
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
        let (name, is_dir, is_link) = {
            let raw = zip
                .by_index_raw(i)
                .map_err(|e| archive_error("A zip entry could not be read.", archive, e))?;
            let name = raw
                .name()
                .map(|n| n.to_string())
                .map_err(|e| archive_error("A zip entry name is not valid text.", archive, e))?;
            (name, raw.is_dir(), raw.is_symlink())
        };
        progress(ExtractProgress {
            done: (i + 1) as u64,
            total,
        });
        if is_dir || !wanted_member(&name) || is_link {
            continue;
        }
        let clean = clean_member_name(&name).ok_or_else(|| unsafe_name(archive, &name))?;
        let target = member_path(dest, &clean, archive)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                archive_error("Could not create a folder from the archive.", parent, e)
            })?;
        }
        let mut entry = zip
            .by_index(i)
            .map_err(|e| archive_error("A zip entry could not be read.", archive, e))?;
        let mut out = File::create(&target)
            .map_err(|e| archive_error("Could not write an extracted file.", &target, e))?;
        io::copy(&mut entry, &mut out)
            .map_err(|e| archive_error("An entry stopped while extracting.", &target, e))?;
        written += 1;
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
        let listing = unrar::Archive::with_password(archive, PASSWORD.as_bytes())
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
    let mut cursor = unrar::Archive::with_password(archive, PASSWORD.as_bytes())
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
        let name = entry.entry().filename.to_string_lossy().replace('\\', "/");
        let size = entry.entry().unpacked_size;
        let attributes = entry.entry().file_attr;
        let skip = entry.entry().is_directory()
            || entry.entry().is_split_before()
            || !wanted_member(&name)
            || rar_link(attributes);
        cursor = if skip {
            entry.skip().map_err(|e| {
                archive_error(
                    "A rar entry could not be skipped.",
                    archive,
                    format!("{e:?}"),
                )
            })?
        } else {
            let clean = clean_member_name(&name).ok_or_else(|| unsafe_name(archive, &name))?;
            let target = member_path(dest, &clean, archive)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    archive_error("Could not create a folder from the archive.", parent, e)
                })?;
            }
            // UnRAR writes the file and checks its CRC across volumes.
            let next = entry.extract_to(&target).map_err(|e| {
                archive_error(
                    "An entry stopped while extracting.",
                    &target,
                    format!("{e:?}"),
                )
            })?;
            let on_disk = fs::metadata(&target).map(|m| m.len()).unwrap_or(u64::MAX);
            if on_disk != size {
                return Err(archive_error(
                    "An extracted file is the wrong size. The archive may be damaged.",
                    &target,
                    format!("expected {size} bytes, wrote {on_disk}"),
                ));
            }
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

fn extract_7z(
    archive: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &impl Fn(ExtractProgress),
) -> Result<u64> {
    let mut reader =
        sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::from(PASSWORD))
            .map_err(|e| archive_error("The 7z archive could not be opened.", archive, e))?;
    let total = reader.archive().files.len() as u64;
    let mut written = 0u64;
    let mut done = 0u64;
    // The reader's callback can only return its own error type, so a Reka
    // error raised inside it waits here and replaces the reader's on the way out.
    let mut failure: Option<Error> = None;
    let mut stop = |error: Error| {
        failure = Some(error);
        sevenz_rust2::Error::Other("stopped by Reka".into())
    };
    let outcome = reader.for_each_entries(|entry, data| {
        if cancel.load(Ordering::Relaxed) {
            return Err(stop(cancelled_extract(archive)));
        }
        done += 1;
        progress(ExtractProgress {
            done: done.min(total),
            total,
        });
        let name = entry.name().replace('\\', "/");
        if entry.is_directory()
            || entry.is_anti_item()
            || !wanted_member(&name)
            || seven_z_link(entry.windows_attributes())
        {
            // Returning true still reads past the skipped bytes, which a solid
            // archive needs before it can reach the next entry.
            return Ok(true);
        }
        let clean = match clean_member_name(&name) {
            Some(clean) => clean,
            None => return Err(stop(unsafe_name(archive, &name))),
        };
        let target = match member_path(dest, &clean, archive) {
            Ok(target) => target,
            Err(error) => return Err(stop(error)),
        };
        if let Some(parent) = target.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return Err(stop(archive_error(
                    "Could not create a folder from the archive.",
                    parent,
                    e,
                )));
            }
        }
        let mut out = match File::create(&target) {
            Ok(out) => out,
            Err(e) => {
                return Err(stop(archive_error(
                    "Could not write an extracted file.",
                    &target,
                    e,
                )))
            }
        };
        let copied = match io::copy(data, &mut out) {
            Ok(copied) => copied,
            Err(e) => {
                return Err(stop(archive_error(
                    "An entry stopped while extracting.",
                    &target,
                    e,
                )))
            }
        };
        if copied != entry.size() {
            return Err(stop(archive_error(
                "An extracted file is the wrong size. The archive may be damaged.",
                &target,
                format!("expected {} bytes, wrote {copied}", entry.size()),
            )));
        }
        written += 1;
        Ok(true)
    });
    if let Some(error) = failure {
        return Err(error);
    }
    outcome.map_err(|e| archive_error("A 7z entry could not be extracted.", archive, e))?;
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

    fn make_7z(path: &Path, entries: &[(&str, &[u8])]) {
        let mut w = sevenz_rust2::ArchiveWriter::create(path).unwrap();
        for (name, data) in entries {
            w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), Some(*data))
                .unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn a_7z_extracts_into_folders_then_the_archive_is_deleted() {
        let dir = tmp_dir("7z-ok");
        let archive = dir.join("game.7z");
        make_7z(
            &archive,
            &[
                ("Game/bin/game.exe", b"exe"),
                ("Game\\data\\a.pak", b"pak"),
                ("Game/_CommonRedist/vc_redist.x64.exe", b"redist"),
                ("Game/Visit website.url", b"url"),
            ],
        );
        let dest = dir.join("out");
        let last = std::cell::Cell::new(ExtractProgress { done: 0, total: 0 });
        let written = extract_and_remove(&archive, &dest, &never(), |p| last.set(p)).unwrap();
        assert_eq!(written, 2, "the redist folder and the shortcut are skipped");
        assert_eq!(last.get().done, 4);
        assert_eq!(last.get().total, 4);
        assert_eq!(fs::read(dest.join("Game/bin/game.exe")).unwrap(), b"exe");
        assert_eq!(fs::read(dest.join("Game/data/a.pak")).unwrap(), b"pak");
        assert!(!dest.join("Game/_CommonRedist").exists());
        assert!(!dest.join("Game/Visit website.url").exists());
        assert!(!archive.exists(), "archive must be deleted after success");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_7z_locked_with_the_steamrip_password_opens() {
        let dir = tmp_dir("7z-password");
        let src = dir.join("src");
        fs::create_dir_all(src.join("Game")).unwrap();
        fs::write(src.join("Game").join("game.exe"), b"locked exe").unwrap();
        let archive = dir.join("game.7z");
        sevenz_rust2::compress_to_path_encrypted(&src, &archive, PASSWORD.into()).unwrap();
        // Without the password the contents must not be readable, or this
        // test would pass on an archive that was never locked.
        let unlocked = sevenz_rust2::ArchiveReader::open(&archive, sevenz_rust2::Password::empty())
            .and_then(|mut r| {
                r.for_each_entries(|_, data| {
                    io::copy(data, &mut io::sink())
                        .map(|_| true)
                        .map_err(Into::into)
                })
            });
        assert!(unlocked.is_err(), "the fixture must be encrypted");
        let dest = dir.join("out");
        extract_and_remove(&archive, &dest, &never(), |_| {}).unwrap();
        let exe = fs::read_dir(&dest)
            .unwrap()
            .flatten()
            .flat_map(|e| fs::read_dir(e.path()).into_iter().flatten().flatten())
            .find(|e| e.file_name() == "game.exe")
            .map(|e| fs::read(e.path()).unwrap());
        assert_eq!(exe.as_deref(), Some(&b"locked exe"[..]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_traversal_7z_is_refused_and_the_archive_is_kept() {
        let dir = tmp_dir("7z-evil");
        let archive = dir.join("evil.7z");
        make_7z(&archive, &[("../escape.txt", b"bad")]);
        let dest = dir.join("out");
        let err = extract_and_remove(&archive, &dest, &never(), |_| {}).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(err.message.contains("unsafe path"), "{}", err.message);
        assert!(archive.exists(), "archive must survive a failed extraction");
        assert!(
            !dir.join("escape.txt").exists(),
            "nothing may escape the folder"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_7z_keeps_the_archive() {
        let dir = tmp_dir("7z-cancel");
        let archive = dir.join("game.7z");
        make_7z(&archive, &[("Game/data.bin", b"hello")]);
        let cancel = std::sync::atomic::AtomicBool::new(true);
        let err = extract_and_remove(&archive, &dir.join("out"), &cancel, |_| {}).unwrap_err();
        assert_eq!(err.code, Code::Cancelled);
        assert!(archive.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn seven_z_links_are_recognised() {
        assert!(seven_z_link(0x400), "Windows reparse point");
        assert!(seven_z_link(0x8000 | (0o120777 << 16)), "Unix symlink");
        assert!(!seven_z_link(0x20), "plain archive bit");
        assert!(
            !seven_z_link(0x8000 | (0o100644 << 16)),
            "Unix regular file"
        );
    }

    #[test]
    fn sniff_uses_magic_bytes_not_extension() {
        assert_eq!(sniff_bytes(b"PK\x03\x04rest"), Some(Kind::Zip));
        assert_eq!(
            sniff_bytes(b"7z\xbc\xaf\x27\x1c\x00\x04"),
            Some(Kind::SevenZ)
        );
        assert_eq!(sniff_bytes(b"Rar!\x1a\x07\x01\x00"), Some(Kind::Rar));
        assert_eq!(sniff_bytes(b"Rar!\x1a\x07\x00"), Some(Kind::Rar));
        assert_eq!(sniff_bytes(b"not an archive"), None);
        assert_eq!(sniff_bytes(b""), None);
    }

    #[test]
    fn member_names_follow_ascendara() {
        // Ascendara's own cases (util.rs, tests::member_names).
        assert!(clean_member_name("Game/bin/game.exe").is_some());
        assert_eq!(
            clean_member_name("Game\\data\\a.pak").unwrap(),
            "Game/data/a.pak"
        );
        assert!(clean_member_name("../evil.exe").is_none());
        assert!(clean_member_name("/abs").is_none());
        assert!(clean_member_name("C:/x").is_none());
        assert!(clean_member_name("dir/CON.txt").is_none());
        assert!(clean_member_name("dir/COM1").is_none());
        assert!(clean_member_name("dir/COM0").is_some());
        assert!(clean_member_name("trailing./a").is_none());
    }

    #[test]
    fn windows_entry_names_are_accepted_and_traversal_is_not() {
        // unrar on Windows reports names like this; refusing them broke every
        // RAR download on Windows with "unsafe path".
        assert_eq!(
            clean_member_name("MECCHA CHAMELEON\\bin\\game.exe").unwrap(),
            "MECCHA CHAMELEON/bin/game.exe"
        );
        assert_eq!(clean_member_name("Game/").unwrap(), "Game");
        for bad in [
            "..\\evil.txt",
            "Game\\..\\..\\evil.dll",
            "\\Windows\\System32\\evil.dll",
            "save.dat:hidden",
            "a//b",
            "./ok.txt",
            "name ",
            "bad|pipe",
            "",
        ] {
            assert!(clean_member_name(bad).is_none(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn shortcuts_redistributables_and_links_are_skipped() {
        assert!(!wanted_member("Game/Visit website.url"));
        assert!(!wanted_member(
            "Game/_CommonRedist/vcredist/vc_redist.x64.exe"
        ));
        assert!(wanted_member("Game/bin/game.exe"));
        // A Unix symlink mode, and a Windows reparse-point attribute.
        assert!(rar_link(0xA1FF | 0x8000));
        assert!(rar_link(0x400));
        assert!(!rar_link(0x20));
    }

    #[test]
    fn a_link_inside_the_folder_is_not_written_through() {
        let dir = tmp_dir("member-link");
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let dest = dir.join("game");
        std::fs::create_dir_all(&dest).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, dest.join("data")).unwrap();
        #[cfg(unix)]
        assert!(member_path(&dest, "data/x.bin", &dir.join("a.zip")).is_err());
        assert_eq!(
            member_path(&dest, "bin/game.exe", &dir.join("a.zip")).unwrap(),
            dest.join("bin").join("game.exe")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_zip_with_windows_separators_extracts_into_folders() {
        let dir = tmp_dir("winsep");
        let zip = dir.join("game.zip");
        make_zip(
            &zip,
            &[("Game\\bin\\game.exe", b"exe"), ("Game\\readme.txt", b"hi")],
        );
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        extract_zip(&zip, &dest, &never(), &|_| {}).unwrap();
        assert_eq!(
            std::fs::read(dest.join("Game").join("bin").join("game.exe")).unwrap(),
            b"exe"
        );
        assert_eq!(
            std::fs::read(dest.join("Game").join("readme.txt")).unwrap(),
            b"hi"
        );
        let _ = std::fs::remove_dir_all(&dir);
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
