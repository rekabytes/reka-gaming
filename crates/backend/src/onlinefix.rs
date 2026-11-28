//! OnlineFix / SteamFix detection, ported from Ascendara's
//! electron/modules/compat/onlinefix-parser.js (public repo, read 2026-11-28).
//!
//! The fix DLLs ship INSIDE the game archive; nothing here downloads them.
//! We scan for marker files, read FakeAppId/RealAppId from the fix ini
//! (default 480 = Spacewar), and build the Wine DLL-override list.
//! steam_api*.dll alone is never proof: regular games carry it too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Code, Error, Result};

/// Files that only ship with an Online-Fix / SteamFix / FreeTP / Photon fix.
/// Public alias so the launch guard can re-check markers after a scan.
pub fn is_marker_name(name: &str) -> bool {
    is_marker(name)
}

fn is_marker(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "onlinefix.ini"
            | "onlinefix64.dll"
            | "onlinefix.dll"
            | "steamfix.ini"
            | "steamfix64.dll"
            | "steamfix.dll"
            | "winmm.dll"
            | "dlllist.txt"
            | "emp.dll"
            | "custom.dll"
    ) || n.starts_with("launch_data.of")
        || (n.starts_with("online") && (n.ends_with(".dll") || n.ends_with(".ini")))
}

/// DLLs the fix replaces; Wine must load the game's native copy first.
fn override_dll(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("onlinefix") && n.ends_with(".dll")
        || n.starts_with("steamfix") && n.ends_with(".dll")
        || matches!(n.as_str(), "winmm.dll" | "emp.dll" | "custom.dll")
        || n.starts_with("steam_api") && n.ends_with(".dll")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFix {
    pub detected: bool,
    /// The app the fix impersonates for multiplayer (480 = Spacewar).
    pub fake_app_id: String,
    /// The game's real Steam app, when the ini names it.
    pub real_app_id: Option<String>,
    /// Wine WINEDLLOVERRIDES value, e.g. "onlinefix64=n,b;winmm=n,b".
    pub overrides: String,
    /// Marker file names found, for the UI and debugging.
    pub markers: Vec<String>,
}

/// Minimal ini reader: [Section] headers, key=value, ;/# comments.
pub fn parse_ini(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut section = String::from("Main");
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.entry(section.clone())
                .or_default()
                .insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    out
}

/// Folders worth scanning: game root, the exe's folder, and Unreal-style
/// Binaries/Win64 / Binaries/WinGDK dirs up to depth 4.
fn scan_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_path_buf()];
    let mut queue = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = queue.pop() {
        if depth >= 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with('.') || name == "_commonredist" || name == "redist" {
                continue;
            }
            let interesting = name == "binaries"
                || name == "win64"
                || name == "wingdk"
                || name == "engine"
                || name == "game";
            if interesting || depth == 0 {
                dirs.push(p.clone());
                queue.push((p, depth + 1));
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

/// Scan an extracted game folder for an online fix. Pure filesystem reads.
pub fn scan(game_dir: &Path) -> Result<Option<OnlineFix>> {
    if !game_dir.is_dir() {
        return Err(Error::new(Code::Io, "The game folder does not exist.")
            .with_detail(game_dir.display().to_string()));
    }
    let mut markers: Vec<String> = Vec::new();
    let mut dlls: Vec<String> = Vec::new();
    let mut ini_text: Option<String> = None;
    for dir in scan_dirs(game_dir) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            if !e.path().is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if is_marker(&name) && !markers.iter().any(|m| m.eq_ignore_ascii_case(&name)) {
                markers.push(name.clone());
            }
            if override_dll(&name) && !dlls.iter().any(|d| d.eq_ignore_ascii_case(&name)) {
                dlls.push(name.to_ascii_lowercase());
            }
            let lower = name.to_ascii_lowercase();
            if ini_text.is_none() && (lower == "onlinefix.ini" || lower == "steamfix.ini") {
                ini_text = std::fs::read_to_string(e.path()).ok();
            }
        }
    }
    if markers.is_empty() {
        return Ok(None);
    }

    let ini = ini_text.map(|t| parse_ini(&t)).unwrap_or_default();
    let main = ini.get("Main").cloned().unwrap_or_default();
    let fake = main.get("fakeappid").filter(|s| !s.is_empty()).cloned();
    let real = main.get("realappid").filter(|s| !s.is_empty()).cloned();
    let fake_app_id = fake.clone().unwrap_or_else(|| "480".into());
    // Ascendara: realAppId falls back to fakeAppId (480) when unnamed.
    let real_app_id = Some(real.unwrap_or_else(|| fake_app_id.clone()));

    dlls.sort();
    let overrides = dlls
        .iter()
        .map(|d| format!("{}=n,b", d.trim_end_matches(".dll")))
        .collect::<Vec<_>>()
        .join(";");

    markers.sort();
    Ok(Some(OnlineFix {
        detected: true,
        fake_app_id,
        real_app_id,
        overrides,
        markers,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("reka-of-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ini_sections_keys_and_comments_parse() {
        let ini =
            parse_ini("; comment\n[Main]\nFakeAppId=480\nRealAppId = 3164500\n# x\n[Other]\nA=1\n");
        assert_eq!(ini["Main"]["fakeappid"], "480");
        assert_eq!(ini["Main"]["realappid"], "3164500");
        assert_eq!(ini["Other"]["a"], "1");
    }

    #[test]
    fn steam_api_alone_is_not_a_fix() {
        let d = tmp("plain");
        std::fs::write(d.join("steam_api64.dll"), b"x").unwrap();
        std::fs::write(d.join("Game.exe"), b"x").unwrap();
        assert_eq!(scan(&d).unwrap(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_real_fix_folder_yields_ids_and_overrides() {
        let d = tmp("fix");
        std::fs::write(
            d.join("OnlineFix.ini"),
            "[Main]\nFakeAppId=480\nRealAppId=3164500\n",
        )
        .unwrap();
        std::fs::write(d.join("OnlineFix64.dll"), b"x").unwrap();
        std::fs::write(d.join("winmm.dll"), b"x").unwrap();
        std::fs::write(d.join("steam_api64.dll"), b"x").unwrap();
        let fix = scan(&d).unwrap().expect("fix must be detected");
        assert!(fix.detected);
        assert_eq!(fix.fake_app_id, "480");
        assert_eq!(fix.real_app_id.as_deref(), Some("3164500"));
        assert!(fix.overrides.contains("onlinefix64=n,b"));
        assert!(fix.overrides.contains("winmm=n,b"));
        assert!(fix.overrides.contains("steam_api64=n,b"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_ini_values_default_to_spacewar() {
        let d = tmp("default");
        std::fs::write(d.join("dlllist.txt"), b"onlinefix64.dll\n").unwrap();
        let fix = scan(&d).unwrap().unwrap();
        assert_eq!(fix.fake_app_id, "480");
        assert_eq!(fix.real_app_id.as_deref(), Some("480"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn markers_deep_in_ue_binaries_are_found() {
        let d = tmp("ue");
        let bin = d.join("Game").join("Binaries").join("Win64");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("OnlineFix64.dll"), b"x").unwrap();
        std::fs::write(d.join("OnlineFix.ini"), "[Main]\nFakeAppId=480\n").unwrap();
        let fix = scan(&d).unwrap().unwrap();
        assert!(fix
            .markers
            .iter()
            .any(|m| m.eq_ignore_ascii_case("OnlineFix64.dll")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_folder_is_an_io_error_with_detail() {
        let err = scan(Path::new("/no/such/reka-game-folder")).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(!err.detail.is_empty());
    }
}
