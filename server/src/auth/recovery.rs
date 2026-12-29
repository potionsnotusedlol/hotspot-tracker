//! Email confirmation and password reset (FR-AUTH-07).

use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::auth::{refresh, tokens, validation};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::state::AppState;
use crate::users::{self, User};

const VERIFY_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const RESET_TTL: Duration = Duration::from_secs(60 * 60);
const RESETS_PER_HOUR: i64 = 3;
const TOKEN_MAX_LENGTH: usize = 128;
const EMAIL_MAX_LENGTH: usize = 254;

#[derive(Clone, Copy)]
enum Purpose {
    Verify,
    Reset,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Self::Verify => "VERIFY",
            Self::Reset => "RESET",
        }
    }
}

#[derive(sqlx::FromRow)]
struct TokenRow {
    id: Uuid,
    user_id: Uuid,
    purpose: String,
    expires_at: DateTime<Utc>,
    used_at: Option<DateTime<Utc>>,
}

fn invalid() -> ApiError {
    ApiError::new(400, ErrorCode::InvalidEmailToken, "Email token is invalid.")
}

/// Replaces the unused tokens of this purpose with a new one.
async fn issue(
    conn: &mut PgConnection,
    user_id: Uuid,
    purpose: Purpose,
    ttl: Duration,
) -> ApiResult<String> {
    let now = Utc::now();
    sqlx::query(
        "UPDATE email_token SET used_at = $3 WHERE user_id = $1 AND purpose = $2 AND used_at IS NULL",
    )
    .bind(user_id)
    .bind(purpose.as_str())
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let raw = tokens::generate();
    sqlx::query(
        "INSERT INTO email_token (user_id, purpose, token_hash, expires_at, issued_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(purpose.as_str())
    .bind(tokens::hash(&raw))
    .bind(now + ttl)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(raw)
}

/// Marks the token used and returns its owner, who must still be enabled.
async fn consume(conn: &mut PgConnection, raw: Option<&str>, purpose: Purpose) -> ApiResult<User> {
    let raw = raw
        .filter(|raw| raw.len() <= TOKEN_MAX_LENGTH)
        .ok_or_else(|| {
            ApiError::new(
                400,
                ErrorCode::ValidationFailed,
                "Token is required and must be at most 128 characters.",
            )
        })?;
    if raw.trim().is_empty() {
        return Err(invalid());
    }
    let row: Option<TokenRow> = sqlx::query_as(
        "SELECT id, user_id, purpose, expires_at, used_at FROM email_token WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(tokens::hash(raw))
    .fetch_optional(&mut *conn)
    .await?;
    let TokenRow {
        id,
        user_id,
        expires_at,
        used_at,
        ..
    } = row
        .filter(|row| row.purpose == purpose.as_str())
        .ok_or_else(invalid)?;
    let now = Utc::now();
    if used_at.is_some() || expires_at <= now {
        return Err(invalid());
    }
    sqlx::query("UPDATE email_token SET used_at = $2 WHERE id = $1")
        .bind(id)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    users::find_by_id(conn, user_id)
        .await?
        .filter(|user| user.enabled)
        .ok_or_else(invalid)
}

/// Sends the address confirmation inside the caller's transaction.
pub async fn send_verification(
    state: &AppState,
    conn: &mut PgConnection,
    user_id: Uuid,
    email: &str,
) -> ApiResult<()> {
    let token = issue(conn, user_id, Purpose::Verify, VERIFY_TTL).await?;
    state.mailer.send(email, "confirm-email", &token);
    Ok(())
}

pub async fn confirm_email(state: &AppState, raw: Option<&str>) -> ApiResult<()> {
    let mut tx = state.pool.begin().await?;
    let user = consume(&mut tx, raw, Purpose::Verify).await?;
    sqlx::query("UPDATE app_user SET email_verified = true, updated_at = now() WHERE id = $1")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Sends a reset token. Unknown and disabled accounts and the hourly limit are silent, so the
/// response does not reveal whether an address is registered.
pub async fn forgot_password(state: &AppState, raw: Option<&str>) -> ApiResult<()> {
    let raw = raw
        .filter(|raw| raw.len() <= EMAIL_MAX_LENGTH)
        .ok_or_else(|| {
            ApiError::new(
                400,
                ErrorCode::ValidationFailed,
                "Email is required and must be at most 254 characters.",
            )
        })?;
    let mut tx = state.pool.begin().await?;
    let Some(user) = users::find_by_email(&mut *tx, &raw.trim().to_lowercase())
        .await?
        .filter(|user| user.enabled)
    else {
        return Ok(());
    };
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM email_token WHERE user_id = $1 AND purpose = $2 AND issued_at > $3",
    )
    .bind(user.id)
    .bind(Purpose::Reset.as_str())
    .bind(Utc::now() - Duration::from_secs(60 * 60))
    .fetch_one(&mut *tx)
    .await?;
    if recent >= RESETS_PER_HOUR {
        return Ok(());
    }
    let token = issue(&mut tx, user.id, Purpose::Reset, RESET_TTL).await?;
    state.mailer.send(&user.email, "reset-password", &token);
    tx.commit().await?;
    Ok(())
}

/// Sets a new password and revokes every session of the user.
pub async fn reset_password(
    state: &AppState,
    raw: Option<&str>,
    password: Option<String>,
) -> ApiResult<()> {
    let password = validation::password(password)?;
    let hash = state.passwords.hash(password).await?;
    let mut tx = state.pool.begin().await?;
    let user = consume(&mut tx, raw, Purpose::Reset).await?;
    sqlx::query(
        "UPDATE app_user SET password_hash = $2, email_verified = true, \
         token_version = token_version + 1, updated_at = now() WHERE id = $1",
    )
    .bind(user.id)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    refresh::revoke_all_for_user(&mut *tx, user.id).await?;
    tx.commit().await?;
    Ok(())
}
