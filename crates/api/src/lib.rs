//! The Reka Gaming API server. Reka Bytes sign-in, user accounts and
//! activation keys, stored in Postgres. The desktop app talks to it over HTTPS; it never holds
//! database credentials.
//!
//! Every route is under `/v1` except `/health`.

pub mod admin;
pub mod cli;
pub mod config;
pub mod devices;
pub mod error;
pub mod keys;
pub mod oidc;
pub mod sellers;
pub mod sessions;

use axum::http::{header, HeaderValue};
use axum::routing::{get, post};
use axum::Router;
use config::Config;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;
use tower_http::set_header::SetResponseHeaderLayer;

/// The schema, from `crates/db/migrations`.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../db/migrations");

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    /// Caps sign-ins redeeming a code with the issuer at once.
    pub sign_in_slots: Arc<Semaphore>,
    /// Admin logins this minute: (minute, count). At most 5 a minute.
    pub login_gate: Arc<Mutex<(i64, u32)>>,
    /// Seller logins this minute, per username: (minute, count).
    pub seller_login_gate: Arc<Mutex<HashMap<String, (i64, u32)>>>,
}

impl AppState {
    pub fn new(pool: PgPool, config: Config) -> Self {
        Self {
            pool,
            config: Arc::new(config),
            sign_in_slots: Arc::new(Semaphore::new(16)),
            login_gate: Arc::new(Mutex::new((0, 0))),
            seller_login_gate: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

/// The public API. It includes `/admin/v1` only when no ADMIN_BIND_ADDR is
/// set (local development); otherwise the admin API is on `admin_router`.
pub fn router(state: AppState) -> Router {
    let v1 = Router::new()
        .route("/auth", get(sessions::configuration))
        .route("/auth/session", post(sessions::exchange))
        .route("/auth/refresh", post(sessions::refresh))
        .route("/auth/sign-out", post(sessions::sign_out))
        .route("/me", get(sessions::me))
        .route("/activate", post(keys::activate))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    let public = Router::new()
        .route("/health", get(|| async { "ok" }))
        .nest("/v1", v1);
    let public = if state.config.admin_bind_addr.is_none() {
        public.merge(admin_routes(state.clone()))
    } else {
        public
    };
    public.with_state(state)
}

/// The admin API and the seller API, for the internal ADMIN_BIND_ADDR
/// listener.
pub fn admin_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .merge(admin_routes(state.clone()))
        .with_state(state)
}

fn admin_routes(state: AppState) -> Router<AppState> {
    admin::routes(state.clone())
        .merge(sellers::seller_routes(state))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}
