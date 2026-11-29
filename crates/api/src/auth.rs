//! Reka Bytes sign-in for the desktop app, ported from Rooxcode's Hibiscus
//! device sessions (`packages/backend/src/api/accounts/hibiscus.rs`).
//!
//! 1. The app starts Authorization Code + PKCE (S256) in the system browser,
//!    with a loopback callback on `http://127.0.0.1:{port}/oauth/callback`.
//! 2. It checks `state` itself, then posts the code, verifier and nonce to
//!    `POST /v1/auth/session`.
//! 3. This server redeems the code with the issuer, verifies the ID token
//!    (JWKS, issuer, audience, nonce, at_hash), reads userinfo, and upserts the
//!    user by issuer + subject.
//! 4. It returns its own access and refresh tokens. Only their SHA-256 hashes
//!    are stored. Access lasts 30 minutes, the device session 30 days.

use crate::config::Login;
use crate::error::ApiError;
use crate::AppState;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use openidconnect::core::{CoreClient, CoreProviderMetadata, CoreUserInfoClaims};
use openidconnect::{
    AccessTokenHash, AuthorizationCode, EndpointMaybeSet, EndpointNotSet, EndpointSet, Nonce,
    OAuth2TokenResponse, PkceCodeVerifier, RedirectUrl, TokenResponse,
};
use rand::rngs::OsRng;
use rand::RngCore;
use reka_db::account::{AuthConfig, Me, RefreshRequest, Session, SessionRequest};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const ACCESS_SECONDS: i64 = 1800;
pub const SESSION_SECONDS: i64 = 30 * 86400;
/// A refresh token replayed this soon after it rotated rotates again instead
/// of revoking the device: the app most likely lost the response.
pub const REFRESH_GRACE_SECONDS: i64 = 60;

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn random_token() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Our tokens are 32 random bytes in unpadded base64url: 43 characters.
fn token_hash(value: &str) -> Result<String, ApiError> {
    if value.len() != 43
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(ApiError::sign_in_required());
    }
    Ok(hash(value))
}

/// A PKCE verifier or nonce: 43 to 128 unreserved characters (RFC 7636).
fn valid_secret(value: &str) -> bool {
    (43..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
}

/// Only a native loopback callback, exactly as the app registered it.
pub fn loopback(uri: &str) -> Result<RedirectUrl, ApiError> {
    let invalid = || ApiError::invalid("Use an HTTP loopback callback on /oauth/callback.");
    let url = reqwest::Url::parse(uri).map_err(|_| invalid())?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
        || !matches!(url.port(), Some(port) if port != 0)
        || url.path() != "/oauth/callback"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || uri != url.as_str()
    {
        return Err(invalid());
    }
    RedirectUrl::new(uri.to_owned()).map_err(|_| invalid())
}

fn new_session() -> Session {
    Session {
        access_token: random_token(),
        refresh_token: random_token(),
        token_type: "Bearer".into(),
        expires_in: ACCESS_SECONDS,
    }
}

/// `GET /v1/auth`
pub async fn configuration(State(state): State<AppState>) -> Json<AuthConfig> {
    Json(match &state.config.login {
        Some(login) => AuthConfig {
            enabled: true,
            issuer: Some(login.issuer.as_str().to_owned()),
            client_id: Some(login.client_id.as_str().to_owned()),
            activation_required: state.config.activation_required,
        },
        None => AuthConfig {
            enabled: false,
            issuer: None,
            client_id: None,
            activation_required: false,
        },
    })
}

async fn oidc_client(
    login: &Login,
    callback: RedirectUrl,
) -> Result<(Client, reqwest::Client), ApiError> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| ApiError::auth_unavailable())?;
    let metadata = CoreProviderMetadata::discover_async(login.issuer.clone(), &http)
        .await
        .map_err(|_| ApiError::auth_unavailable())?;
    // Every endpoint the issuer advertises must be on the issuer's own origin.
    let origin = login.issuer.url().origin();
    if metadata.authorization_endpoint().url().origin() != origin
        || metadata.jwks_uri().url().origin() != origin
        || !metadata
            .token_endpoint()
            .is_some_and(|url| url.url().origin() == origin)
        || !metadata
            .userinfo_endpoint()
            .is_some_and(|url| url.url().origin() == origin)
    {
        return Err(ApiError::auth_unavailable());
    }
    let client = CoreClient::from_provider_metadata(metadata, login.client_id.clone(), None)
        .set_redirect_uri(callback);
    Ok((client, http))
}

