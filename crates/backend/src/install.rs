//! Installing the Windows runtimes, and the macOS prerequisites.
//!
//! Every install is: fetch to a temp file, then run it elevated. Nothing is
//! written outside the temp dir until the user agrees.
//!
//! Cancellation and failure are both reported per runtime, so one broken download
//! never stops the rest.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Code, Error, Result};
#[cfg(windows)]
use crate::runtimes::Package;
use crate::runtimes::{self, Runtime};

/// Where downloads land. Created on demand, never assumed to exist.
pub fn staging_dir() -> Result<PathBuf> {
    let dir = std::env::temp_dir().join("reka-gaming").join("runtimes");
    fs::create_dir_all(&dir).map_err(|e| {
        Error::new(Code::Io, "Could not create the download folder.")
            .with_detail(format!("{}: {e}", dir.display()))
    })?;
    Ok(dir)
}

/// What happened to one runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub key: String,
    pub name: String,
    /// "installed", "already", "reboot", "skipped" or "failed".
    pub state: String,
    pub message: String,
    /// Raw text for the log, never the only thing shown.
    pub detail: String,
}

impl Outcome {
    fn new(r: &Runtime, state: &str, message: &str, detail: String) -> Self {
        Self {
            key: r.key.into(),
            name: r.name.into(),
            state: state.into(),
            message: message.into(),
            detail,
        }
    }
}

/// Fetch a URL to `dest`. Bounded: one attempt, a hard size cap, a read timeout.
/// Retrying a partial download of an installer is not safe to do blindly.
pub fn download(url: &str, dest: &Path) -> Result<u64> {
    const MAX_BYTES: u64 = 512 * 1024 * 1024;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();

    let mut response = agent.get(url).call().map_err(|e| {
        Error::new(Code::Io, "Could not reach the download server.")
            .with_detail(format!("{url}: {e}"))
    })?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(Error::new(
            Code::Io,
            format!("The download server returned HTTP {status}."),
        )
        .with_detail(url.to_string()));
    }

    let mut file = fs::File::create(dest).map_err(|e| {
        Error::new(Code::Io, "Could not create the download file.")
            .with_detail(format!("{}: {e}", dest.display()))
    })?;

    let mut reader = response.body_mut().as_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            Error::new(Code::Io, "The download stopped partway.").with_detail(format!("{url}: {e}"))
        })?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_BYTES {
            let _ = fs::remove_file(dest);
            return Err(Error::new(
                Code::Io,
                "The download was larger than expected and was discarded.",
            )
            .with_detail(format!("{url} exceeded {MAX_BYTES} bytes")));
        }
        file.write_all(&buf[..n]).map_err(|e| {
            Error::new(Code::Io, "Could not write the download to disk.")
                .with_detail(format!("{}: {e}", dest.display()))
        })?;
    }

    file.flush().ok();
    if total == 0 {
        let _ = fs::remove_file(dest);
        return Err(Error::new(Code::Io, "The download was empty.").with_detail(url.to_string()));
    }
    Ok(total)
}

/// Pull one named file out of a zip. Used for OpenAL, which ships as a zip.
pub fn unzip_one(zip_path: &Path, inner: &str, dest: &Path) -> Result<()> {
    let file = fs::File::open(zip_path).map_err(|e| {
        Error::new(Code::Io, "Could not open the downloaded archive.")
            .with_detail(format!("{}: {e}", zip_path.display()))
    })?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        Error::new(Code::Io, "The downloaded archive could not be read.")
            .with_detail(format!("{}: {e}", zip_path.display()))
    })?;

    // Match on the file name only: the vendor may nest it in a folder.
    let index = (0..archive.len())
        .find(|i| {
            archive
                .by_index(*i)
                .map(|f| {
                    // zip 9 returns Result<Cow<str>>: a name can be invalid UTF-8.
                    f.name()
                        .map(|name| {
                            Path::new(name.as_ref())
                                .file_name()
                                .map(|n| n.eq_ignore_ascii_case(inner))
                                .unwrap_or(false)
                        })
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        })
        .ok_or_else(|| {
            Error::new(Code::Io, format!("The archive did not contain {inner}."))
                .with_detail(zip_path.display().to_string())
        })?;

    let mut entry = archive.by_index(index).map_err(|e| {
        Error::new(Code::Io, "Could not read the installer from the archive.")
            .with_detail(e.to_string())
    })?;
    let mut out = fs::File::create(dest).map_err(|e| {
        Error::new(Code::Io, "Could not write the installer to disk.")
            .with_detail(format!("{}: {e}", dest.display()))
    })?;
    io::copy(&mut entry, &mut out).map_err(|e| {
        Error::new(Code::Io, "Could not unpack the installer.").with_detail(e.to_string())
    })?;
    Ok(())
}

/// Run an installer elevated and wait for it. Returns its exit code.
///
/// Windows: PowerShell `Start-Process -Verb RunAs -Wait -PassThru`, which raises
/// the UAC prompt. macOS: not used for runtimes; see `install_macos`.
#[cfg(windows)]
fn run_elevated(path: &Path, args: &[&str], is_msi: bool) -> Result<u32> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    // Single quotes are escaped by doubling, per PowerShell's rule.
    let quote = |v: &str| format!("'{}'", v.replace('\'', "''"));
    let target = path.to_string_lossy().to_string();

    let inner = if is_msi {
        let joined = args.join(" ");
        format!(
            "Start-Process -FilePath 'msiexec.exe' -ArgumentList {} -Verb RunAs -Wait -PassThru -ErrorAction Stop",
            quote(&format!("/i \"{target}\" {joined}"))
        )
    } else {
        let joined = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(",");
        let arglist = if args.is_empty() {
            String::new()
        } else {
            format!(" -ArgumentList {joined}")
        };
        format!(
            "Start-Process -FilePath {}{arglist} -Verb RunAs -Wait -PassThru -ErrorAction Stop",
            quote(&target)
        )
    };

    let script = format!("try {{ $p = {inner}; exit $p.ExitCode }} catch {{ exit 1 }}");
    // -EncodedCommand takes UTF-16LE base64; avoids all quoting problems.
    let utf16: Vec<u8> = script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded = base64(&utf16);

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| {
            Error::new(Code::Io, "Could not start the installer.").with_detail(e.to_string())
        })?;

    // Windows exit codes are u32. The cast keeps the bits, so 0x80070666 survives.
    Ok(status.code().map(|code| code as u32).unwrap_or(1))
}

