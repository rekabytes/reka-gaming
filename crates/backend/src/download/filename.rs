//! Names a download is allowed to take on disk.
//!
//! A share link is public text chosen by whoever posted it, so its file name
//! can hold path separators, control characters or a Windows reserved device
//! name. Each helper answers None instead of guessing, and the caller falls
//! back to the game's own title.

use percent_encoding::percent_decode_str;

pub(super) fn disposition_name(value: &str) -> Option<String> {
    let mut plain = None;
    let mut quoted = false;
    let mut escaped = false;
    let params = value.split(|c| {
        if escaped {
            escaped = false;
        } else if quoted && c == '\\' {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        }
        c == ';' && !quoted
    });
    for param in params.skip(1) {
        let Some((key, value)) = param.trim().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.trim().eq_ignore_ascii_case("filename*") {
            if let Some((charset, rest)) = value.split_once('\'') {
                if charset.eq_ignore_ascii_case("utf-8") {
                    if let Some((_, name)) = rest.split_once('\'') {
                        if let Ok(name) = percent_decode_str(name).decode_utf8() {
                            return Some(name.into_owned());
                        }
                    }
                }
            }
        } else if key.trim().eq_ignore_ascii_case("filename") {
            plain = Some(value.to_owned());
        }
    }
    plain
}

pub(super) fn filename_from_url(url: &url::Url) -> Option<String> {
    let name = url.path_segments()?.next_back()?;
    safe_filename(&percent_decode_str(name).decode_utf8_lossy())
}

pub(super) fn safe_filename(name: &str) -> Option<String> {
    let name = name.trim().trim_end_matches('.');
    if name.is_empty()
        || name.starts_with('.')
        || name.len() > 180
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return None;
    }
    let stem = name.split('.').next()?.trim_end().to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(suffix.as_bytes(), [b'0'..=b'9']) || matches!(suffix, "¹" | "²" | "³")
        });
    (!reserved).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_provider_filename_and_preserves_archive_names() {
        assert_eq!(
            disposition_name("attachment; filename=\"Game; Part 1.rar\"").as_deref(),
            Some("Game; Part 1.rar"),
        );
        assert_eq!(
            disposition_name("attachment; filename=fallback.zip; filename*=UTF-8''Game%20Name.zip")
                .as_deref(),
            Some("Game Name.zip"),
        );
        for name in [
            "../game.zip",
            "x\\game.zip",
            "CON.zip",
            "LPT1.bin",
            ".reka.part",
            "game:stream",
        ] {
            assert_eq!(safe_filename(name), None);
        }
    }
}