/// What we keep from the issuer about a user.
pub struct Profile {
    pub issuer: String,
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
    pub picture: Option<String>,
}

fn failed<E>(_: E) -> ApiError {
    ApiError::sign_in_failed()
}

async fn redeem(login: &Login, request: &SessionRequest) -> Result<Profile, ApiError> {
    let (client, http) = oidc_client(login, loopback(&request.redirect_uri)?).await?;
    let tokens = client
        .exchange_code(AuthorizationCode::new(request.code.clone()))
        .map_err(|_| ApiError::auth_unavailable())?
        .set_pkce_verifier(PkceCodeVerifier::new(request.code_verifier.clone()))
        .request_async(&http)
        .await
        .map_err(failed)?;
    let token = tokens.id_token().ok_or_else(ApiError::sign_in_failed)?;
    let verifier = client.id_token_verifier();
    let claims = token
        .claims(&verifier, &Nonce::new(request.nonce.clone()))
        .map_err(failed)?;
    if let Some(expected) = claims.access_token_hash() {
        let algorithm = token.signing_alg().map_err(failed)?;
        let key = token.signing_key(&verifier).map_err(failed)?;
        let actual =
            AccessTokenHash::from_token(tokens.access_token(), algorithm, key).map_err(failed)?;
        if actual != *expected {
            return Err(ApiError::sign_in_failed());
        }
    }
    let user: CoreUserInfoClaims = client
        .user_info(
            tokens.access_token().to_owned(),
            Some(claims.subject().clone()),
        )
        .map_err(|_| ApiError::auth_unavailable())?
        .request_async(&http)
        .await
        .map_err(failed)?;
    let subject = claims.subject().as_str();
    if user.subject().as_str() != subject || subject.is_empty() || subject.len() > 255 {
        return Err(ApiError::sign_in_failed());
    }
    let picture = user
        .picture()
        .and_then(|v| v.get(None))
        .map(|v| v.as_str())
        .filter(|v| {
            v.len() <= 2048
                && reqwest::Url::parse(v)
                    .is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some())
        });
    let email = user
        .email()
        .map(|v| v.as_str())
        .filter(|v| v.len() <= 320)
        .map(str::to_owned);
    Ok(Profile {
        issuer: login.issuer.as_str().to_owned(),
        subject: subject.to_owned(),
        name: user
            .name()
            .and_then(|v| v.get(None))
            .map(|v| v.as_str())
            .filter(|v| v.len() <= 256)
            .map(str::to_owned),
        email_verified: user.email_verified().unwrap_or(false) && email.is_some(),
        email,
        picture: picture.map(str::to_owned),
    })
}

/// Insert the user, or refresh their profile on a later sign-in.
pub async fn upsert_user(
    tx: &mut sqlx::PgConnection,
    profile: &Profile,
    timestamp: i64,
) -> Result<i64, ApiError> {
    let row = sqlx::query(
        "INSERT INTO users (issuer, subject, name, email, email_verified, picture, first_sign_in, last_sign_in)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$7) ON CONFLICT (issuer, subject) DO UPDATE SET
         name=EXCLUDED.name, email=EXCLUDED.email, email_verified=EXCLUDED.email_verified,
         picture=EXCLUDED.picture, last_sign_in=GREATEST(users.last_sign_in, EXCLUDED.last_sign_in)
         RETURNING id",
    )
    .bind(&profile.issuer)
    .bind(&profile.subject)
    .bind(&profile.name)
    .bind(&profile.email)
    .bind(profile.email_verified)
    .bind(&profile.picture)
    .bind(timestamp)
    .fetch_one(tx)
    .await?;
    Ok(row.get(0))
}

