//! The Windows game runtimes, and how to install them.
//!
//! URLs are the vendor's own, verified 2026-11-25. See
//! `.agents/memories/dependency-map.md` for the research.

use serde::Serialize;

/// How an installer is packaged and launched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Package {
    /// A plain executable, run with its silent switches.
    Exe,
    /// A Windows Installer package, run through msiexec.
    Msi,
    /// A zip whose payload is an exe. Unpack before running.
    ZipExe,
}

/// One runtime Reka can install on Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub key: &'static str,
    pub name: &'static str,
    pub why: &'static str,
    pub url: &'static str,
    /// File name to save the download as.
    pub file: &'static str,
    pub package: Package,
    /// Inner exe name when the download is a zip.
    pub inner: &'static str,
    /// Arguments that make the installer non-interactive.
    pub args: &'static [&'static str],
}

/// Exit codes that mean the runtime is present afterwards.
///
/// Windows Installer reports "already installed" and "reboot required" as
/// non-zero. Treating those as failure makes a healthy PC look broken.
/// Source: Ascendara `dependency-installer.js`, verified against MSI docs.
pub const OK_EXIT_CODES: [u32; 5] = [
    0,          // success
    1638,       // another version already installed
    1641,       // success, reboot initiated
    3010,       // success, reboot required
    0x80070666, // ERROR_PRODUCT_VERSION, same as 1638 via HRESULT
];

pub fn exit_is_success(code: u32) -> bool {
    OK_EXIT_CODES.contains(&code)
}

/// True when the installer succeeded but wants a restart to finish.
pub fn exit_needs_reboot(code: u32) -> bool {
    code == 1641 || code == 3010
}

/// The catalogue, in install order. .NET before XNA: XNA depends on it.
pub const CATALOGUE: [Runtime; 5] = [
    Runtime {
        key: "dotnet",
        name: ".NET Framework 4",
        why: "Required by many modern games.",
        url: "https://download.microsoft.com/download/9/5/A/95A9616B-7A37-4AF6-BC36-D6EA96C8DAAE/dotNetFx40_Full_x86_x64.exe",
        file: "dotNetFx40_Full_x86_x64.exe",
        package: Package::Exe,
        inner: "",
        args: &["/q", "/norestart"],
    },
    Runtime {
        key: "directx",
        name: "DirectX",
        why: "Graphics and audio components games call into.",
        url: "https://download.microsoft.com/download/1/7/1/1718CCC4-6315-4D8E-9543-8E28A4E18C4C/dxwebsetup.exe",
        file: "dxwebsetup.exe",
        package: Package::Exe,
        inner: "",
        args: &["/Q"],
    },
    Runtime {
        key: "openal",
        name: "OpenAL",
        why: "Audio for games that use it.",
        url: "https://openal.org/downloads/oalinst.zip",
        file: "oalinst.zip",
        package: Package::ZipExe,
        inner: "oalinst.exe",
        args: &["/s"],
    },
    Runtime {
        key: "vcredist",
        name: "Visual C++ runtime",
        why: "Most games need it to start at all.",
        url: "https://aka.ms/vs/17/release/vc_redist.x64.exe",
        file: "VC_redist.x64.exe",
        package: Package::Exe,
        inner: "",
        args: &["/install", "/passive", "/norestart"],
    },
    Runtime {
        key: "xna",
        name: "XNA Framework 4",
        why: "Needed by games built on XNA.",
        url: "https://download.microsoft.com/download/a/c/2/ac2c903b-e6e8-42c2-9fd7-bebac362a930/xnafx40_redist.msi",
        file: "xnafx40_redist.msi",
        package: Package::Msi,
        inner: "",
        args: &["/passive", "/norestart"],
    },
];

