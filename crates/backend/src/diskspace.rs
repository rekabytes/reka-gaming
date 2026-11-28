//! Free-space checks and drive-loss detection for the library volume.
//!
//! Two failures this module turns into plain language:
//!   * The drive is too full for the download (or the extract that follows).
//!     Checked before any bytes are written, with a margin so a nearly-full
//!     APFS volume is never pushed to zero.
//!   * The drive vanished mid-transfer (USB drop). The OS reports ENXIO /
//!     "Device not configured"; a generic IO error would send the user
//!     hunting for folder permissions instead of the cable.

use std::path::Path;

use crate::{Code, Error, Result};

/// Keep at least 1 GiB free after the operation. APFS on a full USB volume
/// slows down and, on this project's hardware, precedes drive drops.
const MARGIN: u64 = 1024 * 1024 * 1024;

/// Bytes available to a non-root user on the volume holding `path`.
/// The path may not exist yet; the nearest existing ancestor is queried.
#[cfg(unix)]
pub fn free_bytes(path: &Path) -> Result<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let mut anchor = path;
    while !anchor.exists() {
        anchor = anchor.parent().ok_or_else(|| {
            Error::new(Code::Io, "The library drive is not available.")
                .with_detail(path.display().to_string())
        })?;
    }
    let c = CString::new(anchor.as_os_str().as_bytes())
        .map_err(|_| Error::new(Code::Io, "The library path is not readable."))?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
        let err = std::io::Error::last_os_error();
        return Err(drive_error("Could not read the library drive.", err));
    }
    Ok(stat.f_bavail as u64 * stat.f_frsize as u64)
}

#[cfg(windows)]
pub fn free_bytes(path: &Path) -> Result<u64> {
    // GetDiskFreeSpaceExW via a narrow extern: no extra windows crate needed.
    // The wide path is built by hand from UTF-16.
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            avail: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let mut anchor = path;
    while !anchor.exists() {
        anchor = anchor.parent().ok_or_else(|| {
            Error::new(Code::Io, "The library drive is not available.")
                .with_detail(path.display().to_string())
        })?;
    }
    let wide: Vec<u16> = anchor
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        return Err(drive_error("Could not read the library drive.", err));
    }
    Ok(avail)
}

/// Refuse an operation of `needed` bytes unless the volume can hold it plus
/// the safety margin. `what` names the step for the message ("download",
/// "extraction").
pub fn require(path: &Path, needed: u64, what: &str) -> Result<()> {
    let free = free_bytes(path)?;
    let required = needed.saturating_add(MARGIN);
    if free >= required {
        return Ok(());
    }
    let mut error = Error::new(Code::Io, format!("Not enough free space for the {what}."))
        .with_detail(format!(
            "{}: needs {} plus a 1 GB margin, {} free on {}",
            what,
            gib(needed),
            gib(free),
            path.display()
        ));
    error.action =
        "Free up space on the library drive, or pick a library folder on another drive.".into();
    Err(error)
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

/// Map an OS error to a message. ENXIO (macOS "Device not configured") and
/// friends mean the volume disappeared, not that the folder is wrong.
pub fn drive_error(message: &str, err: std::io::Error) -> Error {
    let raw = err.raw_os_error();
    let vanished = raw == Some(libc_enxio())
        || raw == Some(libc_enodev())
        || err
            .to_string()
            .to_ascii_lowercase()
            .contains("device not configured");
    if vanished {
        let mut error = Error::new(
            Code::Io,
            "The library drive disconnected during the download.",
        )
        .with_detail(format!("{message} {err}"));
        error.action =
            "Reconnect the drive (try a direct port, not a hub), then download again.".into();
        return error;
    }
    Error::new(Code::Io, message).with_detail(err.to_string())
}

#[cfg(unix)]
fn libc_enxio() -> i32 {
    libc::ENXIO
}
#[cfg(unix)]
fn libc_enodev() -> i32 {
    libc::ENODEV
}
#[cfg(windows)]
fn libc_enxio() -> i32 {
    6
}
#[cfg(windows)]
fn libc_enodev() -> i32 {
    19
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_bytes_reports_a_real_volume() {
        let dir = std::env::temp_dir();
        let free = free_bytes(&dir).expect("temp dir volume must be readable");
        assert!(free > 0, "a live volume has some free space");
    }

    #[test]
    fn free_bytes_walks_up_to_an_existing_ancestor() {
        let ghost = std::env::temp_dir().join("reka-not-created-9x8y7z/child");
        assert!(!ghost.exists());
        assert!(free_bytes(&ghost).is_ok());
    }

    #[test]
    fn require_refuses_when_the_margin_cannot_be_met() {
        let dir = std::env::temp_dir();
        let free = free_bytes(&dir).unwrap();
        // Ask for everything that is free: the 1 GB margin must refuse it.
        let err = require(&dir, free, "download").unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(err.message.contains("Not enough free space"));
        assert!(err.action.contains("another drive"));
        assert!(err.detail.contains("margin"));
    }

    #[test]
    fn require_passes_for_a_small_need() {
        let dir = std::env::temp_dir();
        // 1 byte + margin; any dev machine has a spare GB on temp.
        require(&dir, 1, "download").expect("a byte plus margin must fit");
    }

    #[test]
    fn a_vanished_device_gets_the_reconnect_action() {
        let err = std::io::Error::from_raw_os_error(libc_enxio());
        let mapped = drive_error("Could not write the game file.", err);
        assert!(mapped.message.contains("disconnected"));
        assert!(mapped.action.contains("Reconnect"));
        assert!(!mapped.action.contains("folder exists"));
    }

    #[test]
    fn an_ordinary_io_error_keeps_the_original_message() {
        let err = std::io::Error::from_raw_os_error(13); // EACCES
        let mapped = drive_error("Could not write the game file.", err);
        assert_eq!(mapped.message, "Could not write the game file.");
        assert!(!mapped.message.contains("disconnected"));
    }
}
