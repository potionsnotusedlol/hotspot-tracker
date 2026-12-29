//! State shared by all request handlers.

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;

use crate::auth::jwt::JwtService;
use crate::auth::mail::{MailQueue, Mailer};
use crate::auth::password::PasswordHasher;
use crate::config::Config;
use crate::importing::launcher::FileImportLauncher;
use crate::limits::RateLimiter;
use crate::ports::Ports;
use crate::reports::excel::ReportWriter;
use crate::reports::service::{self, ReportService, ReportWorker};
use crate::web::session::Sessions;

/// Cheap to clone: everything inside is reference counted.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub jwt: Arc<JwtService>,
    pub passwords: PasswordHasher,
    /// Account mail waiting to be delivered.
    pub mail: MailQueue,
    /// Request limits per client address.
    pub limits: Arc<RateLimiter>,
    /// For calls to external services; redirects are not followed.
    pub http: reqwest::Client,
    /// Data of other modules used by the web pages and reports.
    pub ports: Ports,
    pub reports: Arc<ReportService>,
    /// Accepts files for the import worker.
    pub launcher: Arc<FileImportLauncher>,
    /// Browser sessions of the web pages.
    pub sessions: Arc<Sessions>,
}

impl AppState {
    /// Builds the state with the demo ports, see [`Self::with_ports`].
    pub fn new(pool: PgPool, config: Config, mailer: Arc<dyn Mailer>) -> anyhow::Result<Self> {
        Self::with_ports(pool, config, mailer, Ports::demo())
    }

    /// Builds the state and starts the report and mail workers, so it must be called inside a
    /// Tokio runtime. Fails when the configured JWT keys or the Redis address cannot be read.
    pub fn with_ports(
        pool: PgPool,
        config: Config,
        mailer: Arc<dyn Mailer>,
        ports: Ports,
    ) -> anyhow::Result<Self> {
        let jwt = Arc::new(JwtService::new(&config.jwt)?);
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let (reports, queue) = ReportService::new(pool.clone());
        let worker = ReportWorker::new(
            pool.clone(),
            ReportWriter::new(&ports),
            std::path::absolute(&config.reports_dir)?,
        );
        service::spawn_workers(queue, Arc::new(worker));
        let limits = Arc::new(RateLimiter::new(&config.redis_url, &config.redis_prefix)?);
        let launcher = Arc::new(FileImportLauncher::new(
            pool.clone(),
            std::path::absolute(&config.imports.directory)?,
            config.imports.max_bytes,
            ports.calculations.clone(),
        ));
        Ok(Self {
            reports: Arc::new(reports),
            launcher,
            sessions: Arc::default(),
            ports,
            http,
            pool,
            config: Arc::new(config),
            jwt,
            passwords: PasswordHasher::new(),
            mail: MailQueue::start(mailer),
            limits,
        })
    }
}
