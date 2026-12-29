//! Sign-in with Google and Yandex ID: authorization code flow with PKCE (FR-AUTH-03).

use std::time::Duration;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{AppendHeaders, IntoResponse, Json, Response};
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use crate::auth::{routes, tokens};
use crate::config::{OauthClient, OauthConfig};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::limits::{ClientIp, Rule};
use crate::state::AppState;
use crate::users::{self, User};

const STATE_TTL: Duration = Duration::from_secs(10 * 60);
const STATE_COOKIE: &str = "oauth_state";
const COOKIE_PATH: &str = "/api/v1/auth/oauth";
const START_LIMIT: Rule = Rule {
    name: "oauth:start",
    limit: 30,
    window: Duration::from_secs(15 * 60),
};
const CALLBACK_LIMIT: Rule = Rule {
    name: "oauth:callback",
    limit: 30,
    window: Duration::from_secs(15 * 60),
};

#[derive(Clone, Copy)]
enum Provider {
    Google,
    Yandex,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Yandex => "yandex",
        }
    }

    fn client(self, config: &OauthConfig) -> &OauthClient {
        match self {
            Self::Google => &config.google,
            Self::Yandex => &config.yandex,
        }
    }

    fn require(raw: &str, config: &OauthConfig) -> ApiResult<Self> {
        let provider = match raw.trim().to_ascii_lowercase().as_str() {
            "google" => Self::Google,
            "yandex" => Self::Yandex,
            _ => {
                return Err(ApiError::new(
                    404,
                    ErrorCode::NotFound,
                    "OAuth provider is not supported.",
                ));
            }
        };
        if !provider.client(config).is_configured() {
            return Err(ApiError::new(
                503,
                ErrorCode::OauthNotConfigured,
                "OAuth provider is not configured.",
            ));
        }
        Ok(provider)
    }
}

/// The account reported by a provider.
struct Identity {
    subject: String,
    email: String,
    email_verified: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    authorization_url: String,
    state: String,
}

#[derive(Deserialize)]
struct Callback {
    code: Option<String>,
    state: Option<String>,
    /// Set by the provider when the user refused the login.
    error: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{provider}/start", get(start))
        .route("/{provider}/callback", get(callback))
}

fn invalid_state() -> ApiError {
    ApiError::new(400, ErrorCode::InvalidOauthState, "OAuth state is invalid.")
}

/// A callback parameter that breaks the published contract.
fn invalid_parameter(field: &'static str, message: String) -> ApiError {
    let mut error = ApiError::new(
        400,
        ErrorCode::ValidationError,
        "Invalid request parameters.",
    );
    error.errors.insert(field, message);
    error
}

fn require_length(value: Option<&str>, maximum: usize, field: &'static str) -> ApiResult<()> {
    match value {
        Some(value) if value.encode_utf16().count() > maximum => Err(invalid_parameter(
            field,
            format!("must be at most {maximum} characters"),
        )),
        _ => Ok(()),
    }
}

/// The cause may contain credentials, so only its kind is logged.
fn provider_error() -> ApiError {
    ApiError::new(
        502,
        ErrorCode::OauthProviderError,
        "The identity provider rejected the request.",
    )
}

fn state_cookie(value: &str, max_age: u64) -> String {
    format!(
        "{STATE_COOKIE}={value}; Path={COOKIE_PATH}; Max-Age={max_age}; Secure; HttpOnly; SameSite=Lax"
    )
}

