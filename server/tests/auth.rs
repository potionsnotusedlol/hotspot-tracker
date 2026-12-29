//! Contract of registration, login, tokens and the login lock (FR-AUTH-01, 02, 06).

mod common;

use axum::http::{Method, StatusCode, header};
use common::{PASSWORD, TestApp, assert_problem};
use serde_json::json;

const LOGIN: &str = "/api/v1/auth/login";

#[tokio::test]
async fn registration_returns_the_profile_and_stores_only_an_argon2id_hash() {
    let app = TestApp::start().await;
    let reply = app.register(" New.User@Example.com ").await;

    assert_eq!(reply.status, StatusCode::CREATED);
    assert_eq!(reply.body["email"], "New.User@Example.com");
    assert_eq!(reply.body["role"], "USER");
    assert_eq!(reply.body.as_object().unwrap().len(), 3);
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM app_user")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{hash}"
    );
    assert!(!hash.contains(PASSWORD));
}

#[tokio::test]
async fn a_taken_email_is_rejected_regardless_of_case() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let reply = app.register("USER@example.com").await;
    assert_problem(&reply, 409, "EMAIL_TAKEN");
    assert_eq!(reply.body["instance"], "/api/v1/auth/register");
    assert_eq!(reply.body["type"], "/problems/email-taken");
}

#[tokio::test]
async fn concurrent_registrations_create_one_user() {
    let app = TestApp::start().await;
    let (first, second) = tokio::join!(
        app.register("race@example.com"),
        app.register("race@example.com")
    );
    let mut statuses = [first.status.as_u16(), second.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(app.count("SELECT count(*) FROM app_user").await, 1);
}

#[tokio::test]
async fn invalid_input_names_the_field() {
    let app = TestApp::start().await;
    let email = app
        .post("/api/v1/auth/register", json!({ "password": PASSWORD }))
        .await;
    assert_problem(&email, 400, "VALIDATION_FAILED");
    assert!(email.body["errors"]["email"].is_string());

    let password = app
        .post(
            "/api/v1/auth/register",
            json!({ "email": "a@example.com", "password": "short" }),
        )
        .await;
    assert_problem(&password, 400, "VALIDATION_FAILED");
    assert!(password.body["errors"]["password"].is_string());

    let unreadable = app
        .send(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some("{".into()),
        )
        .await;
    assert_problem(&unreadable, 400, "MALFORMED_BODY");
}

#[tokio::test]
async fn login_returns_tokens_that_open_the_profile() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let reply = app.login("USER@example.com", PASSWORD).await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.body["tokenType"], "Bearer");
    assert_eq!(reply.body["expiresIn"], 900);
    assert_eq!(reply.body["refreshExpiresIn"], 2_592_000);
    assert_eq!(reply.body["role"], "USER");
    let access = reply.body["accessToken"].as_str().unwrap();
    let me = app.get("/api/v1/auth/me", Some(access)).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["email"], "user@example.com");

    let anonymous = app.get("/api/v1/auth/me", None).await;
    assert_problem(&anonymous, 401, "UNAUTHORIZED");
    assert_eq!(anonymous.headers[header::WWW_AUTHENTICATE], "Bearer");
}

#[tokio::test]
async fn unknown_email_and_wrong_password_answer_alike() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let wrong = app.login("user@example.com", "wrong-password-here").await;
    let unknown = app.login("nobody@example.com", PASSWORD).await;
    assert_problem(&wrong, 401, "INVALID_CREDENTIALS");
    assert_problem(&unknown, 401, "INVALID_CREDENTIALS");
    assert_eq!(wrong.body["detail"], unknown.body["detail"]);
}

#[tokio::test]
async fn a_disabled_user_cannot_log_in() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    sqlx::query("UPDATE app_user SET enabled = false")
        .execute(&app.pool)
        .await
        .unwrap();
    let reply = app.login("user@example.com", PASSWORD).await;
    assert_problem(&reply, 403, "USER_DISABLED");
}

