//! Linking a Telegram account with a one-time code (FR-AUTH-05).

use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json};
use axum::routing::post;
use chrono::{DateTime, Utc};
use rand::RngExt as _;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::auth::{throttle, tokens};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::extract::Body;
use crate::security::CurrentUser;
use crate::state::AppState;
use crate::users;

const ISSUE_WINDOW: Duration = Duration::from_secs(60 * 60);
const CODE_TTL: Duration = Duration::from_secs(10 * 60);
const ISSUE_LIMIT: usize = 5;
const CODE_LENGTH: usize = 8;
/// Without the look-alike characters I, O, 0 and 1.
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// A code the user sends to the bot.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCode {
    pub code: String,
    pub expires_in: u64,
}

#[derive(Default, Deserialize)]
struct PasswordConfirmation {
    password: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/link-code", post(issue_route))
        .route("/unlink", post(unlink_route))
}

async fn issue_route(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Body(body): Body<PasswordConfirmation>,
) -> ApiResult<impl IntoResponse> {
    let code = issue(&state, user.id, body.password).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(code)))
}

async fn unlink_route(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Body(body): Body<PasswordConfirmation>,
) -> ApiResult<StatusCode> {
    unlink(&state, user.id, body.password).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn unauthorized() -> ApiError {
    ApiError::new(401, ErrorCode::Unauthorized, "Authentication is required.")
}

fn invalid_code() -> ApiError {
    ApiError::new(
        401,
        ErrorCode::InvalidLinkCode,
        "Telegram link code is invalid.",
    )
}

fn already_linked() -> ApiError {
    ApiError::new(
        409,
        ErrorCode::TelegramAlreadyLinked,
        "This Telegram account is already linked.",
    )
}

/// Asks for the current password again; wrong attempts count towards the login lock. Returns the
/// token version the password was checked against.
async fn confirm_password(
    state: &AppState,
    user_id: Uuid,
    password: Option<String>,
) -> ApiResult<i64> {
    let password = password
        .filter(|password| (1..=128).contains(&password.encode_utf16().count()))
        .ok_or_else(|| {
            ApiError::new(
                400,
                ErrorCode::ValidationFailed,
                "Password must be 1 to 128 characters.",
            )
        })?;
    let user = users::find_by_id(&state.pool, user_id)
        .await?
        .filter(|user| user.enabled)
        .ok_or_else(unauthorized)?;
    let email = user.email.to_ascii_lowercase();
    throttle::check_allowed(&state.pool, &email).await?;
    if !state
        .passwords
        .matches(password, user.password_hash)
        .await?
    {
        throttle::on_failure(&state.pool, &email, state.config.lockout).await?;
        return Err(ApiError::new(
            403,
            ErrorCode::WrongPassword,
            "The current password is incorrect.",
        ));
    }
    throttle::on_success(&state.pool, &email).await?;
    Ok(user.token_version)
}

/// Locks the account and fails if the password was reset after it had been checked.
async fn require_current_password(
    conn: &mut PgConnection,
    user_id: Uuid,
    checked_version: i64,
) -> ApiResult<()> {
    users::find_for_update(conn, user_id)
        .await?
        .filter(|user| user.enabled && user.token_version == checked_version)
        .map(|_| ())
        .ok_or_else(unauthorized)
}

/// Removes the link and cancels pending codes, for unlinking and for a password reset.
pub async fn remove_link(conn: &mut PgConnection, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM telegram_account WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    cancel_active_codes(conn, user_id).await
}

/// Locks the account row so that codes of one user are issued and used one at a time.
async fn lock_account(conn: &mut PgConnection, user_id: Uuid) -> ApiResult<bool> {
    let enabled: Option<bool> =
        sqlx::query_scalar("SELECT enabled FROM app_user WHERE id = $1 FOR UPDATE")
            .bind(user_id)
            .fetch_optional(conn)
            .await?;
    Ok(enabled == Some(true))
}

async fn cancel_active_codes(conn: &mut PgConnection, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE telegram_link_code SET used_at = now() \
         WHERE user_id = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

fn random_code() -> String {
    let mut rng = rand::rng();
    (0..CODE_LENGTH)
        .map(|_| char::from(ALPHABET[rng.random_range(0..ALPHABET.len())]))
        .collect()
}

/// Issues a new code, cancelling the previous one; at most five per hour.
pub async fn issue(
    state: &AppState,
    user_id: Uuid,
    password: Option<String>,
) -> ApiResult<LinkCode> {
    let version = confirm_password(state, user_id, password).await?;
    let mut tx = state.pool.begin().await?;
    require_current_password(&mut tx, user_id, version).await?;
    let now = Utc::now();
    let issued: Vec<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT created_at FROM telegram_link_code WHERE user_id = $1 AND created_at > $2 ORDER BY created_at",
    )
    .bind(user_id)
    .bind(now - ISSUE_WINDOW)
    .fetch_all(&mut *tx)
    .await?;
    if issued.len() >= ISSUE_LIMIT {
        let remaining = (issued[0] + ISSUE_WINDOW - now)
            .to_std()
            .unwrap_or_default();
        let mut error = ApiError::new(429, ErrorCode::RateLimit, "Retry the request later.");
        error.retry_after_seconds =
            Some((remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0)).max(1));
        return Err(error);
    }
    cancel_active_codes(&mut tx, user_id).await?;
    let code = random_code();
    sqlx::query(
        "INSERT INTO telegram_link_code (user_id, code_hash, created_at, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(tokens::hash(&code))
    .bind(now)
    .bind(now + CODE_TTL)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(LinkCode {
        code,
        expires_in: CODE_TTL.as_secs(),
    })
}

/// Binds the Telegram account to the owner of the code. Called by the bot.
pub async fn confirm(state: &AppState, raw_code: &str, telegram_id: i64) -> ApiResult<()> {
    if raw_code.trim().is_empty() {
        return Err(invalid_code());
    }
    let hash = tokens::hash(raw_code.trim());
    let mut tx = state.pool.begin().await?;
    let user_id: Uuid =
        sqlx::query_scalar("SELECT user_id FROM telegram_link_code WHERE code_hash = $1")
            .bind(&hash)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(invalid_code)?;
    if !lock_account(&mut tx, user_id).await? {
        return Err(invalid_code());
    }
    let (code_id, expires_at, used_at): (Uuid, DateTime<Utc>, Option<DateTime<Utc>>) =
        sqlx::query_as(
            "SELECT id, expires_at, used_at FROM telegram_link_code WHERE code_hash = $1 FOR UPDATE",
        )
        .bind(&hash)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(invalid_code)?;
    if used_at.is_some() || expires_at <= Utc::now() {
        return Err(invalid_code());
    }
    // The database message of this conflict contains the Telegram ID, so it is not logged.
    sqlx::query(
        "INSERT INTO telegram_account (user_id, telegram_id, linked_at) VALUES ($1, $2, now()) \
         ON CONFLICT (user_id) DO UPDATE SET telegram_id = excluded.telegram_id, linked_at = excluded.linked_at",
    )
    .bind(user_id)
    .bind(telegram_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => already_linked(),
        _ => error.into(),
    })?;
    sqlx::query("UPDATE telegram_link_code SET used_at = now() WHERE id = $1")
        .bind(code_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn unlink(state: &AppState, user_id: Uuid, password: Option<String>) -> ApiResult<()> {
    let version = confirm_password(state, user_id, password).await?;
    let mut tx = state.pool.begin().await?;
    require_current_password(&mut tx, user_id, version).await?;
    remove_link(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(())
}
