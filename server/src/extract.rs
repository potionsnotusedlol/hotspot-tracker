//! Request extractors that report failures as problem details.

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use serde::de::DeserializeOwned;

use crate::error::{ApiError, ErrorCode};

/// A JSON request body. A missing or unreadable body is `malformed_body`.
///
/// A literal `null` body yields the default value, so field validation reports what is missing.
pub struct Body<T>(pub T);

impl<S, T> FromRequest<S> for Body<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Default,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let malformed = || {
            ApiError::new(
                400,
                ErrorCode::MalformedBody,
                "Request body is missing or is not valid JSON.",
            )
        };
        let bytes = Bytes::from_request(request, state)
            .await
            .map_err(|_| malformed())?;
        let value: Option<T> = serde_json::from_slice(&bytes).map_err(|_| malformed())?;
        Ok(Self(value.unwrap_or_default()))
    }
}

/// The error for a path or query parameter that has the wrong format.
pub fn invalid_parameter(name: &'static str) -> ApiError {
    ApiError::invalid_field(
        name,
        "A request parameter has an invalid value.",
        "must have the expected format",
    )
}
