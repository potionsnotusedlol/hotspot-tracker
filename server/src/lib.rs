//! Wi-Fi Moscow (LineAccess) server: web pages and REST API over PostgreSQL.

pub mod admin;
pub mod audit;
pub mod auth;
pub mod config;
pub mod domain;
pub mod error;
pub mod extract;
pub mod importing;
pub mod limits;
pub mod maintenance;
pub mod ports;
pub mod reports;
pub mod security;
pub mod services;
pub mod state;
pub mod users;
pub mod web;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use state::AppState;
use tower_http::trace::TraceLayer;

/// Database migrations embedded into the binary.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Builds the application router with all routes and error rendering.
pub fn app(state: AppState) -> Router {
    let api = Router::new()
        .route("/actuator/health", get(health))
        .nest("/api/v1/auth", auth::routes::router(&state))
        .nest("/api/v1/admin", admin::router());
    web::router(&state)
        .merge(api)
        .layer(axum::middleware::from_fn(error::render_problems))
        .layer(axum::middleware::from_fn(web::security_headers))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Down when the database or Redis does not answer; the mail relay is optional and not checked.
async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let database = sqlx::query("SELECT 1").execute(&state.pool).await;
    if let Err(error) = &database {
        tracing::warn!(%error, "database health check failed");
    }
    let redis = state.limits.ping().await;
    if let Err(error) = &redis {
        tracing::warn!(%error, "Redis health check failed");
    }
    let (status, name) = if database.is_ok() && redis.is_ok() {
        (StatusCode::OK, "UP")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "DOWN")
    };
    (status, Json(serde_json::json!({ "status": name })))
}
