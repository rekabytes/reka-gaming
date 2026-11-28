//! Add or remove the library folder as a Windows Defender exclusion.
//!
//! Cracked and repacked games often trip a false positive, and Defender then
//! deletes or locks a file in the middle of a download or an extraction. An
//! exclusion on the library folder stops that. Reka never turns Defender off.
//!
//! Ported from Ascendara's `folder-exclusion` handler
//! (`electron/modules/system/system.js`, commit `7379ebe`):
//!
//! 1. Check `(Get-MpComputerStatus).AntivirusEnabled`. When another antivirus
//!    is in charge, Defender is not scanning and an exclusion there does
//!    nothing, so say which antivirus to change instead.
//! 2. Run `Add-MpPreference` or `Remove-MpPreference` in an elevated PowerShell.
//!    That raises one UAC prompt.
//! 3. Windows hides the exclusion list from non-admin processes, so the
//!    elevated process reads the list back and writes it to a temp file. Reka
//!    reads that file to confirm the change stuck. Tamper Protection or a
//!    company policy can silently undo it.
//!
//! The user turns this on themselves, in Account. It is never automatic.

use std::path::Path;

use crate::{Code, Error, Result};

/// Windows' ERROR_CANCELLED, which the launcher exits with when the user
/// declines the UAC prompt.
#[cfg_attr(not(windows), allow(dead_code))]
const DECLINED: i32 = 1223;

/// The script the elevated PowerShell runs. It changes the exclusion, then
/// writes the full list, or the error, to `result_file`.
#[cfg_attr(not(windows), allow(dead_code))]
fn elevated_script(folder: &str, add: bool, result_file: &str) -> String {
    let cmdlet = if add {
        "Add-MpPreference"
    } else {
        "Remove-MpPreference"
    };
    let folder = quote(folder);
    let result_file = quote(result_file);
    format!(
        "$ErrorActionPreference = 'Stop'\n\
         try {{\n\
         \x20 {cmdlet} -ExclusionPath {folder}\n\
         \x20 @((Get-MpPreference).ExclusionPath) | Set-Content -LiteralPath {result_file} -Encoding UTF8\n\
         }} catch {{\n\
         \x20 'ERROR: ' + $_.Exception.Message | Set-Content -LiteralPath {result_file} -Encoding UTF8\n\
         }}"
    )
}

/// The non-elevated script that raises UAC and waits for the elevated one.
#[cfg_attr(not(windows), allow(dead_code))]
fn launcher_script(encoded: &str) -> String {
    format!(
        "try {{\n\
         \x20 Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ErrorAction Stop \
         -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand','{encoded}'\n\
         \x20 exit 0\n\
         }} catch {{\n\
         \x20 if ($_.Exception.Message -match 'cancel') {{ exit {DECLINED} }}\n\
         \x20 exit 1\n\
         }}"
    )
}

/// PowerShell single-quoted string: a quote is escaped by doubling it.
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Compare Windows paths the way Windows does: no case, no trailing slash,
/// either slash.
fn normalize(path: &str) -> String {
    path.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// What the elevated process wrote back.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    List(Vec<String>),
    Failed(String),
}

#[cfg_attr(not(windows), allow(dead_code))]
fn parse_reply(raw: &str) -> Reply {
    // PowerShell 5.1 writes a BOM with -Encoding UTF8.
    let text = raw.trim_start_matches('\u{feff}').trim();
    if let Some(message) = text.strip_prefix("ERROR:") {
        return Reply::Failed(message.trim().to_string());
    }
    Reply::List(
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(normalize)
            .collect(),
    )
}

/// Check the elevated process' reply against what we asked for.
#[cfg_attr(not(windows), allow(dead_code))]
fn confirm(folder: &str, add: bool, raw: &str) -> Result<()> {
    match parse_reply(raw) {
        Reply::Failed(message) => Err(io_error(
            "Windows Security refused the change.",
            "Open Windows Security and add the folder under Virus & threat protection, Exclusions.",
        )
        .with_detail(message)),
        Reply::List(list) => {
            let present = list.contains(&normalize(folder));
            if present == add {
                Ok(())
            } else if add {
                Err(io_error(
                    "Windows Security did not keep the exclusion.",
                    "Tamper Protection or a policy from your organisation may block it. Add the folder in Windows Security yourself.",
                ))
            } else {
                Err(io_error(
                    "Windows Security still lists the folder as an exclusion.",
                    "Remove it in Windows Security under Virus & threat protection, Exclusions.",
                ))
            }
        }
    }
}

fn io_error(message: &str, action: &str) -> Error {
    let mut error = Error::new(Code::Io, message);
    error.action = action.into();
    error
}

/// Add (`exclude = true`) or remove the library folder as a Defender exclusion.
///
/// Blocks while the UAC prompt is open, so call it from an async command.
pub fn set_exclusion(folder: &str, exclude: bool) -> Result<()> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err(Error::new(
            Code::InvalidInput,
            "Choose a library folder first.",
        ));
    }
    if !Path::new(folder).is_dir() {
        return Err(io_error(
            "The library folder does not exist.",
            "Pick the library folder again in Account, then try again.",
        ));
    }
    apply(folder, exclude)
}