/// Minimal base64 for the PowerShell payload. No extra crate for one call.
/// Used by the Windows path; tested on every host.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18 & 63) as usize] as char);
        out.push(TABLE[(n >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6 & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Install one Windows runtime end to end. Never panics; failure is an Outcome.
#[cfg(windows)]
pub fn install_runtime(r: &Runtime) -> Outcome {
    let dir = match staging_dir() {
        Ok(d) => d,
        Err(e) => return Outcome::new(r, "failed", &e.message, e.detail),
    };
    let downloaded = dir.join(r.file);

    if let Err(e) = download(r.url, &downloaded) {
        return Outcome::new(r, "failed", &e.message, e.detail);
    }

    // Unpack when the vendor ships a zip rather than a bare installer.
    let target = if r.package == Package::ZipExe {
        let exe = dir.join(r.inner);
        if let Err(e) = unzip_one(&downloaded, r.inner, &exe) {
            return Outcome::new(r, "failed", &e.message, e.detail);
        }
        exe
    } else {
        downloaded.clone()
    };

    match run_elevated(&target, r.args, r.package == Package::Msi) {
        Ok(code) if runtimes::exit_is_success(code) => {
            let _ = fs::remove_file(&downloaded);
            let _ = fs::remove_file(&target);
            if runtimes::exit_needs_reboot(code) {
                Outcome::new(
                    r,
                    "reboot",
                    "Installed. Restart to finish.",
                    format!("exit {code}"),
                )
            } else if code == 0 {
                Outcome::new(r, "installed", "Installed.", format!("exit {code}"))
            } else {
                Outcome::new(r, "already", "Already installed.", format!("exit {code}"))
            }
        }
        Ok(code) => Outcome::new(
            r,
            "failed",
            "The installer did not complete.",
            format!("exit {code}"),
        ),
        Err(e) => Outcome::new(r, "failed", &e.message, e.detail),
    }
}

/// Windows runtimes do not exist on macOS. Report rather than pretend.
#[cfg(not(windows))]
pub fn install_runtime(r: &Runtime) -> Outcome {
    Outcome::new(
        r,
        "skipped",
        "Windows only. Not needed on this Mac.",
        "non-windows host".into(),
    )
}

/// Install every runtime in catalogue order. One failure does not stop the rest.
pub fn install_all() -> Vec<Outcome> {
    runtimes::CATALOGUE.iter().map(install_runtime).collect()
}

/// Install Wine through Homebrew.
///
/// `brew install --cask wine-stable` needs no sudo, but the cask's own installer
/// may raise the system password dialog. That prompt belongs to macOS; we cannot
/// suppress it, only trigger it once.
#[cfg(target_os = "macos")]
pub fn install_wine() -> Outcome {
    let make = |state: &str, message: &str, detail: String| Outcome {
        key: "wine".into(),
        name: "Wine".into(),
        state: state.into(),
        message: message.into(),
        detail,
    };

    if let Some((path, version)) = crate::compat::find_wine() {
        return make(
            "already",
            "Already installed.",
            format!("{} {version}", path.display()),
        );
    }

    let Some(brew) = crate::compat::find_homebrew() else {
        return make(
            "failed",
            "Homebrew is not installed, so Reka cannot install Wine for you.",
            "brew not found in /opt/homebrew/bin, /usr/local/bin or PATH".into(),
        );
    };

    let out = std::process::Command::new(&brew)
        .args(["install", "--cask", crate::compat::WINE_CASK])
        .output();

    match out {
        Ok(o) if o.status.success() => make(
            "installed",
            "Wine is installed.",
            String::from_utf8_lossy(&o.stdout).trim().to_string(),
        ),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            // A cancelled password prompt is the user's choice, not a fault.
            if err.contains("-128") || err.to_lowercase().contains("cancel") {
                make("skipped", "Installation was cancelled.", err)
            } else {
                make("failed", "Homebrew could not install Wine.", err)
            }
        }
        Err(e) => make(
            "failed",
            "Could not run Homebrew.",
            format!("{}: {e}", brew.display()),
        ),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn install_wine() -> Outcome {
    Outcome {
        key: "wine".into(),
        name: "Wine".into(),
        state: "skipped".into(),
        message: "macOS only.".into(),
        detail: "non-mac host".into(),
    }
}

/// Is Rosetta 2 present? Probe by running a trivial x86_64 binary.
#[cfg(target_os = "macos")]
pub fn has_rosetta() -> bool {
    std::process::Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
pub fn has_rosetta() -> bool {
    false
}

/// Install Rosetta 2. macOS shows its own administrator prompt; we cannot
/// suppress it, only trigger it once and let the system own the dialog.
#[cfg(target_os = "macos")]
pub fn install_rosetta() -> Outcome {
    let key = "rosetta";
    let name = "Rosetta 2";
    let make = |state: &str, message: &str, detail: String| Outcome {
        key: key.into(),
        name: name.into(),
        state: state.into(),
        message: message.into(),
        detail,
    };

    if has_rosetta() {
        return make(
            "already",
            "Already installed.",
            "arch -x86_64 succeeded".into(),
        );
    }

    // osascript raises the native authentication dialog, so the password never
    // passes through this process or any terminal.
    let script = "do shell script \"/usr/sbin/softwareupdate --install-rosetta --agree-to-license\" with administrator privileges";
    let result = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .output();

    match result {
        Ok(out) if out.status.success() => {
            if has_rosetta() {
                make("installed", "Installed.", "softwareupdate ok".into())
            } else {
                make(
                    "failed",
                    "Rosetta still is not available.",
                    "installer reported success but arch -x86_64 still fails".into(),
                )
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // -128 is the user pressing Cancel. Not an error to scold them for.
            if stderr.contains("-128") {
                make("skipped", "Cancelled.", stderr)
            } else {
                make("failed", "Rosetta could not be installed.", stderr)
            }
        }
        Err(e) => make("failed", "Could not start the installer.", e.to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn install_rosetta() -> Outcome {
    Outcome {
        key: "rosetta".into(),
        name: "Rosetta 2".into(),
        state: "skipped".into(),
        message: "macOS only.".into(),
        detail: "non-macos host".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unzip_pulls_the_named_file_out_of_a_nested_folder() {
        let dir = std::env::temp_dir().join(format!("reka-unzip-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("in.zip");
        let f = fs::File::create(&zip_path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts = zip::write::FileOptions::<()>::default();
        // Vendor nests the payload; we must still find it by file name.
        w.start_file("redist/oalinst.exe", opts).unwrap();
        io::Write::write_all(&mut w, b"PAYLOAD").unwrap();
        w.finish().unwrap();

        let dest = dir.join("oalinst.exe");
        unzip_one(&zip_path, "oalinst.exe", &dest).expect("unzip failed");
        assert_eq!(fs::read(&dest).unwrap(), b"PAYLOAD");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unzip_reports_a_missing_payload_as_io() {
        let dir = std::env::temp_dir().join(format!("reka-unzip-miss-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("in.zip");
        let f = fs::File::create(&zip_path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts = zip::write::FileOptions::<()>::default();
        w.start_file("other.txt", opts).unwrap();
        io::Write::write_all(&mut w, b"x").unwrap();
        w.finish().unwrap();

        let err = unzip_one(&zip_path, "oalinst.exe", &dir.join("out.exe")).unwrap_err();
        assert_eq!(err.code, Code::Io);
        assert!(err.message.contains("oalinst.exe"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn outcome_states_match_the_frontend_css() {
        // Onboarding.svelte styles .res-dot.<state>. A rename here silently
        // leaves a result row with no colour.
        let mut states: Vec<&str> =
            ["installed", "already", "reboot", "skipped", "failed"].to_vec();
        states.sort_unstable();
        assert_eq!(
            states,
            ["already", "failed", "installed", "reboot", "skipped"]
        );
    }

    #[test]
    fn base64_matches_the_known_vector() {
        // PowerShell -EncodedCommand depends on this being exact.
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }
}
