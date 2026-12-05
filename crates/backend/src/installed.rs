//! Detect games already present in the library folders, whether Reka
//! downloaded them or the user copied them in. Model: Ascendara's
//! games.json + per-folder sidecars (research 2026-11-28), simplified to
//! one sidecar per game folder: `{folder}/reka.json`.
//!
//! A folder counts as a game when it has a sidecar OR a plausible game
//! exe (launch::find_exes + pick_exe heuristics). Redist-only folders and
//! the .reka internals directory never count.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Code, Error, Result};
use crate::launch;

/// What Reka knows about one installed game folder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub title: String,
    pub folder: String,
    /// Catalog id when the game came from our catalog; empty for manual adds.
    #[serde(default)]
    pub catalog_id: String,
    #[serde(default)]
    pub steam_app_id: Option<u64>,
    /// "reka" (we downloaded it), "manual" (user added), "steam" (imported).
    pub source: String,
    /// The exe a launch would use, when one was found.
    #[serde(default)]
    pub exe: Option<String>,
    #[serde(default)]
    pub online_fix: bool,
}

/// The sidecar file name inside each game folder.
pub const SIDECAR: &str = "reka.json";

/// Read a sidecar, or None when absent/unreadable. A corrupt sidecar is not
/// fatal: the folder can still be detected by its exe.
pub fn read_sidecar(folder: &Path) -> Option<Installed> {
    let text = std::fs::read_to_string(folder.join(SIDECAR)).ok()?;
    let mut rec: Installed = serde_json::from_str(&text).ok()?;
    rec.folder = folder.to_string_lossy().into_owned();
    Some(rec)
}

/// Write the sidecar atomically (tmp + rename), like Ascendara's games.json.
pub fn write_sidecar(folder: &Path, rec: &Installed) -> Result<()> {
    let path = folder.join(SIDECAR);
    let tmp = folder.join(format!("{SIDECAR}.tmp"));
    let json = serde_json::to_vec_pretty(rec).map_err(|e| {
        Error::new(Code::Internal, "Could not encode the game record.").with_detail(e.to_string())
    })?;
    std::fs::write(&tmp, json).map_err(|e| {
        Error::new(Code::Io, "Could not write the game record.").with_detail(e.to_string())
    })?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        Error::new(Code::Io, "Could not save the game record.").with_detail(e.to_string())
    })?;
    Ok(())
}

/// Folders that are never games.
const SKIP: &[&str] = &[".reka", "_commonredist", "redist"];

/// Reka's download container inside a library: games install to
/// `{library}/Downloads/{title}`, so a root scan must descend into it.
/// Matches the folder download/mod.rs creates.
pub const DOWNLOADS_CONTAINER: &str = "Downloads";

/// Scan one library root for game folders. Bounded: one level of folders,
/// plus one extra level inside the download container, because Reka installs
/// games at `{library}/Downloads/{title}`. Never follows symlinks out.
pub fn scan_root(root: &Path) -> Result<Vec<Installed>> {
    if !root.is_dir() {
        return Err(Error::new(Code::Io, "The library folder does not exist.")
            .with_detail(root.display().to_string()));
    }
    let mut out = Vec::new();
    let entries = std::fs::read_dir(root).map_err(|e| {
        Error::new(Code::Io, "Could not read the library folder.").with_detail(e.to_string())
    })?;
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if !p.is_dir() || name.starts_with('.') {
            continue;
        }
        // The download container holds the games, so descend into it; the
        // other skip names hold no games at all.
        if name.eq_ignore_ascii_case(DOWNLOADS_CONTAINER) {
            let inner = std::fs::read_dir(&p).map_err(|e| {
                Error::new(Code::Io, "Could not read the downloads folder.")
                    .with_detail(e.to_string())
            })?;
            for ie in inner.flatten() {
                let ip = ie.path();
                let iname = ie.file_name().to_string_lossy().to_string();
                if !ip.is_dir() || iname.starts_with('.') {
                    continue;
                }
                if let Some(rec) = game_in(&ip, &iname) {
                    out.push(rec);
                }
            }
            continue;
        }
        if SKIP.contains(&name.to_lowercase().as_str()) {
            continue;
        }
        if let Some(rec) = game_in(&p, &name) {
            out.push(rec);
        }
    }
    out.sort_by_key(|a| a.title.to_lowercase());
    Ok(out)
}

