//! What the server sends to Google and Yandex ID, how it reads their answers and how long a sign-in
//! attempt lives (FR-AUTH-03).

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Json;
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use common::{Reply, TestApp, assert_problem};
use reqwest::Url;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

const TOKEN: &str = r#"{"access_token":"provider-token"}"#;

/// What the provider has received.
#[derive(Default)]
struct Seen {
    form: HashMap<String, String>,
    authorization: String,
}

#[derive(Clone)]
struct Fake {
    token: (StatusCode, &'static str),
    info: Value,
    seen: Arc<Mutex<Seen>>,
}

/// The application with both providers on a local port that answers as given.
async fn app_with(token: (StatusCode, &'static str), info: Value) -> (TestApp, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let fake = Fake {
        token,
        info,
        seen: seen.clone(),
    };
    let router = Router::new()
        .route(
            "/token",
            post(
                |State(fake): State<Fake>, Form(form): Form<HashMap<String, String>>| async move {
                    fake.seen.lock().unwrap().form = form;
                    (
                        fake.token.0,
                        [(header::CONTENT_TYPE, "application/json")],
                        fake.token.1,
                    )
                },
            ),
        )
        .route(
            "/info",
            get(|State(fake): State<Fake>, headers: HeaderMap| async move {
                fake.seen.lock().unwrap().authorization =
                    headers[header::AUTHORIZATION].to_str().unwrap().to_owned();
                Json(fake.info)
            }),
        )
        .with_state(fake);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let app = TestApp::start_with(|config| {
        for client in [&mut config.oauth.google, &mut config.oauth.yandex] {
            client.client_id = "client".into();
            client.client_secret = "example-secret".into();
            client.token_url = format!("{provider}/token");
            client.user_info_url = format!("{provider}/info");
        }
    })
    .await;
    (app, seen)
}

fn google_account() -> Value {
    json!({ "sub": "google-id", "email": "person@example.com", "email_verified": true })
}

struct Started {
    state: String,
    url: Url,
    cookie: String,
}

async fn start(app: &TestApp, provider: &str) -> Started {
    let reply = app
        .get(&format!("/api/v1/auth/oauth/{provider}/start"), None)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    Started {
        state: reply.body["state"].as_str().unwrap().to_owned(),
        url: Url::parse(reply.body["authorizationUrl"].as_str().unwrap()).unwrap(),
        cookie: reply.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_owned(),
    }
}

/// Calls back with a code and the cookie of the browser that started the attempt.
async fn callback(app: &TestApp, provider: &str, state: &str) -> Reply {
    app.send_with_cookie(
        &format!("/api/v1/auth/oauth/{provider}/callback?code=abc&state={state}"),
        &format!("oauth_state={state}"),
    )
    .await
}

async fn sign_in(app: &TestApp, provider: &str) -> Reply {
    let started = start(app, provider).await;
    callback(app, provider, &started.state).await
}

fn parameters(url: &Url) -> HashMap<String, String> {
    url.query_pairs().into_owned().collect()
}

#[tokio::test]
async fn google_gets_the_code_with_the_verifier_of_the_challenge() {
    let (app, seen) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    let started = start(&app, "google").await;
    let sent = parameters(&started.url);
    assert_eq!(sent["response_type"], "code");
    assert_eq!(sent["client_id"], "client");
    assert_eq!(sent["state"], started.state);
    assert_eq!(sent["code_challenge_method"], "S256");
    assert!(!started.url.as_str().contains("example-secret"));
    assert!(started.cookie.contains("Max-Age=600"), "{}", started.cookie);

    let reply = callback(&app, "google", &started.state).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.form["grant_type"], "authorization_code");
    assert_eq!(seen.form["code"], "abc");
    assert_eq!(seen.form["client_id"], "client");
    assert_eq!(seen.form["client_secret"], "example-secret");
    assert_eq!(seen.form["redirect_uri"], sent["redirect_uri"]);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(seen.form["code_verifier"].as_bytes()));
    assert_eq!(sent["code_challenge"], challenge);
    assert_eq!(seen.authorization, "Bearer provider-token");
}

#[tokio::test]
async fn a_provider_login_is_journalled_and_trusts_the_confirmed_address() {
    let (app, _) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    assert_eq!(sign_in(&app, "google").await.status, StatusCode::OK);
    assert_eq!(
        app.count("SELECT count(*) FROM app_user WHERE email_verified")
            .await,
        1
    );
    assert_eq!(
        app.count("SELECT count(*) FROM audit_log WHERE action = 'LOGIN'")
            .await,
        1
    );
}

