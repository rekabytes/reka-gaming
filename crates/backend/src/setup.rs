//! Real folder locations and dependency checks for onboarding.
//!
//! Nothing here installs anything. It reports what exists on this machine so the
//! user can decide, and the install step arrives with the downloader.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::error::{Code, Error, Result};

/// A place games could live, read from the actual machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// Absolute path to offer.
    pub path: String,
    /// Short name for the dropdown, for example "Macintosh HD".
    pub label: String,
    /// Why this is offered, for example "System drive".
    pub note: String,
    /// True for the one we preselect.
    pub recommended: bool,
    /// Free space on the volume, when it could be read. The folder step shows
    /// this so a nearly-full USB drive is visible before anything downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_bytes: Option<u64>,
}

/// One runtime Reka needs, and whether it is present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub key: String,
    pub name: String,
    pub why: String,
    pub installed: bool,
    /// Version string when we could read one, otherwise empty.
    pub version: String,
    /// True when Reka cannot work without it.
    pub required: bool,
}

fn location(path: PathBuf, label: &str, note: &str, recommended: bool) -> Location {
    let free_bytes = crate::diskspace::free_bytes(&path).ok();
    Location {
        path: path.to_string_lossy().into_owned(),
        label: label.into(),
        note: note.into(),
        recommended,
        free_bytes,
    }
}

/// The drive the OS runs from. `C:\` on Windows, `/` on macOS.
pub fn system_root() -> PathBuf {
    if cfg!(windows) {
        // SYSTEMDRIVE is set by Windows itself. Fall back to C: when absent.
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!("{drive}\\"))
    } else {
        PathBuf::from("/")
    }
}

/// Candidate library folders, best first. Only paths that exist are returned.
///
/// The system drive is always offered so the user can pick the root if they want.
pub fn suggested_locations() -> Vec<Location> {
    let mut out = Vec::new();
    let root = system_root();

    if cfg!(windows) {
        // Windows keeps games under the user profile by default.
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let games = Path::new(&profile).join("Games");
            out.push(location(
                games.clone(),
                "Games in your user folder",
                "Recommended",
                true,
            ));
            let _ = games;
        }
        out.push(location(
            root.clone(),
            "System drive",
            "Where Windows lives",
            false,
        ));
    } else {
        if let Some(home) = home_dir() {
            out.push(location(
                home.join("Games"),
                "Games in your home folder",
                "Recommended",
                true,
            ));
            out.push(location(
                home.join("Applications"),
                "Applications",
                "Your user Applications folder",
                false,
            ));
        }
        out.push(location(
            PathBuf::from("/Applications"),
            "Applications",
            "Shared by every user",
            false,
        ));
        out.push(location(
            root.clone(),
            "System drive",
            "Where macOS lives",
            false,
        ));

        // Other mounted volumes, which is where a second drive shows up on macOS.
        for volume in mounted_volumes() {
            out.push(location(
                volume.clone(),
                &volume_name(&volume),
                "External drive",
                false,
            ));
        }
    }

    // Keep only what exists, but never drop the recommended default: the user is
    // choosing a folder to create, so its parent must exist rather than the leaf.
    out.retain(|l| {
        let p = Path::new(&l.path);
        p.exists() || p.parent().map(|parent| parent.exists()).unwrap_or(false)
    });

    // Guarantee exactly one recommendation.
    if !out.iter().any(|l| l.recommended) {
        if let Some(first) = out.first_mut() {
            first.recommended = true;
        }
    }
    out
}

fn volume_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Mounted volumes under /Volumes, skipping the boot disk alias and our own home.
fn mounted_volumes() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/Volumes") else {
        return Vec::new();
    };
    let home = home_dir();
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        // The boot volume is already offered as the system drive.
        .filter(|p| volume_name(p) != "Macintosh HD" && volume_name(p) != "Recovery")
        // Do not offer a path inside the user's own home as an external drive.
        .filter(|p| match &home {
            Some(h) => !h.starts_with(p),
            None => true,
        })
        .collect();
    out.sort();
    out
}

