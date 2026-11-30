//! Play path: find the game exe, check Steam, guard the fix DLLs, launch.
//! Windows launches for real; macOS gets an honest UnsupportedPlatform error
//! until the Wine engine phase ships. Research: .agents/memories/ascendara-onlinefix.md

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Code, Error, Result};
use crate::onlinefix::{self, OnlineFix};

/// Folders that never hold the game binary.
const SKIP_DIRS: &[&str] = &[
    "_commonredist",
    "redist",
    "redistributables",
    "directx",
    "vcredist",
    "support",
    "docs",
    "manual",
    "soundtrack",
    "ost",
    "_installer",
];

/// Exe names that are installers/helpers, never the game.
const SKIP_EXES: &[&str] = &[
    "unins000.exe",
    "uninstall.exe",
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    "crashpad_handler.exe",
    "dxsetup.exe",
    "vcredist_x64.exe",
    "vcredist_x86.exe",
    "dotnetfx.exe",
    "oalinst.exe",
];

/// Pick the game exe: prefer a name matching the folder/title, else the
/// largest .exe (game binaries dwarf helpers). Pure for tests.
pub fn pick_exe(candidates: &[(PathBuf, u64)], title: &str) -> Option<PathBuf> {
    let usable: Vec<&(PathBuf, u64)> = candidates
        .iter()
        .filter(|(p, _)| {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();
            !SKIP_EXES.contains(&name.as_str())
        })
        .collect();
    if usable.is_empty() {
        return None;
    }
    let needle: String = title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if !needle.is_empty() {
        for (p, _) in &usable {
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let flat: String = stem.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            if flat == needle {
                return Some(p.clone());
            }
        }
    }
    usable
        .iter()
        .max_by_key(|(_, size)| *size)
        .map(|(p, _)| p.clone())
}

/// Walk the install (bounded depth) collecting .exe candidates outside
/// redist folders.
pub fn find_exes(root: &Path) -> Result<Vec<(PathBuf, u64)>> {
    let mut out = Vec::new();
    let mut queue = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = queue.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if p.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    queue.push((p, depth + 1));
                }
            } else if name.ends_with(".exe") {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((p, size));
            }
        }
    }
    Ok(out)
}

/// Pre-launch read-only guard: every marker DLL the fix needs must still be
/// present. Antivirus quarantine is the #1 confusing crash cause.
pub fn guard_fix(root: &Path, fix: Option<&OnlineFix>) -> Result<()> {
    let Some(fix) = fix else { return Ok(()) };
    if !fix.detected {
        return Ok(());
    }
    // Markers were found at scan time (possibly in Binaries/Win64); re-check
    // they still exist anywhere in the install now.
    let present = find_marker_names(root);
    for m in &fix.markers {
        if !present.iter().any(|n| n.eq_ignore_ascii_case(m)) {
            let mut err = Error::new(Code::Io, format!("{m} is missing from the game folder."));
            err.action = "Antivirus may have quarantined it. Restore the file in your antivirus, then play again.".into();
            return Err(err);
        }
    }
    Ok(())
}

