//! macOS compatibility: what lets a Windows game run on a Mac.
//!
//! Rosetta alone is not enough. It only translates x86_64 instructions; a Wine
//! engine is what actually runs the Windows binary.
//!
//! Reference: Ascendara `compat/wine-setup.js` and the macOS docs.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Directories a GUI app must search itself. An app launched from Finder does
/// not inherit the shell PATH, so Homebrew installs are invisible otherwise.
const EXTRA_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// Homebrew's own locations, in the order Apple Silicon then Intel use.
const BREW_PATHS: [&str; 2] = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compat {
    /// True on Apple Silicon, where a bundled engine is the better path.
    pub apple_silicon: bool,
    pub rosetta: bool,
    pub wine: bool,
    pub wine_version: String,
    pub wine_path: String,
    pub homebrew: bool,
    pub homebrew_path: String,
    /// True when a Windows game could actually launch right now.
    pub can_run_windows_games: bool,
    /// What is still missing, in the order it should be fixed.
    pub missing: Vec<String>,
}

/// Is this Apple Silicon? Asks the kernel, not the build target, so an x86_64
/// build running under Rosetta still reports the real hardware.
pub fn apple_silicon() -> bool {
    std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.optional.arm64"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
        .unwrap_or(false)
}

/// Search PATH plus the Homebrew directories for an executable.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = EXTRA_DIRS.iter().map(PathBuf::from).collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.into_iter()
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Windows has no execute bit. Wine and Homebrew are macOS tools, so this only
/// keeps the crate compiling there.
#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

pub fn find_homebrew() -> Option<PathBuf> {
    BREW_PATHS
        .iter()
        .map(PathBuf::from)
        .find(|p| is_executable(p))
        .or_else(|| find_tool("brew"))
}

/// Wine, preferring `wine` then `wine64`, as Ascendara does.
pub fn find_wine() -> Option<(PathBuf, String)> {
    for name in ["wine", "wine64"] {
        if let Some(bin) = find_tool(name) {
            let version = std::process::Command::new(&bin)
                .arg("--version")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            return Some((bin, version));
        }
    }
    None
}

/// The Homebrew cask that provides a system Wine on macOS.
/// Verified 2026-11-25 against formulae.brew.sh/api/cask/wine-stable.json.
pub const WINE_CASK: &str = "wine-stable";

/// What this Mac has, and what it still needs to run a Windows game.
pub fn status() -> Compat {
    let apple = apple_silicon();
    let rosetta = crate::install::has_rosetta();
    let wine = find_wine();
    let brew = find_homebrew();

    let mut missing = Vec::new();
    // Rosetta is only required on Apple Silicon.
    if apple && !rosetta {
        missing.push("rosetta".into());
    }
    if wine.is_none() {
        missing.push("wine".into());
    }

    Compat {
        apple_silicon: apple,
        rosetta,
        wine: wine.is_some(),
        wine_version: wine.as_ref().map(|(_, v)| v.clone()).unwrap_or_default(),
        wine_path: wine
            .as_ref()
            .map(|(p, _)| p.display().to_string())
            .unwrap_or_default(),
        homebrew: brew.is_some(),
        homebrew_path: brew.map(|p| p.display().to_string()).unwrap_or_default(),
        can_run_windows_games: missing.is_empty(),
        missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homebrew_dirs_are_searched_without_path() {
        // A Finder-launched app has a minimal PATH. The two brew dirs must be
        // searched regardless, or a Homebrew Wine looks absent.
        assert!(EXTRA_DIRS.contains(&"/opt/homebrew/bin"));
        assert!(EXTRA_DIRS.contains(&"/usr/local/bin"));
    }

    #[test]
    fn a_missing_tool_is_not_found() {
        assert!(find_tool("reka-not-a-real-tool-9x8y7z").is_none());
    }

    #[test]
    fn wine_cask_name_is_the_verified_one() {
        assert_eq!(WINE_CASK, "wine-stable");
    }

    #[test]
    fn status_never_claims_ready_while_something_is_missing() {
        let s = status();
        assert_eq!(s.can_run_windows_games, s.missing.is_empty());
        if s.wine {
            assert!(!s.wine_path.is_empty());
        }
    }

    #[test]
    fn intel_macs_do_not_require_rosetta() {
        let s = status();
        if !s.apple_silicon {
            assert!(!s.missing.contains(&"rosetta".to_string()));
        }
    }

    #[test]
    fn serializes_to_camel_case_for_the_frontend() {
        let json = serde_json::to_string(&status()).expect("serialization failed");
        assert!(json.contains("canRunWindowsGames"));
        assert!(json.contains("appleSilicon"));
    }

    #[test]
    fn serialised_field_names_match_the_frontend() {
        // Onboarding.svelte reads compat.appleSilicon / canRunWindowsGames.
        // A rename here silently disables the "not ready" warning.
        let c = Compat {
            apple_silicon: true,
            rosetta: false,
            wine: false,
            wine_version: String::new(),
            wine_path: String::new(),
            homebrew: true,
            homebrew_path: "/opt/homebrew/bin/brew".into(),
            can_run_windows_games: false,
            missing: vec!["rosetta".into(), "wine".into()],
        };
        let v: serde_json::Value = serde_json::to_value(&c).unwrap();
        for key in [
            "appleSilicon",
            "rosetta",
            "wine",
            "canRunWindowsGames",
            "homebrew",
        ] {
            assert!(v.get(key).is_some(), "missing field {key}");
        }
        assert!(
            v.get("ready").is_none(),
            "the UI must not use a `ready` field"
        );
    }
}
