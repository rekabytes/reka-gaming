//! reka-admin: the admin console server, in the place of Rooxcode's Next.js
//! admin (`packages/admin`). It serves the Svelte pages and forwards
//! `/api/admin/v1/*` to reka-api.
//!
//! - Without ADMIN_TOKEN_SECRET and ADMIN_URL_KEY everything is 404.
//! - `/login?key=<ADMIN_URL_KEY>` is the only way to the login form. A wrong
//!   or missing key is 404.
//! - Pages need a valid token cookie, or they redirect to `/login`.
//! - The proxy forwards an allow-listed set of paths and methods. Writes must
//!   come from this origin. The browser's own cookies and Authorization never
//!   reach reka-api; the token from the HttpOnly cookie does.
//! - On login, reka-api's token is checked with the shared secret before it is
//!   stored in the cookie. A mismatch is a 502 that names the setting.
//! - The seller page is the same, on its own: `/seller/login?key=<SELLER_URL_KEY>`,
//!   its own cookie, and `/api/seller/v1/*` forwarded to reka-api's
//!   `/seller/v1`. A seller cookie never opens an admin page or route.

pub mod config;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{any, get};
use axum::Router;
use config::Config;
use reka_db::account::ApiFailure;
use reka_db::admin_token;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(config: Config) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| format!("Could not build the HTTP client: {e}"))?;
        Ok(Self {
            config: Arc::new(config),
            http,
        })
    }
}

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

pub fn router(state: AppState) -> Router {
    let assets = ServeDir::new(state.config.static_dir.join("assets"));
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/login", get(login_page))
        .route("/", get(page))
        .route("/keys", get(page))
        .route("/keys/{id}", get(page))
        .route("/users", get(page))
        .route("/audit", get(page))
        .route("/alerts", get(page))
        .route("/sellers", get(page))
        .route("/seller/login", get(seller_login_page))
        .route("/seller", get(seller_page))
        .route("/api/admin/v1/{*path}", any(proxy))
        .route("/api/seller/v1/{*path}", any(seller_proxy))
        .nest_service("/assets", assets)
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .with_state(state)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn failure(status: StatusCode, code: &str, message: &str, action: &str) -> Response {
    let mut response = (
        status,
        axum::Json(ApiFailure {
            code: code.into(),
            message: message.into(),
            action: action.into(),
        }),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn not_found() -> Response {
    failure(
        StatusCode::NOT_FOUND,
        "not_found",
        "Not found.",
        "Check the address.",
    )
}

fn cookie_token(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

/// Which console a request belongs to. Each has its own cookie, key,
/// allow-list and token audience.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Admin,
    Seller,
}

impl Side {
    fn on(self, config: &Config) -> bool {
        match self {
            Side::Admin => config.configured(),
            Side::Seller => config.sellers_on(),
        }
    }

    fn cookie(self, config: &Config) -> &'static str {
        match self {
            Side::Admin => config.cookie_name(),
            Side::Seller => config.seller_cookie_name(),
        }
    }

    fn url_key(self, config: &Config) -> &str {
        match self {
            Side::Admin => &config.url_key,
            Side::Seller => &config.seller_url_key,
        }
    }

    fn upstream(self) -> &'static str {
        match self {
            Side::Admin => "admin/v1",
            Side::Seller => "seller/v1",
        }
    }

    fn verify(self, token: &str, secret: &str) -> bool {
        match self {
            Side::Admin => admin_token::verify(token, secret, now()),
            Side::Seller => admin_token::verify_seller(token, secret, now()).is_some(),
        }
    }

    fn allowed(self, path: &[&str], method: &Method) -> bool {
        match self {
            Side::Admin => allowed(path, method),
            Side::Seller => seller_allowed(path, method),
        }
    }

    fn login_again(self) -> &'static str {
        match self {
            Side::Admin => "Reopen your keyed login URL.",
            Side::Seller => "Open your seller link again.",
        }
    }
}

fn signed_in(state: &AppState, headers: &HeaderMap, side: Side) -> Option<String> {
    let token = cookie_token(headers, side.cookie(&state.config))?;
    side.verify(&token, &state.config.token_secret)
        .then_some(token)
}

fn set_cookie(state: &AppState, side: Side, value: &str, max_age: i64) -> HeaderValue {
    let secure = if state.config.production {
        "; Secure"
    } else {
        ""
    };
    let text = format!(
        "{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}",
        side.cookie(&state.config)
    );
    HeaderValue::from_str(&text).unwrap_or_else(|_| HeaderValue::from_static(""))
}

