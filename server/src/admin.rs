//! Administration of users and the audit journal. Every route requires the ADMIN role.

use std::collections::HashMap;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::response::Json;
use axum::routing::{get, patch};
use serde::Deserialize;
use uuid::Uuid;

use crate::audit::{self, Action};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::extract::{Body, invalid_parameter};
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
    let detail = format!("{previous} -> {}", role.as_str());
    audit::record(
        &mut *tx,
        Some(actor.id),
        Action::RoleChanged,
        "user",
        &id.to_string(),
        &detail,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(user.into()))
}

async fn list_audit(
    _admin: AdminUser,
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Json<audit::Page>> {
    let number = |name: &'static str, default: i32| match query.get(name) {
        Some(value) if !value.is_empty() => value
            .parse::<i32>()
            .map_err(|_| invalid_parameter(name)),
        _ => Ok(default),
    };
    let page = number("page", 0)?;
    let size = number("size", 20)?;
    Ok(Json(
        audit::list(&state.pool, page.into(), size.into()).await?,
    ))
}
