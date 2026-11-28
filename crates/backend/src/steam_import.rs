//! Import games the user already owns in Steam. Model: Ascendara's
//! launcher-discovery.js (research 2026-11-28): Steam root ->
//! libraryfolders.vdf -> every appmanifest_{id}.acf, StateFlags & 4,
//! installdir must stay inside steamapps/common. Launch is a
//! steam://rungameid URI so Steam owns DRM and updates; no Wine needed
//! for games Steam can run itself.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Code, Error, Result};

/// One fully-installed Steam game found on this machine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamGame {
    pub app_id: u64,
    pub title: String,
    pub folder: String,
    pub size_bytes: u64,
    /// steam://rungameid/{id}
    pub launch_uri: String,
}

/// Steamworks redist, never a game.
const REDIST_APPID: u64 = 228980;

/// Types that are not playable games.
const SKIP_TYPES: &[&str] = &["dlc", "tool", "music", "config", "demo", "hardware"];

/// A parsed appmanifest, reduced to what import needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub app_id: u64,
    pub name: String,
    pub installdir: String,
    pub state_flags: u32,
    pub size_bytes: u64,
    pub kind: String,
}

/// Minimal VDF/ACF reader: quoted "key" "value" pairs, nested braces.
/// Only the flat fields we need are extracted; unknown structure is
/// skipped, never fatal. Pure for tests.
pub fn vdf_value(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key.to_lowercase());
    let lower = text.to_lowercase();
    let mut from = 0;
    while let Some(pos) = lower[from..].find(&needle) {
        let after = from + pos + needle.len();
        let rest = lower[after..].trim_start();
        if rest.starts_with('"') {
            let start = after + (lower[after..].len() - rest.len()) + 1;
            if let Some(end) = text[start..].find('"') {
                return Some(text[start..start + end].to_string());
            }
        }
        from = after;
    }
    None
}

/// Parse one appmanifest_{id}.acf. None when appid/name/installdir missing.
pub fn parse_manifest(text: &str) -> Option<Manifest> {
    let app_id: u64 = vdf_value(text, "appid")?.parse().ok()?;
    let name = vdf_value(text, "name")?;
    let installdir = vdf_value(text, "installdir")?;
    if name.trim().is_empty() || installdir.trim().is_empty() {
        return None;
    }
    Some(Manifest {
        app_id,
        name,
        installdir,
        state_flags: vdf_value(text, "stateflags")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        size_bytes: vdf_value(text, "sizeondisk")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        kind: vdf_value(text, "type").unwrap_or_default().to_lowercase(),
    })
}

/// Ascendara's rules: fully installed (bit 4), not redist/DLC/tool, and the
/// install dir must be a single safe path component (no escapes).
pub fn accept(m: &Manifest) -> bool {
    if m.app_id == REDIST_APPID || m.state_flags & 4 == 0 {
        return false;
    }
    if SKIP_TYPES.contains(&m.kind.as_str()) {
        return false;
    }
    let d = &m.installdir;
    !d.is_empty() && !d.contains("..") && !d.contains('/') && !d.contains('\\') && !d.contains(':')
}

/// Where Steam keeps its libraries on this platform.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(home) = crate::setup::home_dir() {
            roots.push(home.join("Library/Application Support/Steam"));
        }
    } else if cfg!(windows) {
        // Default install locations; registry lookup is a later refinement.
        for pf in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = std::env::var_os(pf) {
                roots.push(PathBuf::from(base).join("Steam"));
            }
        }
    }
    roots
}

/// Every steamapps dir: the root's own plus each libraryfolders.vdf entry.
pub fn steamapps_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let own = root.join("steamapps");
    if own.is_dir() {
        dirs.push(own);
    }
    for vdf in [
        root.join("steamapps/libraryfolders.vdf"),
        root.join("config/libraryfolders.vdf"),
    ] {
        let Ok(text) = std::fs::read_to_string(&vdf) else {
            continue;
        };
        // Each library block has "path" "<dir>".
        let mut from = 0;
        let lower = text.to_lowercase();
        while let Some(pos) = lower[from..].find("\"path\"") {
            let after = from + pos + 6;
            let rest = &text[after..];
            if let Some(q1) = rest.find('"') {
                if let Some(q2) = rest[q1 + 1..].find('"') {
                    let raw = &rest[q1 + 1..q1 + 1 + q2];
                    let lib = PathBuf::from(raw.replace("\\\\", "\\"));
                    let apps = lib.join("steamapps");
                    if apps.is_dir() && !dirs.contains(&apps) {
                        dirs.push(apps);
                    }
                }
            }
            from = after;
        }
    }
    dirs
}

