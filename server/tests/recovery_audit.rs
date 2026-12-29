//! Contract of email confirmation, password reset and the audit journal (FR-AUTH-07, 08).

mod common;

use std::sync::atomic::Ordering;

use axum::http::{Method, StatusCode, header};
use common::{PASSWORD, Reply, TestApp, assert_problem};
use hotspot_server::auth::telegram;
use hotspot_server::maintenance;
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
    assert_eq!(
        journal["content"][0]["details"],
        json!({ "from": "USER", "to": "ANALYST" })
    );
    assert_eq!(journal["content"][0]["targetType"], "USER");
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
    let allowed = app.get("/api/v1/admin/audit", Some(&admin)).await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.body);
}

#[tokio::test]
async fn journal_parameters_are_validated_instead_of_being_clamped() {
    let app = TestApp::start().await;
    let admin = app.admin_token().await;
    for (query, field) in [
        ("page=-1", "page"),
        ("page=10001", "page"),
        ("page=x", "page"),
        ("size=0", "size"),
        ("size=101", "size"),
        ("action=login", "action"),
        ("action=", "action"),
        ("actorId=nobody", "actorId"),
        ("from=yesterday", "from"),
        ("to=2026-12-30", "to"),
        ("from=2026-12-30T00:00:00Z&to=2026-12-29T00:00:00Z", "from"),
    ] {
        let reply = app
            .get(&format!("/api/v1/admin/audit?{query}"), Some(&admin))
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            reply.headers[header::CONTENT_TYPE],
            "application/problem+json"
        );
        assert_eq!(reply.body["type"], "/problems/validation-error", "{query}");
        assert_eq!(reply.body["instance"], "/api/v1/admin/audit");
        assert_eq!(reply.body["errors"][0]["field"], field, "{query}");
    }
    let empty = app
        .get("/api/v1/admin/audit?page=&size=", Some(&admin))
        .await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.body);
    assert_eq!(empty.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(empty.body["size"], 20);
}

