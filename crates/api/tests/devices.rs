//! The PC lock: one key binds to one machine, a copied session dies, and a
//! ban locks the account out until an admin lifts it. Helpers in `support`.

mod support;

use axum::http::StatusCode;
use reka_api::sessions;
use serde_json::json;
use support::{activate, admin, admin_login, call, me_request, on_pc, profile, TestDb, ADMIN_ENV};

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
    let a = sessions::open_session(state, &profile("d@example.com"), "PC A", Some(&pc_a))
        .await
        .unwrap();
    let (status, body) = call(state, on_pc(activate(&a.access_token, &key[0].key), &pc_a)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["device_blocked"], false);

    // The same account on PC B: signed in, activation known, but blocked.
    let b = sessions::open_session(state, &profile("d@example.com"), "PC B", Some(&pc_b))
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
    let session = sessions::open_session(state, &profile("e@example.com"), "PC A", Some(&pc_a))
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
    let session = sessions::open_session(state, &profile("f@example.com"), "PC", Some(&pc))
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
    let refused = sessions::open_session(state, &profile("f@example.com"), "PC", Some(&pc)).await;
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
