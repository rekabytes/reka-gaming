//! Proof Key for Code Exchange (RFC 7636, method S256). The verifier stays on
//! this machine; only its hash goes to the issuer.

use crate::{Code, Error, Result};
use sha2::{Digest, Sha256};

pub(super) fn base64url(bytes: &[u8]) -> String {
    crate::install::base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

pub(super) fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| {
        Error::new(Code::Internal, "Reka could not start sign-in.").with_detail(e.to_string())
    })?;
    Ok(base64url(&bytes))
}

pub(super) fn challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_the_rfc_7636_example() {
        // RFC 7636 appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn random_values_are_43_url_safe_characters() {
        let a = random().unwrap();
        assert_eq!(a.len(), 43);
        assert!(a
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)));
        assert_ne!(a, random().unwrap());
    }
}