#[cfg(windows)]
fn apply(folder: &str, exclude: bool) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let powershell = |args: &[&str]| {
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive"])
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
    };
    let encode = |script: &str| {
        let utf16: Vec<u8> = script
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        crate::install::base64(&utf16)
    };

    // 1. Is Defender the antivirus that is scanning?
    let scanning = powershell(&["-Command", "(Get-MpComputerStatus).AntivirusEnabled"])
        .ok()
        .filter(|out| out.status.success())
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .trim()
                .eq_ignore_ascii_case("true")
        });
    if exclude && scanning != Some(true) {
        return Err(io_error(
            "Windows Security is not scanning on this PC, so another antivirus is probably in charge.",
            "Add the library folder as an exclusion in that antivirus instead.",
        ));
    }

    // 2. Change it in an elevated process that reports back through a file.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let result_file =
        std::env::temp_dir().join(format!("reka-exclusion-{}-{nanos}.txt", std::process::id()));
    let result_path = result_file.to_string_lossy().to_string();
    let inner = encode(&elevated_script(folder, exclude, &result_path));
    let outer = encode(&launcher_script(&inner));

    let launched = powershell(&["-EncodedCommand", &outer]);
    let reply = std::fs::read_to_string(&result_file).unwrap_or_default();
    let _ = std::fs::remove_file(&result_file);

    let status = launched.map_err(|error| {
        io_error(
            "Reka could not start PowerShell.",
            "Add the folder in Windows Security under Virus & threat protection, Exclusions.",
        )
        .with_detail(error.to_string())
    })?;
    if status.status.code() == Some(DECLINED) {
        let mut error = Error::new(Code::Cancelled, "The administrator prompt was declined.");
        error.action = "Try again and choose Yes when Windows asks.".into();
        return Err(error);
    }
    if reply.trim().is_empty() {
        return Err(io_error(
            "Windows Security did not report back.",
            "Try again. If it keeps happening, add the folder in Windows Security yourself.",
        )
        .with_detail(String::from_utf8_lossy(&status.stderr).trim().to_string()));
    }

    // 3. Confirm the list now says what we asked for.
    confirm(folder, exclude, &reply)
}

#[cfg(not(windows))]
fn apply(_folder: &str, _exclude: bool) -> Result<()> {
    Err(Error::new(
        Code::UnsupportedPlatform,
        "Antivirus exclusions are only for Windows.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_elevated_script_quotes_paths_and_picks_the_cmdlet() {
        let script = elevated_script(r"D:\Bob's Games", true, r"C:\Temp\r.txt");
        assert!(script.contains(r"Add-MpPreference -ExclusionPath 'D:\Bob''s Games'"));
        assert!(script.contains(r"Set-Content -LiteralPath 'C:\Temp\r.txt'"));
        assert!(elevated_script("D:\\Games", false, "r").contains("Remove-MpPreference"));
    }

    #[test]
    fn the_launcher_maps_a_declined_prompt_to_error_cancelled() {
        let script = launcher_script("QUJD");
        assert!(script.contains("-Verb RunAs -Wait"));
        assert!(script.contains("'-EncodedCommand','QUJD'"));
        assert!(script.contains("exit 1223"));
    }

    #[test]
    fn paths_compare_like_windows() {
        assert_eq!(normalize(r"D:\Games\"), normalize("d:/games"));
        assert_ne!(normalize(r"D:\Games"), normalize(r"D:\Games2"));
    }

    #[test]
    fn the_reply_is_read_with_or_without_a_bom() {
        assert_eq!(
            parse_reply("\u{feff}C:\\One\r\nD:\\Games\\\r\n"),
            Reply::List(vec![r"c:\one".into(), r"d:\games".into()])
        );
        assert_eq!(
            parse_reply("\u{feff}ERROR: Access denied"),
            Reply::Failed("Access denied".into())
        );
    }

    #[test]
    fn confirm_checks_the_list_matches_the_request() {
        assert!(confirm(r"D:\Games", true, "d:\\games\r\n").is_ok());
        assert!(confirm(r"D:\Games", false, "c:\\other").is_ok());
        let kept = confirm(r"D:\Games", true, "c:\\other").unwrap_err();
        assert!(kept.message.contains("did not keep"));
        assert!(kept.action.contains("Tamper Protection"));
        assert!(confirm(r"D:\Games", false, "d:\\games").is_err());
        let refused = confirm(r"D:\Games", true, "ERROR: denied").unwrap_err();
        assert_eq!(refused.detail, "denied");
    }

    #[test]
    fn an_empty_or_missing_folder_is_rejected_first() {
        assert_eq!(
            set_exclusion("  ", true).unwrap_err().code,
            Code::InvalidInput
        );
        let missing = set_exclusion("/no/such/reka/folder", true).unwrap_err();
        assert_eq!(missing.code, Code::Io);
    }

    #[cfg(not(windows))]
    #[test]
    fn other_platforms_say_it_is_windows_only() {
        let dir = std::env::temp_dir();
        let error = set_exclusion(&dir.to_string_lossy(), true).unwrap_err();
        assert_eq!(error.code, Code::UnsupportedPlatform);
    }
}
