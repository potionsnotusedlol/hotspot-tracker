//! Refresh tokens with rotation and reuse detection (FR-AUTH-02).

use chrono::{DateTime, Utc};
use sqlx::{PgExecutor, PgPool};
use std::time::Duration;
use uuid::Uuid;

use crate::auth::tokens;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::users::{self, User};

/// A successful rotation: the new token and its owner.
pub struct Rotated {
    pub raw_token: String,
    pub user: User,
}

fn invalid() -> ApiError {
    ApiError::new(
        401,
        ErrorCode::InvalidRefreshToken,
        "Refresh token is invalid.",
    )
}

async fn insert(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    family_id: Uuid,
    ttl: Duration,
) -> Result<(Uuid, String), sqlx::Error> {
    let raw = tokens::generate();
    let now = Utc::now();
    let id = sqlx::query_scalar(
        "INSERT INTO refresh_token (user_id, token_hash, family_id, issued_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(user_id)
    .bind(tokens::hash(&raw))
    .bind(family_id)
    .bind(now)
    .bind(now + ttl)
    .fetch_one(executor)
    .await?;
    Ok((id, raw))
}

/// Starts a new token family.
pub async fn issue(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    ttl: Duration,
) -> ApiResult<String> {
    let (_, raw) = insert(executor, user_id, Uuid::new_v4(), ttl).await?;
    Ok(raw)
}

/// Exchanges a token for the next one of its family.
///
/// Presenting a used token revokes the whole family; that revocation is committed although the
/// call fails.
pub async fn rotate(pool: &PgPool, raw: Option<&str>, ttl: Duration) -> ApiResult<Rotated> {
    let raw = raw
        .filter(|raw| !raw.trim().is_empty())
        .ok_or_else(invalid)?;
    let hash = tokens::hash(raw);
    let mut tx = pool.begin().await?;
    // The account is locked before the token, in the same order as a password reset.
    let owner: Uuid = sqlx::query_scalar("SELECT user_id FROM refresh_token WHERE token_hash = $1")
        .bind(&hash)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(invalid)?;
    let user = users::find_for_update(&mut *tx, owner)
        .await?
        .ok_or_else(invalid)?;
    #[derive(sqlx::FromRow)]
    struct Current {
        id: Uuid,
        family_id: Uuid,
        expires_at: DateTime<Utc>,
        used_at: Option<DateTime<Utc>>,
        revoked_at: Option<DateTime<Utc>>,
    }
    let current: Current = sqlx::query_as(
        "SELECT id, family_id, expires_at, used_at, revoked_at FROM refresh_token \
         WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(invalid)?;

    let now = Utc::now();
    if current.revoked_at.is_some() || current.expires_at < now {
        return Err(invalid());
    }
    if current.used_at.is_some() {
        revoke_family_by_id(&mut *tx, current.family_id).await?;
        tx.commit().await?;
        return Err(ApiError::new(
            401,
            ErrorCode::RefreshTokenReused,
            "Refresh token has already been used. The token family was revoked.",
        ));
    }
    if !user.enabled {
        return Err(ApiError::new(
            403,
            ErrorCode::UserDisabled,
            "User is disabled.",
        ));
    }
    let (next_id, raw_token) = insert(&mut *tx, user.id, current.family_id, ttl).await?;
    sqlx::query("UPDATE refresh_token SET used_at = $2, replaced_by = $3 WHERE id = $1")
        .bind(current.id)
        .bind(now)
        .bind(next_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Rotated { raw_token, user })
}

async fn revoke_family_by_id(
    executor: impl PgExecutor<'_>,
    family_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE refresh_token SET revoked_at = now() WHERE family_id = $1 AND revoked_at IS NULL",
    )
    .bind(family_id)
    .execute(executor)
    .await?;
    Ok(())
}

/// Revokes the family of the token. Unknown and blank tokens are ignored, so logout is idempotent.
pub async fn revoke_family(pool: &PgPool, raw: Option<&str>) -> ApiResult<()> {
    let Some(raw) = raw.filter(|raw| !raw.trim().is_empty()) else {
        return Ok(());
    };
    let family: Option<Uuid> =
        sqlx::query_scalar("SELECT family_id FROM refresh_token WHERE token_hash = $1")
            .bind(tokens::hash(raw))
            .fetch_optional(pool)
            .await?;
    if let Some(family) = family {
        revoke_family_by_id(pool, family).await?;
    }
    Ok(())
}

pub async fn revoke_all_for_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE refresh_token SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(executor)
    .await?;
    Ok(())
}
