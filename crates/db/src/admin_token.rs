//! Admin console tokens, ported from Rooxcode's `operator_auth.rs`: an
//! eight-hour HS256 token with a fixed subject, issuer and audience, signed
//! with ADMIN_TOKEN_SECRET. reka-api issues it; reka-admin verifies it with
//! the same secret before it forwards a request. One copy for both.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const SESSION_SECONDS: i64 = 8 * 60 * 60;
pub const ISSUER: &str = "reka";
pub const AUDIENCE: &str = "reka-admin";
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
    let header = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&Header {
            alg: "HS256".into(),
            typ: "JWT".into(),
        })
        .ok()?,
    );
    let claims = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&Claims {
            sub: "admin".into(),
            iss: ISSUER.into(),
            aud: AUDIENCE.into(),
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

pub fn verify(token: &str, secret: &str, now: i64) -> bool {
    if token.len() > 2048 || secret.is_empty() {
        return false;
    }
    let parts: Vec<_> = token.split('.').collect();
    let [header, payload, signature] = parts.as_slice() else {
        return false;
    };
    let Ok(signature) = URL_SAFE_NO_PAD.decode(signature) else {
        return false;
    };
    let Some(mut signer) = mac(secret.as_bytes()) else {
        return false;
    };
    signer.update(format!("{header}.{payload}").as_bytes());
    if signer.verify_slice(&signature).is_err() {
        return false;
    }
    let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).ok();
    let Some(header) = decode(header).and_then(|v| serde_json::from_slice::<Header>(&v).ok())
    else {
        return false;
    };
    let Some(claims) = decode(payload).and_then(|v| serde_json::from_slice::<Claims>(&v).ok())
    else {
        return false;
    };
    header.alg == "HS256"
        && header.typ == "JWT"
        && claims.sub == "admin"
        && claims.iss == ISSUER
        && claims.aud == AUDIENCE
        && uuid::Uuid::parse_str(&claims.jti).is_ok()
        && claims.iat <= now + 30
        && claims.iat > 0
        && claims.exp > now
        && claims.exp.checked_sub(claims.iat) == Some(SESSION_SECONDS)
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
}