#[tokio::test]
async fn a_refresh_token_works_once_and_reuse_revokes_the_family() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let first = app.login("user@example.com", PASSWORD).await.body["refreshToken"].clone();

    let rotated = app
        .post("/api/v1/auth/refresh", json!({ "refreshToken": first }))
        .await;
    assert_eq!(rotated.status, StatusCode::OK);
    let second = rotated.body["refreshToken"].clone();
    assert_ne!(first, second);

    let reused = app
        .post("/api/v1/auth/refresh", json!({ "refreshToken": first }))
        .await;
    assert_problem(&reused, 401, "REFRESH_TOKEN_REUSED");
    let after_reuse = app
        .post("/api/v1/auth/refresh", json!({ "refreshToken": second }))
        .await;
    assert_problem(&after_reuse, 401, "INVALID_REFRESH_TOKEN");
}

#[tokio::test]
async fn logout_ends_the_session_and_may_be_repeated() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let token = app.login("user@example.com", PASSWORD).await.body["refreshToken"].clone();
    for _ in 0..2 {
        let reply = app
            .post("/api/v1/auth/logout", json!({ "refreshToken": token }))
            .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
    }
    let reply = app
        .post("/api/v1/auth/refresh", json!({ "refreshToken": token }))
        .await;
    assert_problem(&reply, 401, "INVALID_REFRESH_TOKEN");
}

#[tokio::test]
async fn the_fifth_failure_locks_the_address_even_for_the_right_password() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    for _ in 0..4 {
        let reply = app.login("user@example.com", "wrong-password-here").await;
        assert_problem(&reply, 401, "INVALID_CREDENTIALS");
    }
    let fifth = app.login("User@example.com", "wrong-password-here").await;
    assert_problem(&fifth, 429, "LOGIN_LOCKED");
    let seconds: u64 = fifth.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((890..=900).contains(&seconds), "{seconds}");
    let right = app.login("user@example.com", PASSWORD).await;
    assert_problem(&right, 429, "LOGIN_LOCKED");
}

#[tokio::test]
async fn an_unknown_address_is_locked_like_a_registered_one() {
    let app = TestApp::start_with(|config| config.lockout.max_attempts = 2).await;
    app.login("nobody@example.com", PASSWORD).await;
    let reply = app.login("nobody@example.com", PASSWORD).await;
    assert_problem(&reply, 429, "LOGIN_LOCKED");
}

#[tokio::test]
async fn a_successful_login_resets_the_counter_and_an_expired_lock_is_forgotten() {
    let app = TestApp::start_with(|config| config.lockout.max_attempts = 2).await;
    app.register("user@example.com").await;
    app.login("user@example.com", "wrong-password-here").await;
    assert_eq!(
        app.login("user@example.com", PASSWORD).await.status,
        StatusCode::OK
    );
    let reply = app.login("user@example.com", "wrong-password-here").await;
    assert_problem(&reply, 401, "INVALID_CREDENTIALS");

    app.login("user@example.com", "wrong-password-here").await;
    sqlx::query("UPDATE login_throttle SET locked_until = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        app.login("user@example.com", PASSWORD).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn concurrent_failures_are_all_counted() {
    let app = TestApp::start().await;
    let attempt = || {
        app.post(
            LOGIN,
            json!({ "email": "a@example.com", "password": PASSWORD }),
        )
    };
    let (a, b, c, d, e) = tokio::join!(attempt(), attempt(), attempt(), attempt(), attempt());
    let locked = [a, b, c, d, e]
        .iter()
        .filter(|reply| reply.status.as_u16() == 429)
        .count();
    assert_eq!(locked, 1);
}

#[tokio::test]
async fn cleanup_keeps_locks_and_recent_failures() {
    let app = TestApp::start().await;
    sqlx::query(
        "INSERT INTO login_throttle (email_normalized, failed_count, locked_until, updated_at) VALUES \
         ('old', 1, NULL, now() - interval '25 hours'), \
         ('recent', 1, NULL, now()), \
         ('locked', 0, now() + interval '1 hour', now() - interval '25 hours')",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    hotspot_server::auth::throttle::delete_inactive(&app.pool)
        .await
        .unwrap();
    assert_eq!(app.count("SELECT count(*) FROM login_throttle").await, 2);
    assert_eq!(
        app.count("SELECT count(*) FROM login_throttle WHERE email_normalized = 'old'")
            .await,
        0
    );
}
