//! Settings read from environment variables.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use anyhow::Context;
use cron::Schedule;
use sqlx::postgres::PgConnectOptions;

use crate::importing::dataset::Dataset;
use crate::importing::launcher;
use crate::importing::schedule::parse_cron;
use crate::limits::TrustedProxies;
use crate::load;
use crate::services::load::ModelParamValues;

const DAY: u64 = 24 * 60 * 60;
const STATISTICS_CRON: &str = "0 0 3 * * *";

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

/// One OAuth client registration and the endpoints of its provider.
#[derive(Clone, Debug, Default)]
pub struct OauthClient {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub authorize_url: String,
    pub token_url: String,
    pub user_info_url: String,
    pub scope: String,
}

impl OauthClient {
    /// A provider without credentials is reported as not configured.
    pub fn is_configured(&self) -> bool {
        [&self.client_id, &self.client_secret, &self.redirect_uri]
            .iter()
            .all(|value| !value.trim().is_empty())
    }
}

/// Sign-in providers (FR-AUTH-03).
#[derive(Clone, Debug)]
pub struct OauthConfig {
    pub google: OauthClient,
    pub yandex: OauthClient,
}

impl Default for OauthConfig {
    fn default() -> Self {
        let redirect =
            |provider: &str| format!("http://localhost:8080/api/v1/auth/oauth/{provider}/callback");
        Self {
            google: OauthClient {
                redirect_uri: redirect("google"),
                authorize_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
                token_url: "https://oauth2.googleapis.com/token".into(),
                user_info_url: "https://openidconnect.googleapis.com/v1/userinfo".into(),
                scope: "openid email".into(),
                ..OauthClient::default()
            },
            yandex: OauthClient {
                redirect_uri: redirect("yandex"),
                authorize_url: "https://oauth.yandex.ru/authorize".into(),
                token_url: "https://oauth.yandex.ru/token".into(),
                user_info_url: "https://login.yandex.ru/info?format=json".into(),
                ..OauthClient::default()
            },
        }
    }
}

/// SMTP relay for account mail. An empty host keeps mail out of the network.
#[derive(Clone, Debug)]
pub struct MailConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    /// Sender address, required when the host is set.
    pub from: String,
    pub auth: bool,
    pub starttls: bool,
    /// Implicit TLS, usually on port 465.
    pub ssl: bool,
}

impl Default for MailConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 587,
            username: String::new(),
            password: String::new(),
            from: String::new(),
            auth: true,
            starttls: true,
            ssl: false,
        }
    }
}

/// Import of CSV files (FR-IMP-10).
#[derive(Clone, Debug)]
pub struct ImportConfig {
    /// Where the copies of accepted files are kept.
    pub directory: PathBuf,
    /// The largest accepted file.
    pub max_bytes: u64,
    /// Pause between the rounds of the worker.
    pub poll: Duration,
    /// Local file that the schedule queues.
    pub file: Option<PathBuf>,
    /// Data set of the local file, of the command line too.
    pub dataset: Dataset,
    /// Absent switches the scheduled import off.
    pub cron: Option<Schedule>,
}

impl Default for ImportConfig {
    fn default() -> Self {
        Self {
            directory: PathBuf::from("../var/imports"),
            max_bytes: launcher::LIMIT,
            poll: Duration::from_secs(10),
            file: None,
            dataset: Dataset::AccessPoints,
            cron: None,
        }
    }
}

/// The Telegram bot of the server (FR-TG-01).
#[derive(Clone)]
pub struct BotConfig {
    pub token: String,
    /// Messages of one chat answered within a minute (FR-TG-09).
    pub rate_limit: u32,
    /// Address of the Bot API; tests put their own here.
    pub api_url: String,
}

impl BotConfig {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            rate_limit: 20,
            api_url: "https://api.telegram.org".into(),
        }
    }
}

/// Leaves the token out.
impl std::fmt::Debug for BotConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BotConfig")
            .field("rate_limit", &self.rate_limit)
            .field("api_url", &self.api_url)
            .finish_non_exhaustive()
    }
}

