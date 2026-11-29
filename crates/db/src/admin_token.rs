//! Admin console tokens, ported from Rooxcode's `operator_auth.rs`: an
//! eight-hour HS256 token with a fixed subject, issuer and audience, signed
//! with ADMIN_TOKEN_SECRET. reka-api issues it; reka-admin verifies it with
//! the same secret before it forwards a request. One copy for both.
//!
//! Seller tokens use the same format with audience `reka-seller` and subject
//! `seller:<id>`. An admin token never passes `verify_seller`, and a seller
//! token never passes `verify`.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const SESSION_SECONDS: i64 = 8 * 60 * 60;
pub const ISSUER: &str = "reka";
pub const AUDIENCE: &str = "reka-admin";
pub const SELLER_AUDIENCE: &str = "reka-seller";
type Signature = Hmac<Sha256>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    alg: String,
    typ: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Claims {
    sub: String,
    iss: String,
    aud: String,
    jti: String,
    iat: i64,
    exp: i64,
}

fn mac(key: &[u8]) -> Option<Signature> {
    Signature::new_from_slice(key).ok()
}

/// Compare two credentials in time that does not depend on where they differ
/// or on their lengths.
pub fn safe_equal(left: &str, right: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (
        mac(b"reka-credential-comparison"),
        mac(b"reka-credential-comparison"),
    ) else {
        return false;
    };
    a.update(left.as_bytes());
    b.update(right.as_bytes());
    a.verify_slice(&b.finalize().into_bytes()).is_ok()
}

pub fn issue(secret: &str, now: i64) -> Option<String> {
    issue_as(secret, now, "admin", AUDIENCE)
}

pub fn verify(token: &str, secret: &str, now: i64) -> bool {
    claims(token, secret, now).is_some_and(|c| c.sub == "admin" && c.aud == AUDIENCE)
}

/// An eight-hour token for seller `id`.
pub fn issue_seller(secret: &str, now: i64, id: i64) -> Option<String> {
    issue_as(secret, now, &format!("seller:{id}"), SELLER_AUDIENCE)
}

/// The seller id in a valid seller token.
pub fn verify_seller(token: &str, secret: &str, now: i64) -> Option<i64> {
    let claims = claims(token, secret, now)?;
    if claims.aud != SELLER_AUDIENCE {
        return None;
    }
    let id: i64 = claims.sub.strip_prefix("seller:")?.parse().ok()?;
    (id > 0).then_some(id)
}

fn issue_as(secret: &str, now: i64, sub: &str, aud: &str) -> Option<String> {
    let header = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&Header {
            alg: "HS256".into(),
            typ: "JWT".into(),
        })
        .ok()?,
    );
    let claims = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&Claims {
            sub: sub.into(),
            iss: ISSUER.into(),
            aud: aud.into(),
            jti: uuid::Uuid::new_v4().to_string(),
            iat: now,
            exp: now + SESSION_SECONDS,
        })
        .ok()?,
    );
    let data = format!("{header}.{claims}");
    let mut signer = mac(secret.as_bytes())?;
    signer.update(data.as_bytes());
    Some(format!(
        "{data}.{}",
        URL_SAFE_NO_PAD.encode(signer.finalize().into_bytes())
    ))
}

/// The claims of a correctly signed, unexpired token, whatever its audience.
fn claims(token: &str, secret: &str, now: i64) -> Option<Claims> {
    if token.len() > 2048 || secret.is_empty() {
        return None;
    }
    let parts: Vec<_> = token.split('.').collect();
    let [header, payload, signature] = parts.as_slice() else {
        return None;
    };
    let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
    let mut signer = mac(secret.as_bytes())?;
    signer.update(format!("{header}.{payload}").as_bytes());
    signer.verify_slice(&signature).ok()?;
    let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).ok();
    let header: Header = decode(header).and_then(|v| serde_json::from_slice(&v).ok())?;
    let claims: Claims = decode(payload).and_then(|v| serde_json::from_slice(&v).ok())?;
    let valid = header.alg == "HS256"
        && header.typ == "JWT"
        && claims.iss == ISSUER
        && uuid::Uuid::parse_str(&claims.jti).is_ok()
        && claims.iat <= now + 30
        && claims.iat > 0
        && claims.exp > now
        && claims.exp.checked_sub(claims.iat) == Some(SESSION_SECONDS);
    valid.then_some(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_admin_tokens_reject_tampering_expiry_and_other_keys() {
        let token = issue("fixture-signing-key", 1000).unwrap();
        assert!(verify(&token, "fixture-signing-key", 1001));
        assert!(!verify(&token, "other-key", 1001));
        assert!(!verify(
            &token,
            "fixture-signing-key",
            1000 + SESSION_SECONDS
        ));
        assert!(!verify(&token, "fixture-signing-key", 900));
        assert!(!verify(&(token.clone() + "x"), "fixture-signing-key", 1001));
        assert!(!verify("a.b.c.d", "fixture-signing-key", 1001));
        assert!(!verify(&token, "", 1001));
        assert!(safe_equal("same", "same"));
        assert!(!safe_equal("same", "different-length"));
    }

    #[test]
    fn seller_and_admin_tokens_never_stand_in_for_each_other() {
        let seller = issue_seller("fixture-signing-key", 1000, 7).unwrap();
        assert_eq!(verify_seller(&seller, "fixture-signing-key", 1001), Some(7));
        assert!(!verify(&seller, "fixture-signing-key", 1001));
        assert_eq!(verify_seller(&seller, "other-key", 1001), None);
        assert_eq!(
            verify_seller(&seller, "fixture-signing-key", 1000 + SESSION_SECONDS),
            None
        );
        let admin = issue("fixture-signing-key", 1000).unwrap();
        assert_eq!(verify_seller(&admin, "fixture-signing-key", 1001), None);
        assert_eq!(
            verify_seller(&issue_seller("k", 1000, 0).unwrap(), "k", 1001),
            None
        );
    }
}
