//! Temporary lock of an email address after repeated failed logins (FR-AUTH-06).
//!
//! The key is the normalized address, registered or not, so the lock does not reveal accounts.

use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};

use crate::config::LockoutConfig;
use crate::error::{ApiError, ApiResult, ErrorCode};

const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);
const CLEANUP_PERIOD: Duration = Duration::from_secs(60 * 60);

fn locked(until: DateTime<Utc>) -> ApiError {
    let remaining = (until - Utc::now()).to_std().unwrap_or_default();
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    let mut error = ApiError::new(
        429,
        ErrorCode::LoginLocked,
        "Too many login attempts. Try again later.",
    );
    error.retry_after_seconds = Some(seconds.max(1));
    error
}

/// Fails with `login_locked` while the address is locked.
pub async fn check_allowed(pool: &PgPool, email: &str) -> ApiResult<()> {
    let until: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT locked_until FROM login_throttle WHERE email_normalized = $1 AND locked_until > now()",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    until.map_or(Ok(()), |until| Err(locked(until)))
}

async fn row_for_update(
    conn: &mut PgConnection,
    email: &str,
) -> Result<Option<(i32, Option<DateTime<Utc>>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT failed_count, locked_until FROM login_throttle WHERE email_normalized = $1 FOR UPDATE",
    )
    .bind(email)
    .fetch_optional(conn)
    .await
}

/// Counts a failed attempt and fails with `login_locked` once the limit is reached.
pub async fn on_failure(pool: &PgPool, email: &str, config: LockoutConfig) -> ApiResult<()> {
    let mut tx = pool.begin().await?;
    // The no-op update locks the row, so concurrent failures are counted one by one.
    sqlx::query(
        "INSERT INTO login_throttle (email_normalized, failed_count) VALUES ($1, 0) \
         ON CONFLICT (email_normalized) DO UPDATE SET failed_count = login_throttle.failed_count",
    )
    .bind(email)
    .execute(&mut *tx)
    .await?;
    let (mut failed, mut until) = row_for_update(&mut tx, email)
        .await?
        .ok_or_else(|| ApiError::internal("login throttle row was not created"))?;

    let now = Utc::now();
    if let Some(end) = until {
        if end > now {
            return Err(locked(end));
        }
        failed = 0;
        until = None;
    }
    failed += 1;
    if failed >= config.max_attempts {
        failed = 0;
        until = Some(now + config.lock_duration);
    }
    sqlx::query(
        "UPDATE login_throttle SET failed_count = $2, locked_until = $3, updated_at = $4 \
         WHERE email_normalized = $1",
    )
    .bind(email)
    .bind(failed)
    .bind(until)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    until.map_or(Ok(()), |until| Err(locked(until)))
}

/// Forgets the failures; refuses the login if a concurrent attempt has just locked the address.
pub async fn on_success(pool: &PgPool, email: &str) -> ApiResult<()> {
    let mut tx = pool.begin().await?;
    if let Some((_, until)) = row_for_update(&mut tx, email).await? {
        if let Some(until) = until.filter(|until| *until > Utc::now()) {
            return Err(locked(until));
        }
        sqlx::query("DELETE FROM login_throttle WHERE email_normalized = $1")
            .bind(email)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Deletes counters that have been idle for a day and are not locked.
pub async fn delete_inactive(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM login_throttle WHERE updated_at <= $1 AND (locked_until IS NULL OR locked_until <= now())",
    )
    .bind(Utc::now() - RETENTION)
    .execute(pool)
    .await?;
    Ok(())
}

/// Runs [`delete_inactive`] every hour.
pub async fn cleanup_forever(pool: PgPool) {
    let mut timer = tokio::time::interval(CLEANUP_PERIOD);
    loop {
        timer.tick().await;
        if let Err(error) = delete_inactive(&pool).await {
            tracing::warn!(%error, "could not delete inactive login counters");
        }
    }
}
