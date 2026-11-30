//! Add, remove or look up the library folder as a Windows Defender exclusion.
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
//! The user turns this on themselves, in onboarding or Account. It is never
//! automatic. A user who added the exclusion in Windows Security can ask Reka
//! to check, which reads the list through the same single prompt.

use std::path::Path;

use crate::{Code, Error, Result};

/// Windows' ERROR_CANCELLED, which the launcher exits with when the user
/// declines the UAC prompt.
#[cfg_attr(not(windows), allow(dead_code))]
const DECLINED: i32 = 1223;

/// The first line of every list the elevated process writes. An empty
/// exclusion list would otherwise leave an empty file, which reads the same as
/// a process that never ran.
const LIST_MARK: &str = "REKA-LIST";

/// What the elevated process does before it writes the list back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Action {
    Add,
    Remove,
    /// Change nothing. Only read the list, so Reka can see an exclusion the
    /// user added in Windows Security.
    Read,
}

/// The script the elevated PowerShell runs. It changes the exclusion, if
/// asked to, then writes the full list, or the error, to `result_file`.
#[cfg_attr(not(windows), allow(dead_code))]
fn elevated_script(folder: &str, action: Action, result_file: &str) -> String {
    let folder = quote(folder);
    let change = match action {
        Action::Add => format!("\x20 Add-MpPreference -ExclusionPath {folder}\n"),
        Action::Remove => format!("\x20 Remove-MpPreference -ExclusionPath {folder}\n"),
        Action::Read => String::new(),
    };
    let result_file = quote(result_file);
    format!(
        "$ErrorActionPreference = 'Stop'\n\
         try {{\n\
         {change}\
         \x20 @('{LIST_MARK}') + @((Get-MpPreference).ExclusionPath) | Set-Content -LiteralPath {result_file} -Encoding UTF8\n\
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
            .filter(|line| !line.is_empty() && *line != LIST_MARK)
            .map(str::to_string)
            .collect(),
    )
}

/// The exclusion that covers `folder`: the folder itself or a folder above
/// it, since Defender skips everything under an excluded path. Returns the
/// entry as Windows wrote it, so it can be shown and removed as is.
fn covering(folder: &str, list: &[String]) -> Option<String> {
    let folder = normalize(folder);
    list.iter()
        .find(|entry| {
            let entry = normalize(entry);
            !entry.is_empty() && (folder == entry || folder.starts_with(&format!("{entry}\\")))
        })
        .cloned()
}

/// Read the elevated process' reply to a lookup.
#[cfg_attr(not(windows), allow(dead_code))]
fn lookup(folder: &str, raw: &str) -> Result<Option<String>> {
    match parse_reply(raw) {
        Reply::Failed(message) => Err(io_error(
            "Windows Security did not show its exclusions.",
            "Open Windows Security and look under Virus & threat protection, Exclusions.",
        )
        .with_detail(message)),
        Reply::List(list) => Ok(covering(folder, &list)),
    }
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
            let present = list
                .iter()
                .any(|entry| normalize(entry) == normalize(folder));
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

/// The folder as the user gave it, trimmed, once it is a full path.
fn validate(folder: &str) -> Result<&str> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err(Error::new(
            Code::InvalidInput,
            "Choose a library folder first.",
        ));
    }
    if !Path::new(folder).is_absolute() {
        return Err(Error::new(
            Code::InvalidInput,
            "Use a full path that starts at the drive.",
        )
        .with_detail(folder));
    }
    Ok(folder)
}

/// Make sure there is a folder to exclude. During onboarding the library
/// folder often does not exist yet, so excluding it creates it. Removing an
/// exclusion needs nothing on disk: the old folder may be gone already.
fn prepare(folder: &str, exclude: bool) -> Result<()> {
    if !exclude {
        return Ok(());
    }
    let path = Path::new(folder);
    if path.is_dir() {
        return Ok(());
    }
    if path.exists() {
        return Err(
            Error::new(Code::InvalidInput, "That path is a file, not a folder.")
                .with_detail(folder),
        );
    }
    std::fs::create_dir_all(path).map_err(|error| {
        io_error(
            "Reka could not create the library folder.",
            "Pick a folder on a drive you can write to, then try again.",
        )
        .with_detail(error.to_string())
    })
}

/// Add (`exclude = true`) or remove the library folder as a Defender exclusion.
///
/// Blocks while the UAC prompt is open, so call it from an async command.
pub fn set_exclusion(folder: &str, exclude: bool) -> Result<()> {
    let folder = validate(folder)?;
    windows_only()?;
    prepare(folder, exclude)?;
    let action = if exclude { Action::Add } else { Action::Remove };
    let raw = run_elevated(folder, action)?;
    confirm(folder, exclude, &raw)
}

/// Is the library folder already excluded, for example by the user in
/// Windows Security? Returns the exclusion that covers it, which may be a
/// folder above it, or `None`.
///
/// Windows shows the list only to an administrator, so this raises the same
/// single UAC prompt as `set_exclusion`. It changes nothing.
pub fn check_exclusion(folder: &str) -> Result<Option<String>> {
    let folder = validate(folder)?;
    windows_only()?;
    let raw = run_elevated(folder, Action::Read)?;
    lookup(folder, &raw)
}