async fn index(state: &AppState) -> Response {
    match tokio::fs::read(state.config.static_dir.join("index.html")).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "pages_missing",
            "The admin pages are not built.",
            "Run `npm run build` in crates/admin/frontend, or set STATIC_DIR.",
        ),
    }
}

#[derive(serde::Deserialize)]
struct KeyQuery {
    key: Option<String>,
}

/// `/login?key=...`: the form, only for the configured key.
async fn login_page(
    State(state): State<AppState>,
    axum::extract::Query(query): axum::extract::Query<KeyQuery>,
) -> Response {
    let config = &state.config;
    match query.key {
        Some(key) if config.configured() && admin_token::safe_equal(&key, &config.url_key) => {
            index(&state).await
        }
        _ => not_found(),
    }
}

/// Every console page. Without a valid cookie, go to `/login`.
async fn page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !state.config.configured() {
        return not_found();
    }
    if signed_in(&state, &headers, Side::Admin).is_none() {
        return Redirect::to("/login").into_response();
    }
    index(&state).await
}

/// `/seller/login?key=...`: the seller sign-in form, only for SELLER_URL_KEY.
async fn seller_login_page(
    State(state): State<AppState>,
    axum::extract::Query(query): axum::extract::Query<KeyQuery>,
) -> Response {
    let config = &state.config;
    match query.key {
        Some(key)
            if config.sellers_on() && admin_token::safe_equal(&key, &config.seller_url_key) =>
        {
            index(&state).await
        }
        _ => not_found(),
    }
}

/// The seller's page. Without a valid seller cookie, go to `/seller/login`.
async fn seller_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !state.config.sellers_on() {
        return not_found();
    }
    if signed_in(&state, &headers, Side::Seller).is_none() {
        return Redirect::to("/seller/login").into_response();
    }
    index(&state).await
}

/// The paths and methods the browser may reach on reka-api.
pub fn allowed(path: &[&str], method: &Method) -> bool {
    match (path, method.as_str()) {
        (["session"], "GET" | "POST" | "DELETE") => true,
        (["overview"], "GET") => true,
        (["keys"], "GET" | "POST") => true,
        (["keys", id], "GET") => id.parse::<i64>().is_ok(),
        (["keys", id, "revoke" | "reset-pcs"], "POST") => id.parse::<i64>().is_ok(),
        (["users"], "GET") => true,
        (["users", id, "ban" | "unban"], "POST") => id.parse::<i64>().is_ok(),
        (["alerts"], "GET") => true,
        (["audit"], "GET") => true,
        (["sellers"], "GET" | "POST") => true,
        (["sellers", id], "POST") => id.parse::<i64>().is_ok(),
        (["sellers", id, "topup" | "disable" | "enable"], "POST") => id.parse::<i64>().is_ok(),
        _ => false,
    }
}

/// The paths and methods a seller's browser may reach on reka-api.
pub fn seller_allowed(path: &[&str], method: &Method) -> bool {
    matches!(
        (path, method.as_str()),
        (["session"], "GET" | "POST" | "DELETE")
            | (["me"], "GET")
            | (["keys"], "GET" | "POST")
            | (["password"], "POST")
    )
}

/// A write must come from the page this server served: the Origin header
/// must name the same host the browser asked for.
pub fn same_origin(headers: &HeaderMap, production: bool) -> bool {
    let (Some(origin), Some(host)) = (
        headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()),
        headers.get(header::HOST).and_then(|v| v.to_str().ok()),
    ) else {
        return false;
    };
    let Ok(url) = reqwest::Url::parse(origin) else {
        return false;
    };
    let authority = match url.port() {
        Some(port) => format!("{}:{port}", url.host_str().unwrap_or("")),
        None => url.host_str().unwrap_or("").to_owned(),
    };
    url.origin().ascii_serialization() == origin
        && authority == host
        && match url.scheme() {
            "https" => true,
            "http" => !production,
            _ => false,
        }
}

async fn proxy(state: State<AppState>, path: Path<String>, request: Request) -> Response {
    forward(state, path, request, Side::Admin).await
}

async fn seller_proxy(state: State<AppState>, path: Path<String>, request: Request) -> Response {
    forward(state, path, request, Side::Seller).await
}

