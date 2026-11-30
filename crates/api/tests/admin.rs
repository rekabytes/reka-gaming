//! The admin API: hidden until configured, then sign-in, keys, users, audit,
//! rate limits, and the split between public and internal listeners.
//! Helpers in `support`.

mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use reka_api::sessions;
use serde_json::json;
use support::{activate, admin, admin_login, call, on_pc, profile, TestDb, ADMIN_ENV};
use tower::ServiceExt;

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
    let user = sessions::open_session(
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
    let response = reka_api::router(db.state.clone())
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
    let public = reka_api::router(db.state.clone())
        .oneshot(login())
        .await
        .unwrap();
    assert_eq!(public.status(), StatusCode::NOT_FOUND);
    let public = reka_api::router(db.state.clone())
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
