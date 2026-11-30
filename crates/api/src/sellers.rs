//! Resellers and the free seller.
//!
//! - The admin adds a seller with a username, a password, a price per key
//!   and an optional monthly cap. A price of 0 is a free seller.
//! - A paid seller pays the admin outside Reka (Discord or Telegram). The
//!   admin records it as a top-up, which adds keys to the seller's balance.
//! - The seller signs in on the seller page and makes keys. Each key takes
//!   one from the balance (paid sellers) and counts toward the monthly cap.
//!   The check and the spend happen in one transaction with the seller row
//!   locked, so two quick clicks cannot overspend.
//! - Seller keys are lifetime keys for one PC. Only the admin can revoke a
//!   key or reset its PC.
//! - The password the admin sets travels over chat, so it only works once:
//!   until the seller chooses their own, `/seller/v1/keys` answers 403
//!   `password_change_required`. An admin reset sets the flag again.
//!
//! Both halves live on the internal admin listener, never on the public API.
//! `/admin/v1/sellers*` needs the admin token; `/seller/v1/*` needs a seller
//! token (`reka_db::admin_token::issue_seller`), which never passes as an
//! admin token.

use crate::error::ApiError;
use crate::keys;
use crate::sessions::hash;
use crate::AppState;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rand::rngs::OsRng;
use rand::RngCore;
use reka_db::admin_token;
use reka_db::time::now;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

/// Months turn over at midnight Malaysia time (UTC+8).
const MONTH_OFFSET: i64 = 8 * 3600;
/// Most keys a seller may make in one request.
const MAX_PER_REQUEST: i32 = 10;
/// RM 100,000 in sen, the most a price or a top-up may be.
const MAX_SEN: i32 = 10_000_000;
/// Seller sign-in attempts per username per minute.
const LOGINS_PER_MINUTE: u32 = 5;
/// Checked when the username is unknown, so the reply time does not tell
/// which usernames exist. No password matches it.
const DECOY: &str = "$argon2id$v=19$m=19456,t=2,p=1$cmVrYS1zZWxsZXItZGVjb3k$W5n8Gm3nJbVZT3iU3dZ6Kp3W0hX1v2yQkqgq1H8yQ3w";

// ---------------------------------------------------------------------------
// Pure rules, unit-tested below.

/// Unix seconds at the start of the calendar month that `secs` falls in,
/// Malaysia time.
pub fn month_start(secs: i64) -> i64 {
    let local = secs + MONTH_OFFSET;
    let days = local.div_euclid(86400);
    let date = keys::date(days * 86400);
    let day_of_month: i64 = date[8..10].parse().unwrap_or(1);
    (days - (day_of_month - 1)) * 86400 - MONTH_OFFSET
}

/// How many more keys a seller may make right now, or None when nothing
/// limits them (free and no cap).
pub fn remaining(
    price_sen: i32,
    balance: i32,
    cap: Option<i32>,
    made_this_month: i64,
) -> Option<i64> {
    let by_balance = (price_sen > 0).then_some(i64::from(balance));
    let by_cap = cap.map(|c| (i64::from(c) - made_this_month).max(0));
    match (by_balance, by_cap) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// A username is 3 to 32 of `a-z`, `0-9`, `.`, `_` and `-`, stored lowercase.
pub fn clean_username(input: &str) -> Option<String> {
    let name = input.trim().to_ascii_lowercase();
    let ok = (3..=32).contains(&name.len())
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        });
    ok.then_some(name)
}

fn hash_password(password: &str) -> Result<String, ApiError> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let salt = SaltString::encode_b64(&salt).map_err(|_| ApiError::storage())?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| ApiError::storage())
}

fn password_matches(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Errors.

fn hidden() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "Not found.",
        "Check the address.",
    )
}

fn bad(code: &str, message: &str, action: &str) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, code, message, action)
}

fn unauthorized() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "seller_authentication_required",
        "Wrong username or password, or your session ended.",
        "Open your seller link and sign in again.",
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

fn unique_violation(error: &sqlx::Error) -> bool {
    error.as_database_error().and_then(|e| e.code()).as_deref() == Some("23505")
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

// ---------------------------------------------------------------------------
// The seller page: /seller/v1.

#[derive(Clone, Copy)]
struct SellerId(i64);

/// True while the seller still has the password the admin sent them.
#[derive(Clone, Copy)]
struct MustChange(bool);

fn change_first() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "password_change_required",
        "Choose a new password first.",
        "Set your own password, then make keys.",
    )
}

