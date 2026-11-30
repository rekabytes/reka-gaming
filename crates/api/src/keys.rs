//! Activation keys. An admin creates them with `reka-api keys create`, gives
//! one to a user, and the user redeems it in the app with `POST /v1/activate`.
//!
//! A key looks like `REKA-7KQ2-M9XD-4HTP-W3NB`: 16 characters of Crockford
//! base32, 80 random bits. Only the SHA-256 of the 16 characters is stored.
//! A key belongs to one account once redeemed, and to up to `max_devices`
//! PCs (1 by default). `devices.rs` binds the PCs and records sharing.
//!
//! The functions here take a pool, not HTTP types, so the command line and a
//! future admin web page can share them.

use crate::error::ApiError;
use crate::sessions::{authenticate, hash};
use crate::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use rand::rngs::OsRng;
use rand::RngCore;
use reka_db::account::{codes, ActivateRequest, Activation, Me};
use reka_db::time::now;
use sqlx::{PgPool, Row};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const ATTEMPT_WINDOW: i64 = 600;
const MAX_ATTEMPTS: i64 = 5;

/// A fresh key, formatted for people.
pub fn generate() -> String {
    let mut bytes = [0u8; 10];
    OsRng.fill_bytes(&mut bytes);
    let mut bits: u128 = 0;
    for b in bytes {
        bits = (bits << 8) | b as u128;
    }
    let chars: String = (0..16)
        .rev()
        .map(|i| ALPHABET[((bits >> (i * 5)) & 31) as usize] as char)
        .collect();
    format_key(&chars)
}

fn format_key(chars: &str) -> String {
    let groups: Vec<&str> = (0..4).map(|i| &chars[i * 4..i * 4 + 4]).collect();
    format!("REKA-{}", groups.join("-"))
}

/// What the user typed, reduced to the 16 characters that get hashed.
/// Case, spaces, dashes and the `REKA` prefix do not matter, and the
/// look-alikes O, I and L read as 0 and 1.
pub fn normalize(input: &str) -> Option<String> {
    let mut text: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    if text.len() == 20 && text.starts_with("REKA") {
        text.drain(..4);
    }
    let text: String = text
        .chars()
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    (text.len() == 16 && text.bytes().all(|b| ALPHABET.contains(&b))).then_some(text)
}

pub fn key_hash(normalized: &str) -> String {
    hash(normalized)
}

/// One new key and its id. The key is shown once and never stored.
pub struct NewKey {
    pub id: i64,
    pub key: String,
}

pub async fn create(
    pool: &PgPool,
    count: u32,
    label: &str,
    valid_days: Option<i32>,
    max_devices: i32,
) -> Result<Vec<NewKey>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let out = create_in(&mut tx, count, label, valid_days, max_devices, None).await?;
    tx.commit().await?;
    Ok(out)
}

/// Make `count` keys inside an open transaction, marked as made by `seller`
/// when a seller made them.
pub async fn create_in(
    conn: &mut sqlx::PgConnection,
    count: u32,
    label: &str,
    valid_days: Option<i32>,
    max_devices: i32,
    seller: Option<i64>,
) -> Result<Vec<NewKey>, sqlx::Error> {
    let mut out = Vec::new();
    for _ in 0..count {
        let key = generate();
        let normalized = normalize(&key).unwrap_or_default();
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO activation_keys (key_hash, label, max_devices, valid_days, created_at, seller_id)
             VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
        )
        .bind(key_hash(&normalized))
        .bind(label)
        .bind(max_devices)
        .bind(valid_days)
        .bind(now())
        .bind(seller)
        .fetch_one(&mut *conn)
        .await?;
        out.push(NewKey { id, key });
    }
    Ok(out)
}

/// A key as `keys list` and `keys show` print it.
#[derive(Debug, Clone)]
pub struct KeyRow {
    pub id: i64,
    pub label: String,
    pub status: &'static str,
    pub max_devices: i32,
    pub valid_days: Option<i32>,
    pub created_at: i64,
    pub email: Option<String>,
    pub name: Option<String>,
    pub redeemed_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub devices: i64,
    pub last_active: Option<i64>,
    /// The seller who made the key, or None for the admin's own keys.
    pub seller: Option<String>,
}

pub(crate) fn status(
    revoked: Option<i64>,
    redeemed: Option<i64>,
    expires: Option<i64>,
    now: i64,
) -> &'static str {
    if revoked.is_some() {
        "revoked"
    } else if redeemed.is_none() {
        "unused"
    } else if expires.is_some_and(|e| e <= now) {
        "expired"
    } else {
        "active"
    }
}

