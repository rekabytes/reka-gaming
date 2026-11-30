//! The admin console API, ported from Rooxcode's `api/admin.rs`.
//!
//! - All four ADMIN_* settings must be set, or every route here is 404.
//! - `POST /admin/v1/session` takes `{username, password, url_key}`, checks
//!   them in constant time, allows 5 logins a minute, and returns an
//!   eight-hour HS256 token. The token's hash is stored so `DELETE` revokes it.
//! - Every other route needs `Authorization: Bearer <token>`.
//! - Logins, key creation and revocation are written to the `audit` table.
//!
//! The browser never calls this directly. reka-admin holds the token in an
//! HttpOnly cookie and forwards an allow-listed set of paths.

use crate::error::ApiError;
use crate::keys::{self, KeyRow};
use crate::sessions::hash;
use crate::AppState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use reka_db::admin_token as operator_auth;
use reka_db::time::now;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes(state: AppState) -> Router<AppState> {
    let protected = Router::new()
        .route("/admin/v1/session", get(session).delete(logout))
        .route("/admin/v1/overview", get(overview))
        .route("/admin/v1/keys", get(list_keys).post(create_keys))
        .route("/admin/v1/keys/{id}", get(show_key))
        .route("/admin/v1/keys/{id}/revoke", post(revoke_key))
        .route("/admin/v1/keys/{id}/reset-pcs", post(reset_pcs))
        .route("/admin/v1/users", get(users))
        .route("/admin/v1/users/{id}/ban", post(ban))
        .route("/admin/v1/users/{id}/unban", post(unban))
        .route("/admin/v1/alerts", get(alerts))
        .route("/admin/v1/audit", get(audit))
        .merge(crate::sellers::admin_routes())
        .route_layer(middleware::from_fn_with_state(state, authorize));
    Router::new()
        .route(
            "/admin/v1/session",
            post(login).layer(DefaultBodyLimit::max(4096)),
        )
        .merge(protected)
}

fn hidden() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "Not found.",
        "Check the address.",
    )
}

fn unauthorized() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "admin_authentication_required",
        "Invalid admin credentials or session.",
        "Open your keyed login URL and sign in again.",
    )
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::to_owned)
}

async fn authorize(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let admin = state.config.admin.as_ref().ok_or_else(hidden)?;
    let token = bearer(request.headers()).ok_or_else(unauthorized)?;
    if !operator_auth::verify(&token, &admin.token_secret, now()) {
        return Err(unauthorized());
    }
    let valid: Option<bool> =
        sqlx::query_scalar("SELECT expires_at > $2 FROM admin_sessions WHERE token_hash = $1")
            .bind(hash(&token))
            .bind(now())
            .fetch_optional(&state.pool)
            .await?;
    if valid != Some(true) {
        return Err(unauthorized());
    }
    Ok(next.run(request).await)
}

async fn record(state: &AppState, action: &str, target: &str) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO audit (created_at, action, target) VALUES ($1, $2, $3)")
        .bind(now())
        .bind(action)
        .bind(target)
        .execute(&state.pool)
        .await?;
    Ok(())
}

fn limited(seconds: u32) -> Response {
    let mut response = ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "admin_login_rate_exhausted",
        "Too many sign-in attempts.",
        "Wait a minute, then try again.",
    )
    .into_response();
    if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    username: String,
    password: String,
    url_key: String,
}

async fn login(
    State(state): State<AppState>,
    payload: Result<Json<Login>, JsonRejection>,
) -> Result<Response, ApiError> {
    let admin = state.config.admin.as_ref().ok_or_else(hidden)?;
    let Json(login) = payload.map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload_too_large",
                "Sign-in request is too large.",
                "Send only the username, password and URL key.",
            )
        } else {
            ApiError::invalid("Invalid login request.")
        }
    })?;
    if login.username.len() > 100 || login.password.len() > 200 || login.url_key.len() > 512 {
        return Err(unauthorized());
    }
    let key_ok = operator_auth::safe_equal(&login.url_key, &admin.url_key);
    let user_ok = operator_auth::safe_equal(&login.username, &admin.username);
    let pass_ok = operator_auth::safe_equal(&login.password, &admin.password);
    if !key_ok {
        return Err(unauthorized());
    }
    {
        let mut gate = state.login_gate.lock().map_err(|_| ApiError::storage())?;
        let minute = now() / 60;
        if gate.0 != minute {
            *gate = (minute, 0);
        }
        if gate.1 >= 5 {
            return Ok(limited(60));
        }
        gate.1 += 1;
    }
    if !user_ok || !pass_ok {
        return Err(unauthorized());
    }
    let token = operator_auth::issue(&admin.token_secret, now()).ok_or_else(ApiError::storage)?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM admin_sessions WHERE expires_at <= $1")
        .bind(now())
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO admin_sessions (token_hash, expires_at) VALUES ($1, $2)")
        .bind(hash(&token))
        .bind(now() + operator_auth::SESSION_SECONDS)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO audit (created_at, action, target) VALUES ($1, 'admin_login', 'admin')",
    )
    .bind(now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "token": token })).into_response())
}

