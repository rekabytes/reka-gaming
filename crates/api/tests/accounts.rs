//! Device sessions against a real Postgres. Set REKA_TEST_DATABASE_URL to a
//! server where this user may create databases, for example
//! `postgres://localhost/postgres`. Without it the test is skipped.
//!
//! The issuer half (code redemption and ID token checks) is not covered here;
//! the session starts from a profile as `exchange` would produce it.

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use reka_api::auth::{self, Profile};
use reka_api::config::Config;
use reka_api::{router, AppState, MIGRATOR};
use reka_db::account::{AuthConfig, Me, Session};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;

struct TestDb {
    admin: String,
    name: String,
    state: AppState,
}

impl TestDb {
    async fn new() -> Option<Self> {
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
        let config = Config::from_lookup(|key| match key {
            "DATABASE_URL" => Some(url.clone()),
            _ => None,
        })
        .unwrap();
        Some(Self {
            admin,
            name,
            state: AppState::new(pool, config),
        })
    }

    async fn drop_db(self) {
        self.state.pool.close().await;
        let mut conn = PgConnection::connect(&self.admin).await.unwrap();
        sqlx::query(&format!("DROP DATABASE IF EXISTS {}", self.name))
            .execute(&mut conn)
            .await
            .unwrap();
    }
}

