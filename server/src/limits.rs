//! Sliding request windows per client address, shared by every API instance through Redis.
//!
//! The limited endpoints fail closed: without Redis they answer with an internal error instead of
//! accepting unmetered requests.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap};
use redis::Script;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::auth::tokens;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::state::AppState;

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

/// Reverse proxies whose `X-Forwarded-For` header is believed, as addresses or CIDR blocks. Without
/// any, forwarded headers are ignored: a client could set them to get a fresh window for every
/// request.
#[derive(Clone, Debug, Default)]
pub struct TrustedProxies(Vec<(IpAddr, u32)>);

impl TrustedProxies {
    /// Reads a comma separated list such as `10.0.0.5, 172.16.0.0/12`.
    pub fn parse(list: &str) -> anyhow::Result<Self> {
        let blocks = list
            .split(',')
            .map(str::trim)
            .filter(|block| !block.is_empty())
            .map(|block| {
                let (address, length) = match block.split_once('/') {
                    Some((address, length)) => (address, Some(length)),
                    None => (block, None),
                };
                let address: IpAddr = address.parse()?;
                let bits = if address.is_ipv4() { 32 } else { 128 };
                let length = length.map_or(Ok(bits), str::parse)?;
                anyhow::ensure!(length <= bits, "prefix of {block} is too long");
                Ok((address, length))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self(blocks))
    }

    pub fn contains(&self, address: IpAddr) -> bool {
        // The host bits are shifted away; a shift by the whole width matches everything.
        let prefix =
            |value: u128, width: u32, length: u32| value.checked_shr(width - length).unwrap_or(0);
        self.0
            .iter()
            .any(|&(block, length)| match (block, address) {
                (IpAddr::V4(block), IpAddr::V4(address)) => {
                    prefix(u128::from(block.to_bits()), 32, length)
                        == prefix(u128::from(address.to_bits()), 32, length)
                }
                (IpAddr::V6(block), IpAddr::V6(address)) => {
                    prefix(block.to_bits(), 128, length) == prefix(address.to_bits(), 128, length)
                }
                _ => false,
            })
    }

    /// The client behind a connection. When the peer is a trusted proxy, it is the rightmost
    /// address of `X-Forwarded-For` that is not one; an unreadable entry ends the search.
    pub fn client(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        let mut client = peer.to_canonical();
        let forwarded: Vec<&str> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .collect();
        for entry in forwarded.iter().rev() {
            if !self.contains(client) {
                break;
            }
            match entry.trim().parse::<IpAddr>() {
                Ok(address) => client = address.to_canonical(),
                Err(_) => break,
            }
        }
        client
    }
}

/// The address a request is counted against.
pub struct ClientIp(pub String);

impl ClientIp {
    /// The peer recorded by the listener, or the client a trusted proxy names; `unknown` when
    /// there is no peer.
    pub fn of(extensions: &Extensions, headers: &HeaderMap, proxies: &TrustedProxies) -> Self {
        let peer = extensions.get::<ConnectInfo<SocketAddr>>();
        Self(peer.map_or_else(
            || "unknown".to_owned(),
            |info| proxies.client(info.0.ip(), headers).to_string(),
        ))
    }
}

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let proxies = &state.config.trusted_proxies;
        Ok(Self::of(&parts.extensions, &parts.headers, proxies))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn client(proxies: &str, peer: &str, forwarded: &[&str]) -> IpAddr {
        let mut headers = HeaderMap::new();
        for value in forwarded {
            headers.append("x-forwarded-for", value.parse().unwrap());
        }
        TrustedProxies::parse(proxies)
            .unwrap()
            .client(address(peer), &headers)
    }

    #[test]
    fn forwarded_headers_of_strangers_are_ignored() {
        assert_eq!(client("", "10.0.0.1", &["1.2.3.4"]), address("10.0.0.1"));
        assert_eq!(
            client("10.0.0.2", "10.0.0.1", &["1.2.3.4"]),
            address("10.0.0.1")
        );
    }

    #[test]
    fn the_rightmost_untrusted_address_behind_a_trusted_proxy_is_the_client() {
        let proxies = "10.0.0.0/8, ::1";
        // The first entry is what the client itself has sent.
        assert_eq!(
            client(proxies, "10.0.0.1", &["9.9.9.9, 1.2.3.4, 10.1.1.1"]),
            address("1.2.3.4")
        );
        assert_eq!(
            client(proxies, "::1", &["1.2.3.4", "10.2.2.2"]),
            address("1.2.3.4")
        );
        assert_eq!(
            client(proxies, "::ffff:10.0.0.1", &["2001:db8::7"]),
            address("2001:db8::7")
        );
        assert_eq!(client(proxies, "10.0.0.1", &[]), address("10.0.0.1"));
        assert_eq!(
            client(proxies, "10.0.0.1", &["1.2.3.4, unknown"]),
            address("10.0.0.1")
        );
    }

    #[test]
    fn blocks_match_by_prefix_and_bad_ones_are_refused() {
        let proxies = TrustedProxies::parse("192.168.1.0/24, 2001:db8::/32").unwrap();
        assert!(proxies.contains(address("192.168.1.200")));
        assert!(!proxies.contains(address("192.168.2.1")));
        assert!(proxies.contains(address("2001:db8:1::1")));
        assert!(!proxies.contains(address("2001:db9::1")));
        assert!(
            TrustedProxies::parse("0.0.0.0/0")
                .unwrap()
                .contains(address("8.8.8.8"))
        );
        for bad in ["10.0.0.0/33", "proxy.local", "10.0.0.0/x"] {
            assert!(TrustedProxies::parse(bad).is_err(), "{bad}");
        }
    }
}