/// All server settings.
#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    /// Replaces the user of `database_url`, so that a password needs no URL escaping.
    pub database_user: Option<String>,
    pub database_password: Option<String>,
    /// Role that runs the migrations (NFR-SEC-05); the role of the application when absent.
    pub migration_user: Option<String>,
    pub migration_password: Option<String>,
    pub port: u16,
    pub jwt: JwtConfig,
    pub lockout: LockoutConfig,
    pub require_email_verification: bool,
    pub oauth: OauthConfig,
    /// Where generated Excel reports are stored.
    pub reports_dir: PathBuf,
    /// Shared by the request limits of all instances.
    pub redis_url: String,
    /// Put in front of every Redis key, so that several installations can share one Redis.
    pub redis_prefix: String,
    pub mail: MailConfig,
    /// Proxies that may name the client for the request limits.
    pub trusted_proxies: TrustedProxies,
    /// Parameters of the load model in force until an ADMIN changes them (FR-LOAD-04).
    pub load_defaults: ModelParamValues,
    /// Audit entries older than this are deleted.
    pub audit_retention: Duration,
    pub imports: ImportConfig,
    /// When the Wi-Fi statistics of the administrative areas are refreshed, Moscow time.
    pub statistics_cron: Schedule,
    /// Absent switches the Telegram bot off. Only one running instance may have it: Telegram gives
    /// the updates of one token to one consumer.
    pub bot: Option<BotConfig>,
}

impl Config {
    /// Settings with default values for everything except the database.
    pub fn with_database(database_url: impl Into<String>) -> Self {
        Self {
            database_url: database_url.into(),
            database_user: None,
            database_password: None,
            migration_user: None,
            migration_password: None,
            port: 8080,
            jwt: JwtConfig::default(),
            lockout: LockoutConfig::default(),
            require_email_verification: false,
            oauth: OauthConfig::default(),
            reports_dir: PathBuf::from("../var/reports"),
            redis_url: "redis://127.0.0.1:6379".into(),
            redis_prefix: String::new(),
            mail: MailConfig::default(),
            trusted_proxies: TrustedProxies::default(),
            load_defaults: load::defaults(),
            audit_retention: Duration::from_secs(90 * DAY),
            imports: ImportConfig::default(),
            statistics_cron: parse_cron(STATISTICS_CRON).expect("the default schedule is valid"),
            bot: None,
        }
    }

    /// Reads the settings; `DATABASE_URL` is required.
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = var("DATABASE_URL").context("DATABASE_URL is not set")?;
        let mut config = Self::with_database(database_url);
        config.database_user = var("DATABASE_USER");
        config.database_password = var("DATABASE_PASSWORD");
        config.migration_user = var("DATABASE_MIGRATION_USER");
        config.migration_password = var("DATABASE_MIGRATION_PASSWORD");
        if let Some(port) = parsed("SERVER_PORT")? {
            config.port = port;
        }
        if let Some(directory) = var("REPORTS_DIR") {
            config.reports_dir = directory.into();
        }
        if let Some(url) = var("REDIS_URL") {
            config.redis_url = url;
        }
        if let Some(days) = parsed::<u64>("AUDIT_RETENTION_DAYS")? {
            config.audit_retention = Duration::from_secs(days.saturating_mul(DAY));
        }
        config.mail = mail_from_env()?;
        if let Some(list) = var("TRUSTED_PROXIES") {
            config.trusted_proxies =
                TrustedProxies::parse(&list).context("TRUSTED_PROXIES has an invalid value")?;
        }
        if let Some(json) = var("LOAD_MODEL_DEFAULTS") {
            config.load_defaults =
                serde_json::from_str(&json).context("LOAD_MODEL_DEFAULTS has an invalid value")?;
            let wrong = load::violations(&config.load_defaults);
            anyhow::ensure!(
                wrong.is_empty(),
                "LOAD_MODEL_DEFAULTS is out of bounds: {wrong:?}"
            );
        }
        config.imports = imports_from_env()?;
        if let Some(expression) = var("STATISTICS_CRON") {
            config.statistics_cron =
                parse_cron(&expression).context("STATISTICS_CRON has an invalid value")?;
        }
        config.bot = bot_from_env()?;
        config.jwt.private_key = var("JWT_PRIVATE_KEY");
        config.jwt.public_key = var("JWT_PUBLIC_KEY");
        if let Some(value) = parsed("REQUIRE_EMAIL_VERIFICATION")? {
            config.require_email_verification = value;
        }
        for (prefix, client) in [
            ("GOOGLE", &mut config.oauth.google),
            ("YANDEX", &mut config.oauth.yandex),
        ] {
            client.client_id = var(&format!("{prefix}_CLIENT_ID")).unwrap_or_default();
            client.client_secret = var(&format!("{prefix}_CLIENT_SECRET")).unwrap_or_default();
            if let Some(uri) = var(&format!("{prefix}_REDIRECT_URI")) {
                client.redirect_uri = uri;
            }
        }
        Ok(config)
    }

    /// Connection settings of the application itself.
    pub fn connect_options(&self) -> anyhow::Result<PgConnectOptions> {
        let mut options: PgConnectOptions = self
            .database_url
            .parse()
            .context("DATABASE_URL has an invalid value")?;
        if let Some(user) = &self.database_user {
            options = options.username(user);
        }
        if let Some(password) = &self.database_password {
            options = options.password(password);
        }
        Ok(options)
    }

    /// Connection settings for the migrations.
    pub fn migration_options(&self) -> anyhow::Result<PgConnectOptions> {
        let mut options = self.connect_options()?;
        if let Some(user) = &self.migration_user {
            let password = self.migration_password.as_deref().unwrap_or_default();
            options = options.username(user).password(password);
        }
        Ok(options)
    }
}

