//! State shared by all request handlers.

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;

use crate::auth::jwt::JwtService;
use crate::auth::mail::Mailer;
use crate::auth::password::PasswordHasher;
use crate::config::Config;

/// Cheap to clone: everything inside is reference counted.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub jwt: Arc<JwtService>,
    pub passwords: PasswordHasher,
    pub mailer: Arc<dyn Mailer>,
    /// For calls to external services; redirects are not followed.
    pub http: reqwest::Client,
}

impl AppState {
    /// Builds the state; fails when the configured JWT keys cannot be read.
    pub fn new(pool: PgPool, config: Config, mailer: Arc<dyn Mailer>) -> anyhow::Result<Self> {
        let jwt = Arc::new(JwtService::new(&config.jwt)?);
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            pool,
            config: Arc::new(config),
            jwt,
            passwords: PasswordHasher::new(),
            mailer,
        })
    }
}
