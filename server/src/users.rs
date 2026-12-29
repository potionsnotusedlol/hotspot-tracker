//! User accounts.

use serde::Serialize;
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

/// Access role (section 2.2 of the specification).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Role {
    Guest,
    User,
    Analyst,
    Admin,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Guest => "GUEST",
            Self::User => "USER",
            Self::Analyst => "ANALYST",
            Self::Admin => "ADMIN",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "GUEST" => Some(Self::Guest),
            "USER" => Some(Self::User),
            "ANALYST" => Some(Self::Analyst),
            "ADMIN" => Some(Self::Admin),
            _ => None,
        }
    }
}

impl TryFrom<String> for Role {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value).ok_or_else(|| format!("unknown role {value}"))
    }
}

/// A row of `app_user`.
#[derive(Clone, Debug, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub password_hash: String,
    #[sqlx(try_from = "String")]
    pub role: Role,
    pub enabled: bool,
    pub email_verified: bool,
    pub token_version: i64,
}

/// The public profile without the password hash.
#[derive(Debug, Serialize)]
pub struct Profile {
    pub id: Uuid,
    pub email: String,
    pub role: Role,
}

impl From<User> for Profile {
    fn from(user: User) -> Self {
        Self {
            id: user.id,
            email: user.email,
            role: user.role,
        }
    }
}

pub async fn find_by_id(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, email, password_hash, role, enabled, email_verified, token_version \
         FROM app_user WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(executor)
    .await
}

/// Locks the account row until the end of the transaction. Everything that issues sessions or
/// changes credentials takes this lock first.
pub async fn find_for_update(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, email, password_hash, role, enabled, email_verified, token_version \
         FROM app_user WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(executor)
    .await
}

pub async fn find_by_email(
    executor: impl PgExecutor<'_>,
    email_normalized: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, email, password_hash, role, enabled, email_verified, token_version \
         FROM app_user WHERE email_normalized = $1",
    )
    .bind(email_normalized)
    .fetch_optional(executor)
    .await
}