/// Swap the database name in a postgres URL, keeping any query string.
fn url_with_db(admin: &str, name: &str) -> String {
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

fn profile(email: &str) -> Profile {
    Profile {
        issuer: "https://auth.reka-bytes.my/api/auth".into(),
        subject: "user-123".into(),
        name: Some("Player One".into()),
        email: Some(email.into()),
        email_verified: true,
        picture: None,
    }
}

async fn call(state: &AppState, request: Request<Body>) -> (StatusCode, Value) {
    let response = router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn me_request(access: &str) -> Request<Body> {
    Request::get("/v1/me")
        .header(header::AUTHORIZATION, format!("Bearer {access}"))
        .body(Body::empty())
        .unwrap()
}

fn post(path: &str, body: Value) -> Request<Body> {
    Request::post(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn sign_in_saves_the_user_and_me_returns_them() {
    let Some(db) = TestDb::new().await else {
        eprintln!("REKA_TEST_DATABASE_URL is not set; skipping");
        return;
    };
    let state = &db.state;

    // Sign-in is off without an issuer, and says so.
    let (status, body) = call(state, Request::get("/v1/auth").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let config: AuthConfig = serde_json::from_value(body).unwrap();
    assert!(!config.enabled);

    // First sign-in stores the user.
    let first = auth::open_session(state, &profile("one@example.com"), "Reka Gaming on Mac")
        .await
        .unwrap();
    let (status, body) = call(state, me_request(&first.access_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let me: Me = serde_json::from_value(body).unwrap();
    assert_eq!(me.email.as_deref(), Some("one@example.com"));
    assert_eq!(me.name.as_deref(), Some("Player One"));
    assert!(me.email_verified);
    assert_eq!(me.device_name, "Reka Gaming on Mac");

    // A second sign-in by the same subject updates the email, same user.
    let second = auth::open_session(state, &profile("new@example.com"), "Reka Gaming on PC")
        .await
        .unwrap();
    let (_, body) = call(state, me_request(&second.access_token)).await;
    let again: Me = serde_json::from_value(body).unwrap();
    assert_eq!(again.id, me.id);
    assert_eq!(again.email.as_deref(), Some("new@example.com"));
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(users, 1);

    // No token, a junk token and an unknown token all need sign-in.
    let (status, body) = call(state, Request::get("/v1/me").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "sign_in_required");
    assert!(body["action"].as_str().is_some_and(|a| !a.is_empty()));
    let (status, _) = call(state, me_request("nope")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    db.drop_db().await;
}

#[tokio::test]
async fn refresh_rotates_and_a_stale_replay_revokes_the_device() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let first = auth::open_session(state, &profile("a@example.com"), "Mac")
        .await
        .unwrap();

    // An expired access token on a live session asks for a refresh.
    sqlx::query("UPDATE device_sessions SET access_expires_at = 0")
        .execute(&state.pool)
        .await
        .unwrap();
    let (status, body) = call(state, me_request(&first.access_token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "session_expired");

    let (status, body) = call(
        state,
        post(
            "/v1/auth/refresh",
            json!({"refresh_token": first.refresh_token}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second: Session = serde_json::from_value(body).unwrap();
    assert_ne!(second.refresh_token, first.refresh_token);
    assert!(second.expires_in > 0);
    assert_eq!(
        call(state, me_request(&second.access_token)).await.0,
        StatusCode::OK
    );

    // Replaying the old token inside the grace window rotates again.
    let (status, body) = call(
        state,
        post(
            "/v1/auth/refresh",
            json!({"refresh_token": first.refresh_token}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let third: Session = serde_json::from_value(body).unwrap();
    assert_eq!(
        call(state, me_request(&second.access_token)).await.0,
        StatusCode::UNAUTHORIZED
    );

    // After the grace window the same replay ends the device.
    sqlx::query("UPDATE used_refresh_tokens SET used_at = 0")
        .execute(&state.pool)
        .await
        .unwrap();
    let (status, _) = call(
        state,
        post(
            "/v1/auth/refresh",
            json!({"refresh_token": first.refresh_token}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        call(state, me_request(&third.access_token)).await.0,
        StatusCode::UNAUTHORIZED
    );

    db.drop_db().await;
}

#[tokio::test]
async fn sign_out_ends_the_session() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let session = auth::open_session(state, &profile("b@example.com"), "PC")
        .await
        .unwrap();
    let (status, _) = call(
        state,
        post(
            "/v1/auth/sign-out",
            json!({"refresh_token": session.refresh_token}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(state, me_request(&session.access_token)).await.0,
        StatusCode::UNAUTHORIZED
    );
    // The user row stays; only the device session is gone.
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(users, 1);
    db.drop_db().await;
}

#[test]
fn test_urls_swap_only_the_database_name() {
    assert_eq!(
        url_with_db("postgres://localhost/postgres", "x"),
        "postgres://localhost/x"
    );
    assert_eq!(
        url_with_db("postgres://u:p@h:5432/postgres?sslmode=disable", "x"),
        "postgres://u:p@h:5432/x?sslmode=disable"
    );
}

fn profile_for(subject: &str, email: &str) -> Profile {
    Profile {
        subject: subject.into(),
        ..profile(email)
    }
}

fn activate(access: &str, key: &str) -> Request<Body> {
    Request::post("/v1/activate")
        .header(header::AUTHORIZATION, format!("Bearer {access}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "key": key }).to_string()))
        .unwrap()
}

#[tokio::test]
async fn a_key_activates_one_account_and_the_admin_sees_who() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let made = reka_api::keys::create(&state.pool, 2, "Discord giveaway", Some(30), 3)
        .await
        .unwrap();
    let alice = auth::open_session(
        state,
        &profile_for("alice", "alice@example.com"),
        "Alice PC",
    )
    .await
    .unwrap();
    let bob = auth::open_session(state, &profile_for("bob", "bob@example.com"), "Bob Mac")
        .await
        .unwrap();

    // Signed in but not activated yet.
    let (_, body) = call(state, me_request(&alice.access_token)).await;
    assert!(body["activation"].is_null(), "{body}");

    // Typed in lower case with spaces, it still works.
    let typed = made[0].key.to_lowercase().replace('-', " ");
    let (status, body) = call(state, activate(&alice.access_token, &typed)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let me: Me = serde_json::from_value(body).unwrap();
    let activation = me.activation.unwrap();
    assert_eq!(activation.label, "Discord giveaway");
    let days = (activation.expires_at.unwrap() - activation.activated_at) / 86400;
    assert_eq!(days, 30);

    // Bob cannot take Alice's key.
    let (status, body) = call(state, activate(&bob.access_token, &made[0].key)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "key_in_use");

    // Without a sign-in nothing is redeemed.
    let (status, _) = call(state, activate("x", &made[1].key)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The admin's list names the account and its PCs.
    let listing = reka_api::cli::keys(&state.pool, &["list".into()])
        .await
        .unwrap();
    assert!(
        listing.contains("Player One <alice@example.com>"),
        "{listing}"
    );
    assert!(listing.contains("unused"), "{listing}");
    assert!(listing.contains("2 keys, 1 redeemed."), "{listing}");
    let shown = reka_api::cli::keys(&state.pool, &["show".into(), made[0].id.to_string()])
        .await
        .unwrap();
    assert!(shown.contains("Alice PC"), "{shown}");
    let active = reka_api::cli::keys(&state.pool, &["list".into(), "active".into()])
        .await
        .unwrap();
    assert!(!active.contains("unused"), "{active}");

    // Revoking the key takes the activation away; the sign-in stays.
    let revoked = reka_api::cli::keys(&state.pool, &["revoke".into(), made[0].id.to_string()])
        .await
        .unwrap();
    assert!(revoked.contains("Revoked key"));
    let (status, body) = call(state, me_request(&alice.access_token)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["activation"].is_null());
    let (_, body) = call(state, activate(&alice.access_token, &made[0].key)).await;
    assert_eq!(body["code"], "key_inactive");

    db.drop_db().await;
}

#[tokio::test]
async fn wrong_keys_are_limited_and_expired_keys_stop_working() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let session = auth::open_session(state, &profile("c@example.com"), "PC")
        .await
        .unwrap();
    for _ in 0..5 {
        let (status, body) = call(
            state,
            activate(&session.access_token, "REKA-0000-0000-0000-0000"),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "key_not_found");
    }
    let good = reka_api::keys::create(&state.pool, 1, "Late", Some(1), 3)
        .await
        .unwrap();
    let (status, body) = call(state, activate(&session.access_token, &good[0].key)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "too_many_attempts");

    // After the window the good key works.
    sqlx::query("UPDATE activation_attempts SET attempted_at = 0")
        .execute(&state.pool)
        .await
        .unwrap();
    let (status, _) = call(state, activate(&session.access_token, &good[0].key)).await;
    assert_eq!(status, StatusCode::OK);

    // Once the day is over, the account is no longer activated.
    sqlx::query("UPDATE activation_keys SET expires_at = 1")
        .execute(&state.pool)
        .await
        .unwrap();
    let (_, body) = call(state, me_request(&session.access_token)).await;
    assert!(body["activation"].is_null());
    let listing = reka_api::cli::keys(&state.pool, &["list".into()])
        .await
        .unwrap();
    assert!(listing.contains("expired"), "{listing}");

    db.drop_db().await;
}

#[tokio::test]
async fn a_sign_in_past_the_device_limit_ends_the_idlest_pc() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let key = reka_api::keys::create(&state.pool, 1, "Solo", None, 1)
        .await
        .unwrap();
    let first = auth::open_session(state, &profile("d@example.com"), "Old PC")
        .await
        .unwrap();
    let (status, _) = call(state, activate(&first.access_token, &key[0].key)).await;
    assert_eq!(status, StatusCode::OK);
    let second = auth::open_session(state, &profile("d@example.com"), "New PC")
        .await
        .unwrap();
    assert_eq!(
        call(state, me_request(&first.access_token)).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = call(state, me_request(&second.access_token)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body["activation"].is_null());
    db.drop_db().await;
}
