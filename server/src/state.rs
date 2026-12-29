//! State shared by all request handlers.

use std::sync::Arc;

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
}

impl AppState {
    /// Builds the state; fails when the configured JWT keys cannot be read.
    pub fn new(pool: PgPool, config: Config, mailer: Arc<dyn Mailer>) -> anyhow::Result<Self> {
        let jwt = Arc::new(JwtService::new(&config.jwt)?);
        Ok(Self {
            pool,
            config: Arc::new(config),
            jwt,
            passwords: PasswordHasher::new(),
            mailer,
        })
    }
}