/// Refuse while the seller still has the admin's password.
fn own_password(must_change: MustChange) -> Result<(), ApiError> {
    if must_change.0 {
        Err(change_first())
    } else {
        Ok(())
    }
}

pub fn seller_routes(state: AppState) -> Router<AppState> {
    let protected = Router::new()
        .route("/seller/v1/session", get(session).delete(logout))
        .route("/seller/v1/me", get(me))
        .route("/seller/v1/keys", get(my_keys).post(make_keys))
        .route("/seller/v1/password", post(change_password))
        .route_layer(middleware::from_fn_with_state(state, authorize));
    Router::new()
        .route(
            "/seller/v1/session",
            post(login).layer(DefaultBodyLimit::max(4096)),
        )
        .merge(protected)
}

async fn authorize(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let admin = state.config.admin.as_ref().ok_or_else(hidden)?;
    let token = bearer(request.headers()).ok_or_else(unauthorized)?;
    let id =
        admin_token::verify_seller(&token, &admin.token_secret, now()).ok_or_else(unauthorized)?;
    let row: Option<(bool, bool)> = sqlx::query_as(
        "SELECT s.expires_at > $3 AND p.disabled_at IS NULL, p.must_change_password
         FROM seller_sessions s JOIN sellers p ON p.id = s.seller_id
         WHERE s.token_hash = $1 AND s.seller_id = $2",
    )
    .bind(hash(&token))
    .bind(id)
    .bind(now())
    .fetch_optional(&state.pool)
    .await?;
    let Some((true, must_change)) = row else {
        return Err(unauthorized());
    };
    request.extensions_mut().insert(SellerId(id));
    request.extensions_mut().insert(MustChange(must_change));
    Ok(next.run(request).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    username: String,
    password: String,
}

/// Per-username limit, so one seller's typos cannot lock out the others.
fn allow_login(state: &AppState, username: &str) -> Result<bool, ApiError> {
    let mut gate = state
        .seller_login_gate
        .lock()
        .map_err(|_| ApiError::storage())?;
    let minute = now() / 60;
    gate.retain(|_, (m, _)| *m == minute);
    let entry = gate.entry(username.to_owned()).or_insert((minute, 0));
    if entry.1 >= LOGINS_PER_MINUTE {
        return Ok(false);
    }
    entry.1 += 1;
    Ok(true)
}

async fn login(
    State(state): State<AppState>,
    payload: Result<Json<Login>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let admin = state.config.admin.as_ref().ok_or_else(hidden)?;
    let Json(login) = payload.map_err(|_| ApiError::invalid("Invalid sign-in request."))?;
    if login.password.len() > 200 {
        return Err(unauthorized());
    }
    let Some(username) = clean_username(&login.username) else {
        return Err(unauthorized());
    };
    if !allow_login(&state, &username)? {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "seller_login_rate_exhausted",
            "Too many sign-in attempts.",
            "Wait a minute, then try again.",
        ));
    }
    let row = sqlx::query(
        "SELECT id, password_hash, disabled_at, must_change_password FROM sellers WHERE username = $1",
    )
    .bind(&username)
    .fetch_optional(&state.pool)
    .await?;
    let (id, stored, disabled, must_change) = match &row {
        Some(r) => (
            r.get::<i64, _>(0),
            r.get::<String, _>(1),
            r.get::<Option<i64>, _>(2).is_some(),
            r.get::<bool, _>(3),
        ),
        None => (0, DECOY.to_owned(), true, false),
    };
    let password = login.password.clone();
    let matches = tokio::task::spawn_blocking(move || password_matches(&password, &stored))
        .await
        .unwrap_or(false);
    if row.is_none() || !matches {
        return Err(unauthorized());
    }
    if disabled {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "seller_disabled",
            "This seller account is turned off.",
            "Contact the Reka admin.",
        ));
    }
    let token =
        admin_token::issue_seller(&admin.token_secret, now(), id).ok_or_else(ApiError::storage)?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM seller_sessions WHERE expires_at <= $1")
        .bind(now())
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO seller_sessions (token_hash, seller_id, expires_at) VALUES ($1, $2, $3)",
    )
    .bind(hash(&token))
    .bind(id)
    .bind(now() + admin_token::SESSION_SECONDS)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO audit (created_at, action, target) VALUES ($1, 'seller_login', $2)")
        .bind(now())
        .bind(&username)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({ "token": token, "must_change_password": must_change }),
    ))
}

