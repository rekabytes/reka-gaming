//! This PC's identity for the server. The raw OS machine ID never leaves the
//! machine: only a salted SHA-256 of it does, worked out once per run.

use crate::{Code, Error, Result};
use sha2::{Digest, Sha256};

/// Pull `IOPlatformUUID` out of `ioreg -rd1 -c IOPlatformExpertDevice`.
#[cfg_attr(windows, allow(dead_code))] // used on macOS, tested everywhere
fn parse_ioreg(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let value = line.split('=').nth(1)?.trim().trim_matches('"').trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Pull `MachineGuid` out of
/// `reg query HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid`.
#[cfg_attr(not(windows), allow(dead_code))] // used on Windows, tested everywhere
fn parse_reg(text: &str) -> Option<String> {
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("MachineGuid"))?;
    let value = line.split_whitespace().last()?;
    (value.len() >= 32).then(|| value.to_owned())
}

/// The operating system's ID for this PC, before hashing. It survives
/// reinstalling Reka and does not change with the network, unlike a MAC
/// address, which macOS and Windows randomise on Wi-Fi.
fn raw_machine_id() -> Option<String> {
    use std::process::Command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // reg.exe is a console program. Without this flag a black window
        // flashes on every launch, because the app asks for this ID at startup.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
                "/reg:64",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        parse_reg(&String::from_utf8_lossy(&out.stdout))
    }
    #[cfg(not(windows))]
    {
        let out = Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()?;
        parse_ioreg(&String::from_utf8_lossy(&out.stdout))
    }
}

/// What the server sees of this PC: a salted SHA-256 of the OS machine ID, as
/// 64 lowercase hex characters. The raw ID never leaves the PC.
fn hash_machine(raw: &str) -> String {
    let digest = Sha256::digest(format!(
        "reka-gaming-machine-v1:{}",
        raw.trim().to_lowercase()
    ));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// This PC's machine ID for the server, worked out once per run.
pub fn machine_id() -> Result<String> {
    static ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ID.get_or_init(|| raw_machine_id().map(|raw| hash_machine(&raw)))
        .clone()
        .ok_or_else(|| {
            let mut error = Error::new(Code::Internal, "Reka could not identify this PC.");
            error.action = "Restart Reka. If it keeps happening, contact the Reka admin.".into();
            error
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machine_id_is_read_from_the_os_output() {
        let ioreg = r#"+-o J316sAP  <class IOPlatformExpertDevice>
    {
      "IOPlatformSerialNumber" = "ABC123"
      "IOPlatformUUID" = "1C2D3E4F-0000-1111-2222-333344445555"
    }"#;
        assert_eq!(
            parse_ioreg(ioreg).as_deref(),
            Some("1C2D3E4F-0000-1111-2222-333344445555")
        );
        let reg = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Cryptography\r\n    MachineGuid    REG_SZ    8f3c2a10-1b2c-4d5e-9f00-aabbccddeeff\r\n";
        assert_eq!(
            parse_reg(reg).as_deref(),
            Some("8f3c2a10-1b2c-4d5e-9f00-aabbccddeeff")
        );
        assert_eq!(parse_ioreg("nothing here"), None);
        assert_eq!(parse_reg("ERROR: not found"), None);
    }

    #[test]
    fn the_server_gets_a_salted_hash_not_the_raw_id() {
        let raw = "1C2D3E4F-0000-1111-2222-333344445555";
        let hashed = hash_machine(raw);
        assert!(reka_db::account::valid_machine_id(&hashed));
        assert!(!hashed.contains("1c2d3e4f"));
        // Case and spaces in the OS output do not change it.
        assert_eq!(hashed, hash_machine(&format!(" {} ", raw.to_lowercase())));
        assert_ne!(hashed, hash_machine("another-pc"));
    }

    #[test]
    fn this_mac_has_a_machine_id() {
        if cfg!(target_os = "macos") {
            assert!(reka_db::account::valid_machine_id(&machine_id().unwrap()));
        }
    }
}