/// Save a signed-in user and open a device session for them.
pub async fn open_session(
    state: &AppState,
    profile: &Profile,
    device_name: &str,
    machine_id: Option<&str>,
) -> Result<Session, ApiError> {
    let session = new_session();
    let timestamp = now();
    let mut tx = state.pool.begin().await?;
    let user = upsert_user(&mut tx, profile, timestamp).await?;
    sqlx::query("DELETE FROM device_sessions WHERE expires_at <= $1")
        .bind(timestamp)
        .execute(&mut *tx)
        .await?;
    let banned: Option<(Option<i64>, Option<String>)> =
        sqlx::query_as("SELECT banned_at, ban_reason FROM users WHERE id = $1")
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((Some(_), reason)) = banned {
        return Err(ApiError::banned(reason.as_deref()));
    }
    sqlx::query(
        "INSERT INTO device_sessions (id,user_id,device_name,access_hash,refresh_hash,access_expires_at,expires_at,created_at,last_active,machine_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$8,$9)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(user)
    .bind(device_name)
    .bind(hash(&session.access_token))
    .bind(hash(&session.refresh_token))
    .bind(timestamp + ACCESS_SECONDS)
    .bind(timestamp + SESSION_SECONDS)
    .bind(timestamp)
    .bind(machine_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(session)
}

/// `POST /v1/auth/session`
pub async fn exchange(
    State(state): State<AppState>,
    Json(request): Json<SessionRequest>,
) -> Result<Json<Session>, ApiError> {
    let login = state
        .config
        .login
        .as_ref()
        .ok_or_else(ApiError::auth_unavailable)?;
    let device = request.device_name.trim().to_owned();
    if request.code.is_empty()
        || request.code.len() > 4096
        || !valid_secret(&request.nonce)
        || !valid_secret(&request.code_verifier)
        || device.is_empty()
        || device.chars().count() > 100
        || device.chars().any(char::is_control)
        || !reka_db::account::valid_machine_id(&request.machine_id)
    {
        return Err(ApiError::invalid("The sign-in request is not valid."));
    }
    let _slot = state.sign_in_slots.try_acquire().map_err(|_| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "sign_in_busy",
            "Too many sign-ins are running.",
            "Wait a few seconds, then start sign-in again.",
        )
    })?;
    let profile = redeem(login, &request).await?;
    Ok(Json(
        open_session(&state, &profile, &device, Some(&request.machine_id)).await?,
    ))
}