fn imports_from_env() -> anyhow::Result<ImportConfig> {
    let mut imports = ImportConfig::default();
    if let Some(directory) = var("IMPORTS_DIR") {
        imports.directory = directory.into();
    }
    if let Some(milliseconds) = parsed("IMPORT_POLL_MS")? {
        anyhow::ensure!(milliseconds > 0, "IMPORT_POLL_MS must be positive");
        imports.poll = Duration::from_millis(milliseconds);
    }
    imports.file = var("IMPORT_FILE").map(PathBuf::from);
    if let Some(name) = var("IMPORT_DATASET") {
        imports.dataset = Dataset::parse(&name).context("IMPORT_DATASET has an invalid value")?;
    }
    // A single dash switches the schedule off.
    if let Some(expression) = var("IMPORT_CRON").filter(|value| value != "-") {
        anyhow::ensure!(imports.file.is_some(), "IMPORT_CRON needs IMPORT_FILE");
        imports.cron = Some(parse_cron(&expression).context("IMPORT_CRON has an invalid value")?);
    }
    Ok(imports)
}

fn bot_from_env() -> anyhow::Result<Option<BotConfig>> {
    if !parsed("TELEGRAM_BOT_ENABLED")?.unwrap_or(false) {
        return Ok(None);
    }
    let token = var("TELEGRAM_BOT_TOKEN").context("set TELEGRAM_BOT_TOKEN to run the bot")?;
    let mut bot = BotConfig::new(token.trim());
    if let Some(limit) = parsed("TELEGRAM_BOT_RATE_LIMIT")? {
        anyhow::ensure!(limit >= 1, "TELEGRAM_BOT_RATE_LIMIT must be at least 1");
        bot.rate_limit = limit;
    }
    Ok(Some(bot))
}

fn mail_from_env() -> anyhow::Result<MailConfig> {
    let mut mail = MailConfig::default();
    for (name, value) in [
        ("MAIL_HOST", &mut mail.host),
        ("MAIL_USERNAME", &mut mail.username),
        ("MAIL_PASSWORD", &mut mail.password),
        ("MAIL_FROM", &mut mail.from),
    ] {
        *value = var(name).unwrap_or_default();
    }
    if let Some(port) = parsed("MAIL_PORT")? {
        mail.port = port;
    }
    for (name, value) in [
        ("MAIL_AUTH", &mut mail.auth),
        ("MAIL_STARTTLS", &mut mail.starttls),
        ("MAIL_SSL", &mut mail.ssl),
    ] {
        if let Some(enabled) = parsed(name)? {
            *value = enabled;
        }
    }
    Ok(mail)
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
