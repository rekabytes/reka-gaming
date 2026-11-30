//! Shared scaffolding for the API integration tests. Every test file starts
//! with `mod support;` and pulls these in with `use support::…`.
//!
//! Device sessions run against a real Postgres. Set REKA_TEST_DATABASE_URL to
//! a server where this user may create databases, for example
//! `postgres://localhost/postgres`. Without it every test skips.
//!
//! The issuer half (code redemption and ID token checks) is not covered here;
//! the session starts from a profile as `exchange` would produce it.
//!
//! Cargo compiles this module into every test binary, so each binary holds
//! helpers its own tests never call. Without the allow, clippy's
//! `-D warnings` in CI would fail on that dead code.
#![allow(dead_code)]

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use reka_api::auth::Profile;
use reka_api::config::Config;
use reka_api::{router, AppState, MIGRATOR};
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;

pub struct TestDb {
    admin: String,
    name: String,
    pub state: AppState,
}

impl TestDb {
    pub async fn new() -> Option<Self> {
        Self::with(&[]).await
    }

    pub async fn with(extra: &[(&str, &str)]) -> Option<Self> {
        let admin = std::env::var("REKA_TEST_DATABASE_URL").ok()?;
        let name = format!("reka_test_{}", uuid::Uuid::new_v4().simple());
        let mut conn = PgConnection::connect(&admin).await.expect("connect admin");
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&mut conn)
            .await
            .expect("create database");
        let url = url_with_db(&admin, &name);
        let pool = PgPoolOptions::new()
            .connect(&url)
            .await
            .expect("connect test db");
        MIGRATOR.run(&pool).await.expect("migrate");
        let extra: Vec<(String, String)> = extra
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let config = Config::from_lookup(|key| match key {
            "DATABASE_URL" => Some(url.clone()),
            _ => extra.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()),
        })
        .unwrap();
        Some(Self {
            admin,
            name,
            state: AppState::new(pool, config),
        })
    }

    pub async fn drop_db(self) {
        self.state.pool.close().await;
        let mut conn = PgConnection::connect(&self.admin).await.unwrap();
        // FORCE ends any connection a test left open, so cleanup cannot race it.
        sqlx::query(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        ))
        .execute(&mut conn)
        .await
        .unwrap();
    }
}

/// Swap the database name in a postgres URL, keeping any query string.
pub fn url_with_db(admin: &str, name: &str) -> String {
    let (base, query) = match admin.split_once('?') {
        Some((b, q)) => (b, format!("?{q}")),
        None => (admin, String::new()),
    };
    let root = match base.rfind('/') {
        Some(i) if i > "postgres://".len() => &base[..i],
        _ => base,
    };
    format!("{root}/{name}{query}")
}

pub fn profile(email: &str) -> Profile {
    Profile {
        issuer: "https://auth.reka-bytes.my/api/auth".into(),
        subject: "user-123".into(),
        name: Some("Player One".into()),
        email: Some(email.into()),
        email_verified: true,
        picture: None,
    }
}

pub fn profile_for(subject: &str, email: &str) -> Profile {
    Profile {
        subject: subject.into(),
        ..profile(email)
    }
}

pub async fn call(state: &AppState, request: Request<Body>) -> (StatusCode, Value) {
    let response = router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

pub fn me_request(access: &str) -> Request<Body> {
    Request::get("/v1/me")
        .header(header::AUTHORIZATION, format!("Bearer {access}"))
        .body(Body::empty())
        .unwrap()
}

/// Mark a request as coming from PC `machine`, as the app does.
pub fn on_pc(mut request: Request<Body>, machine: &str) -> Request<Body> {
    request
        .headers_mut()
        .insert(reka_db::account::MACHINE_HEADER, machine.parse().unwrap());
    request
}

pub fn post(path: &str, body: Value) -> Request<Body> {
    Request::post(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub fn activate(access: &str, key: &str) -> Request<Body> {
    Request::post("/v1/activate")
        .header(header::AUTHORIZATION, format!("Bearer {access}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::json!({ "key": key }).to_string()))
        .unwrap()
}

/// The admin credentials every admin-side test configures. A server without
/// them hides the admin routes entirely.
pub const ADMIN_ENV: [(&str, &str); 4] = [
    ("ADMIN_USERNAME", "root"),
    ("ADMIN_PASSWORD", "correct horse"),
    (
        "ADMIN_TOKEN_SECRET",
        "fixture-token-secret-0123456789abcdef",
    ),
    ("ADMIN_URL_KEY", "fixture-url-key-0123"),
];

pub fn admin_login(username: &str, password: &str, url_key: &str) -> Request<Body> {
    post(
        "/admin/v1/session",
        serde_json::json!({ "username": username, "password": password, "url_key": url_key }),
    )
}

pub fn admin(method: &str, path: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}
