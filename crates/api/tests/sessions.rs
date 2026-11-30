//! Device sessions: sign-in writes the user, refresh rotates tokens, and a
//! stale replay ends the device. Helpers in `support`.

mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use reka_api::sessions;
use reka_db::account::{AuthConfig, Me, Session};
use serde_json::json;
use support::{call, me_request, post, profile, url_with_db, TestDb};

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
    let first = sessions::open_session(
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
    let second = sessions::open_session(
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
    let first = sessions::open_session(state, &profile("a@example.com"), "Mac", None)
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
    let session = sessions::open_session(state, &profile("b@example.com"), "PC", None)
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
