//! A fresh database and an in-process application for every test.

// Every test file uses its own part of these helpers.
#![allow(dead_code)]

use std::str::FromStr as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use hotspot_server::auth::mail::{Kind, Mailer};
use hotspot_server::config::Config;
use hotspot_server::ports::Ports;
use hotspot_server::state::AppState;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use tower::ServiceExt as _;

pub const PASSWORD: &str = "correct-horse-battery";

/// Remembers the mail instead of sending it.
#[derive(Default)]
pub struct Outbox {
    sent: Mutex<Vec<(String, Kind, String)>>,
    /// Makes every delivery fail.
    pub broken: AtomicBool,
}

impl Outbox {
    /// Tokens sent to the address in this kind of message, oldest first.
    pub fn tokens(&self, email: &str, kind: &str) -> Vec<String> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|mail| mail.0 == email && mail.1.as_str() == kind)
            .map(|mail| mail.2.clone())
            .collect()
    }
}

impl Mailer for Outbox {
    fn send(&self, email: &str, kind: Kind, token: &str) -> anyhow::Result<()> {
        anyhow::ensure!(!self.broken.load(Ordering::SeqCst), "relay is down");
        self.sent
            .lock()
            .unwrap()
            .push((email.into(), kind, token.into()));
        Ok(())
    }
}

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub outbox: Arc<Outbox>,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl TestApp {
    pub async fn start() -> Self {
        Self::start_with(|_| {}).await
    }

    pub async fn start_with(configure: impl FnOnce(&mut Config)) -> Self {
        Self::start_app(configure, Ports::demo()).await
    }

    /// Runs the application with the given data in place of the demo one.
    pub async fn start_with_ports(ports: Ports) -> Self {
        Self::start_app(|_| {}, ports).await
    }

    pub async fn start_app(configure: impl FnOnce(&mut Config), ports: Ports) -> Self {
        let server = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL is not set");
        let options = PgConnectOptions::from_str(&server).unwrap();
        let name = format!("t_{}", uuid::Uuid::new_v4().simple());
        let admin = PgPool::connect_with(options.clone()).await.unwrap();
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;

        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(options.database(&name))
            .await
            .unwrap();
        // Provisioned by the database owner, as ops/compose does; the migrations expect them.
        sqlx::raw_sql(
            "CREATE EXTENSION IF NOT EXISTS postgis; CREATE EXTENSION IF NOT EXISTS pg_trgm",
        )
        .execute(&pool)
        .await
        .unwrap();
        hotspot_server::MIGRATOR.run(&pool).await.unwrap();

        let mut config = Config::with_database(server);
        config.reports_dir = std::env::temp_dir().join(&name);
        config.imports.directory = std::env::temp_dir().join(format!("{name}_imports"));
        config.redis_url = std::env::var("TEST_REDIS_URL").expect("TEST_REDIS_URL is not set");
        // Tests share one Redis, so each one counts its requests under its own keys.
        config.redis_prefix = format!("{name}:");
        configure(&mut config);
        let outbox = Arc::new(Outbox::default());
        let state = AppState::with_ports(pool.clone(), config, outbox.clone(), ports).unwrap();
        Self {
            router: hotspot_server::app(state.clone()),
            state,
            pool,
            outbox,
        }
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<String>,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = request
            .body(body.map_or_else(Body::empty, Body::from))
            .unwrap();
        self.reply(request).await
    }

    /// A GET request that carries a cookie.
    pub async fn send_with_cookie(&self, path: &str, cookie: &str) -> Reply {
        let request = Request::builder()
            .uri(path)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        self.reply(request).await
    }

    pub async fn reply(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        // Mail is delivered after the response, so tests look at the outbox once it has been sent.
        self.state.mail.flush().await;
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    pub async fn post(&self, path: &str, body: Value) -> Reply {
        self.send(Method::POST, path, None, Some(body.to_string()))
            .await
    }

    pub async fn get(&self, path: &str, token: Option<&str>) -> Reply {
        self.send(Method::GET, path, token, None).await
    }

    pub async fn register(&self, email: &str) -> Reply {
        self.post(
            "/api/v1/auth/register",
            json!({ "email": email, "password": PASSWORD }),
        )
        .await
    }

    pub async fn login(&self, email: &str, password: &str) -> Reply {
        self.post(
            "/api/v1/auth/login",
            json!({ "email": email, "password": password }),
        )
        .await
    }

    /// Registers an administrator and returns an access token.
    pub async fn admin_token(&self) -> String {
        self.register("admin@example.com").await;
        sqlx::query(
            "UPDATE app_user SET role = 'ADMIN' WHERE email_normalized = 'admin@example.com'",
        )
        .execute(&self.pool)
        .await
        .unwrap();
        let reply = self.login("admin@example.com", PASSWORD).await;
        reply.body["accessToken"].as_str().unwrap().to_owned()
    }

    pub async fn count(&self, query: &'static str) -> i64 {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// Checks the problem details of a failed request.
pub fn assert_problem(reply: &Reply, status: u16, code: &str) {
    assert_eq!(reply.status.as_u16(), status, "{}", reply.body);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert_eq!(reply.body["code"], code, "{}", reply.body);
    assert_eq!(reply.body["status"], status);
}
