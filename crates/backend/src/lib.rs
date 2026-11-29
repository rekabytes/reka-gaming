//! Backend logic the desktop shell calls. The API server is `crates/api`.

pub mod account;
pub mod catalog;
pub mod compat;
pub mod defender;
pub mod detail;
pub mod diskspace;
pub mod download;
pub mod engine;
pub mod error;
pub mod extract;
pub mod install;
pub mod installed;
pub mod launch;
pub mod library_match;
pub mod onlinefix;
pub mod runtimes;
pub mod setup;
pub mod steam;
pub mod steam_import;

pub use error::{Code, Error, Result};

use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "Reka Gaming";

/// Desktop builds target Windows and macOS only.
pub const SUPPORTED_PLATFORMS: [&str; 2] = ["windows", "macos"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub app: String,
    pub version: String,
    pub ready: bool,
}

pub fn status() -> AppStatus {
    AppStatus {
        app: APP_NAME.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        ready: true,
    }
}

/// The platform this binary was compiled for, as the welcome screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Platform {
    /// Raw `std::env::consts::OS` value, for example "macos".
    pub os: String,
    /// Name to display, for example "macOS".
    pub label: String,
    /// CPU architecture, for example "aarch64".
    pub arch: String,
    /// False when the build target is one we do not ship.
    pub supported: bool,
}

/// Map a compile-time OS constant to a display name.
fn label_for(os: &str) -> &str {
    match os {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

pub fn platform() -> Platform {
    let os = std::env::consts::OS;
    Platform {
        os: os.into(),
        label: label_for(os).into(),
        arch: std::env::consts::ARCH.into(),
        supported: SUPPORTED_PLATFORMS.contains(&os),
    }
}

/// Games currently known to the backend. Storage is not wired up yet.
pub fn games() -> Vec<reka_db::GameEntry> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reports_this_crate_version() {
        let status = status();
        assert_eq!(status.app, "Reka Gaming");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert!(status.ready);
    }

    #[test]
    fn status_serializes_for_the_frontend() {
        let json = serde_json::to_string(&status()).expect("serialization failed");
        assert!(json.contains("\"ready\":true"));
    }

    #[test]
    fn games_is_empty_until_storage_exists() {
        assert!(games().is_empty());
    }

    #[test]
    fn only_windows_and_macos_are_supported() {
        assert_eq!(SUPPORTED_PLATFORMS, ["windows", "macos"]);
    }

    #[test]
    fn display_labels_cover_the_shipped_platforms() {
        assert_eq!(label_for("macos"), "macOS");
        assert_eq!(label_for("windows"), "Windows");
    }

    #[test]
    fn unsupported_platform_keeps_its_raw_name_and_is_flagged() {
        assert_eq!(label_for("freebsd"), "freebsd");
        assert!(!SUPPORTED_PLATFORMS.contains(&"linux"));
        assert!(!SUPPORTED_PLATFORMS.contains(&"freebsd"));
    }

    #[test]
    fn platform_reports_the_build_target() {
        let platform = platform();
        assert_eq!(platform.os, std::env::consts::OS);
        assert_eq!(platform.arch, std::env::consts::ARCH);
        assert!(!platform.label.is_empty());
        assert_eq!(
            platform.supported,
            SUPPORTED_PLATFORMS.contains(&platform.os.as_str())
        );
    }

    #[test]
    fn platform_serializes_to_camel_case_for_the_frontend() {
        let json = serde_json::to_string(&platform()).expect("serialization failed");
        assert!(json.contains("\"supported\""));
        assert!(json.contains("\"label\""));
        assert!(json.contains("\"arch\""));
    }
}
