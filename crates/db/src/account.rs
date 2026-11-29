//! The account shapes the API server sends and the desktop app reads. Both
//! sides use these types, so a renamed field breaks the build, not sign-in.

use serde::{Deserialize, Serialize};

/// `GET /v1/auth`: where to sign in. `enabled` is false when the server has no
/// Reka Bytes client configured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthConfig {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// When true, the app stays locked until the account redeems a key.
    #[serde(default)]
    pub activation_required: bool,
}

/// `POST /v1/auth/session`: the authorization code from the browser callback,
/// with the PKCE verifier and nonce the app made for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionRequest {
    pub code: String,
    pub code_verifier: String,
    pub nonce: String,
    pub redirect_uri: String,
    pub device_name: String,
    /// The PC, as `machine_id_hash` makes it. 64 lowercase hex characters.
    pub machine_id: String,
}

/// The header that carries the PC's machine ID on every signed-in request.
pub const MACHINE_HEADER: &str = "x-reka-machine";

/// Whether `value` is a machine ID as the app sends it: 64 lowercase hex.
pub fn valid_machine_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `POST /v1/auth/refresh` and `POST /v1/auth/sign-out`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

/// The device session the server hands out. Both tokens are credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    /// Seconds until the access token expires.
    pub expires_in: i64,
}

/// `GET /v1/me`: the signed-in account and this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
    pub picture: Option<String>,
    pub device_name: String,
    /// Unix seconds.
    pub first_sign_in: i64,
    pub last_sign_in: i64,
    /// Present while the account has a redeemed key that has not expired or
    /// been revoked.
    #[serde(default)]
    pub activation: Option<Activation>,
    /// The account is activated, but this PC is not one the key is bound to.
    /// The app stays locked here, and the admin sees an alert.
    #[serde(default)]
    pub device_blocked: bool,
}

/// An account's current activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activation {
    pub label: String,
    /// Unix seconds.
    pub activated_at: i64,
    /// Unix seconds. None never expires.
    pub expires_at: Option<i64>,
    pub max_devices: i32,
}

/// `POST /v1/activate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivateRequest {
    pub key: String,
}

/// Every API failure: a stable `code`, what failed and what to do next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiFailure {
    pub code: String,
    pub message: String,
    pub action: String,
}

/// Codes the desktop app branches on.
pub mod codes {
    /// No session, or the session was revoked: sign in again.
    pub const SIGN_IN_REQUIRED: &str = "sign_in_required";
    /// The access token expired on a live session: refresh and retry.
    pub const SESSION_EXPIRED: &str = "session_expired";
    /// No key matches what the user typed.
    pub const KEY_NOT_FOUND: &str = "key_not_found";
    /// Another account already redeemed the key.
    pub const KEY_IN_USE: &str = "key_in_use";
    /// The key was revoked, or its activation ran out.
    pub const KEY_INACTIVE: &str = "key_inactive";
    /// Too many wrong keys in a short time.
    pub const TOO_MANY_ATTEMPTS: &str = "too_many_attempts";
    /// The admin banned the account. The message carries the reason.
    pub const ACCOUNT_BANNED: &str = "account_banned";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_config_omits_the_client_when_disabled() {
        let off = AuthConfig {
            enabled: false,
            issuer: None,
            client_id: None,
            activation_required: false,
        };
        assert_eq!(
            serde_json::to_string(&off).unwrap(),
            r#"{"enabled":false,"activation_required":false}"#
        );
    }

    #[test]
    fn a_profile_saved_before_activation_existed_still_reads() {
        let old = r#"{"id":"1","name":null,"email":"a@b.c","email_verified":true,"picture":null,"device_name":"Mac","first_sign_in":1,"last_sign_in":2}"#;
        let me: Me = serde_json::from_str(old).unwrap();
        assert!(me.activation.is_none());
        assert!(!me.device_blocked);
    }

    #[test]
    fn machine_ids_are_64_lowercase_hex() {
        assert!(valid_machine_id(&"a1".repeat(32)));
        assert!(!valid_machine_id(&"A1".repeat(32)));
        assert!(!valid_machine_id(&"a1".repeat(31)));
        assert!(!valid_machine_id(&"zz".repeat(32)));
    }

    #[test]
    fn a_session_request_rejects_unknown_fields() {
        let body = r#"{"code":"c","code_verifier":"v","nonce":"n","redirect_uri":"r","device_name":"d","machine_id":"m","extra":1}"#;
        assert!(serde_json::from_str::<SessionRequest>(body).is_err());
    }
}