async fn session() -> Json<Value> {
    Json(json!({ "authenticated": true }))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    let token = bearer(&headers).ok_or_else(unauthorized)?;
    sqlx::query("DELETE FROM seller_sessions WHERE token_hash = $1")
        .bind(hash(&token))
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A seller row plus how many keys they made this month.
struct Account {
    username: String,
    name: String,
    price_sen: i32,
    balance: i32,
    monthly_cap: Option<i32>,
    made_this_month: i64,
}

async fn account(
    conn: &mut sqlx::PgConnection,
    id: i64,
    lock: bool,
) -> Result<Option<Account>, sqlx::Error> {
    let sql = if lock {
        "SELECT username, name, price_sen, balance, monthly_cap FROM sellers WHERE id = $1 FOR UPDATE"
    } else {
        "SELECT username, name, price_sen, balance, monthly_cap FROM sellers WHERE id = $1"
    };
    let Some(row) = sqlx::query(sql).bind(id).fetch_optional(&mut *conn).await? else {
        return Ok(None);
    };
    let made: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM activation_keys WHERE seller_id = $1 AND created_at >= $2",
    )
    .bind(id)
    .bind(month_start(now()))
    .fetch_one(&mut *conn)
    .await?;
    Ok(Some(Account {
        username: row.get(0),
        name: row.get(1),
        price_sen: row.get(2),
        balance: row.get(3),
        monthly_cap: row.get(4),
        made_this_month: made,
    }))
}

fn account_json(a: &Account) -> Value {
    json!({
        "username": a.username,
        "name": a.name,
        "price_sen": a.price_sen,
        "free": a.price_sen == 0,
        "balance": a.balance,
        "monthly_cap": a.monthly_cap,
        "made_this_month": a.made_this_month,
        "remaining": remaining(a.price_sen, a.balance, a.monthly_cap, a.made_this_month),
    })
}

/// The seller's own account. Allowed before the first password change, so
/// the page can tell the seller to choose one after a reload.
async fn me(
    State(state): State<AppState>,
    Extension(SellerId(id)): Extension<SellerId>,
    Extension(must_change): Extension<MustChange>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let account = account(&mut conn, id, false)
        .await?
        .ok_or_else(unauthorized)?;
    let mut body = account_json(&account);
    body["must_change_password"] = json!(must_change.0);
    Ok(Json(body))
}

