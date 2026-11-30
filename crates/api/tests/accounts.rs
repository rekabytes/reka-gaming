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
        Self::with(&[]).await
    }

    async fn with(extra: &[(&str, &str)]) -> Option<Self> {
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

    async fn drop_db(self) {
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

/// Mark a request as coming from PC `machine`, as the app does.
fn on_pc(mut request: Request<Body>, machine: &str) -> Request<Body> {
    request
        .headers_mut()
        .insert(reka_db::account::MACHINE_HEADER, machine.parse().unwrap());
    request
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
    let first = auth::open_session(
        state,
        &profile("one@example.com"),
        "Reka Gaming on Mac",
        None,
    )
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
    let second = auth::open_session(
        state,
        &profile("new@example.com"),
        "Reka Gaming on PC",
        None,
    )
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
    let first = auth::open_session(state, &profile("a@example.com"), "Mac", None)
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
    let session = auth::open_session(state, &profile("b@example.com"), "PC", None)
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
        Some(&"a".repeat(64)),
    )
    .await
    .unwrap();
    let bob = auth::open_session(
        state,
        &profile_for("bob", "bob@example.com"),
        "Bob Mac",
        None,
    )
    .await
    .unwrap();

    // Signed in but not activated yet.
    let (_, body) = call(
        state,
        on_pc(me_request(&alice.access_token), &"a".repeat(64)),
    )
    .await;
    assert!(body["activation"].is_null(), "{body}");

    // Typed in lower case with spaces, it still works.
    let typed = made[0].key.to_lowercase().replace('-', " ");
    let (status, body) = call(
        state,
        on_pc(activate(&alice.access_token, &typed), &"a".repeat(64)),
    )
    .await;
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
    let (status, body) = call(
        state,
        on_pc(me_request(&alice.access_token), &"a".repeat(64)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["activation"].is_null());
    let (_, body) = call(
        state,
        on_pc(activate(&alice.access_token, &made[0].key), &"a".repeat(64)),
    )
    .await;
    assert_eq!(body["code"], "key_inactive");

    db.drop_db().await;
}

#[tokio::test]
async fn wrong_keys_are_limited_and_expired_keys_stop_working() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let session = auth::open_session(state, &profile("c@example.com"), "PC", None)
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
async fn a_key_works_on_one_pc_and_a_second_pc_is_flagged() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let pc_a = "a".repeat(64);
    let pc_b = "b".repeat(64);
    let key = reka_api::keys::create(&state.pool, 1, "Solo", None, 1)
        .await
        .unwrap();

    // PC A signs in and redeems the key: it is bound to PC A.
    let a = auth::open_session(state, &profile("d@example.com"), "PC A", Some(&pc_a))
        .await
        .unwrap();
    let (status, body) = call(state, on_pc(activate(&a.access_token, &key[0].key), &pc_a)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["device_blocked"], false);

    // The same account on PC B: signed in, activation known, but blocked.
    let b = auth::open_session(state, &profile("d@example.com"), "PC B", Some(&pc_b))
        .await
        .unwrap();
    let (status, body) = call(state, on_pc(me_request(&b.access_token), &pc_b)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["device_blocked"], true);
    // PC A still works and was not signed out.
    let (_, body) = call(state, on_pc(me_request(&a.access_token), &pc_a)).await;
    assert_eq!(body["device_blocked"], false);

    // One alert, even after several checks the same day.
    call(state, on_pc(me_request(&b.access_token), &pc_b)).await;
    let alerts: Vec<(String, String)> =
        sqlx::query_as("SELECT kind, device_name FROM device_alerts")
            .fetch_all(&state.pool)
            .await
            .unwrap();
    assert_eq!(alerts, [("second_pc".to_string(), "PC B".to_string())]);

    // After the admin resets the key's PCs, the next PC to check in is bound.
    let mut conn = state.pool.acquire().await.unwrap();
    reka_api::devices::reset(&mut conn, key[0].id)
        .await
        .unwrap();
    drop(conn);
    let (_, body) = call(state, on_pc(me_request(&b.access_token), &pc_b)).await;
    assert_eq!(body["device_blocked"], false);
    let (_, body) = call(state, on_pc(me_request(&a.access_token), &pc_a)).await;
    assert_eq!(body["device_blocked"], true);
    db.drop_db().await;
}

#[tokio::test]
async fn a_copied_sign_in_ends_the_session_and_is_flagged() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let pc_a = "a".repeat(64);
    let session = auth::open_session(state, &profile("e@example.com"), "PC A", Some(&pc_a))
        .await
        .unwrap();
    // The tokens sent from another PC, or with no PC at all.
    let (status, body) = call(
        state,
        on_pc(me_request(&session.access_token), &"c".repeat(64)),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "sign_in_required");
    // The session is gone, even for PC A.
    let (status, _) = call(state, on_pc(me_request(&session.access_token), &pc_a)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let kind: String = sqlx::query_scalar("SELECT kind FROM device_alerts")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(kind, "copied_session");
    db.drop_db().await;
}

#[tokio::test]
async fn a_banned_account_is_locked_out_until_unbanned() {
    let Some(db) = TestDb::with(&ADMIN_ENV).await else {
        return;
    };
    let state = &db.state;
    let pc = "a".repeat(64);
    let session = auth::open_session(state, &profile("f@example.com"), "PC", Some(&pc))
        .await
        .unwrap();
    let (_, body) = call(
        state,
        admin_login("root", "correct horse", "fixture-url-key-0123"),
    )
    .await;
    let token = body["token"].as_str().unwrap().to_owned();
    let (_, body) = call(state, admin("GET", "/admin/v1/users", &token, None)).await;
    let id = body["users"][0]["id"].as_i64().unwrap();

    let (status, _) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/users/{id}/ban"),
            &token,
            Some(json!({"reason": " "})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/users/{id}/ban"),
            &token,
            Some(json!({"reason": "Key shared"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Every request is refused with the reason, and a new sign-in too.
    let (status, body) = call(state, on_pc(me_request(&session.access_token), &pc)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "account_banned");
    assert!(body["message"].as_str().unwrap().contains("Key shared"));
    let refused = auth::open_session(state, &profile("f@example.com"), "PC", Some(&pc)).await;
    assert_eq!(refused.unwrap_err().failure.code, "account_banned");
    let (_, body) = call(state, admin("GET", "/admin/v1/users", &token, None)).await;
    assert_eq!(body["users"][0]["ban_reason"], "Key shared");

    // Unban restores the account.
    let (status, _) = call(
        state,
        admin("POST", &format!("/admin/v1/users/{id}/unban"), &token, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(state, on_pc(me_request(&session.access_token), &pc)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = call(state, admin("GET", "/admin/v1/audit", &token, None)).await;
    let actions: Vec<&str> = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions[..2], ["user_unbanned", "user_banned"]);
    db.drop_db().await;
}

const ADMIN_ENV: [(&str, &str); 4] = [
    ("ADMIN_USERNAME", "root"),
    ("ADMIN_PASSWORD", "correct horse"),
    (
        "ADMIN_TOKEN_SECRET",
        "fixture-token-secret-0123456789abcdef",
    ),
    ("ADMIN_URL_KEY", "fixture-url-key-0123"),
];

fn admin_login(username: &str, password: &str, url_key: &str) -> Request<Body> {
    post(
        "/admin/v1/session",
        json!({ "username": username, "password": password, "url_key": url_key }),
    )
}

fn admin(method: &str, path: &str, token: &str, body: Option<Value>) -> Request<Body> {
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

#[tokio::test]
async fn the_admin_api_is_hidden_until_configured() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (status, _) = call(&db.state, admin_login("root", "x", "y")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&db.state, admin("GET", "/admin/v1/keys", "x", None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    db.drop_db().await;
}

#[tokio::test]
async fn an_admin_signs_in_manages_keys_and_signs_out() {
    let Some(db) = TestDb::with(&ADMIN_ENV).await else {
        return;
    };
    let state = &db.state;

    // A wrong URL key, user or password gets nothing.
    for (user, pass, key) in [
        ("root", "correct horse", "wrong-key"),
        ("root", "wrong", "fixture-url-key-0123"),
        ("other", "correct horse", "fixture-url-key-0123"),
    ] {
        let (status, _) = call(state, admin_login(user, pass, key)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{user}/{pass}/{key}");
    }
    let (status, body) = call(
        state,
        admin_login("root", "correct horse", "fixture-url-key-0123"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = body["token"].as_str().unwrap().to_owned();

    // Without the token nothing else answers.
    let (status, _) = call(
        state,
        Request::get("/admin/v1/keys").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Create keys, and a user redeems one.
    let (status, body) = call(
        state,
        admin(
            "POST",
            "/admin/v1/keys",
            &token,
            Some(json!({"label": "Discord", "count": 2, "days": 30})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let made = body["keys"].as_array().unwrap().clone();
    assert_eq!(made.len(), 2);
    let first_id = made[0]["id"].as_i64().unwrap();
    let user = auth::open_session(
        state,
        &profile("gamer@example.com"),
        "Gamer PC",
        Some(&"9".repeat(64)),
    )
    .await
    .unwrap();
    let (status, _) = call(
        state,
        on_pc(
            activate(&user.access_token, made[0]["key"].as_str().unwrap()),
            &"9".repeat(64),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // The admin sees who used it.
    let (_, body) = call(state, admin("GET", "/admin/v1/keys?q=gamer", &token, None)).await;
    let keys = body["keys"].as_array().unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0]["email"], "gamer@example.com");
    assert_eq!(keys[0]["status"], "active");
    let (_, body) = call(
        state,
        admin("GET", &format!("/admin/v1/keys/{first_id}"), &token, None),
    )
    .await;
    assert_eq!(body["devices"][0]["name"], "Gamer PC");
    let (_, body) = call(state, admin("GET", "/admin/v1/users", &token, None)).await;
    assert_eq!(body["users"][0]["email"], "gamer@example.com");
    assert_eq!(body["users"][0]["activation"]["label"], "Discord");
    let (_, body) = call(state, admin("GET", "/admin/v1/overview", &token, None)).await;
    assert_eq!(body["keys"]["active"], 1);
    assert_eq!(body["keys"]["unused"], 1);

    // Bad input is refused with a reason.
    let (status, body) = call(
        state,
        admin(
            "POST",
            "/admin/v1/keys",
            &token,
            Some(json!({"label": " "})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!body["action"].as_str().unwrap().is_empty());

    // Revoke, and the audit log has every step.
    let (status, _) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/keys/{first_id}/revoke"),
            &token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = call(state, admin("GET", "/admin/v1/audit", &token, None)).await;
    let actions: Vec<&str> = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["key_revoked", "keys_created", "admin_login"]);

    // Signing out revokes the token even though its signature is still valid.
    let (status, _) = call(state, admin("DELETE", "/admin/v1/session", &token, None)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(state, admin("GET", "/admin/v1/session", &token, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    db.drop_db().await;
}

#[tokio::test]
async fn admin_logins_are_limited_to_five_a_minute() {
    let Some(db) = TestDb::with(&ADMIN_ENV).await else {
        return;
    };
    for _ in 0..5 {
        let (status, _) = call(
            &db.state,
            admin_login("root", "wrong", "fixture-url-key-0123"),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let response = router(db.state.clone())
        .oneshot(admin_login("root", "correct horse", "fixture-url-key-0123"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[header::RETRY_AFTER], "60");
    db.drop_db().await;
}

#[tokio::test]
async fn with_an_admin_port_the_public_api_has_no_admin_routes() {
    let mut env = ADMIN_ENV.to_vec();
    env.push(("ADMIN_BIND_ADDR", "127.0.0.1:50110"));
    let Some(db) = TestDb::with(&env).await else {
        return;
    };
    let login = || admin_login("root", "correct horse", "fixture-url-key-0123");
    // The public listener does not know the admin routes at all.
    let public = router(db.state.clone()).oneshot(login()).await.unwrap();
    assert_eq!(public.status(), StatusCode::NOT_FOUND);
    let public = router(db.state.clone())
        .oneshot(admin("GET", "/admin/v1/keys", "x", None))
        .await
        .unwrap();
    assert_eq!(public.status(), StatusCode::NOT_FOUND);
    // The internal listener serves them, and nothing else.
    let internal = reka_api::admin_router(db.state.clone())
        .oneshot(login())
        .await
        .unwrap();
    assert_eq!(internal.status(), StatusCode::OK);
    let internal = reka_api::admin_router(db.state.clone())
        .oneshot(Request::get("/v1/auth").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(internal.status(), StatusCode::NOT_FOUND);
    db.drop_db().await;
}

fn seller_login(username: &str, password: &str) -> Request<Body> {
    post(
        "/seller/v1/session",
        json!({ "username": username, "password": password }),
    )
}

#[tokio::test]
async fn sellers_make_keys_only_within_their_balance_and_cap() {
    let Some(db) = TestDb::with(&ADMIN_ENV).await else {
        return;
    };
    let state = &db.state;
    let (_, body) = call(
        state,
        admin_login("root", "correct horse", "fixture-url-key-0123"),
    )
    .await;
    let root = body["token"].as_str().unwrap().to_owned();

    // The admin adds a paid reseller and the free seller.
    let new_seller = |username: &str, price: i64, cap: Value| {
        json!({ "username": username, "name": username, "password": "seller password 1",
                "price_sen": price, "monthly_cap": cap })
    };
    let (status, body) = call(
        state,
        admin(
            "POST",
            "/admin/v1/sellers",
            &root,
            Some(new_seller("ali_store", 2000, Value::Null)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let paid_id = body["id"].as_i64().unwrap();
    let (status, _) = call(
        state,
        admin(
            "POST",
            "/admin/v1/sellers",
            &root,
            Some(new_seller("free_one", 0, json!(2))),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        state,
        admin(
            "POST",
            "/admin/v1/sellers",
            &root,
            Some(new_seller("Ali_Store", 2000, Value::Null)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "username_taken");
    let mut weak = new_seller("weak", 2000, Value::Null);
    weak["password"] = json!("short");
    let (status, body) = call(state, admin("POST", "/admin/v1/sellers", &root, Some(weak))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_password");

    // Sign-in.
    let (status, _) = call(state, seller_login("ali_store", "wrong password")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(state, seller_login("nobody", "seller password 1")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(state, seller_login("ALI_STORE", "seller password 1")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["must_change_password"], true);
    let paid = body["token"].as_str().unwrap().to_owned();
    let (_, body) = call(state, seller_login("free_one", "seller password 1")).await;
    let free = body["token"].as_str().unwrap().to_owned();

    // The admin's password works once: no keys until the seller picks their own.
    let (status, me) = call(state, admin("GET", "/seller/v1/me", &paid, None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["must_change_password"], true);
    for (method, body) in [("GET", None), ("POST", Some(json!({ "label": "buyer#1" })))] {
        let (status, body) = call(state, admin(method, "/seller/v1/keys", &paid, body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
        assert_eq!(body["code"], "password_change_required");
    }
    let change = |token: &str, current: &str, new: &str| {
        admin(
            "POST",
            "/seller/v1/password",
            token,
            Some(json!({ "current": current, "new": new })),
        )
    };
    let (status, body) = call(state, change(&paid, "wrong password", "ali own password")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "wrong_password");
    let (status, body) = call(
        state,
        change(&paid, "seller password 1", "seller password 1"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "same_password");
    let (status, body) = call(state, change(&paid, "seller password 1", "short")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_password");

    // A second session from before the change is ended; this one stays.
    let (_, body) = call(state, seller_login("ali_store", "seller password 1")).await;
    let other = body["token"].as_str().unwrap().to_owned();
    let (status, body) = call(
        state,
        change(&paid, "seller password 1", "ali own password"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = call(state, admin("GET", "/seller/v1/me", &other, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, me) = call(state, admin("GET", "/seller/v1/me", &paid, None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["must_change_password"], false);
    let (status, _) = call(state, seller_login("ali_store", "seller password 1")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(state, seller_login("ali_store", "ali own password")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["must_change_password"], false);
    let (status, _) = call(
        state,
        change(&free, "seller password 1", "free own password"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Sign-ins are limited to five a minute per username; start afresh.
    state.seller_login_gate.lock().unwrap().clear();

    // A seller token is not an admin token, and the other way round.
    for path in ["/admin/v1/keys", "/admin/v1/sellers", "/admin/v1/users"] {
        let (status, _) = call(state, admin("GET", path, &paid, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let (status, _) = call(state, admin("GET", "/seller/v1/me", &root, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        state,
        admin("POST", "/admin/v1/keys/1/reset-pcs", &paid, None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let make = |token: &str, count: i64| {
        admin(
            "POST",
            "/seller/v1/keys",
            token,
            Some(json!({ "label": "buyer#1", "count": count })),
        )
    };

    // No balance yet: nothing to make.
    let (status, body) = call(state, make(&paid, 1)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "seller_limit_reached");

    // The admin records RM 60 for 3 keys.
    let (status, body) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/sellers/{paid_id}/topup"),
            &root,
            Some(json!({ "keys": 3, "paid_sen": 6000, "note": "DuitNow 29 Nov" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["balance"], 3);

    let (status, body) = call(state, make(&paid, 2)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["keys"].as_array().unwrap().len(), 2);
    let (_, me) = call(state, admin("GET", "/seller/v1/me", &paid, None)).await;
    assert_eq!(me["balance"], 1);
    assert_eq!(me["remaining"], 1);
    assert_eq!(me["price_sen"], 2000);
    let (status, _) = call(state, make(&paid, 2)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Two clicks at once with one key left: exactly one key is made.
    let (a, b) = tokio::join!(call(state, make(&paid, 1)), call(state, make(&paid, 1)));
    let made = [a.0, b.0].iter().filter(|s| **s == StatusCode::OK).count();
    assert_eq!(made, 1, "{:?} {:?}", a.1, b.1);
    let (_, me) = call(state, admin("GET", "/seller/v1/me", &paid, None)).await;
    assert_eq!(me["balance"], 0);

    // The free seller spends nothing, but stops at the monthly cap.
    let (status, _) = call(state, make(&free, 2)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(state, make(&free, 1)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["message"].as_str().unwrap().contains("this month"),
        "{body}"
    );
    let (_, me) = call(state, admin("GET", "/seller/v1/me", &free, None)).await;
    assert_eq!(me["free"], true);
    assert_eq!(me["made_this_month"], 2);
    assert_eq!(me["remaining"], 0);

    // Each seller sees only their own keys; the admin sees who made each.
    let (_, mine) = call(state, admin("GET", "/seller/v1/keys", &paid, None)).await;
    assert_eq!(mine["keys"].as_array().unwrap().len(), 3);
    assert!(mine["keys"][0].get("email").is_none());
    let (_, all) = call(
        state,
        admin("GET", "/admin/v1/keys?q=free_one", &root, None),
    )
    .await;
    assert_eq!(all["keys"].as_array().unwrap().len(), 2);
    assert_eq!(all["keys"][0]["seller"], "free_one");
    let (_, sellers) = call(state, admin("GET", "/admin/v1/sellers", &root, None)).await;
    let ali = sellers["sellers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["username"] == "ali_store")
        .unwrap()
        .clone();
    assert_eq!(ali["made_total"], 3);
    assert_eq!(ali["must_change_password"], false);
    assert_eq!(ali["paid_sen"], 6000);

    state.seller_login_gate.lock().unwrap().clear();

    // Turning a seller off ends their session and blocks sign-in.
    let (status, _) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/sellers/{paid_id}/disable"),
            &root,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(state, admin("GET", "/seller/v1/me", &paid, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(state, seller_login("ali_store", "ali own password")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "seller_disabled");

    // A new password signs the seller out.
    let (status, _) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/sellers/{paid_id}/enable"),
            &root,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = call(state, seller_login("ali_store", "ali own password")).await;
    let paid = body["token"].as_str().unwrap().to_owned();
    let (status, _) = call(
        state,
        admin(
            "POST",
            &format!("/admin/v1/sellers/{paid_id}"),
            &root,
            Some(
                json!({ "name": "Ali", "price_sen": 2000, "monthly_cap": null,
                         "password": "a brand new password" }),
            ),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(state, admin("GET", "/seller/v1/me", &paid, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // A reset by the admin means choosing a new password again.
    let (status, body) = call(state, seller_login("ali_store", "a brand new password")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["must_change_password"], true);
    let paid = body["token"].as_str().unwrap().to_owned();
    let (status, _) = call(state, admin("GET", "/seller/v1/keys", &paid, None)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (_, audit) = call(state, admin("GET", "/admin/v1/audit", &root, None)).await;
    let actions: Vec<&str> = audit["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    for action in [
        "seller_created",
        "seller_topped_up",
        "seller_keys_created",
        "seller_disabled",
        "seller_updated_with_password",
        "seller_password_changed",
    ] {
        assert!(
            actions.contains(&action),
            "{action} missing from {actions:?}"
        );
    }
    db.drop_db().await;
}

#[tokio::test]
async fn with_an_admin_port_the_public_api_has_no_seller_routes() {
    let mut env = ADMIN_ENV.to_vec();
    env.push(("ADMIN_BIND_ADDR", "127.0.0.1:50110"));
    let Some(db) = TestDb::with(&env).await else {
        return;
    };
    let (status, _) = call(&db.state, seller_login("ali_store", "seller password 1")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    db.drop_db().await;
}