async fn session() -> Json<Value> {
    Json(json!({ "authenticated": true }))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    let token = bearer(&headers).ok_or_else(unauthorized)?;
    sqlx::query("DELETE FROM admin_sessions WHERE token_hash = $1")
        .bind(hash(&token))
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn key_json(row: &KeyRow) -> Value {
    json!({
        "id": row.id,
        "label": row.label,
        "status": row.status,
        "max_devices": row.max_devices,
        "valid_days": row.valid_days,
        "created_at": row.created_at,
        "email": row.email,
        "name": row.name,
        "redeemed_at": row.redeemed_at,
        "expires_at": row.expires_at,
        "devices": row.devices,
        "last_active": row.last_active,
        "seller": row.seller,
    })
}

async fn overview(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let rows = keys::list(&state.pool, None).await?;
    let count = |status: &str| rows.iter().filter(|r| r.status == status).count();
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&state.pool)
        .await?;
    let devices: i64 =
        sqlx::query_scalar("SELECT count(*) FROM device_sessions WHERE expires_at > $1")
            .bind(now())
            .fetch_one(&state.pool)
            .await?;
    let alerts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM device_alerts WHERE created_at > $1")
            .bind(now() - 7 * 86400)
            .fetch_one(&state.pool)
            .await?;
    let banned: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE banned_at IS NOT NULL")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(json!({
        "users": users,
        "devices": devices,
        "alerts_7d": alerts,
        "banned": banned,
        "activation_required": state.config.activation_required,
        "keys": {
            "total": rows.len(),
            "unused": count("unused"),
            "active": count("active"),
            "expired": count("expired"),
            "revoked": count("revoked"),
        },
    })))
}

#[derive(Deserialize)]
struct Filter {
    q: Option<String>,
}

async fn list_keys(
    State(state): State<AppState>,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>, ApiError> {
    let q = filter
        .q
        .map(|q| q.trim().to_owned())
        .filter(|q| !q.is_empty());
    let rows = keys::list(&state.pool, q.as_deref()).await?;
    Ok(Json(
        json!({ "keys": rows.iter().map(key_json).collect::<Vec<_>>() }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    label: String,
    count: Option<u32>,
    days: Option<i32>,
    devices: Option<i32>,
}

async fn create_keys(
    State(state): State<AppState>,
    Json(request): Json<Create>,
) -> Result<Json<Value>, ApiError> {
    let label = request.label.trim().to_owned();
    if label.is_empty() || label.chars().count() > 100 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_label",
            "Give the keys a label of up to 100 characters.",
            "For example \"Discord giveaway\".",
        ));
    }
    let count = request.count.unwrap_or(1);
    let devices = request.devices.unwrap_or(1);
    if !(1..=500).contains(&count)
        || !(1..=50).contains(&devices)
        || request.days.is_some_and(|d| !(1..=36500).contains(&d))
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_numbers",
            "Count must be 1 to 500, PCs 1 to 50, and days 1 to 36500.",
            "Fix the number and create again.",
        ));
    }
    let made = keys::create(&state.pool, count, &label, request.days, devices).await?;
    record(&state, "keys_created", &format!("{} x {label}", made.len())).await?;
    Ok(Json(json!({
        "keys": made.iter().map(|k| json!({ "id": k.id, "key": k.key })).collect::<Vec<_>>()
    })))
}

async fn show_key(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let row = keys::list(&state.pool, None)
        .await?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(hidden)?;
    let devices = keys::devices(&state.pool, id).await?;
    Ok(Json(json!({
        "key": key_json(&row),
        "devices": devices
            .iter()
            .map(|(name, machine, last)| json!({ "name": name, "machine": machine, "last_active": last }))
            .collect::<Vec<_>>(),
    })))
}

async fn revoke_key(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    if !keys::revoke(&state.pool, id).await? {
        return Err(hidden());
    }
    record(&state, "key_revoked", &format!("#{id}")).await?;
    Ok(Json(json!({ "revoked": true })))
}

async fn reset_pcs(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM activation_keys WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    if exists.is_none() {
        return Err(hidden());
    }
    let removed = crate::devices::reset(&mut conn, id).await?;
    drop(conn);
    record(&state, "key_pcs_reset", &format!("#{id}, {removed} PCs")).await?;
    Ok(Json(json!({ "removed": removed })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ban {
    reason: String,
}

async fn ban(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<Ban>,
) -> Result<Json<Value>, ApiError> {
    let reason = request.reason.trim().to_owned();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_reason",
            "Give a reason of up to 200 characters.",
            "The user sees it in the app, for example \"Key shared with other players\".",
        ));
    }
    let email: Option<Option<String>> = sqlx::query_scalar(
        "UPDATE users SET banned_at = $2, ban_reason = $3 WHERE id = $1 RETURNING email",
    )
    .bind(id)
    .bind(now())
    .bind(&reason)
    .fetch_optional(&state.pool)
    .await?;
    let Some(email) = email else {
        return Err(hidden());
    };
    record(
        &state,
        "user_banned",
        &format!(
            "{} ({reason})",
            email.unwrap_or_else(|| format!("user #{id}"))
        ),
    )
    .await?;
    Ok(Json(json!({ "banned": true })))
}