/// The seller's own keys, newest first. No buyer email: only whether and
/// when the key was activated.
async fn my_keys(
    State(state): State<AppState>,
    Extension(SellerId(id)): Extension<SellerId>,
    Extension(must_change): Extension<MustChange>,
) -> Result<Json<Value>, ApiError> {
    own_password(must_change)?;
    let at = now();
    let rows = sqlx::query(
        "SELECT id, label, created_at, redeemed_at, expires_at, revoked_at
         FROM activation_keys WHERE seller_id = $1 ORDER BY id DESC LIMIT 500",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(json!({
        "keys": rows.iter().map(|r| {
            let redeemed: Option<i64> = r.get(3);
            json!({
                "id": r.get::<i64, _>(0),
                "label": r.get::<String, _>(1),
                "created_at": r.get::<i64, _>(2),
                "redeemed_at": redeemed,
                "status": keys::status(r.get(5), redeemed, r.get(4), at),
            })
        }).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Make {
    label: String,
    count: Option<i32>,
}

async fn make_keys(
    State(state): State<AppState>,
    Extension(SellerId(id)): Extension<SellerId>,
    Extension(must_change): Extension<MustChange>,
    payload: Result<Json<Make>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    own_password(must_change)?;
    let Json(request) = payload.map_err(|_| ApiError::invalid("Invalid request."))?;
    let label = request.label.trim().to_owned();
    if label.is_empty() || label.chars().count() > 100 {
        return Err(bad(
            "invalid_label",
            "Write who the key is for, in up to 100 characters.",
            "For example the buyer's Discord name.",
        ));
    }
    let count = request.count.unwrap_or(1);
    if !(1..=MAX_PER_REQUEST).contains(&count) {
        return Err(bad(
            "invalid_numbers",
            "You can make 1 to 10 keys at a time.",
            "Change the number and try again.",
        ));
    }
    let mut tx = state.pool.begin().await?;
    let account = account(&mut tx, id, true).await?.ok_or_else(unauthorized)?;
    let left = remaining(
        account.price_sen,
        account.balance,
        account.monthly_cap,
        account.made_this_month,
    );
    if let Some(left) = left {
        if i64::from(count) > left {
            let (message, action) = if account.price_sen > 0 && i64::from(account.balance) == left {
                (
                    format!(
                        "You have {left} key{} left to make.",
                        if left == 1 { "" } else { "s" }
                    ),
                    "Pay for more keys on Discord or Telegram, and the admin adds them.",
                )
            } else {
                (
                    format!(
                        "You can make {left} more key{} this month.",
                        if left == 1 { "" } else { "s" }
                    ),
                    "The limit resets on the 1st. Ask the admin if you need more.",
                )
            };
            return Err(bad("seller_limit_reached", &message, action));
        }
    }
    if account.price_sen > 0 {
        sqlx::query("UPDATE sellers SET balance = balance - $2 WHERE id = $1")
            .bind(id)
            .bind(count)
            .execute(&mut *tx)
            .await?;
    }
    let made = keys::create_in(&mut tx, count as u32, &label, None, 1, Some(id)).await?;
    sqlx::query(
        "INSERT INTO audit (created_at, action, target) VALUES ($1, 'seller_keys_created', $2)",
    )
    .bind(now())
    .bind(format!("{} x {label} by {}", made.len(), account.username))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "keys": made.iter().map(|k| json!({ "id": k.id, "key": k.key })).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordChange {
    current: String,
    new: String,
}

/// The seller replaces their password: required once after the admin sets
/// one, allowed any time after. Ends the seller's other sessions and keeps
/// this one.
async fn change_password(
    State(state): State<AppState>,
    Extension(SellerId(id)): Extension<SellerId>,
    headers: HeaderMap,
    payload: Result<Json<PasswordChange>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let Json(request) = payload.map_err(|_| ApiError::invalid("Invalid request."))?;
    let token = bearer(&headers).ok_or_else(unauthorized)?;
    check_password(&request.new)?;
    if request.new == request.current {
        return Err(bad(
            "same_password",
            "The new password is the same as the old one.",
            "Choose a password the admin does not know.",
        ));
    }
    let stored: Option<(String, String)> =
        sqlx::query_as("SELECT username, password_hash FROM sellers WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    let (username, stored) = stored.ok_or_else(unauthorized)?;
    let current = request.current.clone();
    let new = request.new.clone();
    let new_hash = tokio::task::spawn_blocking(move || {
        password_matches(&current, &stored)
            .then(|| hash_password(&new))
            .transpose()
    })
    .await
    .map_err(|_| ApiError::storage())??;
    let Some(new_hash) = new_hash else {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "wrong_password",
            "Your current password is wrong.",
            "Type the password you signed in with.",
        ));
    };
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE sellers SET password_hash = $2, must_change_password = false WHERE id = $1",
    )
    .bind(id)
    .bind(new_hash)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM seller_sessions WHERE seller_id = $1 AND token_hash <> $2")
        .bind(id)
        .bind(hash(&token))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO audit (created_at, action, target) VALUES ($1, 'seller_password_changed', $2)",
    )
    .bind(now())
    .bind(&username)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "changed": true })))
}

// ---------------------------------------------------------------------------
// The admin's side: /admin/v1/sellers. Mounted behind the admin middleware.

pub fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/admin/v1/sellers", get(list).post(create))
        .route("/admin/v1/sellers/{id}", post(update))
        .route("/admin/v1/sellers/{id}/topup", post(topup))
        .route("/admin/v1/sellers/{id}/disable", post(disable))
        .route("/admin/v1/sellers/{id}/enable", post(enable))
}

async fn list(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT p.id, p.username, p.name, p.price_sen, p.balance, p.monthly_cap, p.created_at,
                p.disabled_at, p.must_change_password,
                (SELECT count(*) FROM activation_keys k WHERE k.seller_id = p.id AND k.created_at >= $1),
                (SELECT count(*) FROM activation_keys k WHERE k.seller_id = p.id),
                (SELECT count(*) FROM activation_keys k WHERE k.seller_id = p.id AND k.redeemed_at IS NOT NULL),
                (SELECT coalesce(sum(paid_sen), 0) FROM seller_topups t WHERE t.seller_id = p.id)
         FROM sellers p ORDER BY p.disabled_at IS NOT NULL, p.name",
    )
    .bind(month_start(now()))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(json!({
        "sellers": rows.iter().map(|r| {
            let price: i32 = r.get(3);
            let balance: i32 = r.get(4);
            let cap: Option<i32> = r.get(5);
            let month: i64 = r.get(9);
            json!({
                "id": r.get::<i64, _>(0),
                "username": r.get::<String, _>(1),
                "name": r.get::<String, _>(2),
                "price_sen": price,
                "free": price == 0,
                "balance": balance,
                "monthly_cap": cap,
                "created_at": r.get::<i64, _>(6),
                "disabled": r.get::<Option<i64>, _>(7).is_some(),
                "must_change_password": r.get::<bool, _>(8),
                "made_this_month": month,
                "made_total": r.get::<i64, _>(10),
                "activated": r.get::<i64, _>(11),
                "paid_sen": r.get::<i64, _>(12),
                "remaining": remaining(price, balance, cap, month),
            })
        }).collect::<Vec<_>>()
    })))
}

