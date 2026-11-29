//! The one failure shape the API returns: `{code, message, action}` as
//! `reka_db::account::ApiFailure`. The desktop app reads the same type.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use reka_db::account::{codes, ApiFailure};

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub failure: ApiFailure,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &str, message: &str, action: &str) -> Self {
        Self {
            status,
            failure: ApiFailure {
                code: code.into(),
                message: message.into(),
                action: action.into(),
            },
        }
    }

    pub fn invalid(message: &str) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            message,
            "Update Reka Gaming, then try again.",
        )
    }

    pub fn sign_in_required() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            codes::SIGN_IN_REQUIRED,
            "You are signed out.",
            "Sign in with Reka Bytes again.",
        )
    }

    pub fn session_expired() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            codes::SESSION_EXPIRED,
            "The session expired.",
            "Refresh the session and send the request again.",
        )
    }

    /// The admin banned the account. The reason goes in the message.
    pub fn banned(reason: Option<&str>) -> Self {
        let message = match reason.map(str::trim).filter(|r| !r.is_empty()) {
            Some(reason) => format!("This account is banned: {reason}"),
            None => "This account is banned.".to_owned(),
        };
        Self::new(
            StatusCode::FORBIDDEN,
            codes::ACCOUNT_BANNED,
            &message,
            "Contact the Reka admin if you think this is a mistake.",
        )
    }

    pub fn sign_in_failed() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "sign_in_failed",
            "Reka Bytes sign-in could not be completed.",
            "Start sign-in again.",
        )
    }

    pub fn auth_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "auth_unavailable",
            "Reka Bytes sign-in is not available right now.",
            "Try again in a few minutes.",
        )
    }

    pub fn storage() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "storage_unavailable",
            "The Reka server could not reach its database.",
            "Try again in a few minutes.",
        )
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        eprintln!("database error: {error}");
        Self::storage()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.failure)).into_response()
    }
}