pub fn find(key: &str) -> Option<&'static Runtime> {
    CATALOGUE.iter().find(|r| r.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_runtime_has_a_presence_marker() {
        for r in CATALOGUE.iter() {
            assert!(marker(r.key).is_some(), "{} has no marker", r.key);
        }
        assert!(marker("nope").is_none());
    }

    #[test]
    fn directx_and_openal_are_file_checks_not_registry() {
        // The DirectX registry key exists on every modern Windows install, so
        // it cannot prove the legacy runtime is there.
        assert_eq!(
            marker("directx"),
            Some(Marker::File("System32\\d3dx9_43.dll"))
        );
        assert_eq!(
            marker("openal"),
            Some(Marker::File("System32\\OpenAL32.dll"))
        );
    }

    #[test]
    fn registry_markers_require_a_named_flag() {
        assert_eq!(
            marker("vcredist"),
            Some(Marker::Flag(
                r"SOFTWARE\Microsoft\DevDiv\VC\Servicing\14.0\RuntimeMinimum",
                "Install"
            ))
        );
        assert_eq!(
            marker("dotnet"),
            Some(Marker::Flag(
                r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full",
                "Install"
            ))
        );
    }

    #[test]
    fn xna_is_looked_up_under_wow6432node() {
        match marker("xna") {
            Some(Marker::Flag(path, value)) => {
                assert!(path.contains("WOW6432Node"), "XNA is 32-bit only");
                assert_eq!(value, "Installed");
            }
            other => panic!("unexpected marker: {other:?}"),
        }
    }

    #[test]
    fn already_installed_counts_as_success() {
        assert!(exit_is_success(1638));
        assert!(exit_is_success(0x80070666));
    }

    #[test]
    fn reboot_required_counts_as_success() {
        assert!(exit_is_success(1641));
        assert!(exit_is_success(3010));
        assert!(exit_needs_reboot(1641));
        assert!(exit_needs_reboot(3010));
        assert!(!exit_needs_reboot(0));
    }

    #[test]
    fn a_real_failure_is_not_success() {
        for code in [1u32, 1603, 1618, u32::MAX, 5] {
            assert!(!exit_is_success(code), "{code} must not pass");
        }
    }

    #[test]
    fn every_url_is_https_and_every_entry_has_a_reason() {
        for r in CATALOGUE.iter() {
            assert!(r.url.starts_with("https://"), "{} is not https", r.key);
            assert!(!r.why.is_empty());
            assert!(!r.file.is_empty());
            assert!(!r.args.is_empty(), "{} would run interactively", r.key);
        }
    }

    #[test]
    fn dotnet_is_installed_before_xna() {
        let pos = |k: &str| CATALOGUE.iter().position(|r| r.key == k).unwrap();
        assert!(pos("dotnet") < pos("xna"));
    }

    #[test]
    fn the_zip_entry_names_its_inner_exe() {
        for r in CATALOGUE.iter() {
            if r.package == Package::ZipExe {
                assert!(!r.inner.is_empty(), "{} needs an inner file name", r.key);
            }
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<&str> = CATALOGUE.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn find_returns_none_for_an_unknown_key() {
        assert!(find("nope").is_none());
        assert_eq!(find("vcredist").unwrap().name, "Visual C++ runtime");
    }
}

/// How presence is proven for a runtime.
///
/// A registry key merely existing is not proof: the DirectX key is on every
/// modern Windows install even when the legacy runtime games need is absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marker {
    /// A file that only the runtime itself places on disk.
    File(&'static str),
    /// A registry value that must read as 1.
    Flag(&'static str, &'static str),
}

/// The presence marker for a runtime, verified against Ascendara's
/// `DEPENDENCY_REGISTRY_PATHS` in `electron/modules/core/config.js`.
pub fn marker(key: &str) -> Option<Marker> {
    match key {
        // Install == 1 under the v4 Full key.
        "dotnet" => Some(Marker::Flag(
            r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full",
            "Install",
        )),
        // NOT the DirectX registry key: that exists on every modern Windows.
        // The legacy D3DX DLL is what older games actually need.
        "directx" => Some(Marker::File("System32\\d3dx9_43.dll")),
        "openal" => Some(Marker::File("System32\\OpenAL32.dll")),
        "vcredist" => Some(Marker::Flag(
            r"SOFTWARE\Microsoft\DevDiv\VC\Servicing\14.0\RuntimeMinimum",
            "Install",
        )),
        // XNA is 32-bit only, so it registers under WOW6432Node.
        "xna" => Some(Marker::Flag(
            r"SOFTWARE\WOW6432Node\Microsoft\XNA\Framework\v4.0",
            "Installed",
        )),
        _ => None,
    }
}

/// Is a runtime already installed?
#[cfg(windows)]
pub fn is_present(key: &str) -> bool {
    match marker(key) {
        Some(Marker::File(rel)) => {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            std::path::Path::new(&root).join(rel).is_file()
        }
        Some(Marker::Flag(path, value)) => reg_flag_is_set(path, value),
        None => false,
    }
}

/// Read a registry DWORD and require it to equal 1. Key existence is not enough.
#[cfg(windows)]
fn reg_flag_is_set(path: &str, value: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let full = format!("HKLM\\{path}");
    let out = std::process::Command::new("reg.exe")
        .args(["query", &full, "/v", value])
        .creation_flags(CREATE_NO_WINDOW)
        .stderr(std::process::Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            // A REG_DWORD line ends with 0x1.
            text.lines().any(|l| {
                l.contains(value)
                    && l.contains("REG_DWORD")
                    && l.split_whitespace().last() == Some("0x1")
            })
        }
        _ => false,
    }
}

/// Off Windows none of these runtimes apply, so none are "present".
#[cfg(not(windows))]
pub fn is_present(_key: &str) -> bool {
    false
}