fn check_terms(name: &str, price_sen: i32, cap: Option<i32>) -> Result<(), ApiError> {
    if name.is_empty() || name.chars().count() > 60 {
        return Err(bad(
            "invalid_name",
            "Give the seller a name of up to 60 characters.",
            "For example their Discord name.",
        ));
    }
    if !(0..=MAX_SEN).contains(&price_sen) {
        return Err(bad(
            "invalid_price",
            "The price must be RM 0 to RM 100,000.",
            "Use 0 for a free seller.",
        ));
    }
    if cap.is_some_and(|c| !(1..=10_000).contains(&c)) {
        return Err(bad(
            "invalid_cap",
            "The monthly cap must be 1 to 10,000 keys.",
            "Leave it empty for no cap.",
        ));
    }
    Ok(())
}

fn check_password(password: &str) -> Result<(), ApiError> {
    if !(10..=200).contains(&password.chars().count()) {
        return Err(bad(
            "invalid_password",
            "The password must be 10 to 200 characters.",
            "Use a long random password and send it to the seller privately.",
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewSeller {
    username: String,
    name: String,
    password: String,
    price_sen: i32,
    monthly_cap: Option<i32>,
}

async fn create(
    State(state): State<AppState>,
    Json(request): Json<NewSeller>,
) -> Result<Json<Value>, ApiError> {
    let username = clean_username(&request.username).ok_or_else(|| {
        bad(
            "invalid_username",
            "The username must be 3 to 32 letters, digits, dots, dashes or underscores.",
            "For example \"ali_store\".",
        )
    })?;
    let name = request.name.trim().to_owned();
    check_terms(&name, request.price_sen, request.monthly_cap)?;
    check_password(&request.password)?;
    let password = request.password.clone();
    let password_hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|_| ApiError::storage())??;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO sellers (username, name, password_hash, price_sen, monthly_cap, created_at,
                              must_change_password)
         VALUES ($1, $2, $3, $4, $5, $6, true) RETURNING id",
    )
    .bind(&username)
    .bind(&name)
    .bind(password_hash)
    .bind(request.price_sen)
    .bind(request.monthly_cap)
    .bind(now())
    .fetch_one(&state.pool)
    .await
    .map_err(|e| {
        if unique_violation(&e) {
            bad(
                "username_taken",
                "That username is taken.",
                "Pick another username.",
            )
        } else {
            e.into()
        }
    })?;
    record(&state, "seller_created", &format!("{username} ({name})")).await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Terms {
    name: String,
    price_sen: i32,
    monthly_cap: Option<i32>,
    /// A new password, or None to keep the current one.
    password: Option<String>,
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<Terms>,
) -> Result<Json<Value>, ApiError> {
    let name = request.name.trim().to_owned();
    check_terms(&name, request.price_sen, request.monthly_cap)?;
    let new_hash = match request.password.filter(|p| !p.is_empty()) {
        Some(password) => {
            check_password(&password)?;
            Some(
                tokio::task::spawn_blocking(move || hash_password(&password))
                    .await
                    .map_err(|_| ApiError::storage())??,
            )
        }
        None => None,
    };
    let mut tx = state.pool.begin().await?;
    let username: Option<String> = sqlx::query_scalar(
        "UPDATE sellers SET name = $2, price_sen = $3, monthly_cap = $4,
                password_hash = coalesce($5, password_hash),
                must_change_password = must_change_password OR $5 IS NOT NULL
         WHERE id = $1 RETURNING username",
    )
    .bind(id)
    .bind(&name)
    .bind(request.price_sen)
    .bind(request.monthly_cap)
    .bind(&new_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(username) = username else {
        return Err(hidden());
    };
    if new_hash.is_some() {
        // A new password signs the seller out everywhere, and they choose
        // their own again at the next sign-in.
        sqlx::query("DELETE FROM seller_sessions WHERE seller_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    let what = if new_hash.is_some() {
        "seller_updated_with_password"
    } else {
        "seller_updated"
    };
    record(&state, what, &username).await?;
    Ok(Json(json!({ "updated": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Topup {
    keys: i32,
    paid_sen: i32,
    note: String,
}

async fn topup(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<Topup>,
) -> Result<Json<Value>, ApiError> {
    let note = request.note.trim().to_owned();
    if !(1..=1000).contains(&request.keys)
        || !(0..=MAX_SEN).contains(&request.paid_sen)
        || note.chars().count() > 200
    {
        return Err(bad(
            "invalid_topup",
            "Add 1 to 1000 keys, with an amount of RM 0 to RM 100,000 and a note of up to 200 characters.",
            "Fix the numbers and try again.",
        ));
    }
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query(
        "UPDATE sellers SET balance = balance + $2 WHERE id = $1 RETURNING username, balance",
    )
    .bind(id)
    .bind(request.keys)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(hidden());
    };
    sqlx::query(
        "INSERT INTO seller_topups (seller_id, keys, paid_sen, note, created_at) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(request.keys)
    .bind(request.paid_sen)
    .bind(&note)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let username: String = row.get(0);
    record(
        &state,
        "seller_topped_up",
        &format!(
            "{username} +{} keys, RM {}.{:02}",
            request.keys,
            request.paid_sen / 100,
            request.paid_sen % 100
        ),
    )
    .await?;
    Ok(Json(json!({ "balance": row.get::<i32, _>(1) })))
}

async fn disable(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let username: Option<String> = sqlx::query_scalar(
        "UPDATE sellers SET disabled_at = coalesce(disabled_at, $2) WHERE id = $1 RETURNING username",
    )
    .bind(id)
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(username) = username else {
        return Err(hidden());
    };
    sqlx::query("DELETE FROM seller_sessions WHERE seller_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    record(&state, "seller_disabled", &username).await?;
    Ok(Json(json!({ "disabled": true })))
}

async fn enable(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let username: Option<String> = sqlx::query_scalar(
        "UPDATE sellers SET disabled_at = NULL WHERE id = $1 RETURNING username",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;
    let Some(username) = username else {
        return Err(hidden());
    };
    record(&state, "seller_enabled", &username).await?;
    Ok(Json(json!({ "disabled": false })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_turn_over_at_midnight_malaysia_time() {
        // 2026-11-30 16:00 UTC is 2026-12-01 00:00 in Malaysia.
        let december = 1_796_054_400;
        assert_eq!(keys::date(december + MONTH_OFFSET), "2026-12-01");
        assert_eq!(month_start(december), december);
        assert_eq!(month_start(december + 20 * 86400), december);
        // One second earlier is still November in Malaysia.
        let november = month_start(december - 1);
        assert_eq!(keys::date(november + MONTH_OFFSET), "2026-11-01");
        assert_eq!(month_start(november), november);
    }

    #[test]
    fn paid_sellers_spend_balance_and_free_sellers_only_the_cap() {
        // Paid, no cap: the balance is the limit.
        assert_eq!(remaining(2000, 7, None, 3), Some(7));
        // Paid with a cap: whichever is smaller.
        assert_eq!(remaining(2000, 7, Some(5), 3), Some(2));
        // Free with a cap of 20, 18 made this month.
        assert_eq!(remaining(0, 0, Some(20), 18), Some(2));
        assert_eq!(remaining(0, 0, Some(20), 25), Some(0));
        // Free and no cap: nothing limits them.
        assert_eq!(remaining(0, 0, None, 100), None);
    }

    #[test]
    fn usernames_are_short_plain_and_lowercase() {
        assert_eq!(clean_username(" Ali_Store ").as_deref(), Some("ali_store"));
        assert_eq!(clean_username("a.b-c").as_deref(), Some("a.b-c"));
        for bad in ["ab", "has space", "émile", "x/y", &"a".repeat(33)] {
            assert!(clean_username(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn passwords_hash_and_check() {
        let stored = hash_password("long enough password").unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert!(password_matches("long enough password", &stored));
        assert!(!password_matches("wrong password here", &stored));
        assert!(!password_matches("anything", "not a hash"));
    }

    #[test]
    fn the_decoy_is_a_real_hash_so_unknown_names_cost_the_same() {
        assert!(PasswordHash::new(DECOY).is_ok());
        assert!(!password_matches("guess", DECOY));
    }
}
