//! Bearer token authentication for the API.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::auth::jwt::Principal;
use crate::error::ApiError;
use crate::state::AppState;
use crate::users::{self, Role};

/// Why a protected route refused the request.
pub enum Rejection {
    Unauthenticated,
    Forbidden,
    Failed(ApiError),
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        match self {
            Self::Unauthenticated => {
                let mut response = problem(
                    StatusCode::UNAUTHORIZED,
                    r#"{"type":"/problems/login-required","title":"Login required","status":401,"code":"UNAUTHORIZED"}"#,
                );
                response
                    .headers_mut()
                    .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
                response
            }
            Self::Forbidden => problem(
                StatusCode::FORBIDDEN,
                r#"{"type":"/problems/forbidden","title":"Forbidden","status":403,"code":"FORBIDDEN"}"#,
            ),
            Self::Failed(error) => error.into_response(),
        }
    }
}

fn problem(status: StatusCode, body: &'static str) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/problem+json")];
    (status, headers, body).into_response()
}

/// The user of a valid access token whose account is enabled and whose tokens were not revoked.
pub struct CurrentUser(pub Principal);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = Rejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .ok_or(Rejection::Unauthenticated)?;
        let principal = state
            .jwt
            .decode(token)
            .map_err(|_| Rejection::Unauthenticated)?;
        let user = users::find_by_id(&state.pool, principal.id)
            .await
            .map_err(|error| Rejection::Failed(error.into()))?;
        match user {
            Some(user) if user.enabled && user.token_version == principal.token_version => {
                Ok(Self(principal))
            }
            _ => Err(Rejection::Unauthenticated),
        }
    }
}

/// A [`CurrentUser`] with the ANALYST or ADMIN role.
pub struct AnalystUser;

impl FromRequestParts<AppState> for AnalystUser {
    type Rejection = Rejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let CurrentUser(principal) = CurrentUser::from_request_parts(parts, state).await?;
        if matches!(principal.role, Role::Analyst | Role::Admin) {
            Ok(Self)
        } else {
            Err(Rejection::Forbidden)
        }
    }
}

/// A [`CurrentUser`] with the ADMIN role.
pub struct AdminUser(pub Principal);

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = Rejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let CurrentUser(principal) = CurrentUser::from_request_parts(parts, state).await?;
        if principal.role == Role::Admin {
            Ok(Self(principal))
        } else {
            Err(Rejection::Forbidden)
        }
    }
}