/// Marker file names present anywhere in the install (bounded walk).
fn find_marker_names(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut queue = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = queue.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                queue.push((p, depth + 1));
            } else {
                let name = e.file_name().to_string_lossy().to_string();
                if onlinefix::is_marker_name(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// Is the Steam client running? Online-fix multiplayer needs it.
pub fn steam_running() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // tasklist is a console program. Hide its window, or it flashes each
        // time a game page or Play checks for Steam.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("tasklist")
            .args(["/fi", "imagename eq steam.exe", "/fo", "csv", "/nh"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("steam.exe"),
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("pgrep")
            .args(["-x", "steam"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayReport {
    pub exe: String,
    pub online_fix: Option<OnlineFix>,
    pub steam_running: bool,
    /// True when the process was actually spawned (Windows only today).
    pub launched: bool,
}

/// Prepare and (on Windows) launch a game. On macOS this returns the honest
/// UnsupportedPlatform error until the Wine engine phase ships.
pub fn play(game_dir: &Path, title: &str) -> Result<PlayReport> {
    if !game_dir.is_dir() {
        return Err(Error::new(Code::Io, "The game folder does not exist.")
            .with_detail(game_dir.display().to_string()));
    }
    let fix = onlinefix::scan(game_dir)?;
    guard_fix(game_dir, fix.as_ref())?;
    let exes = find_exes(game_dir)?;
    let exe = pick_exe(&exes, title).ok_or_else(|| {
        let mut e = Error::new(Code::Io, "No game executable was found in the folder.");
        e.action = "Re-download the game; the archive may be incomplete.".into();
        e
    })?;

    #[cfg(windows)]
    {
        let cwd = exe.parent().unwrap_or(game_dir);
        std::process::Command::new(&exe)
            .current_dir(cwd)
            .spawn()
            .map_err(|e| {
                Error::new(Code::Io, "Windows could not start the game.").with_detail(e.to_string())
            })?;
        Ok(PlayReport {
            exe: exe.display().to_string(),
            online_fix: fix,
            steam_running: steam_running(),
            launched: true,
        })
    }
    #[cfg(not(windows))]
    {
        play_macos(game_dir, &exe, fix)
    }
}

/// The program + args the OS uses to open an already-cleaned URI. Split out
/// so both the validated rungameid path and the fixed steam://open path share
/// one OS dispatch.
fn handler_for(clean_uri: &str) -> (String, Vec<String>) {
    if cfg!(target_os = "macos") {
        ("open".into(), vec![clean_uri.into()])
    } else if cfg!(windows) {
        (
            "cmd".into(),
            vec!["/C".into(), "start".into(), "".into(), clean_uri.into()],
        )
    } else {
        ("xdg-open".into(), vec![clean_uri.into()])
    }
}

/// The decision behind `require_steam`, split out so it is testable without
/// depending on whether Steam happens to be running on the build machine.
fn steam_gate(fix_detected: bool, steam_running: bool) -> Result<()> {
    if fix_detected && !steam_running {
        return Err(Error::new(
            Code::SteamNotRunning,
            "Steam is not running, but this game's online fix needs it.",
        ));
    }
    Ok(())
}

/// An online-fix game talks to the running Steam client as Spacewar. If the
/// client is not up, the fix cannot authenticate and the game fails in a
/// confusing way - so block the launch and hand control to the Start Steam
/// dialog. Ascendara gates here too, in its Proton branch; on Windows the
/// fix talks to the user's own client and is not blocked. Non-fix games
/// ignore Steam entirely.
pub fn require_steam(fix: Option<&onlinefix::OnlineFix>) -> Result<()> {
    steam_gate(fix.is_some_and(|f| f.detected), steam_running())
}

/// The OS-handler command that opens the literal `steam://open`. The URI is a
/// constant we control, not user input, so there is nothing to validate or
/// inject. Kept pure for a test of the shape.
pub fn steam_open_command() -> (String, Vec<String>) {
    handler_for("steam://open")
}

/// Start the Steam client through its own URI handler. Reka never ships or
/// locates steam.exe; the OS already knows what `steam://` means. This is
/// Ascendara's `shell.openExternal("steam://open")` equivalent.
pub fn start_steam() -> Result<()> {
    let (program, args) = steam_open_command();
    let mut cmd = std::process::Command::new(&program);
    cmd.args(&args);
    cmd.spawn().map_err(|e| {
        let mut err = Error::new(Code::Io, "Steam could not be started.");
        err.detail = format!("{program} {}: {e}", args.join(" "));
        err.action = "Open Steam yourself, sign in, then press Play again.".into();
        err
    })?;
    Ok(())
}

/// macOS: run the Windows exe through system Wine. Online-Fix games need the
/// native Steam client running (the fix talks to it as Spacewar); plain
/// games launch without it. The engine-missing error carries the exact brew
/// install command.
#[cfg(not(windows))]
fn play_macos(
    game_dir: &Path,
    exe: &Path,
    fix: Option<onlinefix::OnlineFix>,
) -> Result<PlayReport> {
    let (wine, version) = crate::engine::require_engine()?;
    require_steam(fix.as_ref())?;
    let running = steam_running();
    // Prefix lives beside the game: {game_dir}/../.reka/wine/{title} would
    // scatter state; keep it under the game's own folder parent (library).
    let library = game_dir.parent().unwrap_or(game_dir);
    let title = game_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("game");
    let prefix = crate::engine::prefix_for(library, title);
    std::fs::create_dir_all(&prefix).map_err(|e| {
        Error::new(Code::Io, "Could not create the Wine prefix.").with_detail(e.to_string())
    })?;
    let mut cmd = std::process::Command::new(&wine);
    cmd.current_dir(exe.parent().unwrap_or(game_dir)).arg(exe);
    for (k, v) in crate::engine::launch_env(&prefix, fix.as_ref()) {
        cmd.env(k, v);
    }
    cmd.spawn().map_err(|e| {
        Error::new(Code::Io, "Wine could not start the game.")
            .with_detail(format!("{version}: {e}"))
    })?;
    Ok(PlayReport {
        exe: exe.display().to_string(),
        online_fix: fix,
        steam_running: running,
        launched: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(path: &str, size: u64) -> (PathBuf, u64) {
        (PathBuf::from(path), size)
    }

    #[test]
    fn the_title_named_exe_wins_over_a_bigger_helper() {
        let c = vec![
            p("C:/Game/Binaries/Win64/helper_big.exe", 900),
            p("C:/Game/Schedule I.exe", 100),
        ];
        assert_eq!(
            pick_exe(&c, "Schedule I").unwrap().file_name().unwrap(),
            "Schedule I.exe"
        );
    }

    #[test]
    fn without_a_title_match_the_largest_usable_exe_wins() {
        let c = vec![
            p("C:/Game/unins000.exe", 5000),
            p("C:/Game/Game.exe", 800),
            p("C:/Game/small.exe", 10),
        ];
        assert_eq!(
            pick_exe(&c, "Other").unwrap().file_name().unwrap(),
            "Game.exe"
        );
    }

    #[test]
    fn installers_alone_mean_no_game() {
        let c = vec![
            p("C:/Game/unins000.exe", 5000),
            p("C:/Game/dxsetup.exe", 900),
        ];
        assert!(pick_exe(&c, "Game").is_none());
        assert!(pick_exe(&[], "Game").is_none());
    }

    #[test]
    fn redist_folders_are_skipped_by_the_walk() {
        let dir = std::env::temp_dir().join(format!("reka-launch-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("_CommonRedist")).unwrap();
        std::fs::create_dir_all(dir.join("Game")).unwrap();
        std::fs::write(dir.join("_CommonRedist/vcredist_x64.exe"), b"x").unwrap();
        std::fs::write(dir.join("Game/Game.exe"), b"game").unwrap();
        let exes = find_exes(&dir).unwrap();
        assert_eq!(exes.len(), 1);
        assert!(exes[0].0.ends_with("Game/Game.exe"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_quarantined_marker_blocks_launch_with_a_restore_action() {
        let dir = std::env::temp_dir().join(format!("reka-guard-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fix = OnlineFix {
            detected: true,
            fake_app_id: "480".into(),
            real_app_id: None,
            overrides: String::new(),
            markers: vec!["OnlineFix64.dll".into()],
        };
        let err = guard_fix(&dir, Some(&fix)).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(err.action.contains("antivirus"));
        std::fs::write(dir.join("OnlineFix64.dll"), b"x").unwrap();
        assert!(guard_fix(&dir, Some(&fix)).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(not(windows))]
    #[test]
    fn an_online_fix_game_refuses_to_launch_without_steam() {
        // Engine present but Steam absent: the gate must fire before spawn.
        // Skipped when Steam IS running (dev machine state varies).
        if steam_running() || crate::compat::find_wine().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("reka-steam-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Game.exe"), b"x").unwrap();
        std::fs::write(dir.join("OnlineFix.ini"), b"[Main]\nFakeAppId=480\n").unwrap();
        let err = play(&dir, "Game").unwrap_err();
        assert_eq!(err.code, Code::SteamNotRunning);
        assert!(err.message.contains("Steam"), "{}", err.message);
        assert!(!err.action.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_steam_gate_blocks_only_online_fix_games_without_steam() {
        // Pure: no dependency on whether Steam/Wine are on the build machine.
        // Fix + no Steam -> the dedicated code so the UI can show the dialog.
        let err = steam_gate(true, false).unwrap_err();
        assert_eq!(err.code, Code::SteamNotRunning);
        assert!(!err.action.is_empty());
        // Every other combination proceeds.
        assert!(steam_gate(true, true).is_ok(), "fix + Steam running plays");
        assert!(steam_gate(false, false).is_ok(), "no fix ignores Steam");
        assert!(steam_gate(false, true).is_ok());
    }

    #[test]
    fn steam_open_uses_the_os_handler_with_a_fixed_uri() {
        // The URI is our own constant, never user input.
        let (program, args) = steam_open_command();
        assert!(
            matches!(program.as_str(), "open" | "cmd" | "xdg-open"),
            "{program}"
        );
        assert!(args.iter().any(|a| a == "steam://open"), "{args:?}");
    }

    // Windows launches the .exe directly, so this only means something on macOS.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_play_without_an_engine_names_the_install_command() {
        // On a Mac with Wine installed this test would launch a game; guard
        // so the suite stays deterministic on dev machines that have Wine.
        if crate::compat::find_wine().is_some() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("reka-play-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Game.exe"), b"x").unwrap();
        let err = play(&dir, "Game").unwrap_err();
        assert_eq!(err.code, Code::UnsupportedPlatform);
        assert!(err.action.contains("wine-stable"), "{}", err.action);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The program + args that open a URI through the OS handler. Pure so the
/// shape is testable without running anything.
pub fn uri_command(uri: &str) -> Result<(String, Vec<String>)> {
    let id = crate::steam_import::validate_launch_uri(uri)?;
    let clean = crate::steam_import::launch_uri(id);
    // handler_for already picks the right program per OS, so the validated
    // rungameid path and the literal steam://open path share one dispatch.
    Ok(handler_for(&clean))
}

/// Launch a Steam-owned game through steam://rungameid/{id}. Steam handles
/// DRM, updates and the right compatibility layer, so Reka spawns nothing.
pub fn play_steam(uri: &str) -> Result<()> {
    let (program, args) = uri_command(uri)?;
    std::process::Command::new(&program)
        .args(&args)
        .spawn()
        .map_err(|e| {
            let mut err = Error::new(Code::Io, "Steam could not be asked to start the game.")
                .with_detail(e.to_string());
            err.action = "Make sure Steam is installed and running, then try again.".into();
            err
        })?;
    Ok(())
}

#[cfg(test)]
mod uri_tests {
    use super::*;

    #[test]
    fn a_valid_steam_uri_becomes_the_os_handler_command() {
        let (program, args) = uri_command("steam://rungameid/2626180").unwrap();
        assert!(
            matches!(program.as_str(), "open" | "cmd" | "xdg-open"),
            "{program}"
        );
        assert!(
            args.iter().any(|a| a == "steam://rungameid/2626180"),
            "{args:?}"
        );
        // Nothing that looks like a shell metacharacter reaches the args.
        for a in &args {
            assert!(!a.contains(';') && !a.contains(" && "), "{a}");
        }
    }

    #[test]
    fn a_foreign_uri_never_becomes_a_command() {
        for bad in [
            "https://evil.example/x",
            "steam://connect/169.254.0.1",
            "steam://rungameid/1;curl evil",
            "",
        ] {
            assert!(uri_command(bad).is_err(), "accepted {bad:?}");
        }
    }
}