#[tokio::test]
async fn journal_is_filtered_by_action_actor_and_period() {
    let app = TestApp::start().await;
    let admin = app.admin_token().await;
    let user = app.register("user@example.com").await.body["id"].clone();
    app.login("user@example.com", PASSWORD).await;
    let journal = |query: String| {
        let path = format!("/api/v1/admin/audit?{query}");
        let (app, admin) = (&app, &admin);
        async move { app.get(&path, Some(admin)).await.body }
    };
    let id = user.as_str().unwrap();

    let matched = journal(format!(
        "action=LOGIN&actorId={id}&from=2020-01-01T00:00:00Z&to=2100-01-01T03:00:00%2B03:00"
    ))
    .await;
    assert_eq!(matched["totalElements"], 1, "{matched}");
    assert_eq!(matched["content"][0]["actorId"], user);
    assert_eq!(matched["content"][0]["targetType"], Value::Null);
    assert_eq!(matched["content"][0]["targetId"], Value::Null);
    assert_eq!(matched["content"][0]["details"], json!({}));
    assert!(matched["content"][0]["createdAt"].is_string());

    for query in [
        format!("actorId={id}&from=2100-01-01T00:00:00Z"),
        format!("actorId={id}&to=2020-01-01T00:00:00Z"),
        format!("actorId={id}&action=ROLE_CHANGED"),
    ] {
        assert_eq!(journal(query).await["totalElements"], 0);
    }
    let second_page = journal("size=1&page=1".into()).await;
    assert_eq!(second_page["totalElements"], 2);
    assert_eq!(second_page["totalPages"], 2);
    assert_eq!(second_page["content"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn expired_journal_entries_are_deleted_with_their_actor() {
    let app = TestApp::start().await;
    sqlx::query(
        "INSERT INTO audit_log (actor_id, action, created_at) VALUES \
         (gen_random_uuid(), 'LOGIN', now() - interval '91 days'), (NULL, 'LOGIN', now() - interval '89 days')",
    )
    .execute(&app.pool)
    .await
    .unwrap();

    maintenance::run_once(&app.pool, app.state.config.audit_retention)
        .await
        .unwrap();

    assert_eq!(app.count("SELECT count(*) FROM audit_log").await, 1);
    assert_eq!(
        app.count("SELECT count(*) FROM audit_log WHERE actor_id IS NULL")
            .await,
        1
    );
}

#[tokio::test]
async fn a_reset_lifts_the_lock_drops_telegram_and_is_recorded() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let session = app.login("user@example.com", PASSWORD).await.body;
    let user = uuid::Uuid::parse_str(session["id"].as_str().unwrap()).unwrap();
    let linked = telegram::issue(&app.state, user, Some(PASSWORD.into()))
        .await
        .unwrap();
    telegram::confirm(&app.state, &linked.code, 42)
        .await
        .unwrap();
    let pending = telegram::issue(&app.state, user, Some(PASSWORD.into()))
        .await
        .unwrap();
    forgot(&app, "user@example.com").await;
    for _ in 0..5 {
        app.login("user@example.com", "incorrect-horse-battery")
            .await;
    }
    assert_problem(
        &app.login("user@example.com", PASSWORD).await,
        429,
        "LOGIN_LOCKED",
    );
    let token = app
        .outbox
        .tokens("user@example.com", "reset-password")
        .remove(0);

    assert_eq!(
        reset(&app, &token, NEW_PASSWORD).await.status,
        StatusCode::NO_CONTENT
    );

    assert_eq!(app.count("SELECT count(*) FROM login_throttle").await, 0);
    assert_eq!(app.count("SELECT count(*) FROM telegram_account").await, 0);
    let refused = telegram::confirm(&app.state, &pending.code, 43)
        .await
        .unwrap_err();
    assert_eq!(refused.status, 401);
    assert_eq!(
        app.count(
            "SELECT count(*) FROM audit_log WHERE action = 'PASSWORD_RESET' \
             AND target_type = 'USER' AND target_id = actor_id::text AND details = '{}'"
        )
        .await,
        1
    );
    assert_eq!(
        app.outbox
            .tokens("user@example.com", "password-changed")
            .len(),
        1
    );
    assert_eq!(
        app.login("user@example.com", NEW_PASSWORD).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_disabled_user_cannot_refresh_and_keeps_the_token() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    let session = app.login("user@example.com", PASSWORD).await.body;
    let body = json!({ "refreshToken": session["refreshToken"] });
    let set_enabled = |enabled: bool| {
        sqlx::query("UPDATE app_user SET enabled = $1")
            .bind(enabled)
            .execute(&app.pool)
    };

    set_enabled(false).await.unwrap();
    let refused = app.post("/api/v1/auth/refresh", body.clone()).await;
    assert_problem(&refused, 403, "USER_DISABLED");
    set_enabled(true).await.unwrap();
    let refreshed = app.post("/api/v1/auth/refresh", body).await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
}

#[tokio::test]
async fn recovery_requests_are_limited_per_client_and_invalid_bodies_count() {
    let app = TestApp::start().await;
    for (path, limit, window) in [
        ("/api/v1/auth/email/verify", 30, 900),
        ("/api/v1/auth/password/forgot", 10, 3600),
        ("/api/v1/auth/password/reset", 30, 900),
    ] {
        for _ in 0..limit {
            assert_problem(&app.post(path, json!({})).await, 400, "VALIDATION_FAILED");
        }
        let limited = app.post(path, json!({})).await;
        assert_problem(&limited, 429, "RATE_LIMIT");
        let seconds: u64 = limited.headers[header::RETRY_AFTER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=window).contains(&seconds), "{path}: {seconds}");
    }
    // Other operations of the same client are not affected.
    assert_eq!(
        app.register("user@example.com").await.status,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn recovery_fails_closed_without_redis() {
    let app = TestApp::start_with(|config| config.redis_url = "redis://127.0.0.1:1".into()).await;
    assert_problem(
        &forgot(&app, "user@example.com").await,
        500,
        "INTERNAL_ERROR",
    );
    assert_eq!(
        app.get("/actuator/health", None).await.body["status"],
        "DOWN"
    );
}

#[tokio::test]
async fn a_failing_mail_relay_does_not_change_the_answers() {
    let app = TestApp::start().await;
    app.outbox.broken.store(true, Ordering::SeqCst);
    assert_eq!(
        app.register("user@example.com").await.status,
        StatusCode::CREATED
    );
    for email in ["user@example.com", "nobody@example.com"] {
        assert_eq!(forgot(&app, email).await.status, StatusCode::NO_CONTENT);
    }
    assert_eq!(
        app.login("user@example.com", PASSWORD).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_disabled_account_gets_no_mail_and_its_tokens_change_nothing() {
    let app = TestApp::start().await;
    app.register("user@example.com").await;
    forgot(&app, "user@example.com").await;
    let confirmation = app
        .outbox
        .tokens("user@example.com", "confirm-email")
        .remove(0);
    let token = app
        .outbox
        .tokens("user@example.com", "reset-password")
        .remove(0);
    sqlx::query("UPDATE app_user SET enabled = false")
        .execute(&app.pool)
        .await
        .unwrap();

    forgot(&app, "user@example.com").await;
    let mails = app.outbox.tokens("user@example.com", "reset-password");
    assert_eq!(mails.len(), 1);
    for reply in [
        reset(&app, &token, NEW_PASSWORD).await,
        verify(&app, json!(confirmation)).await,
    ] {
        assert_problem(&reply, 400, "INVALID_EMAIL_TOKEN");
    }
}

#[tokio::test]
async fn the_journal_lists_the_newest_first_and_keeps_details_as_they_are() {
    let app = TestApp::start().await;
    let admin = app.admin_token().await;
    // Three events share one time, so only the identifier orders them.
    sqlx::query(
        "INSERT INTO audit_log (action, created_at, details) \
         SELECT 'LOGIN', '2026-01-01T00:00:00Z', '{\"nested\": {\"text\": \"a\\nb\", \"n\": [1, null]}}' \
         FROM generate_series(1, 3)",
    )
    .execute(&app.pool)
    .await
    .unwrap();

    let mut seen = Vec::new();
    for page in 0..4 {
        let path = format!("/api/v1/admin/audit?size=1&page={page}");
        let body = app.get(&path, Some(&admin)).await.body;
        assert_eq!(body["totalElements"], 4, "{body}");
        seen.push(body["content"][0].clone());
    }
    // The login of the administrator is newer than the inserted events.
    assert_eq!(seen[0]["details"], json!({}));
    assert_eq!(
        seen[1]["details"],
        json!({ "nested": { "text": "a\nb", "n": [1, null] } })
    );
    let ids: Vec<&str> = seen[1..]
        .iter()
        .map(|event| event["id"].as_str().unwrap())
        .collect();
    let ordered: Vec<String> = sqlx::query_scalar(
        "SELECT id::text FROM audit_log WHERE created_at < '2026-02-01' ORDER BY id DESC",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(ids, ordered);
}

#[tokio::test]
async fn only_successful_actions_are_recorded_and_without_secrets() {
    let app = TestApp::start().await;
    let admin = app.admin_token().await;
    let user = app.register("user@example.com").await.body["id"].clone();
    app.login("user@example.com", "wrong-password-here").await;
    let session = app.login("user@example.com", PASSWORD).await.body;
    let path = format!("/api/v1/admin/users/{}/role", user.as_str().unwrap());
    let refused = json!({ "role": "root" }).to_string();
    app.send(Method::PATCH, &path, Some(&admin), Some(refused))
        .await;
    forgot(&app, "user@example.com").await;
    let token = app
        .outbox
        .tokens("user@example.com", "reset-password")
        .remove(0);
    reset(&app, &token, NEW_PASSWORD).await;

    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log ORDER BY action")
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(actions, ["LOGIN", "LOGIN", "PASSWORD_RESET"]);
    let journal: String = sqlx::query_scalar("SELECT string_agg(a::text, ' ') FROM audit_log a")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    for secret in [
        PASSWORD,
        NEW_PASSWORD,
        "wrong-password-here",
        token.as_str(),
        session["accessToken"].as_str().unwrap(),
        session["refreshToken"].as_str().unwrap(),
    ] {
        assert!(!journal.contains(secret), "{secret}");
    }
}
