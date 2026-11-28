//! macOS Windows-game engine: system Wine via Homebrew, per-game prefixes,
//! and the environment an Online-Fix needs (SteamAppId=480 + DLL overrides).
//!
//! Engine choice (2026-11-28): wine-stable cask, verified 11.0_1 on
//! formulae.brew.sh. A bundled GPTK/Highball engine is a later phase; this
//! module is the seam it will plug into.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::compat;
use crate::error::{Code, Error, Result};
use crate::onlinefix::OnlineFix;

/// What the engine layer can do on this machine right now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    pub available: bool,
    pub wine_path: Option<String>,
    pub wine_version: String,
    /// The exact command the user can run to install the engine.
    pub install_hint: String,
}

/// The Homebrew command that installs the engine. Kept in one place so the
/// UI and the error action always agree.
// The main brew cask was Gatekeeper-disabled 2026-09-01; the maintained
// source is the Gcenx tap (same packages WineHQ recommends). The unsigned
// app bundle needs de-quarantine or macOS SIGKILLs wine on first run.
// Both steps verified on this machine 2026-11-28 (wine-11.0 via Rosetta).
pub const INSTALL_CMD: &str =
    "brew install --cask gcenx/wine/wine-stable && xattr -dr com.apple.quarantine '/Applications/Wine Stable.app'";

pub fn status() -> Engine {
    let wine = compat::find_wine();
    Engine {
        available: wine.is_some(),
        wine_path: wine.as_ref().map(|(p, _)| p.to_string_lossy().into_owned()),
        wine_version: wine.map(|(_, v)| v).unwrap_or_default(),
        install_hint: INSTALL_CMD.into(),
    }
}

/// Per-game Wine prefix under the library, so one game's registry/DLL state
/// never leaks into another's. `{library}/.reka/wine/{safe-title}`.
pub fn prefix_for(library: &Path, title: &str) -> PathBuf {
    let safe: String = title
        .chars()
        .take(48)
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let safe = if safe.is_empty() { "game".into() } else { safe };
    library.join(".reka").join("wine").join(safe)
}

/// The environment a launch needs. Pure so tests can assert every variable.
/// Online-Fix games impersonate Spacewar (480) to the running Steam client;
/// WINEDLLOVERRIDES tells Wine to load the fix DLLs native first.
pub fn launch_env(prefix: &Path, fix: Option<&OnlineFix>) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "WINEPREFIX".to_string(),
            prefix.to_string_lossy().into_owned(),
        ),
        // No Gecko/Mono install prompts mid-launch; no desktop menu entries.
        (
            "WINEDLLOVERRIDES".to_string(),
            "mscoree,mshtml=;winemenubuilder.exe=d".to_string(),
        ),
        ("WINEDEBUG".to_string(), "-all".to_string()),
    ];
    if let Some(fix) = fix.filter(|f| f.detected) {
        // Merge the fix overrides ahead of the defaults.
        let merged = if fix.overrides.is_empty() {
            "mscoree,mshtml=;winemenubuilder.exe=d".to_string()
        } else {
            format!("{};mscoree,mshtml=;winemenubuilder.exe=d", fix.overrides)
        };
        env[1].1 = merged;
        env.push(("SteamAppId".into(), fix.fake_app_id.clone()));
        env.push(("SteamGameId".into(), fix.fake_app_id.clone()));
    }
    env
}

/// Refuse to launch when the engine is absent, with the exact install command.
pub fn require_engine() -> Result<(PathBuf, String)> {
    compat::find_wine().ok_or_else(|| {
        let mut err = Error::new(
            Code::UnsupportedPlatform,
            "No Windows engine is installed on this Mac.",
        );
        err.action = format!("Install Wine with: {INSTALL_CMD}");
        err
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix() -> OnlineFix {
        OnlineFix {
            detected: true,
            fake_app_id: "480".into(),
            real_app_id: Some("3164500".into()),
            overrides: "onlinefix64=n,b".into(),
            markers: vec!["OnlineFix.ini".into()],
        }
    }

    #[test]
    fn prefixes_are_per_game_and_sanitised() {
        let lib = Path::new("/Games");
        let a = prefix_for(lib, "Schedule I");
        let b = prefix_for(lib, "Elden Ring");
        assert_ne!(a, b);
        assert_eq!(a, Path::new("/Games/.reka/wine/Schedule_I"));
        assert_eq!(prefix_for(lib, ""), Path::new("/Games/.reka/wine/game"));
        assert_eq!(
            prefix_for(lib, "../evil"),
            Path::new("/Games/.reka/wine/___evil")
        );
    }

    #[test]
    fn an_online_fix_launch_impersonates_spacewar_with_native_dlls() {
        let env = launch_env(Path::new("/pfx"), Some(&fix()));
        let map: std::collections::HashMap<_, _> = env.into_iter().collect();
        assert_eq!(map["WINEPREFIX"], "/pfx");
        assert_eq!(map["SteamAppId"], "480");
        assert_eq!(map["SteamGameId"], "480");
        assert!(map["WINEDLLOVERRIDES"].starts_with("onlinefix64=n,b;"));
        assert!(map["WINEDLLOVERRIDES"].contains("winemenubuilder.exe=d"));
    }

    #[test]
    fn a_plain_game_gets_no_steam_impersonation() {
        let env = launch_env(Path::new("/pfx"), None);
        let map: std::collections::HashMap<_, _> = env.into_iter().collect();
        assert!(!map.contains_key("SteamAppId"));
        assert!(map.contains_key("WINEPREFIX"));
    }

    #[test]
    fn the_install_hint_is_the_exact_brew_command() {
        assert!(INSTALL_CMD.contains("wine-stable"));
        // Newer brew removed --no-quarantine; the plain cask install is the
        // command that actually works (verified on this machine 2026-11-28).
        assert!(INSTALL_CMD.starts_with("brew install --cask"));
    }
}
