//! One PC per key. A key binds to the PC that redeems it, up to the key's
//! `max_devices` (1 by default). The app sends a salted SHA-256 of the
//! operating system's machine ID with every signed-in request, in the
//! `x-reka-machine` header, and once in the sign-in request.
//!
//! - An activated account used on a PC the key is not bound to gets
//!   `device_blocked` in `/v1/me`, so the app stays locked there, and a
//!   `second_pc` alert is recorded for the admin.
//! - A session's tokens used from a PC other than the one that signed in is
//!   treated as a copied sign-in: the session ends and a `copied_session`
//!   alert is recorded.
//! - The admin can reset a key's PCs so the user can move to a new one.
//!
//! Alerts for the same account, PC and kind are recorded at most once a day.

use reka_db::time::now;
use sqlx::{PgConnection, Row};

/// The account's active key: id and how many PCs it allows.
pub async fn active_key(
    conn: &mut PgConnection,
    user_id: i64,
) -> Result<Option<(i64, i32)>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, max_devices FROM activation_keys
         WHERE redeemed_by = $1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > $2)
         ORDER BY expires_at DESC NULLS FIRST LIMIT 1",
    )
    .bind(user_id)
    .bind(now())
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|r| (r.get(0), r.get(1))))
}

/// Whether `machine` may use the account's activation. Binds the PC when the
/// key still has room, and records an alert when it does not.
pub async fn allowed(
    conn: &mut PgConnection,
    user_id: i64,
    machine: &str,
    device_name: &str,
) -> Result<bool, sqlx::Error> {
    let Some((key_id, max_devices)) = active_key(conn, user_id).await? else {
        return Ok(true);
    };
    let at = now();
    let bound = sqlx::query(
        "UPDATE key_machines SET last_seen = $3, device_name = $4 WHERE key_id = $1 AND machine_id = $2",
    )
    .bind(key_id)
    .bind(machine)
    .bind(at)
    .bind(device_name)
    .execute(&mut *conn)
    .await?;
    if bound.rows_affected() == 1 {
        return Ok(true);
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM key_machines WHERE key_id = $1")
        .bind(key_id)
        .fetch_one(&mut *conn)
        .await?;
    if count < i64::from(max_devices.max(1)) {
        bind(conn, key_id, machine, device_name).await?;
        return Ok(true);
    }
    alert(
        conn,
        user_id,
        Some(key_id),
        "second_pc",
        machine,
        device_name,
    )
    .await?;
    Ok(false)
}

pub async fn bind(
    conn: &mut PgConnection,
    key_id: i64,
    machine: &str,
    device_name: &str,
) -> Result<(), sqlx::Error> {
    let at = now();
    sqlx::query(
        "INSERT INTO key_machines (key_id, machine_id, device_name, first_seen, last_seen)
         VALUES ($1, $2, $3, $4, $4) ON CONFLICT (key_id, machine_id)
         DO UPDATE SET last_seen = EXCLUDED.last_seen, device_name = EXCLUDED.device_name",
    )
    .bind(key_id)
    .bind(machine)
    .bind(device_name)
    .bind(at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Record a sharing alert, at most once a day per account, PC and kind.
pub async fn alert(
    conn: &mut PgConnection,
    user_id: i64,
    key_id: Option<i64>,
    kind: &str,
    machine: &str,
    device_name: &str,
) -> Result<(), sqlx::Error> {
    let at = now();
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM device_alerts
         WHERE user_id = $1 AND machine_id = $2 AND kind = $3 AND created_at > $4",
    )
    .bind(user_id)
    .bind(machine)
    .bind(kind)
    .bind(at - 86400)
    .fetch_one(&mut *conn)
    .await?;
    if recent == 0 {
        sqlx::query(
            "INSERT INTO device_alerts (user_id, key_id, kind, machine_id, device_name, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(user_id)
        .bind(key_id)
        .bind(kind)
        .bind(machine)
        .bind(device_name)
        .bind(at)
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Forget the PCs bound to a key, so the next PC that uses it is bound.
pub async fn reset(conn: &mut PgConnection, key_id: i64) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query("DELETE FROM key_machines WHERE key_id = $1")
        .bind(key_id)
        .execute(conn)
        .await?
        .rows_affected())
}

/// The first 8 characters, enough to tell PCs apart in the admin.
pub fn short(machine: &str) -> &str {
    &machine[..machine.len().min(8)]
}
