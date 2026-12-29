//! Contract of Telegram linking and OAuth sign-in (FR-AUTH-05, 03).

mod common;

use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode, header};
use axum::response::Json;
use axum::routing::{get, post};
use common::{PASSWORD, TestApp, assert_problem};
use hotspot_server::auth::telegram;
use hotspot_server::config::Config;
use hotspot_server::state::AppState;
use serde_json::{Value, json};

const LINK_CODE: &str = "/api/v1/auth/telegram/link-code";

async fn user_token(app: &TestApp, email: &str) -> String {
    app.register(email).await;
    let reply = app.login(email, PASSWORD).await;
    reply.body["accessToken"].as_str().unwrap().to_owned()
}

async fn link_code(app: &TestApp, token: &str, password: &str) -> common::Reply {
    let body = json!({ "password": password }).to_string();
    app.send(Method::POST, LINK_CODE, Some(token), Some(body))
        .await
}

fn state_of(app: &TestApp) -> AppState {
    let config = Config::with_database("unused");
    AppState::new(app.pool.clone(), config, app.outbox.clone()).unwrap()
}

#[tokio::test]
async fn a_code_links_one_telegram_account_once() {
    let app = TestApp::start().await;
    let token = user_token(&app, "user@example.com").await;
    let reply = link_code(&app, &token, PASSWORD).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(reply.body["expiresIn"], 600);
    let code = reply.body["code"].as_str().unwrap();
    assert_eq!(code.len(), 8);

    let state = state_of(&app);
    telegram::confirm(&state, &format!(" {code} "), 42)
        .await
        .unwrap();
    let reused = telegram::confirm(&state, code, 42).await.unwrap_err();
    assert_eq!(reused.status, 401);

    let other = user_token(&app, "other@example.com").await;
    let second = link_code(&app, &other, PASSWORD).await.body["code"].clone();
    let taken = telegram::confirm(&state, second.as_str().unwrap(), 42)
        .await
        .unwrap_err();
    assert_eq!(taken.status, 409);

    let unlink = json!({ "password": PASSWORD }).to_string();
    let reply = app
        .send(
            Method::POST,
            "/api/v1/auth/telegram/unlink",
            Some(&token),
            Some(unlink),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(app.count("SELECT count(*) FROM telegram_account").await, 0);
}

#[tokio::test]
async fn codes_need_the_password_and_are_limited_to_five_per_hour() {
    let app = TestApp::start().await;
    let token = user_token(&app, "user@example.com").await;
    assert_problem(
        &link_code(&app, &token, "wrong-password").await,
        403,
        "WRONG_PASSWORD",
    );
    assert_problem(&link_code(&app, &token, "").await, 400, "VALIDATION_FAILED");
    for _ in 0..5 {
        assert_eq!(
            link_code(&app, &token, PASSWORD).await.status,
            StatusCode::OK
        );
    }
    let limited = link_code(&app, &token, PASSWORD).await;
    assert_problem(&limited, 429, "RATE_LIMIT");
    assert!(limited.headers.contains_key(header::RETRY_AFTER));
    let anonymous = app.post(LINK_CODE, json!({ "password": PASSWORD })).await;
    assert_problem(&anonymous, 401, "UNAUTHORIZED");
}

/// A provider on a local port that answers with the given user info.
async fn fake_provider(info: Value) -> String {
    let info = Arc::new(info);
    let router = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({ "access_token": "provider-token" })) }),
        )
        .route("/info", get(move || async move { Json((*info).clone()) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}")
}

async fn oauth_app(info: Value) -> TestApp {
    let provider = fake_provider(info).await;
    TestApp::start_with(|config| {
        let google = &mut config.oauth.google;
        google.client_id = "client".into();
        google.client_secret = "secret".into();
        google.token_url = format!("{provider}/token");
        google.user_info_url = format!("{provider}/info");
    })
    .await
}

/// Starts the flow and returns to the callback with the given cookie, or the issued one.
async fn sign_in(app: &TestApp, forged_cookie: Option<&str>) -> common::Reply {
    let start = app.get("/api/v1/auth/oauth/google/start", None).await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.body);
    let state = start.body["state"].as_str().unwrap();
    let url = start.body["authorizationUrl"].as_str().unwrap();
    assert!(url.contains("code_challenge_method=S256") && url.contains("scope=openid+email"));
    let cookie = start.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("Secure") && cookie.contains("SameSite=Lax")
    );

    let path = format!("/api/v1/auth/oauth/google/callback?code=abc&state={state}");
    let cookie = format!("oauth_state={}", forged_cookie.unwrap_or(state));
    app.send_with_cookie(&path, &cookie).await
}