#[tokio::test]
async fn every_attempt_gets_its_own_state_and_challenge() {
    let (app, _) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    let first = start(&app, "google").await;
    let second = start(&app, "google").await;
    assert_ne!(first.state, second.state);
    assert_ne!(
        parameters(&first.url)["code_challenge"],
        parameters(&second.url)["code_challenge"]
    );
}

#[tokio::test]
async fn yandex_uses_its_own_scheme_and_its_list_of_confirmed_addresses() {
    for (listed, status) in [
        ("person@example.com", StatusCode::OK),
        ("other@example.com", StatusCode::FORBIDDEN),
    ] {
        let info = json!({
            "id": "yandex-id",
            "default_email": "person@example.com",
            "emails": [listed],
        });
        let (app, seen) = app_with((StatusCode::OK, TOKEN), info).await;
        let started = start(&app, "yandex").await;
        assert!(!parameters(&started.url).contains_key("scope"));
        let reply = callback(&app, "yandex", &started.state).await;
        assert_eq!(reply.status, status, "{}", reply.body);
        assert_eq!(seen.lock().unwrap().authorization, "OAuth provider-token");
    }
}

#[tokio::test]
async fn a_failing_provider_is_a_bad_gateway_that_spends_the_state() {
    for token in [
        (StatusCode::OK, ""),
        (StatusCode::OK, "{}"),
        (StatusCode::OK, "{invalid"),
        (StatusCode::BAD_REQUEST, "private-provider-response"),
    ] {
        let (app, _) = app_with(token, google_account()).await;
        let started = start(&app, "google").await;
        let reply = callback(&app, "google", &started.state).await;
        assert_problem(&reply, 502, "OAUTH_PROVIDER_ERROR");
        assert!(!reply.body.to_string().contains("private-provider-response"));
        assert_problem(
            &callback(&app, "google", &started.state).await,
            400,
            "INVALID_OAUTH_STATE",
        );
        assert_eq!(app.count("SELECT count(*) FROM app_user").await, 0);
    }
}

#[tokio::test]
async fn a_profile_without_a_subject_or_an_address_is_a_provider_error() {
    for info in [
        json!({ "email": "a@example.com", "email_verified": true }),
        json!({ "sub": "1", "email_verified": true }),
    ] {
        let (app, _) = app_with((StatusCode::OK, TOKEN), info).await;
        assert_problem(&sign_in(&app, "google").await, 502, "OAUTH_PROVIDER_ERROR");
        assert_eq!(app.count("SELECT count(*) FROM app_user").await, 0);
    }
}

#[tokio::test]
async fn a_state_belongs_to_its_provider_and_browser() {
    let (app, _) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    let state = start(&app, "google").await.state;

    assert_problem(
        &callback(&app, "yandex", &state).await,
        400,
        "INVALID_OAUTH_STATE",
    );
    let path = format!("/api/v1/auth/oauth/google/callback?code=abc&state={state}");
    assert_problem(&app.get(&path, None).await, 400, "INVALID_OAUTH_STATE");
    assert_problem(
        &app.send_with_cookie(&path, "oauth_state=another").await,
        400,
        "INVALID_OAUTH_STATE",
    );

    // None of the attempts above has spent the state.
    assert_eq!(
        callback(&app, "google", &state).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_state_lives_for_ten_minutes_and_is_then_removed() {
    let (app, _) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    let expired = start(&app, "google").await.state;
    let seconds: i64 = app
        .count("SELECT extract(epoch FROM expires_at - now())::bigint FROM oauth_state")
        .await;
    assert!((590..=600).contains(&seconds), "{seconds}");
    sqlx::query("UPDATE oauth_state SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_problem(
        &callback(&app, "google", &expired).await,
        400,
        "INVALID_OAUTH_STATE",
    );

    start(&app, "google").await;
    hotspot_server::maintenance::run_once(&app.pool, Duration::from_secs(3600))
        .await
        .unwrap();
    assert_eq!(app.count("SELECT count(*) FROM oauth_state").await, 1);
}

#[tokio::test]
async fn concurrent_callbacks_spend_a_state_once() {
    let (app, _) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    let state = start(&app, "google").await.state;
    let (first, second) = tokio::join!(
        callback(&app, "google", &state),
        callback(&app, "google", &state)
    );
    let mut statuses = [first.status.as_u16(), second.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 400]);
}

#[tokio::test]
async fn a_disabled_user_cannot_sign_in_through_a_provider() {
    let (app, _) = app_with((StatusCode::OK, TOKEN), google_account()).await;
    assert_eq!(sign_in(&app, "google").await.status, StatusCode::OK);
    sqlx::query("UPDATE app_user SET enabled = false")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_problem(&sign_in(&app, "google").await, 403, "USER_DISABLED");
}