/// `POST /v1/auth/refresh`: rotate both tokens.
pub async fn refresh(
    State(state): State<AppState>,
    Json(request): Json<RefreshRequest>,
) -> Result<Json<Session>, ApiError> {
    let current = token_hash(&request.refresh_token)?;
    let mut session = new_session();
    let access = hash(&session.access_token);
    let next = hash(&session.refresh_token);
    let timestamp = now();
    let mut tx = state.pool.begin().await?;
    let rotated = sqlx::query(
        "UPDATE device_sessions SET access_hash=$2, refresh_hash=$3,
         access_expires_at=LEAST(expires_at,$4), last_active=$5
         WHERE refresh_hash=$1 AND expires_at>$5 RETURNING id, access_expires_at",
    )
    .bind(&current)
    .bind(&access)
    .bind(&next)
    .bind(timestamp + ACCESS_SECONDS)
    .bind(timestamp)
    .fetch_optional(&mut *tx)
    .await?;
    let expiry = match rotated {
        Some(row) => {
            let id: String = row.get(0);
            sqlx::query(
                "INSERT INTO used_refresh_tokens (token_hash,session_id,used_at) VALUES ($1,$2,$3)
                 ON CONFLICT (token_hash) DO NOTHING",
            )
            .bind(&current)
            .bind(&id)
            .bind(timestamp)
            .execute(&mut *tx)
            .await?;
            Some(row.get::<i64, _>(1))
        }
        None => {
            // A replay inside the grace window replaces the pair the app lost.
            let replayed = sqlx::query(
                "UPDATE device_sessions SET access_hash=$2, refresh_hash=$3,
                 access_expires_at=LEAST(expires_at,$4), last_active=$5
                 WHERE expires_at>$5 AND id=(SELECT session_id FROM used_refresh_tokens
                   WHERE token_hash=$1 AND used_at>$6)
                 RETURNING access_expires_at",
            )
            .bind(&current)
            .bind(&access)
            .bind(&next)
            .bind(timestamp + ACCESS_SECONDS)
            .bind(timestamp)
            .bind(timestamp - REFRESH_GRACE_SECONDS)
            .fetch_optional(&mut *tx)
            .await?;
            match replayed {
                Some(row) => Some(row.get::<i64, _>(0)),
                None => {
                    // An old token used again: assume it leaked, end the device.
                    sqlx::query(
                        "DELETE FROM device_sessions WHERE id=(SELECT session_id FROM used_refresh_tokens WHERE token_hash=$1)",
                    )
                    .bind(&current)
                    .execute(&mut *tx)
                    .await?;
                    None
                }
            }
        }
    };
    tx.commit().await?;
    session.expires_in = expiry.ok_or_else(ApiError::sign_in_required)? - timestamp;
    Ok(Json(session))
}

/// `POST /v1/auth/sign-out`: end this device's session. A token that already
/// rotated still names its device, so this works after a refresh elsewhere.
pub async fn sign_out(
    State(state): State<AppState>,
    Json(request): Json<RefreshRequest>,
) -> Result<StatusCode, ApiError> {
    let token = token_hash(&request.refresh_token)?;
    sqlx::query(
        "DELETE FROM device_sessions WHERE refresh_hash=$1
         OR id=(SELECT session_id FROM used_refresh_tokens WHERE token_hash=$1)",
    )
    .bind(&token)
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The signed-in user behind a request.
#[derive(Debug, Clone)]
pub struct Identity {
    pub user_id: i64,
    pub device_id: String,
    /// The PC the session was opened on. None for sessions from older apps.
    pub machine_id: Option<String>,
    pub device_name: String,
}

fn bearer_hash(headers: &HeaderMap) -> Result<String, ApiError> {
    let value = headers
        .get(header::AUTHORIZATION)
        .ok_or_else(ApiError::sign_in_required)?;
    let text = value.to_str().map_err(|_| ApiError::sign_in_required())?;
    let (scheme, token) = text
        .split_once(' ')
        .ok_or_else(ApiError::sign_in_required)?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return Err(ApiError::sign_in_required());
    }
    token_hash(token)
}

