//! Sellers: the admin adds and funds them, they make keys within balance and
//! monthly cap, and turning one off ends its sessions. Helpers in `support`;
//! `seller_login` belongs to this file alone.

mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use support::{admin, admin_login, call, post, TestDb, ADMIN_ENV};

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