/// Every key, newest first. `filter` matches the status, or part of the
/// label, the user's email or the seller's name.
pub async fn list(pool: &PgPool, filter: Option<&str>) -> Result<Vec<KeyRow>, sqlx::Error> {
    let timestamp = now();
    let rows = sqlx::query(
        "SELECT k.id, k.label, k.max_devices, k.valid_days, k.created_at, k.redeemed_at,
                k.expires_at, k.revoked_at, u.email, u.name,
                (SELECT count(*) FROM key_machines m WHERE m.key_id = k.id),
                (SELECT max(last_seen) FROM key_machines m WHERE m.key_id = k.id),
                s.name
         FROM activation_keys k LEFT JOIN users u ON u.id = k.redeemed_by
         LEFT JOIN sellers s ON s.id = k.seller_id
         ORDER BY k.id DESC",
    )
    .fetch_all(pool)
    .await?;
    let filter = filter.map(str::to_lowercase);
    Ok(rows
        .into_iter()
        .map(|row| {
            let redeemed_at: Option<i64> = row.get(5);
            let expires_at: Option<i64> = row.get(6);
            let revoked_at: Option<i64> = row.get(7);
            KeyRow {
                id: row.get(0),
                label: row.get(1),
                max_devices: row.get(2),
                valid_days: row.get(3),
                created_at: row.get(4),
                redeemed_at,
                expires_at,
                status: status(revoked_at, redeemed_at, expires_at, timestamp),
                email: row.get(8),
                name: row.get(9),
                devices: row.get::<Option<i64>, _>(10).unwrap_or(0),
                last_active: row.get(11),
                seller: row.get(12),
            }
        })
        .filter(|row| match &filter {
            None => true,
            Some(f) => {
                row.status == f
                    || row.label.to_lowercase().contains(f)
                    || row
                        .email
                        .as_deref()
                        .is_some_and(|e| e.to_lowercase().contains(f))
                    || row
                        .seller
                        .as_deref()
                        .is_some_and(|s| s.to_lowercase().contains(f))
            }
        })
        .collect())
}

/// The device sessions of the account that redeemed key `id`.
/// The PCs bound to key `id`: name, short machine ID and last seen.
pub async fn devices(pool: &PgPool, id: i64) -> Result<Vec<(String, String, i64)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT device_name, machine_id, last_seen FROM key_machines
         WHERE key_id = $1 ORDER BY last_seen DESC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let machine: String = r.get(1);
            (
                r.get(0),
                crate::devices::short(&machine).to_owned(),
                r.get(2),
            )
        })
        .collect())
}

/// Revoke key `id`. Returns false when there is no such key. The account
/// stays signed in but loses its activation.
pub async fn revoke(pool: &PgPool, id: i64) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE activation_keys SET revoked_at = COALESCE(revoked_at, $2) WHERE id = $1",
    )
    .bind(id)
    .bind(now())
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The account's best current activation: the one that lasts longest.
pub async fn activation_for(
    conn: &mut sqlx::PgConnection,
    user_id: i64,
) -> Result<Option<Activation>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT label, redeemed_at, expires_at, max_devices FROM activation_keys
         WHERE redeemed_by = $1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > $2)
         ORDER BY expires_at DESC NULLS FIRST LIMIT 1",
    )
    .bind(user_id)
    .bind(now())
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|r| Activation {
        label: r.get(0),
        activated_at: r.get(1),
        expires_at: r.get(2),
        max_devices: r.get(3),
    }))
}

fn key_error(code: &str, message: &str, action: &str) -> ApiError {
    let status = if code == codes::TOO_MANY_ATTEMPTS {
        StatusCode::TOO_MANY_REQUESTS
    } else {
        StatusCode::BAD_REQUEST
    };
    ApiError::new(status, code, message, action)
}

