//! Calls to the Reka API. A signed-in request carries the bearer token and the
//! hashed PC identity, which is what the server ties the session to.

use super::store::{write, Stored};
use super::{machine::machine_id, Me};
use crate::{Code, Error, Result};
use reka_db::account::{ApiFailure, Session};
use reka_db::time::now;
use serde::Deserialize;
use std::time::Duration;

pub(super) fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
}

pub(super) fn unreachable(detail: impl std::fmt::Display) -> Error {
    let mut error = Error::new(Code::Io, "Reka could not reach its account server.");
    error.action = "Check your connection, then try again.".into();
    error.with_detail(detail.to_string())
}

/// One JSON call. Returns the status and the body text.
pub(super) fn call(
    method: &str,
    url: &str,
    bearer: Option<&str>,
    body: Option<String>,
) -> Result<(u16, String)> {
    let agent = agent(20);
    // The server ties each session to the PC that signed in, so every signed-in
    // request says which PC it comes from.
    let machine = bearer.and_then(|_| machine_id().ok());
    let mut response = match (method, body) {
        ("POST", body) => {
            let mut request = agent.post(url).header("content-type", "application/json");
            if let Some(token) = bearer {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            if let Some(machine) = &machine {
                request = request.header(reka_db::account::MACHINE_HEADER, machine);
            }
            request.send(body.unwrap_or_default())
        }
        _ => {
            let mut request = agent.get(url);
            if let Some(token) = bearer {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            if let Some(machine) = &machine {
                request = request.header(reka_db::account::MACHINE_HEADER, machine);
            }
            request.call()
        }
    }
    .map_err(|e| unreachable(format!("{url}: {e}")))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map_err(|e| unreachable(format!("{url}: {e}")))?;
    Ok((status, text))
}

/// Turn a non-2xx API reply into our error, keeping the server's message and
/// next step when it sent one.
pub(super) fn api_error(status: u16, text: &str) -> Error {
    match serde_json::from_str::<ApiFailure>(text) {
        Ok(failure) => {
            let code = if status == 429 {
                Code::RateLimited
            } else {
                Code::Io
            };
            let mut error = Error::new(code, failure.message);
            error.action = failure.action;
            error.with_detail(format!("HTTP {status} {}", failure.code))
        }
        Err(_) => unreachable(format!(
            "HTTP {status}: {}",
            text.chars().take(200).collect::<String>()
        )),
    }
}

pub(super) fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| {
        Error::new(
            Code::Internal,
            "The account server sent a reply Reka could not read.",
        )
        .with_detail(e.to_string())
    })
}

pub(super) fn valid_session(session: &Session) -> bool {
    let token = |t: &str| {
        t.len() == 43
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    };
    token(&session.access_token)
        && token(&session.refresh_token)
        && (1..=86400).contains(&session.expires_in)
}

/// `GET /v1/me`. Ok(None) means the session is gone.
/// What `GET /v1/me` said.
pub(super) enum MeReply {
    Me(Me),
    SignedOut,
    /// The admin banned the account; the server's message has the reason.
    Banned(String),
}

/// Read a 403 that means the account is banned.
fn banned_message(status: u16, text: &str) -> Option<String> {
    let failure: ApiFailure = serde_json::from_str(text).ok()?;
    (status == 403 && failure.code == reka_db::account::codes::ACCOUNT_BANNED)
        .then_some(failure.message)
}

pub(super) fn fetch_me(api: &str, access: &str) -> Result<MeReply> {
    let (status, text) = call("GET", &format!("{api}/v1/me"), Some(access), None)?;
    if let Some(message) = banned_message(status, &text) {
        return Ok(MeReply::Banned(message));
    }
    match status {
        200 => parse(&text).map(MeReply::Me),
        401 => Ok(MeReply::SignedOut),
        _ => Err(api_error(status, &text)),
    }
}

/// Rotate the tokens. Ok(None) means the device was signed out elsewhere.
pub(super) fn refresh(api: &str, stored: &Stored) -> Result<Option<Stored>> {
    let body = serde_json::json!({ "refresh_token": stored.refresh }).to_string();
    let (status, text) = call("POST", &format!("{api}/v1/auth/refresh"), None, Some(body))?;
    match status {
        200 => {
            let session: Session = parse(&text)?;
            if !valid_session(&session) {
                return Ok(None);
            }
            let next = Stored {
                access: session.access_token,
                refresh: session.refresh_token,
                expires: now() + session.expires_in,
                me: stored.me.clone(),
                checked: stored.checked,
                banned: stored.banned.clone(),
            };
            write(&next)?;
            Ok(Some(next))
        }
        401 => Ok(None),
        _ => Err(api_error(status, &text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_failures_keep_the_server_message_and_next_step() {
        let error = api_error(
            401,
            r#"{"code":"sign_in_failed","message":"Reka Bytes sign-in could not be completed.","action":"Start sign-in again."}"#,
        );
        assert_eq!(error.message, "Reka Bytes sign-in could not be completed.");
        assert_eq!(error.action, "Start sign-in again.");
        let gateway = api_error(502, "<html>bad gateway</html>");
        assert_eq!(gateway.code, Code::Io);
        assert!(!gateway.action.is_empty());
    }

    #[test]
    fn a_banned_reply_is_recognised() {
        let body =
            r#"{"code":"account_banned","message":"This account is banned: shared","action":"x"}"#;
        assert_eq!(
            banned_message(403, body).as_deref(),
            Some("This account is banned: shared")
        );
        assert_eq!(banned_message(401, body), None);
        assert_eq!(banned_message(403, "{}"), None);
    }
}
