//! Sliding request windows per client address, shared by every API instance through Redis.
//!
//! The limited endpoints fail closed: without Redis they answer with an internal error instead of
//! accepting unmetered requests.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::Extensions;
use axum::http::request::Parts;
use redis::Script;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::auth::tokens;
use crate::error::{ApiError, ApiResult, ErrorCode};

const TIMEOUT: Duration = Duration::from_secs(3);

/// Drops the requests that left the window, then either records this one or returns the number of
/// seconds until the oldest one leaves.
const WINDOW_SCRIPT: &str = r"
local key = KEYS[1]
local window = tonumber(ARGV[1])
local limit = tonumber(ARGV[2])
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
redis.call('ZREMRANGEBYSCORE', key, '-inf', now - window)
if redis.call('ZCARD', key) >= limit then
    local oldest = redis.call('ZRANGE', key, 0, 0, 'WITHSCORES')
    return math.max(1, math.ceil((tonumber(oldest[2]) + window - now) / 1000))
end
redis.call('ZADD', key, now, ARGV[3])
redis.call('PEXPIRE', key, window)
return 0
";

/// How many requests one client may send in a window.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    /// Part of the Redis key that keeps the counters of different operations apart.
    pub name: &'static str,
    pub limit: u32,
    pub window: Duration,
}

/// The Redis connection is opened on first use, so the server starts without Redis.
pub struct RateLimiter {
    client: redis::Client,
    connection: OnceCell<ConnectionManager>,
    prefix: String,
    script: Script,
}

impl RateLimiter {
    /// Fails only when the address cannot be parsed. `prefix` is put in front of every key.
    pub fn new(url: &str, prefix: &str) -> anyhow::Result<Self> {
        Ok(Self {
            client: redis::Client::open(url)?,
            connection: OnceCell::new(),
            prefix: prefix.to_owned(),
            script: Script::new(WINDOW_SCRIPT),
        })
    }

    async fn connection(&self) -> redis::RedisResult<ConnectionManager> {
        let config = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(TIMEOUT))
            .set_response_timeout(Some(TIMEOUT))
            .set_number_of_retries(1);
        self.connection
            .get_or_try_init(|| ConnectionManager::new_with_config(self.client.clone(), config))
            .await
            .cloned()
    }

    /// Whether Redis answers, for the health check.
    pub async fn ping(&self) -> redis::RedisResult<()> {
        let mut connection = self.connection().await?;
        redis::cmd("PING").query_async(&mut connection).await
    }

    /// Counts a request of the client, or fails with `rate_limit` and the delay until the next one.
    pub async fn check(&self, rule: Rule, client: &str) -> ApiResult<()> {
        let key = format!(
            "{}auth:{}:ip:{}",
            self.prefix,
            rule.name,
            tokens::hash(client)
        );
        let unavailable =
            |error: redis::RedisError| ApiError::internal(format!("request limit: {error}"));
        let mut connection = self.connection().await.map_err(unavailable)?;
        let delay: u64 = self
            .script
            .key(key)
            .arg(u64::try_from(rule.window.as_millis()).unwrap_or(u64::MAX))
            .arg(rule.limit)
            .arg(Uuid::new_v4().to_string())
            .invoke_async(&mut connection)
            .await
            .map_err(unavailable)?;
        if delay == 0 {
            return Ok(());
        }
        let mut error = ApiError::new(429, ErrorCode::RateLimit, "Retry the request later.");
        error.retry_after_seconds = Some(delay);
        Err(error)
    }
}

/// The address of the connected peer. Forwarded headers are not trusted: a client could set them
/// to get a fresh window for every request.
pub struct ClientIp(pub String);

impl ClientIp {
    /// The address recorded by the listener, or `unknown` when there is none.
    pub fn of(extensions: &Extensions) -> Self {
        let address = extensions.get::<ConnectInfo<SocketAddr>>();
        Self(address.map_or_else(|| "unknown".to_owned(), |info| info.0.ip().to_string()))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::of(&parts.extensions))
    }
}