/// Scan every library for fully-installed games. One bad manifest never
/// sinks the scan.
pub fn scan() -> Result<Vec<SteamGame>> {
    let roots = steam_roots();
    if roots.is_empty() {
        return Ok(Vec::new());
    }
    let mut out: Vec<SteamGame> = Vec::new();
    for root in roots {
        for apps in steamapps_dirs(&root) {
            let Ok(entries) = std::fs::read_dir(&apps) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(e.path()) else {
                    continue;
                };
                let Some(m) = parse_manifest(&text) else {
                    continue;
                };
                if !accept(&m) {
                    continue;
                }
                let folder = apps.join("common").join(&m.installdir);
                if !folder.is_dir() {
                    continue;
                }
                if out.iter().any(|g| g.app_id == m.app_id) {
                    continue;
                }
                out.push(SteamGame {
                    app_id: m.app_id,
                    title: m.name,
                    folder: folder.to_string_lossy().into_owned(),
                    size_bytes: m.size_bytes,
                    launch_uri: format!("steam://rungameid/{}", m.app_id),
                });
            }
        }
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACF: &str = r#""AppState"
{
    "appid"        "3164500"
    "Universe"      "1"
    "name"         "Schedule I"
    "StateFlags"    "4"
    "installdir"    "Schedule I"
    "SizeOnDisk"    "2184113159"
    "type"         "app"
}"#;

    #[test]
    fn a_real_manifest_parses_and_is_accepted() {
        let m = parse_manifest(ACF).unwrap();
        assert_eq!(m.app_id, 3164500);
        assert_eq!(m.name, "Schedule I");
        assert_eq!(m.state_flags, 4);
        assert!(accept(&m));
    }

    #[test]
    fn partial_downloads_dlcs_tools_and_redist_are_refused() {
        let mut m = parse_manifest(ACF).unwrap();
        m.state_flags = 2;
        assert!(!accept(&m));
        m.state_flags = 6;
        assert!(accept(&m));
        m.state_flags = 4;
        m.kind = "dlc".into();
        assert!(!accept(&m));
        m.kind = "app".into();
        m.app_id = 228980;
        assert!(!accept(&m));
    }

    #[test]
    fn installdir_escapes_are_refused() {
        let mut m = parse_manifest(ACF).unwrap();
        for bad in ["../evil", "a/b", "a\\b", "C:evil", ""] {
            m.installdir = bad.into();
            assert!(!accept(&m), "{bad} must be refused");
        }
    }

    #[test]
    fn a_manifest_missing_fields_is_none_not_a_panic() {
        assert!(parse_manifest(r#""AppState" { }"#).is_none());
        assert!(parse_manifest("garbage").is_none());
        assert!(vdf_value(ACF, "nosuch").is_none());
    }

    #[test]
    fn libraryfolders_paths_are_collected() {
        let dir = std::env::temp_dir().join(format!("reka-vdf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("Steam");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        let extra = dir.join("ExtraLib");
        std::fs::create_dir_all(extra.join("steamapps")).unwrap();
        let vdf = format!(
            r#""libraryfolders" {{ "0" {{ "path" "{}" }} }}"#,
            extra.to_string_lossy()
        );
        std::fs::write(root.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
        let dirs = steamapps_dirs(&root);
        assert!(dirs.contains(&root.join("steamapps")));
        assert!(dirs.contains(&extra.join("steamapps")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The one URI shape we will ever launch.
pub fn launch_uri(app_id: u64) -> String {
    format!("steam://rungameid/{app_id}")
}

/// Accept only our own generated rungameid URIs, so the shell command that
/// opens Steam can never be handed an arbitrary URL by the UI layer.
pub fn validate_launch_uri(uri: &str) -> Result<u64> {
    let rest = uri
        .strip_prefix("steam://rungameid/")
        .ok_or_else(|| Error::new(Code::InvalidInput, "That is not a Steam game link."))?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::new(
            Code::InvalidInput,
            "That is not a Steam game link.",
        ));
    }
    rest.parse::<u64>()
        .map_err(|_| Error::new(Code::InvalidInput, "Steam app id is too large."))
}

#[cfg(test)]
mod uri_tests {
    use super::*;

    #[test]
    fn only_rungameid_uris_with_digits_pass() {
        assert_eq!(
            validate_launch_uri("steam://rungameid/2626180").unwrap(),
            2626180
        );
        for bad in [
            "steam://connect/evil.example",
            "https://example.com",
            "steam://rungameid/",
            "steam://rungameid/42;rm -rf",
            "steam://rungameid/42 extra",
            "",
        ] {
            assert!(validate_launch_uri(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn scanned_games_carry_a_valid_uri() {
        let g = SteamGame {
            app_id: 10,
            title: "T".into(),
            folder: "/f".into(),
            size_bytes: 0,
            launch_uri: launch_uri(10),
        };
        assert_eq!(validate_launch_uri(&g.launch_uri).unwrap(), 10);
    }
}
