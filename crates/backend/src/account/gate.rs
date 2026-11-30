//! Whether the app may open. Three answers, from the server first and the
//! saved file second: sign in, enter a key, or go about your business.

use super::client::{call, fetch_me, refresh, MeReply};
use super::store::{forget, read, settings_dir, write, Stored};
use super::{api_url, Gate, Me};
use reka_db::account::AuthConfig;
use reka_db::time::now;
use serde::{Deserialize, Serialize};

/// How long a saved activation keeps working while the server cannot be
/// reached. Past this the app asks to go online.
pub const OFFLINE_GRACE_SECONDS: i64 = 7 * 86400;

const GATE_FILE: &str = "gate.json";

#[derive(Serialize, Deserialize, Default)]
struct GateCache {
    required: bool,
}

/// The server's `activation_required`, remembered so that blocking the server
/// does not unlock the app.
pub(super) fn required() -> (bool, bool) {
    let path = settings_dir().map(|d| d.join(GATE_FILE));
    let cached = path
        .as_ref()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<GateCache>(&t).ok())
        .unwrap_or_default();
    match call("GET", &format!("{}/v1/auth", api_url()), None, None) {
        Ok((200, text)) => match serde_json::from_str::<AuthConfig>(&text) {
            Ok(config) => {
                if config.activation_required != cached.required {
                    if let Ok(path) = path {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let cache = GateCache {
                            required: config.activation_required,
                        };
                        let _ =
                            std::fs::write(path, serde_json::to_string(&cache).unwrap_or_default());
                    }
                }
                (config.activation_required, true)
            }
            Err(_) => (cached.required, false),
        },
        _ => (cached.required, false),
    }
}

/// Whether `me` holds an activation that has not run out on this clock.
pub fn is_active(me: &Me, at: i64) -> bool {
    match &me.activation {
        None => false,
        Some(activation) => activation.expires_at.map_or(true, |end| end > at),
    }
}

/// Decide the launch screen from what the server and the saved file said.
pub(super) fn decide(
    required: bool,
    me: Option<Me>,
    banned: Option<String>,
    offline: bool,
    checked: i64,
    at: i64,
) -> Gate {
    let stale = offline && me.is_some() && at - checked > OFFLINE_GRACE_SECONDS;
    let active = me.as_ref().is_some_and(|m| is_active(m, at));
    let blocked = required && me.as_ref().is_some_and(|m| m.device_blocked);
    Gate {
        required,
        locked: banned.is_some() || (required && (!active || stale || blocked)),
        me,
        offline,
        stale,
        banned,
        blocked,
    }
}

/// The signed-in account as the server sees it now. The flag is false when
/// the server could not be reached and the saved copy is returned.
pub(super) fn check() -> (Option<Stored>, bool) {
    let Some(mut stored) = read() else {
        return (None, true);
    };
    let api = api_url();
    if stored.expires <= now() + 60 {
        match refresh(&api, &stored) {
            Ok(Some(next)) => stored = next,
            Ok(None) => {
                forget();
                return (None, true);
            }
            Err(_) => return (Some(stored), false),
        }
    }
    let fetched = match fetch_me(&api, &stored.access) {
        // A 401 can be an access token that just expired: refresh once.
        Ok(MeReply::SignedOut) => match refresh(&api, &stored) {
            Ok(Some(next)) => {
                stored = next;
                fetch_me(&api, &stored.access)
            }
            Ok(None) => Ok(MeReply::SignedOut),
            Err(e) => Err(e),
        },
        other => other,
    };
    match fetched {
        Ok(MeReply::Me(me)) => {
            stored.me = me;
            stored.banned = None;
            stored.checked = now();
            let _ = write(&stored);
            (Some(stored), true)
        }
        Ok(MeReply::Banned(message)) => {
            stored.banned = Some(message);
            stored.checked = now();
            let _ = write(&stored);
            (Some(stored), true)
        }
        Ok(MeReply::SignedOut) => {
            forget();
            (None, true)
        }
        Err(_) => (Some(stored), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(expires_at: Option<Option<i64>>) -> Me {
        Me {
            id: "1".into(),
            name: None,
            email: Some("a@example.com".into()),
            email_verified: true,
            picture: None,
            device_name: "Mac".into(),
            first_sign_in: 0,
            last_sign_in: 0,
            device_blocked: false,
            activation: expires_at.map(|end| reka_db::account::Activation {
                label: "Test".into(),
                activated_at: 0,
                expires_at: end,
                max_devices: 3,
            }),
        }
    }

    #[test]
    fn the_gate_stays_open_until_the_server_asks_for_keys() {
        assert!(!decide(false, None, None, false, 0, 100).locked);
        assert!(!decide(false, None, None, true, 0, 100).locked);
    }

    #[test]
    fn the_gate_needs_a_sign_in_and_a_live_activation() {
        let at = 1_000_000;
        assert!(decide(true, None, None, false, at, at).locked);
        assert!(decide(true, Some(me(None)), None, false, at, at).locked);
        assert!(!decide(true, Some(me(Some(None))), None, false, at, at).locked);
        assert!(!decide(true, Some(me(Some(Some(at + 10)))), None, false, at, at).locked);
        // Expired on this clock, even if the server has not said so yet.
        assert!(decide(true, Some(me(Some(Some(at - 10)))), None, true, at, at).locked);
    }

    #[test]
    fn offline_use_lasts_seven_days_after_the_last_check() {
        let at = 10_000_000;
        let active = || Some(me(Some(None)));
        let fresh = decide(
            true,
            active(),
            None,
            true,
            at - OFFLINE_GRACE_SECONDS + 60,
            at,
        );
        assert!(fresh.offline && !fresh.stale && !fresh.locked);
        let stale = decide(
            true,
            active(),
            None,
            true,
            at - OFFLINE_GRACE_SECONDS - 60,
            at,
        );
        assert!(stale.stale && stale.locked);
    }

    #[test]
    fn a_ban_locks_the_app_even_when_keys_are_not_required() {
        let at = 1_000_000;
        let gate = decide(
            false,
            Some(me(Some(None))),
            Some("This account is banned: shared".into()),
            false,
            at,
            at,
        );
        assert!(gate.locked);
        assert_eq!(
            gate.banned.as_deref(),
            Some("This account is banned: shared")
        );
    }

    #[test]
    fn a_pc_the_key_is_not_bound_to_stays_locked() {
        let at = 1_000_000;
        let mut blocked = me(Some(None));
        blocked.device_blocked = true;
        let gate = decide(true, Some(blocked.clone()), None, false, at, at);
        assert!(gate.locked && gate.blocked);
        // Without the activation requirement, the PC lock does not apply.
        assert!(!decide(false, Some(blocked), None, false, at, at).locked);
    }
}
