//! Reka Bytes sign-in for the desktop app. The browser half follows Hibiscus
//! (`src/engine/reka.rs`): Authorization Code + PKCE (S256) with `state` and
//! `nonce`, in the system browser, with a loopback callback on
//! `http://127.0.0.1:{port}/oauth/callback`.
//!
//! The Reka API (`crates/api`) redeems the code, saves the user and returns
//! its own device session. The tokens go only to the Reka API and are kept in
//! `account.json` (owner-only on macOS) in Reka's settings folder.
//!
//! Every function here blocks. Call them from `async` Tauri commands.

mod callback;
mod client;
mod gate;
mod machine;
mod pkce;
mod store;

pub use reka_db::account::Me;

pub use gate::{is_active, OFFLINE_GRACE_SECONDS};
pub use machine::machine_id;

use crate::{Code, Error, Result};
use reka_db::account::{AuthConfig, Session, SessionRequest};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use self::callback::{bind, device_name, open_browser, wait_for_code};
use self::client::{
    api_error, call, fetch_me, parse, refresh, unreachable, valid_session, MeReply,
};
use self::gate::{check, decide, required};
use self::pkce::{challenge, random};
use self::store::{forget, read, write, Stored};
use reka_db::time::now;
use serde::Serialize;

/// The Reka API. A release build sets `REKA_API_URL` at compile time; a dev
/// build talks to `cargo run -p reka-api` on this machine.
pub fn api_url() -> String {
    std::env::var("REKA_API_URL")
        .ok()
        .or_else(|| option_env!("REKA_API_URL").map(str::to_owned))
        .unwrap_or_else(|| "http://127.0.0.1:50100".into())
        .trim_end_matches('/')
        .to_owned()
}

/// Loopback ports registered for the `reka-gaming` client. The issuer matches
/// redirect URIs exactly, so the first free one of these is used.
pub const PORTS: [u16; 3] = [50102, 50103, 50104];

const SIGN_IN_LIMIT: Duration = Duration::from_secs(600);

static CANCEL: AtomicBool = AtomicBool::new(false);

/// What the app shows at launch. `locked` means the sign-in or key screen
/// comes before the tabs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gate {
    /// The server asks for an activated account.
    pub required: bool,
    pub me: Option<Me>,
    /// The server could not be reached; `me` is the saved copy.
    pub offline: bool,
    /// Offline for longer than the grace period.
    pub stale: bool,
    /// The admin banned the account: the server's message with the reason.
    /// The app is locked whether or not activation is required.
    pub banned: Option<String>,
    /// Activated, but this PC is not one the key is bound to.
    pub blocked: bool,
    pub locked: bool,
}

/// Sign in with Reka Bytes in the browser. Blocks until the browser comes
/// back, the user cancels, or 10 minutes pass. Returns the account.
pub fn sign_in() -> Result<Me> {
    CANCEL.store(false, Ordering::SeqCst);
    let api = api_url();
    let (status, text) = call("GET", &format!("{api}/v1/auth"), None, None)?;
    if status != 200 {
        return Err(api_error(status, &text));
    }
    let config: AuthConfig = parse(&text)?;
    let (true, Some(issuer), Some(client_id)) = (config.enabled, config.issuer, config.client_id)
    else {
        let mut error = Error::new(Code::Io, "Reka Bytes sign-in is turned off on the server.");
        error.action = "Try again later.".into();
        return Err(error);
    };

    let discovery_url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    let (status, text) = call("GET", &discovery_url, None, None)?;
    if status != 200 {
        return Err(unreachable(format!("{discovery_url}: HTTP {status}")));
    }
    let discovery: serde_json::Value = parse(&text)?;
    let mut url = discovery["authorization_endpoint"]
        .as_str()
        .and_then(|u| url::Url::parse(u).ok())
        .filter(|u| {
            u.scheme() == "https"
                || u.host_str() == Some("127.0.0.1")
                || u.host_str() == Some("localhost")
        })
        .ok_or_else(|| unreachable("the issuer sent no usable authorization_endpoint"))?;

    let (listener, redirect) = bind()?;
    let verifier = random()?;
    let state = random()?;
    let nonce = random()?;
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", client_id.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("scope", "openid profile email"),
        ("state", state.as_str()),
        ("nonce", nonce.as_str()),
        ("code_challenge", challenge(&verifier).as_str()),
        ("code_challenge_method", "S256"),
    ]);
    open_browser(url.as_str())?;
    let code = wait_for_code(&listener, &state)?;
    drop(listener);

    let body = serde_json::to_string(&SessionRequest {
        code,
        code_verifier: verifier,
        nonce,
        redirect_uri: redirect,
        device_name: device_name(),
        machine_id: machine_id()?,
    })
    .map_err(|e| {
        Error::new(Code::Internal, "Reka could not finish sign-in.").with_detail(e.to_string())
    })?;
    let (status, text) = call("POST", &format!("{api}/v1/auth/session"), None, Some(body))?;
    if status != 200 {
        return Err(api_error(status, &text));
    }
    let session: Session = parse(&text)?;
    if !valid_session(&session) {
        return Err(Error::new(
            Code::Internal,
            "The account server sent an invalid session.",
        ));
    }
    let me = match fetch_me(&api, &session.access_token)? {
        MeReply::Me(me) => me,
        MeReply::Banned(message) => {
            let mut error = Error::new(Code::InvalidInput, message);
            error.action = "Contact the Reka admin if you think this is a mistake.".into();
            return Err(error);
        }
        MeReply::SignedOut => {
            return Err(Error::new(
                Code::Io,
                "The new session was refused right away.",
            ))
        }
    };
    write(&Stored {
        access: session.access_token,
        refresh: session.refresh_token,
        expires: now() + session.expires_in,
        me: me.clone(),
        checked: now(),
        banned: None,
    })?;
    Ok(me)
}