/// Redeem a key for `user_id`. An account that is already active keeps its
/// activation and the key is not used up.
/// Redeem a key for `user_id`, binding it to `machine` (the redeeming PC)
/// when the app sent one.
pub async fn redeem(
    pool: &PgPool,
    user_id: i64,
    input: &str,
    machine: Option<(&str, &str)>,
) -> Result<Activation, ApiError> {
    let timestamp = now();
    let mut tx = pool.begin().await?;
    if let Some(current) = activation_for(&mut tx, user_id).await? {
        return Ok(current);
    }
    let failures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM activation_attempts WHERE user_id = $1 AND attempted_at > $2",
    )
    .bind(user_id)
    .bind(timestamp - ATTEMPT_WINDOW)
    .fetch_one(&mut *tx)
    .await?;
    if failures >= MAX_ATTEMPTS {
        return Err(key_error(
            codes::TOO_MANY_ATTEMPTS,
            "Too many wrong keys.",
            "Wait 10 minutes, then try again.",
        ));
    }
    let found = match normalize(input) {
        Some(normalized) => {
            sqlx::query(
                "SELECT id, redeemed_by, revoked_at, valid_days FROM activation_keys
                 WHERE key_hash = $1 FOR UPDATE",
            )
            .bind(key_hash(&normalized))
            .fetch_optional(&mut *tx)
            .await?
        }
        None => None,
    };
    let Some(row) = found else {
        sqlx::query("INSERT INTO activation_attempts (user_id, attempted_at) VALUES ($1,$2)")
            .bind(user_id)
            .bind(timestamp)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(key_error(
            codes::KEY_NOT_FOUND,
            "That key does not exist.",
            "Check the key and try again.",
        ));
    };
    let id: i64 = row.get(0);
    let redeemed_by: Option<i64> = row.get(1);
    let revoked_at: Option<i64> = row.get(2);
    let valid_days: Option<i32> = row.get(3);
    if revoked_at.is_some() || redeemed_by == Some(user_id) {
        // Our own key that is no longer active means it ran out.
        return Err(key_error(
            codes::KEY_INACTIVE,
            "This key no longer works.",
            "Ask for a new key.",
        ));
    }
    if redeemed_by.is_some() {
        return Err(key_error(
            codes::KEY_IN_USE,
            "This key is already in use on another account.",
            "Ask for a new key.",
        ));
    }
    let expires_at = valid_days.map(|d| timestamp + i64::from(d) * 86400);
    sqlx::query(
        "UPDATE activation_keys SET redeemed_by = $2, redeemed_at = $3, expires_at = $4 WHERE id = $1",
    )
    .bind(id)
    .bind(user_id)
    .bind(timestamp)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM activation_attempts WHERE user_id = $1 OR attempted_at <= $2")
        .bind(user_id)
        .bind(timestamp - ATTEMPT_WINDOW)
        .execute(&mut *tx)
        .await?;
    if let Some((machine, device_name)) = machine {
        crate::devices::bind(&mut tx, id, machine, device_name).await?;
    }
    let activation = activation_for(&mut tx, user_id)
        .await?
        .ok_or_else(ApiError::storage)?;
    tx.commit().await?;
    Ok(activation)
}

/// `POST /v1/activate`: redeem a key for the signed-in account and return
/// the account, as `GET /v1/me` would.
pub async fn activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ActivateRequest>,
) -> Result<Json<Me>, ApiError> {
    let identity = authenticate(&state, &headers).await?;
    if request.key.len() > 64 {
        return Err(key_error(
            codes::KEY_NOT_FOUND,
            "That key does not exist.",
            "Check the key and try again.",
        ));
    }
    let machine = identity
        .machine_id
        .as_deref()
        .map(|m| (m, identity.device_name.as_str()));
    redeem(&state.pool, identity.user_id, &request.key, machine).await?;
    crate::sessions::me_for(&state, &identity).await.map(Json)
}

/// Format unix seconds as a UTC date, `2026-11-29`. No date crate for this.
pub fn date(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_keys_read_back() {
        let key = generate();
        assert_eq!(key.len(), 24);
        assert!(key.starts_with("REKA-"));
        let normalized = normalize(&key).unwrap();
        assert_eq!(normalized.len(), 16);
        assert_ne!(generate(), key);
    }

    #[test]
    fn typing_mistakes_do_not_matter() {
        let canonical = normalize("REKA-7KQ2-M9XD-4HTP-W3NB").unwrap();
        for typed in [
            "reka-7kq2-m9xd-4htp-w3nb",
            " 7KQ2 M9XD 4HTP W3NB ",
            "7KQ2M9XD4HTPW3NB",
        ] {
            assert_eq!(
                normalize(typed).as_deref(),
                Some(canonical.as_str()),
                "{typed}"
            );
        }
        assert_eq!(
            normalize("REKA-0000-1111-0000-1111"),
            normalize("reka-oooo-ilil-OOOO-IIII")
        );
    }

    #[test]
    fn junk_is_not_a_key() {
        for junk in ["", "REKA", "REKA-7KQ2-M9XD-4HTP-W3NU", "7KQ2M9XD4HTPW3NB7"] {
            assert!(normalize(junk).is_none(), "{junk}");
        }
    }

    #[test]
    fn statuses_follow_the_key_lifecycle() {
        assert_eq!(status(None, None, None, 10), "unused");
        assert_eq!(status(None, Some(1), None, 10), "active");
        assert_eq!(status(None, Some(1), Some(20), 10), "active");
        assert_eq!(status(None, Some(1), Some(5), 10), "expired");
        assert_eq!(status(Some(2), Some(1), None, 10), "revoked");
    }

    #[test]
    fn dates_are_utc_calendar_days() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_795_996_800), "2026-11-30");
    }
}
