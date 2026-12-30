//! Administration of users, the audit journal and imports. Every route requires the ADMIN role.

use std::collections::HashMap;

use axum::Router;
use axum::extract::{OriginalUri, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, patch};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::audit::{self, Action, Target};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::extract::{Body, invalid_parameter};
use crate::importing;
use crate::security::AdminUser;
use crate::state::AppState;
use crate::users::{Profile, Role, User};

#[derive(Default, Deserialize)]
struct RoleChange {
    role: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/users", get(list_users))
        .route("/users/{id}/role", patch(change_role))
        .route("/audit", get(list_audit))
        .merge(importing::routes::router())
}

async fn list_users(
    _admin: AdminUser,
    State(state): State<AppState>,
) -> ApiResult<Json<Vec<Profile>>> {
    let users: Vec<User> = sqlx::query_as(
        "SELECT id, email, password_hash, role, enabled, email_verified, token_version FROM app_user",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(users.into_iter().map(Profile::from).collect()))
}

/// Changes the role and revokes the access tokens issued with the old one.
async fn change_role(
    AdminUser(actor): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Body(body): Body<RoleChange>,
) -> ApiResult<Json<Profile>> {
    let id = Uuid::parse_str(&id).map_err(|_| invalid_parameter("id"))?;
    let value = body.role.unwrap_or_default().trim().to_ascii_uppercase();
    let role = Role::parse(&value).ok_or_else(|| {
        ApiError::invalid_field(
            "role",
            "Role is invalid.",
            "must be one of GUEST, USER, ANALYST, ADMIN",
        )
    })?;

    let mut tx = state.pool.begin().await?;
    let previous: Option<String> =
        sqlx::query_scalar("SELECT role FROM app_user WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let previous =
        previous.ok_or_else(|| ApiError::new(404, ErrorCode::NotFound, "User not found."))?;
    let user: User = sqlx::query_as(
        "UPDATE app_user SET role = $2, token_version = token_version + 1, updated_at = now() WHERE id = $1 \
         RETURNING id, email, password_hash, role, enabled, email_verified, token_version",
    )
    .bind(id)
    .bind(role.as_str())
    .fetch_one(&mut *tx)
    .await?;
    let mut details = serde_json::Map::new();
    details.insert("from".into(), Value::String(previous));
    details.insert("to".into(), Value::String(role.as_str().into()));
    audit::record(
        &mut *tx,
        Some(actor.id),
        Action::RoleChanged,
        Some(Target {
            kind: "USER",
            id: &id.to_string(),
        }),
        details,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(user.into()))
}

/// The journal answers invalid parameters with a list of violations, as its contract publishes,
/// instead of the map that other operations use.
async fn list_audit(
    AdminUser(actor): AdminUser,
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let no_store = [(header::CACHE_CONTROL, "no-store")];
    let response = match audit::Filter::parse(&query) {
        Ok(filter) => {
            let page = audit::list(&state.pool, &actor, &filter).await?;
            (no_store, Json(page)).into_response()
        }
        Err(errors) => {
            let body = json!({
                "type": "/problems/validation-error",
                "title": "Invalid request parameters.",
                "status": 400,
                "detail": "One or more parameters did not pass validation.",
                "instance": uri.path(),
                "errors": errors,
            });
            let problem = [(header::CONTENT_TYPE, "application/problem+json")];
            (StatusCode::BAD_REQUEST, no_store, problem, body.to_string()).into_response()
        }
    };
    Ok(response)
}