fn windows_only() -> Result<()> {
    if cfg!(windows) {
        Ok(())
    } else {
        Err(Error::new(
            Code::UnsupportedPlatform,
            "Antivirus exclusions are only for Windows.",
        ))
    }
}

/// Run `action` in an elevated PowerShell and return what it wrote back.
#[cfg(windows)]
fn run_elevated(folder: &str, action: Action) -> Result<String> {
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
        crate::encoding::base64(&utf16)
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
    if action == Action::Add && scanning != Some(true) {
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
    let inner = encode(&elevated_script(folder, action, &result_path));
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

    Ok(reply)
}

#[cfg(not(windows))]
fn run_elevated(_folder: &str, _action: Action) -> Result<String> {
    // `windows_only` stops every caller first.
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
        let script = elevated_script(r"D:\Bob's Games", Action::Add, r"C:\Temp\r.txt");
        assert!(script.contains(r"Add-MpPreference -ExclusionPath 'D:\Bob''s Games'"));
        assert!(script.contains(r"Set-Content -LiteralPath 'C:\Temp\r.txt'"));
        assert!(script.contains("@('REKA-LIST')"));
        assert!(elevated_script("D:\\Games", Action::Remove, "r").contains("Remove-MpPreference"));
    }

    #[test]
    fn a_lookup_changes_nothing() {
        let script = elevated_script(r"D:\Games", Action::Read, "r");
        assert!(!script.contains("Add-MpPreference"));
        assert!(!script.contains("Remove-MpPreference"));
        assert!(script.contains("Get-MpPreference"));
    }

    #[test]
    fn an_empty_list_still_counts_as_a_reply() {
        assert_eq!(
            parse_reply("\u{feff}REKA-LIST\r\n\r\n"),
            Reply::List(vec![])
        );
        assert_eq!(lookup(r"D:\Games", "REKA-LIST\r\n").unwrap(), None);
    }

    #[test]
    fn an_exclusion_on_the_folder_or_above_it_covers_it() {
        let list = |items: &[&str]| items.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        assert_eq!(
            covering(r"D:\Games", &list(&[r"C:\Other", r"d:\games\"])).as_deref(),
            Some(r"d:\games\")
        );
        // The user excluded the whole drive. The entry comes back as written.
        assert_eq!(
            covering(r"D:\Games\Reka", &list(&[r"D:\"])).as_deref(),
            Some(r"D:\")
        );
        // A sibling that shares a prefix is not a parent.
        assert_eq!(covering(r"D:\Games2", &list(&[r"D:\Games"])), None);
        // A folder below the library does not cover the library.
        assert_eq!(covering(r"D:\Games", &list(&[r"D:\Games\Steam"])), None);
    }

    #[test]
    fn a_refused_lookup_is_an_error_with_a_next_step() {
        let error = lookup(r"D:\Games", "ERROR: denied").unwrap_err();
        assert_eq!(error.detail, "denied");
        assert!(error.action.contains("Exclusions"));
    }

    #[test]
    fn excluding_creates_a_missing_folder_and_removing_needs_none() {
        let root = std::env::temp_dir().join(format!("reka-defender-{}", std::process::id()));
        let leaf = root.join("Games");
        let _ = std::fs::remove_dir_all(&root);
        let leaf_text = leaf.to_string_lossy().to_string();

        assert!(prepare(&leaf_text, false).is_ok());
        assert!(!leaf.exists(), "removing must not create anything");

        prepare(&leaf_text, true).unwrap();
        assert!(leaf.is_dir());

        let file = root.join("file.txt");
        std::fs::write(&file, b"x").unwrap();
        let error = prepare(&file.to_string_lossy(), true).unwrap_err();
        assert_eq!(error.code, Code::InvalidInput);

        let _ = std::fs::remove_dir_all(&root);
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
            Reply::List(vec![r"C:\One".into(), r"D:\Games\".into()])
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
    fn an_empty_or_relative_folder_is_rejected_first() {
        assert_eq!(
            set_exclusion("  ", true).unwrap_err().code,
            Code::InvalidInput
        );
        assert_eq!(
            check_exclusion("Games").unwrap_err().code,
            Code::InvalidInput
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn other_platforms_say_it_is_windows_only() {
        let dir = std::env::temp_dir();
        let error = set_exclusion(&dir.to_string_lossy(), true).unwrap_err();
        assert_eq!(error.code, Code::UnsupportedPlatform);
        let error = check_exclusion(&dir.to_string_lossy()).unwrap_err();
        assert_eq!(error.code, Code::UnsupportedPlatform);
        // Nothing is created on a platform that cannot exclude.
        let missing = dir.join(format!("reka-never-{}", std::process::id()));
        let _ = set_exclusion(&missing.to_string_lossy(), true);
        assert!(!missing.exists());
    }
}