async fn start(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    client: ClientIp,
) -> ApiResult<Response> {
    state.limits.check(START_LIMIT, &client.0).await?;
    let provider = Provider::require(&provider, &state.config.oauth)?;
    let client = provider.client(&state.config.oauth);
    let (value, verifier) = (tokens::generate(), tokens::generate());
    sqlx::query(
        "INSERT INTO oauth_state (state, provider, code_verifier, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(&value)
    .bind(provider.name())
    .bind(&verifier)
    .bind(Utc::now() + STATE_TTL)
    .execute(&state.pool)
    .await?;

    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut parameters = vec![
        ("response_type", "code"),
        ("client_id", client.client_id.as_str()),
        ("redirect_uri", client.redirect_uri.as_str()),
        ("state", value.as_str()),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ];
    if !client.scope.is_empty() {
        parameters.push(("scope", client.scope.as_str()));
    }
    let url =
        Url::parse_with_params(&client.authorize_url, parameters).map_err(ApiError::internal)?;

    let headers = AppendHeaders([
        (header::CACHE_CONTROL, "no-store".to_owned()),
        (
            header::SET_COOKIE,
            state_cookie(&value, STATE_TTL.as_secs()),
        ),
    ]);
    let body = Start {
        authorization_url: url.to_string(),
        state: value,
    };
    Ok((headers, Json(body)).into_response())
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

async fn callback(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    Query(query): Query<Callback>,
    client: ClientIp,
    headers: HeaderMap,
) -> Response {
    let no_store = [(header::CACHE_CONTROL, "no-store")];
    if let Err(error) = state.limits.check(CALLBACK_LIMIT, &client.0).await {
        return (no_store, error).into_response();
    }
    match sign_in(&state, &provider, query, cookie(&headers, STATE_COOKIE)).await {
        Ok(login) => {
            let clear = AppendHeaders([(header::SET_COOKIE, state_cookie("", 0))]);
            (no_store, clear, Json(login)).into_response()
        }
        Err(error) => (no_store, error).into_response(),
    }
}

/// Checks the state against the cookie, consumes it and exchanges the code.
async fn sign_in(
    state: &AppState,
    provider: &str,
    query: Callback,
    cookie_state: Option<&str>,
) -> ApiResult<routes::Login> {
    let provider = Provider::require(provider, &state.config.oauth)?;
    require_length(query.state.as_deref(), 512, "state")?;
    require_length(query.code.as_deref(), 2048, "code")?;
    require_length(query.error.as_deref(), 128, "error")?;
    let value = match (cookie_state, query.state.as_deref()) {
        (Some(cookie), Some(query)) if !query.trim().is_empty() => {
            // Comparing the digests does not reveal how much of the value matched.
            if Sha256::digest(cookie.as_bytes()) != Sha256::digest(query.as_bytes()) {
                return Err(invalid_state());
            }
            query
        }
        _ => return Err(invalid_state()),
    };
    let verifier: String = sqlx::query_scalar(
        "DELETE FROM oauth_state WHERE state = $1 AND provider = $2 AND expires_at > now() \
         RETURNING code_verifier",
    )
    .bind(value)
    .bind(provider.name())
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(invalid_state)?;
    if query
        .error
        .as_deref()
        .is_some_and(|error| !error.trim().is_empty())
    {
        return Err(ApiError::new(
            400,
            ErrorCode::OauthDenied,
            "The provider has refused the login.",
        ));
    }
    let code = query
        .code
        .filter(|code| !code.trim().is_empty())
        .ok_or_else(|| invalid_parameter("code", "is required".into()))?;

    let identity = exchange(state, provider, &code, &verifier).await?;
    let email = identity.email.trim();
    if identity.subject.trim().is_empty()
        || identity.subject.len() > 255
        || email.is_empty()
        || email.len() > 254
    {
        return Err(provider_error());
    }
    if !identity.email_verified {
        return Err(ApiError::new(
            403,
            ErrorCode::EmailNotVerified,
            "The provider did not confirm the email.",
        ));
    }
    let user = linked_or_new_user(state, provider, &identity).await?;
    if !user.enabled {
        return Err(ApiError::new(
            403,
            ErrorCode::UserDisabled,
            "User is disabled.",
        ));
    }
    routes::start_session(state, user).await
}

async fn exchange(
    state: &AppState,
    provider: Provider,
    code: &str,
    verifier: &str,
) -> ApiResult<Identity> {
    let client = provider.client(&state.config.oauth);
    let failed = |error: reqwest::Error| {
        tracing::warn!(
            provider = provider.name(),
            status = ?error.status(),
            "OAuth provider rejected the code exchange"
        );
        provider_error()
    };
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", client.client_id.as_str()),
        ("client_secret", client.client_secret.as_str()),
        ("redirect_uri", client.redirect_uri.as_str()),
        ("code_verifier", verifier),
    ];
    let token: Value = state
        .http
        .post(&client.token_url)
        .form(&form)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    let access_token = token["access_token"]
        .as_str()
        .filter(|token| !token.is_empty())
        .ok_or_else(provider_error)?;

    let scheme = match provider {
        Provider::Google => "Bearer",
        Provider::Yandex => "OAuth",
    };
    let info: Value = state
        .http
        .get(&client.user_info_url)
        .header(header::AUTHORIZATION, format!("{scheme} {access_token}"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    Ok(identity(provider, &info))
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn identity(provider: Provider, info: &Value) -> Identity {
    match provider {
        Provider::Google => Identity {
            subject: text(&info["sub"]),
            email: text(&info["email"]),
            email_verified: info["email_verified"].as_bool() == Some(true),
        },
        Provider::Yandex => {
            let email = text(&info["default_email"]);
            // Yandex lists only confirmed addresses in `emails`.
            let listed = info["emails"]
                .as_array()
                .is_some_and(|emails| emails.iter().any(|item| item.as_str() == Some(&email)));
            Identity {
                subject: text(&info["id"]),
                email_verified: listed || info["email_verified"].as_bool() == Some(true),
                email,
            }
        }
    }
}

fn link_required() -> ApiError {
    ApiError::new(
        409,
        ErrorCode::OauthAccountLinkRequired,
        "Sign in to the existing account before linking a provider.",
    )
}

/// Returns the linked user, or registers one. An existing address is never linked automatically.
async fn linked_or_new_user(
    state: &AppState,
    provider: Provider,
    identity: &Identity,
) -> ApiResult<User> {
    let linked: Option<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM oauth_account WHERE provider = $1 AND subject = $2",
    )
    .bind(provider.name())
    .bind(&identity.subject)
    .fetch_optional(&state.pool)
    .await?;
    if let Some(user_id) = linked
        && let Some(user) = users::find_by_id(&state.pool, user_id).await?
    {
        return Ok(user);
    }

    let email = identity.email.trim();
    let normalized = email.to_lowercase();
    if users::find_by_email(&state.pool, &normalized)
        .await?
        .is_some()
    {
        return Err(link_required());
    }
    // The account has no usable password until it is reset.
    let hash = state.passwords.hash(tokens::generate()).await?;
    // A concurrent registration can claim the address or the provider subject first.
    let conflict = |error: sqlx::Error| match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => link_required(),
        _ => error.into(),
    };
    let mut tx = state.pool.begin().await?;
    let user: User = sqlx::query_as(
        "INSERT INTO app_user (email, email_normalized, password_hash, role) VALUES ($1, $2, $3, 'USER') \
         RETURNING id, email, password_hash, role, enabled, email_verified, token_version",
    )
    .bind(email)
    .bind(&normalized)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(conflict)?;
    sqlx::query("INSERT INTO oauth_account (provider, subject, user_id) VALUES ($1, $2, $3)")
        .bind(provider.name())
        .bind(&identity.subject)
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(conflict)?;
    tx.commit().await?;
    Ok(user)
}
