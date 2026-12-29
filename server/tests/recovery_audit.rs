//! Contract of email confirmation, password reset and the audit journal (FR-AUTH-07, 08).

mod common;

use axum::http::{Method, StatusCode};
use common::{PASSWORD, Reply, TestApp, assert_problem};
use serde_json::{Value, json};

const NEW_PASSWORD: &str = "another-long-password";

async fn forgot(app: &TestApp, email: &str) -> Reply {
    app.post("/api/v1/auth/password/forgot", json!({ "email": email }))
        .await
}

async fn reset(app: &TestApp, token: &str, password: &str) -> Reply {
    app.post(
        "/api/v1/auth/password/reset",
        json!({ "token": token, "password": password }),
    )
    .await
}

async fn verify(app: &TestApp, token: Value) -> Reply {
    app.post("/api/v1/auth/email/verify", json!({ "token": token }))
        .await
}

#[tokio::test]
async fn registration_mails_a_token_that_confirms_the_address_once() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    assert_eq!(
        app.count("SELECT count(*) FROM app_user WHERE email_verified")
            .await,
        0
    );
    let token = app
        .outbox
        .tokens("user@example.com", "confirm-email")
        .remove(0);

    assert_eq!(
        verify(&app, json!(token)).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.count("SELECT count(*) FROM app_user WHERE email_verified")
            .await,
        1
    );
    assert_problem(
        &verify(&app, json!(token)).await,
        400,
        "INVALID_EMAIL_TOKEN",
    );
    assert_problem(&verify(&app, json!("")).await, 400, "INVALID_EMAIL_TOKEN");
    assert_problem(&verify(&app, Value::Null).await, 400, "VALIDATION_FAILED");
    assert_problem(
        &verify(&app, json!("x".repeat(129))).await,
        400,
        "VALIDATION_FAILED",
    );
}

#[tokio::test]
async fn login_requires_confirmation_only_when_configured() {
    let app = TestApp::start_with(|config| config.require_email_verification = true).await;
    app.register("user@example.com").await;
    let reply = app.login("user@example.com", PASSWORD).await;
    assert_problem(&reply, 403, "EMAIL_NOT_VERIFIED");
}

#[tokio::test]
async fn forgot_password_is_silent_and_limited_to_three_mails_per_hour() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    for email in ["user@example.com", "nobody@example.com", ""] {
        assert_eq!(forgot(&app, email).await.status, StatusCode::NO_CONTENT);
    }
    for _ in 0..4 {
        forgot(&app, "user@example.com").await;
    }
    let tokens = app.outbox.tokens("user@example.com", "reset-password");
    assert_eq!(tokens.len(), 3);
    assert_problem(
        &reset(&app, &tokens[0], NEW_PASSWORD).await,
        400,
        "INVALID_EMAIL_TOKEN",
    );
    assert_eq!(
        reset(&app, &tokens[2], NEW_PASSWORD).await.status,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn reset_sets_the_password_and_ends_every_session() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let session = app.login("user@example.com", PASSWORD).await.body;
    forgot(&app, "user@example.com").await;
    let token = app
        .outbox
        .tokens("user@example.com", "reset-password")
        .remove(0);

    assert_problem(
        &reset(&app, &token, "short").await,
        400,
        "VALIDATION_FAILED",
    );
    assert_eq!(
        reset(&app, &token, NEW_PASSWORD).await.status,
        StatusCode::NO_CONTENT
    );
    assert_problem(
        &reset(&app, &token, NEW_PASSWORD).await,
        400,
        "INVALID_EMAIL_TOKEN",
    );

    let access = session["accessToken"].as_str().unwrap();
    assert_problem(
        &app.get("/api/v1/auth/me", Some(access)).await,
        401,
        "UNAUTHORIZED",
    );
    let refreshed = app
        .post(
            "/api/v1/auth/refresh",
            json!({ "refreshToken": session["refreshToken"] }),
        )
        .await;
    assert_problem(&refreshed, 401, "INVALID_REFRESH_TOKEN");
    assert_eq!(
        app.login("user@example.com", NEW_PASSWORD).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn expired_and_foreign_purpose_tokens_are_rejected() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let confirmation = app
        .outbox
        .tokens("user@example.com", "confirm-email")
        .remove(0);
    assert_problem(
        &reset(&app, &confirmation, NEW_PASSWORD).await,
        400,
        "INVALID_EMAIL_TOKEN",
    );

    sqlx::query("UPDATE email_token SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_problem(
        &verify(&app, json!(confirmation)).await,
        400,
        "INVALID_EMAIL_TOKEN",
    );
}

#[tokio::test]
async fn role_change_is_recorded_and_revokes_old_tokens() {
    let app = TestApp::start().await;
    let admin = app.admin_token().await;
    let user = app.register("user@example.com").await.body;
    let user_token = app.login("user@example.com", PASSWORD).await.body["accessToken"].clone();
    let path = format!("/api/v1/admin/users/{}/role", user["id"].as_str().unwrap());

    let changed = app
        .send(
            Method::PATCH,
            &path,
            Some(&admin),
            Some(json!({ "role": " analyst " }).to_string()),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(changed.body["role"], "ANALYST");
    let me = app.get("/api/v1/auth/me", user_token.as_str()).await;
    assert_problem(&me, 401, "UNAUTHORIZED");

    let journal = app.get("/api/v1/admin/audit", Some(&admin)).await.body;
    assert_eq!(journal["content"][0]["action"], "ROLE_CHANGED");
    assert_eq!(journal["content"][0]["detail"], "USER -> ANALYST");
    assert_eq!(journal["content"][0]["targetId"], user["id"]);
    assert_eq!(journal["size"], 20);
    assert_eq!(journal["totalElements"], 3);
    assert_eq!(journal["totalPages"], 1);
    assert!(!journal.to_string().contains(PASSWORD));

    let bad_role = app
        .send(
            Method::PATCH,
            &path,
            Some(&admin),
            Some(json!({ "role": "root" }).to_string()),
        )
        .await;
    assert_problem(&bad_role, 400, "VALIDATION_FAILED");
}

#[tokio::test]
async fn only_an_administrator_reads_the_journal() {
    let app = TestApp::start().await;
    let admin = app.admin_token().await;
    app.register("user@example.com").await;
    let user = app.login("user@example.com", PASSWORD).await.body["accessToken"].clone();

    assert_problem(
        &app.get("/api/v1/admin/audit", None).await,
        401,
        "UNAUTHORIZED",
    );
    assert_problem(
        &app.get("/api/v1/admin/audit", user.as_str()).await,
        403,
        "FORBIDDEN",
    );
    let clamped = app.get("/api/v1/admin/audit?size=500", Some(&admin)).await;
    assert_eq!(clamped.body["size"], 100);
    let bad = app.get("/api/v1/admin/audit?page=x", Some(&admin)).await;
    assert_problem(&bad, 400, "VALIDATION_FAILED");
    assert!(bad.body["errors"]["page"].is_string());
}
