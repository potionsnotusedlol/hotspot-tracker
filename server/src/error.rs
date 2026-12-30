//! API errors rendered as RFC 9457 problem details.

use std::collections::BTreeMap;

use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

macro_rules! error_codes {
    ($($variant:ident => $title:literal),+ $(,)?) => {
        /// Machine-readable error code of the API.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub enum ErrorCode {
            $($variant),+
        }

        impl ErrorCode {
            /// Short human-readable summary of the error.
            pub fn title(self) -> &'static str {
                match self {
                    $(Self::$variant => $title),+
                }
            }
        }
    };
}

error_codes! {
    ValidationFailed => "Validation failed",
    MalformedBody => "Malformed request body",
    InvalidCredentials => "Invalid credentials",
    EmailTaken => "Email is already registered",
    UserDisabled => "User is disabled",
    EmailNotVerified => "Email is not confirmed",
    InvalidEmailToken => "Email token is invalid",
    Unauthorized => "Unauthorized",
    Forbidden => "Forbidden",
    NotFound => "Not found",
    InvalidToken => "Access token is invalid",
    TokenExpired => "Access token is expired",
    InvalidRefreshToken => "Refresh token is invalid",
    OauthNotConfigured => "OAuth provider is not configured",
    InvalidOauthState => "The login has to be started again.",
    OauthDenied => "The provider has refused the login.",
    OauthAccountLinkRequired => "Account linking is required",
    OauthProviderError => "Identity provider rejected the request",
    ValidationError => "Invalid request parameters.",
    RefreshTokenReused => "Refresh token was already used",
    InvalidLinkCode => "Telegram link code is invalid",
    TelegramAlreadyLinked => "Telegram account is already linked",
    LoginLocked => "Too many login attempts",
    WrongPassword => "Wrong password",
    RateLimit => "Too many requests",
    ImportInProgress => "Import in progress",
    FileTooLarge => "File too large",
    ImportNotFinished => "Import not finished",
    RejectedFileExpired => "Rejected file expired",
    ImportUnavailable => "Import unavailable",
    InternalError => "Internal server error",
}

/// An error that is returned to the API client.
#[derive(Clone, Debug)]
pub struct ApiError {
    pub status: u16,
    pub code: ErrorCode,
    pub detail: String,
    pub errors: BTreeMap<&'static str, String>,
    pub retry_after_seconds: Option<u64>,
}

/// Result type of services and handlers.
pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn new(status: u16, code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            status,
            code,
            detail: detail.into(),
            errors: BTreeMap::new(),
            retry_after_seconds: None,
        }
    }

    /// A `validation_failed` error that names the offending field.
    pub fn invalid_field(field: &'static str, detail: &str, message: impl Into<String>) -> Self {
        let mut error = Self::new(400, ErrorCode::ValidationFailed, detail);
        error.errors.insert(field, message.into());
        error
    }

    /// Logs the cause and hides it behind a generic 500 response.
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        tracing::error!(%cause, "unexpected error");
        Self::new(500, ErrorCode::InternalError, "Internal server error.")
    }

    fn problem(&self, instance: &str) -> Response {
        let slug = serde_json::to_value(self.code)
            .ok()
            .and_then(|value| value.as_str().map(|name| name.to_ascii_lowercase()))
            .unwrap_or_default()
            .replace('_', "-");
        let body = ProblemDetails {
            kind: format!("/problems/{slug}"),
            title: self.code.title(),
            status: self.status,
            detail: &self.detail,
            instance,
            code: self.code,
            errors: &self.errors,
        };
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, serde_json::to_vec(&body).unwrap_or_default()).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let Some(seconds) = self.retry_after_seconds {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

#[derive(Serialize)]
struct ProblemDetails<'a> {
    #[serde(rename = "type")]
    kind: String,
    title: &'a str,
    status: u16,
    detail: &'a str,
    instance: &'a str,
    code: ErrorCode,
    errors: &'a BTreeMap<&'static str, String>,
}

impl IntoResponse for ApiError {
    /// Stores the error in the response; [`render_problems`] writes the body, which needs the request path.
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = status.into_response();
        response.extensions_mut().insert(self);
        response
    }
}

/// Middleware that turns a stored [`ApiError`] into a problem details body.
pub async fn render_problems(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let response = next.run(request).await;
    match response.extensions().get::<ApiError>() {
        Some(error) => error.problem(&path),
        None => response,
    }
}
