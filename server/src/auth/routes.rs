//! `/api/v1/auth` endpoints.

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audit::{self, Action};
use crate::auth::jwt::Principal;
use crate::auth::{oauth, recovery, refresh, telegram, throttle, validation};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::extract::Body;
use crate::security::CurrentUser;
use crate::state::AppState;
use crate::users::{self, Profile, Role, User};

#[derive(Default, Deserialize)]
struct Credentials {
    email: Option<String>,
    password: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshToken {
    refresh_token: Option<String>,
}

#[derive(Default, Deserialize)]
struct EmailToken {
    token: Option<String>,
}

#[derive(Default, Deserialize)]
struct Forgot {
    email: Option<String>,
}

#[derive(Default, Deserialize)]
struct Reset {
    token: Option<String>,
    password: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Tokens {
    access_token: String,
    refresh_token: String,
    token_type: &'static str,
    expires_in: u64,
    refresh_expires_in: u64,
}

/// The profile together with a new token pair.
#[derive(Serialize)]
pub(crate) struct Login {
    #[serde(flatten)]
    profile: Profile,
    #[serde(flatten)]
    tokens: Tokens,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/refresh", post(refresh_tokens))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/email/verify", post(verify_email))
        .route("/password/forgot", post(forgot_password))
        .route("/password/reset", post(reset_password))
        .nest("/telegram", telegram::router())
        .nest("/oauth", oauth::router())
}

fn email_taken() -> ApiError {
    ApiError::new(409, ErrorCode::EmailTaken, "Email is already registered.")
}

fn tokens_for(state: &AppState, user: &User, refresh_token: String) -> ApiResult<Tokens> {
    let principal = Principal {
        id: user.id,
        email: user.email.clone(),
        role: user.role,
        token_version: user.token_version,
    };
    Ok(Tokens {
        access_token: state.jwt.issue(&principal)?,
        refresh_token,
        token_type: "Bearer",
        expires_in: state.config.jwt.access_ttl.as_secs(),
        refresh_expires_in: state.config.jwt.refresh_ttl.as_secs(),
    })
}

/// Creates a user with the USER role. The unique index settles concurrent registrations.
async fn register(
    State(state): State<AppState>,
    Body(body): Body<Credentials>,
) -> ApiResult<(StatusCode, Json<Profile>)> {
    let email = validation::email(body.email.as_deref())?;
    let password = validation::password(body.password)?;
    let normalized = email.to_ascii_lowercase();
    if users::find_by_email(&state.pool, &normalized)
        .await?
        .is_some()
    {
        return Err(email_taken());
    }
    let hash = state.passwords.hash(password).await?;

    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO app_user (email, email_normalized, password_hash, role, email_verified) \
         VALUES ($1, $2, $3, 'USER', false) RETURNING id",
    )
    .bind(&email)
    .bind(&normalized)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => email_taken(),
        _ => error.into(),
    })?;
    recovery::send_verification(&state, &mut tx, id, &email).await?;
    tx.commit().await?;

    let profile = Profile {
        id,
        email,
        role: Role::User,
    };
    Ok((StatusCode::CREATED, Json(profile)))
}

/// An unknown address and a wrong password give the same answer, so accounts cannot be probed.
async fn login(
    State(state): State<AppState>,
    Body(body): Body<Credentials>,
) -> ApiResult<Json<Login>> {
    let email = validation::email(body.email.as_deref())?;
    let password = validation::password(body.password)?;
    let normalized = email.to_ascii_lowercase();
    throttle::check_allowed(&state.pool, &normalized).await?;

    let user = users::find_by_email(&state.pool, &normalized).await?;
    let user = match user {
        Some(user)
            if state
                .passwords
                .matches(password, user.password_hash.clone())
                .await? =>
        {
            user
        }
        _ => {
            throttle::on_failure(&state.pool, &normalized, state.config.lockout).await?;
            return Err(ApiError::new(
                401,
                ErrorCode::InvalidCredentials,
                "Invalid email or password.",
            ));
        }
    };
    if !user.enabled {
        return Err(ApiError::new(
            403,
            ErrorCode::UserDisabled,
            "User is disabled.",
        ));
    }
    if state.config.require_email_verification && !user.email_verified {
        return Err(ApiError::new(
            403,
            ErrorCode::EmailNotVerified,
            "Email is not confirmed.",
        ));
    }
    throttle::on_success(&state.pool, &normalized).await?;
    audit::record(
        &state.pool,
        Some(user.id),
        Action::Login,
        "user",
        &user.id.to_string(),
        "password",
    )
    .await?;

    Ok(Json(start_session(&state, user).await?))
}

/// Issues a new token pair for an authenticated user.
pub(crate) async fn start_session(state: &AppState, user: User) -> ApiResult<Login> {
    let refresh_token = refresh::issue(&state.pool, user.id, state.config.jwt.refresh_ttl).await?;
    let tokens = tokens_for(state, &user, refresh_token)?;
    Ok(Login {
        profile: user.into(),
        tokens,
    })
}

async fn refresh_tokens(
    State(state): State<AppState>,
    Body(body): Body<RefreshToken>,
) -> ApiResult<Json<Tokens>> {
    let rotated = refresh::rotate(
        &state.pool,
        body.refresh_token.as_deref(),
        state.config.jwt.refresh_ttl,
    )
    .await?;
    let user = users::find_by_id(&state.pool, rotated.user_id)
        .await?
        .ok_or_else(|| {
            ApiError::new(
                401,
                ErrorCode::InvalidRefreshToken,
                "Refresh token is invalid.",
            )
        })?;
    if !user.enabled {
        return Err(ApiError::new(
            403,
            ErrorCode::UserDisabled,
            "User is disabled.",
        ));
    }
    Ok(Json(tokens_for(&state, &user, rotated.raw_token)?))
}

async fn logout(
    State(state): State<AppState>,
    Body(body): Body<RefreshToken>,
) -> ApiResult<StatusCode> {
    refresh::revoke_family(&state.pool, body.refresh_token.as_deref()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn me(CurrentUser(user): CurrentUser) -> Json<Profile> {
    Json(Profile {
        id: user.id,
        email: user.email,
        role: user.role,
    })
}

async fn verify_email(
    State(state): State<AppState>,
    Body(body): Body<EmailToken>,
) -> ApiResult<StatusCode> {
    recovery::confirm_email(&state, body.token.as_deref()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn forgot_password(
    State(state): State<AppState>,
    Body(body): Body<Forgot>,
) -> ApiResult<StatusCode> {
    recovery::forgot_password(&state, body.email.as_deref()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reset_password(
    State(state): State<AppState>,
    Body(body): Body<Reset>,
) -> ApiResult<StatusCode> {
    recovery::reset_password(&state, body.token.as_deref(), body.password).await?;
    Ok(StatusCode::NO_CONTENT)
}