/// One folder: its sidecar record, else a manual record if it has a game exe.
pub fn game_in(dir: &Path, fallback_title: &str) -> Option<Installed> {
    if let Some(mut rec) = read_sidecar(dir) {
        // Refresh the exe/fix facts; the folder may have changed.
        let exes = launch::find_exes(dir).unwrap_or_default();
        rec.exe = launch::pick_exe(&exes, &rec.title).map(|x| x.display().to_string());
        rec.online_fix = crate::onlinefix::scan(dir)
            .ok()
            .flatten()
            .map(|f| f.detected)
            .unwrap_or(false);
        return Some(rec);
    }
    // No sidecar: a plausible exe makes it a manual game.
    let exes = launch::find_exes(dir).unwrap_or_default();
    let exe = launch::pick_exe(&exes, fallback_title)?;
    let fix = crate::onlinefix::scan(dir)
        .ok()
        .flatten()
        .map(|f| f.detected)
        .unwrap_or(false);
    Some(Installed {
        title: fallback_title.to_string(),
        folder: dir.to_string_lossy().into_owned(),
        catalog_id: String::new(),
        steam_app_id: None,
        source: "manual".into(),
        exe: Some(exe.display().to_string()),
        online_fix: fix,
    })
}

/// Register one user-chosen folder as a game (manual import). Validates the
/// folder has an exe, writes the sidecar, returns the record.
pub fn add_folder(folder: &Path, title: &str) -> Result<Installed> {
    if !folder.is_dir() {
        return Err(Error::new(
            Code::InvalidInput,
            "Pick a game folder that exists.",
        ));
    }
    let title = title.trim();
    let title = if title.is_empty() {
        folder
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Game")
    } else {
        title
    };
    let exes = launch::find_exes(folder)?;
    let exe = launch::pick_exe(&exes, title).ok_or_else(|| {
        let mut e = Error::new(
            Code::InvalidInput,
            "No game executable was found in that folder.",
        );
        e.action = "Pick the folder that contains the game's .exe.".into();
        e
    })?;
    let fix = crate::onlinefix::scan(folder)
        .ok()
        .flatten()
        .map(|f| f.detected)
        .unwrap_or(false);
    let rec = Installed {
        title: title.into(),
        folder: folder.to_string_lossy().into_owned(),
        catalog_id: String::new(),
        steam_app_id: None,
        source: "manual".into(),
        exe: Some(exe.display().to_string()),
        online_fix: fix,
    };
    write_sidecar(folder, &rec)?;
    Ok(rec)
}

/// The in-progress marker `download/destination.rs` writes inside a game
/// folder while bytes are still arriving.
const PARTIAL: &str = ".reka.part";

