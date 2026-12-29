//! Server entry point.

use std::sync::Arc;

use hotspot_server::auth::mail::LoggingMailer;
use hotspot_server::config::Config;
use hotspot_server::maintenance;
use hotspot_server::reports::service::run_retention_forever;
use hotspot_server::state::AppState;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config = Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await?;
    hotspot_server::MIGRATOR.run(&pool).await?;

    let port = config.port;
    let state = AppState::new(pool.clone(), config, Arc::new(LoggingMailer))?;
    tokio::spawn(maintenance::run_forever(pool));
    state.reports.requeue_unfinished().await?;
    tokio::spawn(run_retention_forever(state.reports.clone()));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!(port, "server started");
    axum::serve(listener, hotspot_server::app(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
