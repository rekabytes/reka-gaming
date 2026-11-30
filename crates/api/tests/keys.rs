//! Activation keys: redeeming binds a key to an account, wrong tries are
//! rate-limited, and expiry takes the activation away. Helpers in `support`.

mod support;

use axum::http::StatusCode;
use reka_api::sessions;
use reka_db::account::Me;
use support::{activate, call, me_request, on_pc, profile, profile_for, TestDb};

#[tokio::test]
async fn a_key_activates_one_account_and_the_admin_sees_who() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let state = &db.state;
    let made = reka_api::keys::create(&state.pool, 2, "Discord giveaway", Some(30), 3)
        .await
        .unwrap();
    let alice = sessions::open_session(
        state,
        &profile_for("alice", "alice@example.com"),
        "Alice PC",
        Some(&"a".repeat(64)),
    )
    .await
    .unwrap();
    let bob = sessions::open_session(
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
    let session = sessions::open_session(state, &profile("c@example.com"), "PC", None)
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