/// Stop a sign-in that is waiting for the browser.
pub fn cancel_sign_in() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Redeem an activation key for the signed-in account.
pub fn activate(key: &str) -> Result<Me> {
    let key = key.trim();
    if key.is_empty() {
        return Err(Error::new(
            Code::InvalidInput,
            "Type the activation key first.",
        ));
    }
    let mut stored = read().ok_or_else(|| {
        let mut error = Error::new(Code::InvalidInput, "You are signed out.");
        error.action = "Sign in with Reka Bytes, then enter the key.".into();
        error
    })?;
    let api = api_url();
    let body = serde_json::json!({ "key": key }).to_string();
    let signed_out = || {
        forget();
        let mut error = Error::new(Code::InvalidInput, "You are signed out.");
        error.action = "Sign in with Reka Bytes again, then enter the key.".into();
        error
    };
    if stored.expires <= now() + 60 {
        stored = refresh(&api, &stored)?.ok_or_else(signed_out)?;
    }
    let mut attempt = call(
        "POST",
        &format!("{api}/v1/activate"),
        Some(&stored.access),
        Some(body.clone()),
    )?;
    if attempt.0 == 401 {
        stored = refresh(&api, &stored)?.ok_or_else(signed_out)?;
        attempt = call(
            "POST",
            &format!("{api}/v1/activate"),
            Some(&stored.access),
            Some(body),
        )?;
    }
    let (status, text) = attempt;
    if status == 401 {
        return Err(signed_out());
    }
    if status != 200 {
        return Err(api_error(status, &text));
    }
    let me: Me = parse(&text)?;
    stored.me = me.clone();
    stored.checked = now();
    write(&stored)?;
    Ok(me)
}

/// Sign out here at once, then tell the server if it can be reached.
pub fn sign_out() -> Result<()> {
    let stored = read();
    forget();
    if let Some(stored) = stored {
        let body = serde_json::json!({ "refresh_token": stored.refresh }).to_string();
        let _ = call(
            "POST",
            &format!("{}/v1/auth/sign-out", api_url()),
            None,
            Some(body),
        );
    }
    Ok(())
}

/// What to show at launch: the tabs, the sign-in screen, the key screen, or
/// the banned or blocked notice.
pub fn gate() -> Gate {
    let (required, reached_config) = required();
    let (stored, reached) = check();
    let checked = stored.as_ref().map(|s| s.checked).unwrap_or(0);
    let banned = stored.as_ref().and_then(|s| s.banned.clone());
    decide(
        required,
        stored.map(|s| s.me),
        banned,
        !(reached && reached_config),
        checked,
        now(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_api_url_has_no_trailing_slash() {
        assert!(!api_url().ends_with('/'));
    }
}