#[tokio::test]
async fn a_confirmed_provider_account_signs_in_and_stays_linked() {
    let app =
        oauth_app(json!({ "sub": "1", "email": "New@Example.com", "email_verified": true })).await;
    let first = sign_in(&app, None).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["email"], "New@Example.com");
    assert!(first.body["accessToken"].is_string());
    let second = sign_in(&app, None).await;
    assert_eq!(second.body["id"], first.body["id"]);
    assert_eq!(app.count("SELECT count(*) FROM oauth_state").await, 0);
}

#[tokio::test]
async fn an_existing_address_is_not_linked_automatically() {
    let app =
        oauth_app(json!({ "sub": "1", "email": "user@example.com", "email_verified": true })).await;
    app.register("user@example.com").await;
    assert_problem(
        &sign_in(&app, None).await,
        409,
        "OAUTH_ACCOUNT_LINK_REQUIRED",
    );
}

#[tokio::test]
async fn forged_state_and_unconfirmed_email_are_refused() {
    let app =
        oauth_app(json!({ "sub": "1", "email": "a@example.com", "email_verified": false })).await;
    assert_problem(
        &sign_in(&app, Some("forged")).await,
        400,
        "INVALID_OAUTH_STATE",
    );
    assert_problem(&sign_in(&app, None).await, 403, "EMAIL_NOT_VERIFIED");
}

/// Starts the flow and calls back with the given query, where `{state}` stands for the state.
async fn callback(app: &TestApp, query: &str) -> (common::Reply, String) {
    let start = app.get("/api/v1/auth/oauth/google/start", None).await;
    let state = start.body["state"].as_str().unwrap().to_owned();
    let query = query.replace("{state}", &state);
    let reply = app
        .send_with_cookie(
            &format!("/api/v1/auth/oauth/google/callback?{query}"),
            &format!("oauth_state={state}"),
        )
        .await;
    (reply, state)
}

async fn replay(app: &TestApp, state: &str) -> common::Reply {
    app.send_with_cookie(
        &format!("/api/v1/auth/oauth/google/callback?code=abc&state={state}"),
        &format!("oauth_state={state}"),
    )
    .await
}

#[tokio::test]
async fn a_refusal_or_a_missing_code_spends_the_state() {
    let app =
        oauth_app(json!({ "sub": "1", "email": "a@example.com", "email_verified": true })).await;

    let (refused, state) = callback(&app, "error=access_denied&state={state}").await;
    assert_problem(&refused, 400, "OAUTH_DENIED");
    assert_problem(&replay(&app, &state).await, 400, "INVALID_OAUTH_STATE");

    let (missing, state) = callback(&app, "state={state}").await;
    assert_problem(&missing, 400, "VALIDATION_ERROR");
    assert_eq!(missing.body["type"], "/problems/validation-error");
    assert!(missing.body["errors"]["code"].is_string());
    assert_problem(&replay(&app, &state).await, 400, "INVALID_OAUTH_STATE");
}

#[tokio::test]
async fn overlong_callback_parameters_are_rejected_before_the_state_is_spent() {
    let app =
        oauth_app(json!({ "sub": "1", "email": "a@example.com", "email_verified": true })).await;
    for (name, length) in [("state", 513), ("code", 2049), ("error", 129)] {
        let query = match name {
            "state" => format!("state={}", "x".repeat(length)),
            _ => format!("state={{state}}&{name}={}", "x".repeat(length)),
        };
        let (reply, state) = callback(&app, &query).await;
        assert_problem(&reply, 400, "VALIDATION_ERROR");
        assert!(reply.body["errors"][name].is_string(), "{}", reply.body);
        assert_eq!(replay(&app, &state).await.status, StatusCode::OK, "{name}");
    }
}