async fn forward(
    State(state): State<AppState>,
    Path(path): Path<String>,
    request: Request,
    side: Side,
) -> Response {
    let config = state.config.clone();
    if !side.on(&config) {
        return not_found();
    }
    let parts: Vec<&str> = path.split('/').collect();
    let method = request.method().clone();
    if !side.allowed(&parts, &method) {
        return not_found();
    }
    let headers = request.headers().clone();
    if method != Method::GET && !same_origin(&headers, config.production) {
        return failure(
            StatusCode::FORBIDDEN,
            "wrong_origin",
            "This action requires the admin origin.",
            "Use the admin page itself, not another site or tool.",
        );
    }
    let login = parts == ["session"] && method == Method::POST;
    let token = signed_in(&state, &headers, side);
    if !login && token.is_none() {
        // An expired cookie can still be cleared.
        if parts == ["session"] && method == Method::DELETE {
            let mut response = StatusCode::NO_CONTENT.into_response();
            response
                .headers_mut()
                .insert(header::SET_COOKIE, set_cookie(&state, side, "", 0));
            return response;
        }
        return failure(
            StatusCode::UNAUTHORIZED,
            "admin_authentication_required",
            "Your session has expired.",
            side.login_again(),
        );
    }
    let query = request.uri().query().map(str::to_owned);
    let mut body = None;
    if method == Method::POST {
        let json = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .map(str::trim)
            == Some("application/json");
        if !json {
            return failure(
                StatusCode::BAD_REQUEST,
                "json_required",
                "Expected a JSON request.",
                "Reload the admin page and try again.",
            );
        }
        let limit = if login { 4096 } else { 16384 };
        match to_bytes(request.into_body(), limit).await {
            Ok(bytes) => body = Some(bytes),
            Err(_) => {
                return failure(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "payload_too_large",
                    "Request is too large.",
                    "Send less at once.",
                )
            }
        }
    }
    if login {
        let mut parsed = body
            .as_ref()
            .and_then(|b| serde_json::from_slice::<Value>(b).ok());
        let key_ok = parsed
            .as_ref()
            .and_then(|v| v.get("url_key").and_then(Value::as_str))
            .is_some_and(|key| admin_token::safe_equal(key, side.url_key(&config)));
        if !key_ok {
            return not_found();
        }
        // reka-api checks the admin key itself; the seller key is checked
        // only here, so it is taken out before the request goes on.
        if side == Side::Seller {
            if let Some(Value::Object(map)) = parsed.as_mut() {
                map.remove("url_key");
            }
            body = parsed
                .and_then(|v| serde_json::to_vec(&v).ok())
                .map(Into::into);
        }
    }
    let mut url = format!("{}/{}/{path}", config.backend, side.upstream());
    if side == Side::Admin && matches!(parts.as_slice(), ["keys"] | ["users"]) {
        if let Some(query) = query {
            url.push('?');
            url.push_str(&query);
        }
    }
    let mut upstream = state
        .http
        .request(method.clone(), &url)
        .header(header::ACCEPT, "application/json");
    if let Some(token) = &token {
        if !login {
            upstream = upstream.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
    }
    if let Some(body) = body {
        upstream = upstream
            .header(header::CONTENT_TYPE, "application/json")
            .body(body);
    }
    let reply = match upstream.send().await {
        Ok(reply) => reply,
        Err(_) => {
            return failure(
                StatusCode::BAD_GATEWAY,
                "backend_unreachable",
                "reka-api did not answer.",
                "Check that reka-api is running and BACKEND_URL points at it.",
            )
        }
    };
    let status = StatusCode::from_u16(reply.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let retry = reply.headers().get(header::RETRY_AFTER).cloned();
    let raw = match reply.bytes().await {
        Ok(bytes) if bytes.len() <= 2 * 1024 * 1024 => bytes,
        _ => {
            return failure(
                StatusCode::BAD_GATEWAY,
                "backend_reply_unreadable",
                "reka-api sent a reply that could not be read.",
                "Try again.",
            )
        }
    };
    if login && status == StatusCode::OK {
        let token = serde_json::from_slice::<Value>(&raw)
            .ok()
            .and_then(|v| v.get("token").and_then(Value::as_str).map(str::to_owned))
            .filter(|t| side.verify(t, &config.token_secret));
        let Some(token) = token else {
            return failure(
                StatusCode::BAD_GATEWAY,
                "token_secret_mismatch",
                "reka-api's token did not verify here.",
                "Set the same ADMIN_TOKEN_SECRET on reka-api and reka-admin.",
            );
        };
        let mut response = (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "authenticated": true })),
        )
            .into_response();
        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(
            header::SET_COOKIE,
            set_cookie(&state, side, &token, admin_token::SESSION_SECONDS),
        );
        return response;
    }
    let mut response = if status == StatusCode::NO_CONTENT {
        StatusCode::NO_CONTENT.into_response()
    } else {
        (
            status,
            [(header::CONTENT_TYPE, "application/json")],
            Body::from(raw),
        )
            .into_response()
    };
    let out = response.headers_mut();
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(retry) = retry.filter(|v| {
        v.to_str()
            .is_ok_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
    }) {
        out.insert(header::RETRY_AFTER, retry);
    }
    if parts == ["session"] && method == Method::DELETE {
        out.insert(header::SET_COOKIE, set_cookie(&state, side, "", 0));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_paths_and_methods_pass() {
        assert!(allowed(&["session"], &Method::POST));
        assert!(allowed(&["keys"], &Method::POST));
        assert!(allowed(&["keys", "12"], &Method::GET));
        assert!(allowed(&["keys", "12", "revoke"], &Method::POST));
        assert!(!allowed(&["keys", "12"], &Method::DELETE));
        assert!(!allowed(&["keys", "x", "revoke"], &Method::POST));
        assert!(!allowed(&["keys", "12", "revoke"], &Method::GET));
        assert!(!allowed(&["users"], &Method::POST));
        assert!(!allowed(&["anything"], &Method::GET));
        assert!(allowed(&["keys", "12", "reset-pcs"], &Method::POST));
        assert!(allowed(&["users", "7", "ban"], &Method::POST));
        assert!(allowed(&["users", "7", "unban"], &Method::POST));
        assert!(!allowed(&["users", "7", "ban"], &Method::GET));
        assert!(!allowed(&["users", "x", "ban"], &Method::POST));
        assert!(allowed(&["alerts"], &Method::GET));
        assert!(allowed(&["sellers"], &Method::POST));
        assert!(allowed(&["sellers", "3"], &Method::POST));
        assert!(allowed(&["sellers", "3", "topup"], &Method::POST));
        assert!(!allowed(&["sellers", "x", "topup"], &Method::POST));
        assert!(!allowed(&["sellers", "3"], &Method::DELETE));
    }

    #[test]
    fn sellers_reach_only_their_own_routes() {
        assert!(seller_allowed(&["session"], &Method::POST));
        assert!(seller_allowed(&["me"], &Method::GET));
        assert!(seller_allowed(&["keys"], &Method::POST));
        assert!(seller_allowed(&["password"], &Method::POST));
        assert!(!seller_allowed(&["password"], &Method::GET));
        for (path, method) in [
            (&["keys", "1"][..], Method::GET),
            (&["keys", "1", "reset-pcs"][..], Method::POST),
            (&["keys", "1", "revoke"][..], Method::POST),
            (&["users"][..], Method::GET),
            (&["sellers"][..], Method::GET),
            (&["me"][..], Method::POST),
        ] {
            assert!(!seller_allowed(path, &method), "{path:?} {method}");
        }
    }

    fn headers(origin: &str, host: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::ORIGIN, origin.parse().unwrap());
        h.insert(header::HOST, host.parse().unwrap());
        h
    }

    #[test]
    fn writes_must_come_from_this_origin() {
        assert!(same_origin(
            &headers("http://localhost:50105", "localhost:50105"),
            false
        ));
        assert!(same_origin(
            &headers("https://admin.example.com", "admin.example.com"),
            true
        ));
        assert!(!same_origin(
            &headers("http://admin.example.com", "admin.example.com"),
            true
        ));
        assert!(!same_origin(
            &headers("https://evil.example", "admin.example.com"),
            false
        ));
        assert!(!same_origin(&headers("null", "admin.example.com"), false));
        assert!(!same_origin(&HeaderMap::new(), false));
    }

    #[test]
    fn the_token_cookie_is_read_by_name() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            "a=1; reka_admin_token=abc.def.ghi; b=2".parse().unwrap(),
        );
        assert_eq!(
            cookie_token(&h, "reka_admin_token").as_deref(),
            Some("abc.def.ghi")
        );
        assert_eq!(cookie_token(&h, "other"), None);
    }
}