/// Resolve `Authorization: Bearer`. An expired access token on a live device
/// is `session_expired` (refresh and retry); anything else needs sign-in.
pub async fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<Identity, ApiError> {
    let token = bearer_hash(headers)?;
    let timestamp = now();
    let row = sqlx::query(
        "SELECT s.user_id, s.id, s.access_expires_at, s.machine_id, s.device_name, u.banned_at, u.ban_reason
         FROM device_sessions s JOIN users u ON u.id = s.user_id
         WHERE s.access_hash=$1 AND s.expires_at>$2",
    )
    .bind(&token)
    .bind(timestamp)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(ApiError::sign_in_required)?;
    if row.get::<Option<i64>, _>(5).is_some() {
        return Err(ApiError::banned(row.get::<Option<String>, _>(6).as_deref()));
    }
    if row.get::<i64, _>(2) <= timestamp {
        return Err(ApiError::session_expired());
    }
    let identity = Identity {
        user_id: row.get(0),
        device_id: row.get(1),
        machine_id: row.get(3),
        device_name: row.get(4),
    };
    // A session belongs to the PC that signed in. Its tokens used anywhere
    // else mean the sign-in file was copied: end it and tell the admin.
    if let Some(expected) = &identity.machine_id {
        let sent = headers
            .get(reka_db::account::MACHINE_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if sent != expected {
            let mut tx = state.pool.begin().await?;
            let key = crate::devices::active_key(&mut tx, identity.user_id)
                .await?
                .map(|(id, _)| id);
            let machine = if reka_db::account::valid_machine_id(sent) {
                sent
            } else {
                "unknown"
            };
            crate::devices::alert(
                &mut tx,
                identity.user_id,
                key,
                "copied_session",
                machine,
                &identity.device_name,
            )
            .await?;
            sqlx::query("DELETE FROM device_sessions WHERE id = $1")
                .bind(&identity.device_id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Err(ApiError::sign_in_required());
        }
    }
    sqlx::query("UPDATE device_sessions SET last_active=$2 WHERE id=$1")
        .bind(&identity.device_id)
        .bind(timestamp)
        .execute(&state.pool)
        .await?;
    Ok(identity)
}

/// `GET /v1/me`
pub async fn me(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Me>, ApiError> {
    let identity = authenticate(&state, &headers).await?;
    me_for(&state, &identity).await.map(Json)
}

/// The account behind `identity`, with its activation.
pub async fn me_for(state: &AppState, identity: &Identity) -> Result<Me, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let row = sqlx::query(
        "SELECT u.id, u.name, u.email, u.email_verified, u.picture, s.device_name, u.first_sign_in, u.last_sign_in
         FROM device_sessions s JOIN users u ON u.id = s.user_id WHERE s.id=$1",
    )
    .bind(&identity.device_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(ApiError::sign_in_required)?;
    let activation = crate::keys::activation_for(&mut conn, identity.user_id).await?;
    let device_blocked = match (&activation, &identity.machine_id) {
        (Some(_), Some(machine)) => {
            !crate::devices::allowed(&mut conn, identity.user_id, machine, &identity.device_name)
                .await?
        }
        _ => false,
    };
    Ok(Me {
        id: row.get::<i64, _>(0).to_string(),
        name: row.get(1),
        email: row.get(2),
        email_verified: row.get(3),
        picture: row.get(4),
        device_name: row.get(5),
        first_sign_in: row.get(6),
        last_sign_in: row.get(7),
        activation,
        device_blocked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_native_loopback_callbacks_are_accepted() {
        assert!(loopback("http://127.0.0.1:50102/oauth/callback").is_ok());
        assert!(loopback("http://[::1]:50102/oauth/callback").is_ok());
        for bad in [
            "https://example.com:50102/oauth/callback",
            "http://localhost:50102/oauth/callback",
            "http://127.0.0.1:50102/oauth/callback?next=1",
            "http://127.0.0.1:50102/other",
            "http://127.0.0.1/oauth/callback",
            "http://user@127.0.0.1:50102/oauth/callback",
        ] {
            assert!(loopback(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tokens_are_43_url_safe_characters() {
        let token = random_token();
        assert_eq!(token.len(), 43);
        assert!(token_hash(&token).is_ok());
        assert!(token_hash("short").is_err());
        assert!(token_hash(&"+".repeat(43)).is_err());
        assert_ne!(random_token(), token);
    }

    #[test]
    fn verifiers_follow_rfc_7636() {
        assert!(valid_secret(&"a".repeat(43)));
        assert!(!valid_secret(&"a".repeat(42)));
        assert!(!valid_secret(&"a".repeat(129)));
        assert!(!valid_secret(&format!("{}!", "a".repeat(43))));
    }

    #[test]
    fn a_bearer_header_is_required() {
        let mut headers = HeaderMap::new();
        assert!(bearer_hash(&headers).is_err());
        headers.insert(header::AUTHORIZATION, "Basic abc".parse().unwrap());
        assert!(bearer_hash(&headers).is_err());
        let token = random_token();
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        );
        assert_eq!(bearer_hash(&headers).unwrap(), hash(&token));
    }
}