#[tokio::test]
async fn each_oauth_operation_is_limited_to_thirty_requests_per_client() {
    let app = oauth_app(json!({ "sub": "1" })).await;
    for path in [
        "/api/v1/auth/oauth/google/start",
        "/api/v1/auth/oauth/google/callback",
    ] {
        for _ in 0..30 {
            assert_ne!(
                app.get(path, None).await.status,
                StatusCode::TOO_MANY_REQUESTS
            );
        }
        let limited = app.get(path, None).await;
        assert_problem(&limited, 429, "RATE_LIMIT");
        assert!(limited.headers.contains_key(header::RETRY_AFTER));
    }
}

#[tokio::test]
async fn unknown_and_unconfigured_providers_are_reported() {
    let app = TestApp::start().await;
    let unknown = app.get("/api/v1/auth/oauth/github/start", None).await;
    assert_problem(&unknown, 404, "NOT_FOUND");
    let unconfigured = app.get("/api/v1/auth/oauth/yandex/start", None).await;
    assert_problem(&unconfigured, 503, "OAUTH_NOT_CONFIGURED");
}

async fn issue(app: &TestApp, token: &str) -> String {
    let reply = link_code(app, token, PASSWORD).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["code"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn only_the_newest_unexpired_code_links_and_it_is_stored_as_a_hash() {
    let app = TestApp::start().await;
    let token = user_token(&app, "user@example.com").await;
    let state = state_of(&app);
    let first = issue(&app, &token).await;
    let second = issue(&app, &token).await;
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM telegram_link_code WHERE code_hash IN ($1, $2)")
            .bind(&first)
            .bind(&second)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(stored, 0);

    for code in [first.as_str(), "", "WRONG123"] {
        let refused = telegram::confirm(&state, code, 42).await.unwrap_err();
        assert_eq!(refused.status, 401, "{code:?}");
    }
    sqlx::query("UPDATE telegram_link_code SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    let expired = telegram::confirm(&state, &second, 42).await.unwrap_err();
    assert_eq!(expired.status, 401);

    // A new code may replace the linked account.
    telegram::confirm(&state, &issue(&app, &token).await, 42)
        .await
        .unwrap();
    telegram::confirm(&state, &issue(&app, &token).await, 43)
        .await
        .unwrap();
    let linked: i64 = app.count("SELECT telegram_id FROM telegram_account").await;
    assert_eq!(linked, 43);
}

#[tokio::test]
async fn a_conflict_or_a_refused_request_does_not_spend_the_code() {
    let app = TestApp::start().await;
    let state = state_of(&app);
    let first = user_token(&app, "first@example.com").await;
    telegram::confirm(&state, &issue(&app, &first).await, 42)
        .await
        .unwrap();

    let token = user_token(&app, "second@example.com").await;
    let code = issue(&app, &token).await;
    let taken = telegram::confirm(&state, &code, 42).await.unwrap_err();
    assert_eq!(taken.status, 409);
    telegram::confirm(&state, &code, 7).await.unwrap();

    // The limit refuses a new code and leaves the last one usable.
    let mut last = String::new();
    for _ in 0..4 {
        last = issue(&app, &token).await;
    }
    assert_problem(&link_code(&app, &token, PASSWORD).await, 429, "RATE_LIMIT");
    telegram::confirm(&state, &last, 8).await.unwrap();
}

#[tokio::test]
async fn unlinking_cancels_the_pending_code_and_keeps_the_session() {
    let app = TestApp::start().await;
    let state = state_of(&app);
    let token = user_token(&app, "user@example.com").await;
    let code = issue(&app, &token).await;
    let body = json!({ "password": PASSWORD }).to_string();
    let path = "/api/v1/auth/telegram/unlink";
    let reply = app.send(Method::POST, path, Some(&token), Some(body)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);

    let cancelled = telegram::confirm(&state, &code, 42).await.unwrap_err();
    assert_eq!(cancelled.status, 401);
    let me = app.get("/api/v1/auth/me", Some(&token)).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    // Codes are confirmed by the bot only: there is no HTTP operation for it.
    let none = app
        .post("/api/v1/auth/telegram/confirm", json!({ "code": code }))
        .await;
    assert_eq!(none.status, StatusCode::NOT_FOUND);
}
