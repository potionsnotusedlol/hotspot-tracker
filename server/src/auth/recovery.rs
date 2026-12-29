//! Email confirmation and password reset (FR-AUTH-07).

use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::audit::{self, Action, Target};
use crate::auth::mail::Kind;
use crate::auth::{refresh, telegram, throttle, tokens, validation};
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
    let hash = tokens::hash(raw);
    // The account is locked before the token, in the same order as a login and a refresh.
    let owner: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM email_token WHERE token_hash = $1 AND purpose = $2",
    )
    .bind(&hash)
    .bind(purpose.as_str())
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(invalid)?;
    let user = users::find_for_update(&mut *conn, owner)
        .await?
        .filter(|user| user.enabled)
        .ok_or_else(invalid)?;
    let row: Option<TokenRow> = sqlx::query_as(
        "SELECT id, purpose, expires_at, used_at FROM email_token WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *conn)
    .await?;
    let TokenRow {
        id,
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
        .execute(conn)
        .await?;
    Ok(user)
}

/// Creates the address confirmation token inside the caller's transaction. The caller mails it
/// after the commit.
pub async fn issue_verification(conn: &mut PgConnection, user_id: Uuid) -> ApiResult<String> {
    issue(conn, user_id, Purpose::Verify, VERIFY_TTL).await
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

/// Queues a reset mail. The account is looked up on the mail worker, so neither the response nor
/// its timing reveals whether an address is registered.
pub fn forgot_password(state: &AppState, raw: Option<&str>) -> ApiResult<()> {
    let raw = raw
        .filter(|raw| raw.len() <= EMAIL_MAX_LENGTH)
        .ok_or_else(|| {
            ApiError::new(
                400,
                ErrorCode::ValidationFailed,
                "Email is required and must be at most 254 characters.",
            )
        })?;
    let email = raw.trim().to_lowercase();
    let pool = state.pool.clone();
    let mail = state.mail.clone();
    state.mail.submit(async move {
        if let Some((address, token)) = prepare_reset(&pool, &email).await? {
            mail.delivery(address, Kind::ResetPassword, token).await?;
        }
        Ok(())
    });
    Ok(())
}

/// Returns the address and a new token, unless the account is unknown, disabled or has already
/// had its mails for this hour.
async fn prepare_reset(pool: &PgPool, email: &str) -> anyhow::Result<Option<(String, String)>> {
    let mut tx = pool.begin().await?;
    let Some(user) = users::find_by_email(&mut *tx, email).await? else {
        return Ok(None);
    };
    let Some(user) = users::find_for_update(&mut *tx, user.id)
        .await?
        .filter(|user| user.enabled)
    else {
        return Ok(None);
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
        return Ok(None);
    }
    let token = issue(&mut tx, user.id, Purpose::Reset, RESET_TTL)
        .await
        .map_err(|error| anyhow::anyhow!("reset token: {}", error.detail))?;
    tx.commit().await?;
    Ok(Some((user.email, token)))
}

/// Sets a new password, lifts the login lock, removes the Telegram link and revokes every session.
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
    throttle::clear(&mut *tx, &user.email.to_ascii_lowercase()).await?;
    telegram::remove_link(&mut tx, user.id).await?;
    refresh::revoke_all_for_user(&mut *tx, user.id).await?;
    let id = user.id.to_string();
    let target = Target {
        kind: "USER",
        id: &id,
    };
    audit::record(
        &mut *tx,
        Some(user.id),
        Action::PasswordReset,
        Some(target),
        serde_json::Map::new(),
    )
    .await?;
    tx.commit().await?;
    state
        .mail
        .deliver(user.email, Kind::PasswordChanged, String::new());
    Ok(())
}
