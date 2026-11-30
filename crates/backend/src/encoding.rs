//! Base64 for three callers: the PowerShell `-EncodedCommand` payloads in
//! `install` and `defender`, the cover-art data URLs in `catalog`, and the PKCE
//! verifier and challenge of Reka Bytes sign-in.
//!
//! Hand-rolled, so there is no extra crate for it. `base64` uses the standard
//! alphabet with padding; `base64url` maps the last two characters and drops
//! padding, which is what RFC 7636 requires.

/// Standard base64, with padding.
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

/// Base64url (RFC 4648 section 5) without padding, which is the form RFC 7636
/// asks for. 32 random bytes give 43 characters, a token length the API checks.
pub fn base64url(bytes: &[u8]) -> String {
    base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_known_vector() {
        // PowerShell -EncodedCommand depends on this being exact.
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn base64url_swaps_the_last_two_and_drops_padding() {
        // The 0xfb 0xff 0xbf triple is what produces both '+' and '/' in
        // standard base64, so it covers both substitutions in one call.
        assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
        assert_eq!(base64url(&[0xfb, 0xff, 0xbf]), "-_-_");
        assert_eq!(base64url(b"Ma"), "TWE");
        assert!(!base64url(b"M").contains('='));
    }

    #[test]
    fn a_32_byte_secret_becomes_43_characters() {
        // The shape PKCE needs: 32 bytes, unpadded, no reserved characters.
        let bytes = [7u8; 32];
        let token = base64url(&bytes);
        assert_eq!(token.len(), 43);
        assert!(token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    }
}
