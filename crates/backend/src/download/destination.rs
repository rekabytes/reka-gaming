//! Where one download writes, and what it leaves behind.
//!
//! A release goes to `{library}/Downloads/{safe title}`. Bytes land in
//! `.reka.part` and are renamed only once the count matches, so a truncated
//! file stays visibly unfinished. Until `finished` is set, dropping the value
//! removes everything it wrote, which is what keeps a cancelled download from
//! leaving a folder behind.

use super::filename::safe_filename;
use super::{cancelled, file_error, transfer_error, Progress, Stage};
use crate::Result;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The game folder a download writes into. Until `finished` is set, dropping
/// it removes everything it wrote, so a failed or cancelled download leaves
/// nothing behind.
pub(super) struct Destination {
    pub(super) folder: PathBuf,
    /// Files committed so far, in download order.
    pub(super) files: Vec<PathBuf>,
    pub(super) finished: bool,
}

impl Destination {
    fn partial_path(&self) -> PathBuf {
        self.folder.join(".reka.part")
    }

    pub(super) fn reserve(library: &Path, title: &str) -> Result<Self> {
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
    pub(super) fn write(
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
    use crate::download::transfer::finish;
    use crate::Code;
    use std::cell::Cell;
    use std::fs;
    use std::sync::atomic::AtomicBool;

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
}
