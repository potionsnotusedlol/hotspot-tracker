//! Contract of registration, login, tokens and the login lock (FR-AUTH-01, 02, 06).

mod common;

use axum::http::{Method, StatusCode, header};
use common::{PASSWORD, TestApp, assert_problem};
use serde_json::{Value, json};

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
    assert_eq!(
        password.body["detail"],
        "Password must be between 12 and 128 characters."
    );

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

async fn session(app: &TestApp, email: &str) -> common::Reply {
    let reply = app.login(email, PASSWORD).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply
}

async fn refresh(app: &TestApp, token: &Value) -> common::Reply {
    app.post("/api/v1/auth/refresh", json!({ "refreshToken": token }))
        .await
}

async fn logout(app: &TestApp, token: &Value) {
    let reply = app
        .post("/api/v1/auth/logout", json!({ "refreshToken": token }))
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_token_of_one_kind_is_not_accepted_as_the_other() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let tokens = session(&app, "user@example.com").await.body;

    let refreshed = refresh(&app, &tokens["accessToken"]).await;
    assert_problem(&refreshed, 401, "INVALID_REFRESH_TOKEN");
    let access = tokens["refreshToken"].as_str().unwrap();
    let me = app.get("/api/v1/auth/me", Some(access)).await;
    assert_problem(&me, 401, "UNAUTHORIZED");

    let stored: String = sqlx::query_scalar("SELECT token_hash FROM refresh_token")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_ne!(stored, access);
}

#[tokio::test]
async fn a_missing_blank_or_expired_refresh_token_is_refused() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let token = session(&app, "user@example.com").await.body["refreshToken"].clone();
    for body in [json!({}), json!({ "refreshToken": "  " })] {
        let reply = app.post("/api/v1/auth/refresh", body).await;
        assert_problem(&reply, 401, "INVALID_REFRESH_TOKEN");
    }
    sqlx::query("UPDATE refresh_token SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_problem(&refresh(&app, &token).await, 401, "INVALID_REFRESH_TOKEN");
}

#[tokio::test]
async fn concurrent_rotation_succeeds_once_and_revokes_the_family() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let token = session(&app, "user@example.com").await.body["refreshToken"].clone();
    let (first, second) = tokio::join!(refresh(&app, &token), refresh(&app, &token));
    let (winner, loser) = if first.status == StatusCode::OK {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(winner.status, StatusCode::OK, "{}", winner.body);
    assert_problem(&loser, 401, "REFRESH_TOKEN_REUSED");
    let next = refresh(&app, &winner.body["refreshToken"]).await;
    assert_problem(&next, 401, "INVALID_REFRESH_TOKEN");
}

#[tokio::test]
async fn logout_revokes_the_whole_session_and_no_other() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let first = session(&app, "user@example.com").await.body["refreshToken"].clone();
    let other = session(&app, "user@example.com").await.body["refreshToken"].clone();
    let rotated = refresh(&app, &first).await.body["refreshToken"].clone();

    // The token that was already exchanged still names its session.
    logout(&app, &first).await;
    assert_problem(&refresh(&app, &rotated).await, 401, "INVALID_REFRESH_TOKEN");
    assert_eq!(refresh(&app, &other).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_broken_access_token_does_not_stand_in_the_way_of_signing_in() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let body = json!({ "email": "user@example.com", "password": PASSWORD }).to_string();
    let reply = app
        .send(Method::POST, LOGIN, Some("broken"), Some(body))
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[tokio::test]
async fn administration_and_analytics_follow_the_role() {
    let app = TestApp::start().await;
    let id = app.register("user@example.com").await.body["id"].clone();
    let user = session(&app, "user@example.com").await.body["accessToken"].clone();
    let user = user.as_str().unwrap();
    let admin = app.admin_token().await;
    let role = format!("/api/v1/admin/users/{}/role", id.as_str().unwrap());
    let change = |token: &str, path: &str, value: &str| {
        let body = json!({ "role": value }).to_string();
        let (token, path) = (token.to_owned(), path.to_owned());
        let app = &app;
        async move {
            app.send(Method::PATCH, &path, Some(&token), Some(body))
                .await
        }
    };

    let analytics = "/api/v1/analytics/summary";
    assert_problem(&app.get(analytics, None).await, 401, "UNAUTHORIZED");
    assert_problem(&app.get(analytics, Some(user)).await, 403, "FORBIDDEN");
    assert_problem(&app.get(analytics, Some(&admin)).await, 404, "NOT_FOUND");
    let list = app.get("/api/v1/admin/users", Some(user)).await;
    assert_problem(&list, 403, "FORBIDDEN");
    assert_problem(&change(user, &role, "ADMIN").await, 403, "FORBIDDEN");

    let users = app.get("/api/v1/admin/users", Some(&admin)).await;
    assert_eq!(users.body.as_array().unwrap().len(), 2);
    assert!(!users.body.to_string().contains("argon2"), "{}", users.body);

    assert_problem(
        &change(&admin, &role, "ROOT").await,
        400,
        "VALIDATION_FAILED",
    );
    let nobody = format!("/api/v1/admin/users/{}/role", uuid::Uuid::new_v4());
    assert_problem(&change(&admin, &nobody, "USER").await, 404, "NOT_FOUND");
    let changed = change(&admin, &role, "analyst").await;
    assert_eq!(changed.body["role"], "ANALYST", "{}", changed.body);

    // The token issued with the old role no longer works; a new one carries the new role.
    assert_problem(&app.get(analytics, Some(user)).await, 401, "UNAUTHORIZED");
    let analyst = session(&app, "user@example.com").await.body["accessToken"].clone();
    let analyst = analyst.as_str().unwrap();
    assert_problem(&app.get(analytics, Some(analyst)).await, 404, "NOT_FOUND");
    let list = app.get("/api/v1/admin/users", Some(analyst)).await;
    assert_problem(&list, 403, "FORBIDDEN");
}
