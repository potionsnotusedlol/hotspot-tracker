//! Periodic removal of expired rows.

use std::time::Duration;

use sqlx::PgPool;

use crate::auth::throttle;

const PERIOD: Duration = Duration::from_secs(10 * 60);

/// Deletes expired login counters, link codes and OAuth states once.
pub async fn run_once(pool: &PgPool) -> Result<(), sqlx::Error> {
    throttle::delete_inactive(pool).await?;
    // Codes younger than an hour still count towards the issue limit.
    sqlx::query(
        "DELETE FROM telegram_link_code WHERE created_at <= now() - interval '1 hour' AND expires_at <= now()",
    )
    .execute(pool)
    .await?;
    sqlx::query("DELETE FROM oauth_state WHERE expires_at <= now()")
        .execute(pool)
        .await?;
    Ok(())
}

/// Runs [`run_once`] every ten minutes.
pub async fn run_forever(pool: PgPool) {
    let mut timer = tokio::time::interval(PERIOD);
    loop {
        timer.tick().await;
        if let Err(error) = run_once(&pool).await {
            tracing::warn!(%error, "maintenance failed");
        }
    }
}
