//! Settings read from environment variables.

use std::str::FromStr;
use std::time::Duration;

use anyhow::Context;

/// Access and refresh token settings (FR-AUTH-02).
#[derive(Clone, Debug)]
pub struct JwtConfig {
    pub issuer: String,
    pub audience: String,
    pub access_ttl: Duration,
    pub refresh_ttl: Duration,
    /// PKCS#8 key, PEM or bare base64. Empty together with `public_key` means an ephemeral pair.
    pub private_key: Option<String>,
    /// X.509 SubjectPublicKeyInfo, PEM or bare base64.
    pub public_key: Option<String>,
}

impl Default for JwtConfig {
    fn default() -> Self {
        Self {
            issuer: "hotspot-tracker".into(),
            audience: "hotspot-tracker-api".into(),
            access_ttl: Duration::from_secs(15 * 60),
            refresh_ttl: Duration::from_secs(30 * 24 * 60 * 60),
            private_key: None,
            public_key: None,
        }
    }
}

/// Temporary lock after repeated failed logins (FR-AUTH-06).
#[derive(Clone, Copy, Debug)]
pub struct LockoutConfig {
    pub max_attempts: i32,
    pub lock_duration: Duration,
}

impl Default for LockoutConfig {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            lock_duration: Duration::from_secs(15 * 60),
        }
    }
}

/// All server settings.
#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub port: u16,
    pub jwt: JwtConfig,
    pub lockout: LockoutConfig,
    pub require_email_verification: bool,
}

impl Config {
    /// Settings with default values for everything except the database.
    pub fn with_database(database_url: impl Into<String>) -> Self {
        Self {
            database_url: database_url.into(),
            port: 8080,
            jwt: JwtConfig::default(),
            lockout: LockoutConfig::default(),
            require_email_verification: false,
        }
    }

    /// Reads the settings; `DATABASE_URL` is required.
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = var("DATABASE_URL").context("DATABASE_URL is not set")?;
        let mut config = Self::with_database(database_url);
        if let Some(port) = parsed("SERVER_PORT")? {
            config.port = port;
        }
        config.jwt.private_key = var("JWT_PRIVATE_KEY");
        config.jwt.public_key = var("JWT_PUBLIC_KEY");
        if let Some(value) = parsed("REQUIRE_EMAIL_VERIFICATION")? {
            config.require_email_verification = value;
        }
        Ok(config)
    }
}

/// Returns the variable if it is set and not blank.
fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn parsed<T>(name: &str) -> anyhow::Result<Option<T>>
where
    T: FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    var(name)
        .map(|value| {
            value
                .parse()
                .with_context(|| format!("{name} has an invalid value"))
        })
        .transpose()
}