/// Uninstall a game by deleting its folder. Guards so a wrong path can never
/// wipe a folder the user cares about:
///   * The folder must be a real directory of its own, never a symlink or a
///     file, and never a hidden or root-level path.
///   * It must look like a game: a sidecar, a plausible exe, or a direct
///     child of `{library}/Downloads` (a saved archive has none of the first
///     two until extraction writes the sidecar).
///   * A download must not be writing into it right now.
///
/// `library` is the configured library root; `None` skips the container and
/// root checks because nothing proves a root exists.
pub fn uninstall(folder: &Path, library: Option<&Path>) -> Result<()> {
    let meta = std::fs::symlink_metadata(folder).map_err(|e| {
        Error::new(Code::Io, "Could not read the game folder.").with_detail(e.to_string())
    })?;
    if meta.file_type().is_symlink() {
        let mut error = Error::new(
            Code::InvalidInput,
            "Reka will not delete a link to a folder.",
        );
        error.action = "Delete the game folder it points at instead.".into();
        return Err(error);
    }
    if !meta.is_dir() {
        return Err(Error::new(
            Code::InvalidInput,
            "Reka only deletes whole game folders.",
        ));
    }
    let Some(name) = folder.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Err(Error::new(
            Code::InvalidInput,
            "That is a drive root, not a game folder.",
        ));
    };
    if name.starts_with('.') {
        return Err(Error::new(
            Code::InvalidInput,
            "Reka will not delete an internal folder.",
        ));
    }
    if library == Some(folder) {
        return Err(Error::new(
            Code::InvalidInput,
            "Reka will not delete the library folder itself.",
        ));
    }
    let container = library.map(|l| l.join(DOWNLOADS_CONTAINER));
    if container.as_deref() == Some(folder) {
        return Err(Error::new(
            Code::InvalidInput,
            "Reka will not delete the Downloads container.",
        ));
    }
    let in_container = container.as_deref() == folder.parent();
    let game_like = folder.join(SIDECAR).is_file()
        || launch::find_exes(folder)
            .map(|exes| !exes.is_empty())
            .unwrap_or(false);
    if !in_container && !game_like {
        let mut error = Error::new(
            Code::InvalidInput,
            "That folder does not look like an installed game.",
        );
        error.action = "Pick the game's own folder inside the library.".into();
        return Err(error);
    }
    if std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with(PARTIAL))
        })
        .unwrap_or(false)
    {
        let mut error = Error::new(Code::InvalidInput, "This game is still downloading.");
        error.action = "Cancel the download on the Downloads page first.".into();
        return Err(error);
    }
    std::fs::remove_dir_all(folder).map_err(|e| {
        let mut error =
            Error::new(Code::Io, "Could not delete the game folder.").with_detail(e.to_string());
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            error.message = "The game folder is busy.".into();
            error.action = "Close the game and try again. Windows keeps files locked while a \
                            program is reading them."
                .into();
        }
        error
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("reka-inst-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_sidecar_folder_is_detected_and_refreshed() {
        let root = tmp("sidecar");
        let g = root.join("My Game");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("Game.exe"), b"x").unwrap();
        let rec = Installed {
            title: "My Game".into(),
            folder: String::new(),
            catalog_id: "abc".into(),
            steam_app_id: Some(1),
            source: "reka".into(),
            exe: None,
            online_fix: false,
        };
        write_sidecar(&g, &rec).unwrap();
        let found = scan_root(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].catalog_id, "abc");
        assert!(found[0].exe.is_some(), "exe refreshed");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_exe_only_folder_is_a_manual_game_and_redist_is_skipped() {
        let root = tmp("manual");
        let g = root.join("Copied Game");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("game.exe"), b"xxxx").unwrap();
        let r = root.join("_CommonRedist");
        std::fs::create_dir_all(&r).unwrap();
        std::fs::write(r.join("vcredist_x64.exe"), b"x").unwrap();
        let i = root.join("EmptyFolder");
        std::fs::create_dir_all(&i).unwrap();
        let found = scan_root(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source, "manual");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn add_folder_writes_a_sidecar_and_refuses_an_exe_less_folder() {
        let root = tmp("add");
        let g = root.join("Added");
        std::fs::create_dir_all(&g).unwrap();
        let err = add_folder(&g, "").unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        std::fs::write(g.join("Added.exe"), b"x").unwrap();
        let rec = add_folder(&g, "").unwrap();
        assert_eq!(rec.title, "Added");
        assert!(g.join(SIDECAR).exists());
        let back = read_sidecar(&g).unwrap();
        assert_eq!(back.folder, g.to_string_lossy());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_corrupt_sidecar_falls_back_to_exe_detection() {
        let root = tmp("corrupt");
        let g = root.join("Broken");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join(SIDECAR), b"not json").unwrap();
        std::fs::write(g.join("Broken.exe"), b"x").unwrap();
        let found = scan_root(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source, "manual");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_reka_game_in_the_downloads_container_survives_a_rescan() {
        // Regression: scan_root used to skip the download container entirely,
        // so our own installed games (library/Downloads/Title) vanished on
        // rescan. The container must be descended one level.
        let root = tmp("downloads-container");
        let game = root.join(DOWNLOADS_CONTAINER).join("Pack Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Pack Game.exe"), vec![0u8; 4096]).unwrap();
        let rec = Installed {
            title: "Pack Game".into(),
            folder: game.to_string_lossy().into_owned(),
            catalog_id: "abc".into(),
            steam_app_id: Some(7),
            source: "reka".into(),
            exe: None,
            online_fix: false,
        };
        write_sidecar(&game, &rec).unwrap();

        let found = scan_root(&root).unwrap();
        assert_eq!(
            found.len(),
            1,
            "the container must be scanned one level deep"
        );
        assert_eq!(found[0].source, "reka");
        assert_eq!(found[0].catalog_id, "abc");
        // The "Downloads" folder alone, with no game inside, stays invisible.
        let empty = tmp("downloads-empty");
        std::fs::create_dir_all(empty.join(DOWNLOADS_CONTAINER)).unwrap();
        assert!(scan_root(&empty).unwrap().is_empty());
    }

    #[test]
    fn a_missing_root_is_an_io_error_with_detail() {
        let err = scan_root(Path::new("/no/such/root/reka-test")).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(!err.detail.is_empty());
    }

    #[test]
    fn uninstall_deletes_a_game_folder_and_every_file_in_it() {
        let root = tmp("uninstall-ok");
        let game = root.join("Done Game");
        std::fs::create_dir_all(game.join("bin")).unwrap();
        std::fs::write(game.join("bin").join("Game.exe"), b"x").unwrap();
        std::fs::write(game.join(SIDECAR), b"{}").unwrap();
        uninstall(&game, None).unwrap();
        assert!(!game.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uninstall_refuses_a_plain_folder_that_is_not_a_game() {
        let root = tmp("uninstall-plain");
        let docs = root.join("Taxes");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("2025.pdf"), b"x").unwrap();
        let err = uninstall(&docs, None).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(docs.exists(), "a refused folder must survive");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uninstall_takes_an_archive_folder_inside_the_downloads_container() {
        // A saved-but-unextracted download has no sidecar and no exe: only
        // its place under {library}/Downloads marks it as ours to delete.
        let root = tmp("uninstall-container");
        let game = root.join(DOWNLOADS_CONTAINER).join("Archive Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("game.zip"), b"pk").unwrap();
        uninstall(&game, Some(&root)).unwrap();
        assert!(!game.exists());
        assert!(root.join(DOWNLOADS_CONTAINER).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uninstall_never_deletes_the_library_root_or_the_container() {
        let root = tmp("uninstall-roots");
        std::fs::create_dir_all(root.join(DOWNLOADS_CONTAINER)).unwrap();
        std::fs::write(root.join("game.exe"), b"x").unwrap(); // would look game-like
        let err = uninstall(&root, Some(&root)).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        let container = root.join(DOWNLOADS_CONTAINER);
        let err = uninstall(&container, Some(&root)).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(root.exists() && container.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uninstall_refuses_a_folder_with_a_partial_file() {
        let root = tmp("uninstall-live");
        let game = root.join("Live Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Game.exe"), b"x").unwrap();
        std::fs::write(game.join(PARTIAL), b"half").unwrap();
        let err = uninstall(&game, None).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(err.action.contains("Cancel the download"), "{}", err.action);
        assert!(game.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_refuses_a_symlink_and_keeps_what_it_targets() {
        let root = tmp("uninstall-symlink");
        let real = root.join("Real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("Game.exe"), b"x").unwrap();
        let link = root.join("Link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let err = uninstall(&link, None).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(real.exists(), "the link target must survive");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uninstall_refuses_a_file_and_a_hidden_folder() {
        let root = tmp("uninstall-shapes");
        let file = root.join("not-a-folder");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(uninstall(&file, None).unwrap_err().code, Code::InvalidInput);
        let hidden = root.join(".reka");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::write(hidden.join("Game.exe"), b"x").unwrap();
        assert_eq!(
            uninstall(&hidden, None).unwrap_err().code,
            Code::InvalidInput
        );
        assert!(hidden.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Fill in what the game index knows about scanned folders.
///
/// A folder Reka did not download has no sidecar, so it comes back with no app
/// id and the Library cannot fetch its art. The index carries the id for every
/// title it knows, so a scan can say what a folder is from its name alone. The
/// table is built once and shared, however many folders are scanned.
///
/// A sidecar is never rewritten here; this only fills what the scan reports.
pub fn enrich(games: &mut [Installed]) {
    crate::catalog::with_titles(|titles| {
        if titles.is_empty() {
            return;
        }
        for game in games {
            let hit = titles.resolve_folder(&game.folder, &game.title, &game.catalog_id);
            // A recorded id outranks a guessed one, and a recorded catalog id is
            // never replaced: enrich only fills gaps.
            if game.steam_app_id.is_none() {
                game.steam_app_id = hit.app_id;
            }
            if game.catalog_id.is_empty() {
                game.catalog_id = hit.catalog_id.unwrap_or_default();
            }
        }
    });
}

/// Record a completed Reka download next to the files we just wrote. The
/// sidecar carries the catalog id so a re-scan matches the card and art.
/// Never fatal: a failed sidecar write must not fail the download.
pub fn record_download(folder: &Path, catalog_id: &str, title: &str, steam_app_id: Option<u64>) {
    let mut exe = None;
    if let Ok(exes) = crate::launch::find_exes(folder) {
        exe = crate::launch::pick_exe(&exes, title).map(|p| p.to_string_lossy().into_owned());
    }
    let online_fix = crate::onlinefix::scan(folder)
        .ok()
        .flatten()
        .is_some_and(|f| f.detected);
    let rec = Installed {
        title: title.into(),
        folder: folder.to_string_lossy().into_owned(),
        catalog_id: catalog_id.into(),
        steam_app_id,
        source: "reka".into(),
        exe,
        online_fix,
    };
    let _ = write_sidecar(folder, &rec);
}

#[cfg(test)]
mod record_tests {
    use super::*;

    #[test]
    fn a_recorded_download_survives_a_rescan_with_catalog_id() {
        let root = std::env::temp_dir().join(format!("reka-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Test Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Test Game.exe"), vec![0u8; 4096]).unwrap();

        record_download(&game, "abc123", "Test Game", Some(42));
        let found = scan_root(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].catalog_id, "abc123");
        assert_eq!(found[0].steam_app_id, Some(42));
        assert_eq!(found[0].source, "reka");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn record_download_never_panics_on_a_missing_folder() {
        let missing = std::env::temp_dir().join(format!("reka-rec-gone-{}", std::process::id()));
        record_download(&missing, "x", "Gone", None);
        assert!(!missing.exists());
    }
}