async fn unban(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let email: Option<Option<String>> = sqlx::query_scalar(
        "UPDATE users SET banned_at = NULL, ban_reason = NULL WHERE id = $1 RETURNING email",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;
    let Some(email) = email else {
        return Err(hidden());
    };
    record(
        &state,
        "user_unbanned",
        &email.unwrap_or_else(|| format!("user #{id}")),
    )
    .await?;
    Ok(Json(json!({ "banned": false })))
}

/// The last 200 sharing alerts, newest first.
async fn alerts(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT a.id, a.kind, a.machine_id, a.device_name, a.created_at, a.user_id,
                u.email, u.name, u.banned_at, a.key_id, k.label
         FROM device_alerts a JOIN users u ON u.id = a.user_id
         LEFT JOIN activation_keys k ON k.id = a.key_id
         ORDER BY a.id DESC LIMIT 200",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(json!({
        "alerts": rows.iter().map(|r| {
            let machine: String = r.get(2);
            json!({
                "id": r.get::<i64, _>(0),
                "kind": r.get::<String, _>(1),
                "machine": crate::devices::short(&machine),
                "device_name": r.get::<String, _>(3),
                "created_at": r.get::<i64, _>(4),
                "user_id": r.get::<i64, _>(5),
                "email": r.get::<Option<String>, _>(6),
                "name": r.get::<Option<String>, _>(7),
                "banned": r.get::<Option<i64>, _>(8).is_some(),
                "key_id": r.get::<Option<i64>, _>(9),
                "key_label": r.get::<Option<String>, _>(10),
            })
        }).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
struct Page {
    page: Option<i64>,
}

const PAGE_SIZE: i64 = 50;

async fn users(
    State(state): State<AppState>,
    Query(page): Query<Page>,
) -> Result<Json<Value>, ApiError> {
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&state.pool)
        .await?;
    let last = (total - 1).max(0) / PAGE_SIZE;
    let page = page.page.unwrap_or(0).clamp(0, last);
    let at = now();
    let rows = sqlx::query(
        "SELECT u.id, u.name, u.email, u.email_verified, u.first_sign_in, u.last_sign_in,
                (SELECT count(*) FROM device_sessions s WHERE s.user_id = u.id AND s.expires_at > $1),
                (SELECT max(last_active) FROM device_sessions s WHERE s.user_id = u.id),
                k.label, k.expires_at, u.banned_at, u.ban_reason,
                (SELECT count(*) FROM device_alerts a WHERE a.user_id = u.id)
         FROM users u
         LEFT JOIN LATERAL (
           SELECT label, expires_at FROM activation_keys
           WHERE redeemed_by = u.id AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > $1)
           ORDER BY expires_at DESC NULLS FIRST LIMIT 1
         ) k ON TRUE
         ORDER BY u.last_sign_in DESC, u.id DESC LIMIT $2 OFFSET $3",
    )
    .bind(at)
    .bind(PAGE_SIZE)
    .bind(page * PAGE_SIZE)
    .fetch_all(&state.pool)
    .await?;
    let users: Vec<Value> = rows
        .iter()
        .map(|r| {
            let label: Option<String> = r.get(8);
            json!({
                "id": r.get::<i64, _>(0),
                "name": r.get::<Option<String>, _>(1),
                "email": r.get::<Option<String>, _>(2),
                "email_verified": r.get::<bool, _>(3),
                "first_sign_in": r.get::<i64, _>(4),
                "last_sign_in": r.get::<i64, _>(5),
                "devices": r.get::<Option<i64>, _>(6).unwrap_or(0),
                "last_active": r.get::<Option<i64>, _>(7),
                "activation": label.map(|label| json!({
                    "label": label,
                    "expires_at": r.get::<Option<i64>, _>(9),
                })),
                "banned_at": r.get::<Option<i64>, _>(10),
                "ban_reason": r.get::<Option<String>, _>(11),
                "alerts": r.get::<Option<i64>, _>(12).unwrap_or(0),
            })
        })
        .collect();
    Ok(Json(
        json!({ "page": page, "pages": last + 1, "total": total, "users": users }),
    ))
}

async fn audit(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let rows =
        sqlx::query("SELECT created_at, action, target FROM audit ORDER BY id DESC LIMIT 100")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(json!({
        "events": rows
            .iter()
            .map(|r| json!({
                "created_at": r.get::<i64, _>(0),
                "action": r.get::<String, _>(1),
                "target": r.get::<String, _>(2),
            }))
            .collect::<Vec<_>>()
    })))
}