/// The user's home directory without pulling in a crate.
pub fn home_dir() -> Option<PathBuf> {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Validate a folder the user typed or picked. Does not create anything.
pub fn check_folder(path: &str) -> Result<Location> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(
            Error::new(Code::InvalidInput, "Pick a folder for your library.")
                .with_detail("empty path"),
        );
    }
    let p = Path::new(trimmed);
    if !p.is_absolute() {
        return Err(Error::new(
            Code::InvalidInput,
            "Use a full path that starts at the drive.",
        )
        .with_detail(trimmed));
    }
    if p.exists() && !p.is_dir() {
        return Err(
            Error::new(Code::InvalidInput, "That path is a file, not a folder.")
                .with_detail(trimmed),
        );
    }
    // The leaf may not exist yet. Its parent must, or we cannot create it later.
    let anchor = if p.exists() {
        p
    } else {
        p.parent().unwrap_or(p)
    };
    if !anchor.exists() {
        return Err(
            Error::new(Code::Io, "That folder is not on a drive Reka can see.")
                .with_detail(trimmed),
        );
    }
    Ok(location(
        p.to_path_buf(),
        &volume_name(p),
        if p.exists() {
            "Exists"
        } else {
            "Will be created"
        },
        false,
    ))
}

/// Look for an executable on PATH. Returns its path when found.
fn which(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let suffixes: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    for dir in std::env::split_paths(&paths) {
        for suffix in suffixes {
            let candidate = dir.join(format!("{name}{suffix}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Ask a tool for its version. Bounded, and never fails the whole check.
fn probe_version(program: &Path, arg: &str) -> String {
    let mut command = std::process::Command::new(program);
    command.arg(arg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Most tools are console programs. Hide the window each probe opens.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(output) = command.output() else {
        return String::new();
    };
    if !output.status.success() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // First line only, trimmed, capped so a chatty tool cannot flood the UI.
    text.lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(80)
        .collect()
}

/// The runtimes and tools Reka needs, checked against this machine.
pub fn dependencies() -> Vec<Dependency> {
    let mut out = Vec::new();

    // A free function, not a closure: a closure would hold `out` borrowed and
    // block the direct pushes below.
    fn push(
        out: &mut Vec<Dependency>,
        key: &str,
        name: &str,
        why: &str,
        required: bool,
        program: &str,
        arg: &str,
    ) {
        let found = which(program);
        let version = found
            .as_ref()
            .map(|p| probe_version(p, arg))
            .unwrap_or_default();
        out.push(Dependency {
            key: key.into(),
            name: name.into(),
            why: why.into(),
            installed: found.is_some(),
            version,
            required,
        });
    }

    if cfg!(windows) {
        // Runtimes are registered in the registry, not on PATH, so `which`
        // cannot find them. Each is reported from its own registry marker.
        for r in crate::runtimes::CATALOGUE.iter() {
            let present = crate::runtimes::is_present(r.key);
            out.push(Dependency {
                key: r.key.into(),
                name: r.name.into(),
                why: r.why.into(),
                installed: present,
                version: String::new(),
                required: true,
            });
        }
    } else {
        push(
            &mut out,
            "xcode-clt",
            "Command line tools",
            "Needed to build and codesign some titles.",
            false,
            "xcode-select",
            "--version",
        );
        let compat = crate::compat::status();
        // Rosetta only matters on Apple Silicon; an Intel Mac runs x86 natively.
        if compat.apple_silicon {
            out.push(Dependency {
                key: "rosetta".into(),
                name: "Rosetta 2".into(),
                why: "Translates x86_64 code so a Wine engine can run.".into(),
                installed: compat.rosetta,
                version: String::new(),
                required: true,
            });
        }
        // Wine is what actually runs a Windows game. Without it nothing launches.
        out.push(Dependency {
            key: "wine".into(),
            name: "Wine".into(),
            why: "Runs Windows games on macOS. Without it nothing launches.".into(),
            installed: compat.wine,
            version: compat.wine_version.clone(),
            required: true,
        });
        out.push(Dependency {
            key: "homebrew".into(),
            name: "Homebrew".into(),
            why: "Installs Wine for you. Optional if you install Wine yourself.".into(),
            installed: compat.homebrew,
            version: String::new(),
            required: false,
        });
    }

    push(
        &mut out,
        "git",
        "Git",
        "Fetches sources hosted in a repository.",
        false,
        "git",
        "--version",
    );

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_root_matches_the_platform() {
        let root = system_root();
        assert!(root.is_absolute() || cfg!(windows));
        if cfg!(target_os = "macos") {
            assert_eq!(root, PathBuf::from("/"));
        }
    }

    #[test]
    fn suggestions_are_absolute_and_have_one_recommendation() {
        let list = suggested_locations();
        assert!(!list.is_empty(), "must offer at least the system drive");
        for l in &list {
            assert!(
                Path::new(&l.path).is_absolute(),
                "{} is not absolute",
                l.path
            );
            assert!(!l.label.is_empty());
        }
        assert_eq!(list.iter().filter(|l| l.recommended).count(), 1);
    }

    #[test]
    fn suggestions_only_offer_paths_we_can_reach() {
        for l in suggested_locations() {
            let p = Path::new(&l.path);
            let reachable = p.exists() || p.parent().map(|x| x.exists()).unwrap_or(false);
            assert!(reachable, "{} is not reachable", l.path);
        }
    }

    #[test]
    fn check_folder_rejects_empty_and_relative() {
        assert!(check_folder("").is_err());
        assert!(check_folder("   ").is_err());
        assert!(check_folder("relative/path").is_err());
    }

    #[test]
    fn check_folder_rejects_a_missing_drive() {
        // An absolute path on each OS; a leading slash is not absolute on Windows.
        let missing = if cfg!(windows) {
            r"Q:\definitely-not-a-real-drive-9x8y7z\Games"
        } else {
            "/definitely-not-a-real-drive-9x8y7z/Games"
        };
        let err = check_folder(missing).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(!err.action.is_empty());
    }

    #[test]
    fn check_folder_accepts_a_new_folder_under_a_real_parent() {
        let parent = std::env::temp_dir();
        let target = parent.join("reka-test-new-folder");
        let ok = check_folder(&target.to_string_lossy()).expect("should accept");
        assert_eq!(ok.note, "Will be created");
    }

    #[test]
    fn check_folder_accepts_an_existing_directory() {
        let dir = std::env::temp_dir();
        let ok = check_folder(&dir.to_string_lossy()).expect("should accept");
        assert_eq!(ok.note, "Exists");
    }

    #[test]
    fn check_folder_rejects_a_file() {
        // A file that exists on every platform we ship.
        let file = std::env::current_exe().expect("test binary path");
        let err = check_folder(&file.to_string_lossy()).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
    }

    #[test]
    fn dependencies_report_required_flags_and_names() {
        let deps = dependencies();
        assert!(!deps.is_empty());
        for d in &deps {
            assert!(!d.key.is_empty());
            assert!(!d.name.is_empty());
            assert!(!d.why.is_empty());
        }
        // git is checked on both platforms.
        assert!(deps.iter().any(|d| d.key == "git"));
    }

    #[test]
    fn a_missing_tool_is_reported_not_assumed() {
        assert!(which("reka-definitely-not-a-real-tool-9x8y7z").is_none());
    }

    #[test]
    fn dependencies_serialize_to_camel_case() {
        let json = serde_json::to_string(&dependencies()).expect("serialize");
        assert!(json.contains("\"installed\""));
        assert!(json.contains("\"required\""));
    }

    #[test]
    fn location_serializes_to_camel_case() {
        let json = serde_json::to_string(&suggested_locations()).expect("serialize");
        assert!(json.contains("\"recommended\""));
        assert!(json.contains("\"note\""));
    }
}
