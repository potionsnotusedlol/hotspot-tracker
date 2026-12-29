//! Server entry point.

use std::net::SocketAddr;
use std::sync::Arc;

use hotspot_server::auth::mail::{LoggingMailer, Mailer, SmtpMailer};
use hotspot_server::config::Config;
use hotspot_server::maintenance;
use hotspot_server::reports::service::run_retention_forever;
use hotspot_server::state::AppState;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection as _, PgConnection};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config = Config::from_env()?;
    let mut migration = PgConnection::connect_with(&config.migration_options()?).await?;
    hotspot_server::MIGRATOR.run(&mut migration).await?;
    migration.close().await?;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect_with(config.connect_options()?)
        .await?;

    let port = config.port;
    let mailer: Arc<dyn Mailer> = if config.mail.host.is_empty() {
        Arc::new(LoggingMailer)
    } else {
        Arc::new(SmtpMailer::new(&config.mail)?)
    };
    let retention = config.audit_retention;
    let state = AppState::new(pool.clone(), config, mailer)?;
    tokio::spawn(maintenance::run_forever(pool, retention));
    state.reports.requeue_unfinished().await?;
    tokio::spawn(run_retention_forever(state.reports.clone()));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!(port, "server started");
    // The request limits need the address of the peer.
    let app = hotspot_server::app(state).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
