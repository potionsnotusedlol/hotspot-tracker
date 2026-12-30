//! Server entry point.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use hotspot_server::auth::mail::{LoggingMailer, Mailer, SmtpMailer};
use hotspot_server::bot::polling::Bot;
use hotspot_server::config::Config;
use hotspot_server::importing::schedule;
use hotspot_server::importing::worker::ImportWorker;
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

    let import_file = import_argument(std::env::args_os().skip(1))?;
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
    let imports = state.config.imports.clone();
    // A file named on the command line is queued and the process ends.
    if let Some(file) = import_file {
        schedule::submit_file(&state.launcher, &file, imports.dataset, false).await?;
        return Ok(());
    }
    let worker = ImportWorker::new(pool.clone(), state.ports.calculations.clone());
    tokio::spawn(schedule::run_worker(worker, imports.poll));
    let statistics = pool.clone();
    tokio::spawn(schedule::run_on_schedule(
        state.config.statistics_cron.clone(),
        move || {
            let pool = statistics.clone();
            async move { schedule::refresh_statistics(&pool).await }
        },
    ));
    if let (Some(cron), Some(file)) = (imports.cron, imports.file) {
        let launcher = state.launcher.clone();
        tokio::spawn(schedule::run_on_schedule(cron, move || {
            schedule::submit_scheduled_file(launcher.clone(), file.clone(), imports.dataset)
        }));
    }
    tokio::spawn(maintenance::run_forever(pool, retention));
    state.reports.requeue_unfinished().await?;
    tokio::spawn(run_retention_forever(state.reports.clone()));
    if let Some(config) = &state.config.bot {
        tokio::spawn(Bot::start(config).await?.run());
    }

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

/// The file of `--import-csv=PATH` or `--import-csv PATH`; other arguments are refused, so a
/// mistyped option does not start the server instead.
fn import_argument(
    mut arguments: impl Iterator<Item = OsString>,
) -> anyhow::Result<Option<PathBuf>> {
    let Some(first) = arguments.next() else {
        return Ok(None);
    };
    let file = match first.to_str() {
        Some("--import-csv") => arguments.next().map(PathBuf::from),
        Some(argument) => argument.strip_prefix("--import-csv=").map(PathBuf::from),
        None => None,
    };
    match file {
        Some(file) if arguments.next().is_none() && !file.as_os_str().is_empty() => Ok(Some(file)),
        _ => anyhow::bail!("usage: hotspot-server [--import-csv=PATH]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> anyhow::Result<Option<PathBuf>> {
        import_argument(arguments.iter().map(OsString::from))
    }

    #[test]
    fn only_the_import_option_is_understood() {
        let file = Some(PathBuf::from("data/wifi.csv"));
        assert_eq!(parse(&[]).unwrap(), None);
        assert_eq!(parse(&["--import-csv=data/wifi.csv"]).unwrap(), file);
        assert_eq!(parse(&["--import-csv", "data/wifi.csv"]).unwrap(), file);
        for wrong in [
            &["--import-csv"][..],
            &["--import-csv="],
            &["--import_csv=a"],
            &["--import-csv=a", "b"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }
}
