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
        };
        assert_eq!(serde_json::to_string(&off).unwrap(), r#"{"enabled":false}"#);
    }

    #[test]
    fn a_session_request_rejects_unknown_fields() {
        let body = r#"{"code":"c","code_verifier":"v","nonce":"n","redirect_uri":"r","device_name":"d","extra":1}"#;
        assert!(serde_json::from_str::<SessionRequest>(body).is_err());
    }
}
