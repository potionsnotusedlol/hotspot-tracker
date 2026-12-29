//! Wi-Fi Moscow (LineAccess) server: REST API over PostgreSQL.

pub mod admin;
pub mod audit;
pub mod auth;
pub mod config;
pub mod error;
pub mod extract;
pub mod importing;
pub mod maintenance;
pub mod ports;
pub mod reports;
pub mod security;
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

use crate::error::{ApiError, ErrorCode};

/// Database migrations embedded into the binary.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Builds the application router with all routes and error rendering.
pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/actuator/health", get(health))
        .nest("/api/v1/auth", auth::routes::router())
        .nest("/api/v1/admin", admin::router())
        .fallback(not_found)
        .layer(axum::middleware::from_fn(error::render_problems))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "status": "UP" }))),
        Err(error) => {
            tracing::warn!(%error, "database health check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({ "status": "DOWN" })),
            )
        }
    }
}

async fn not_found() -> ApiError {
    ApiError::new(404, ErrorCode::NotFound, "Resource not found.")
}
