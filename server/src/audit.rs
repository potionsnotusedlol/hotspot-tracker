//! Audit journal (FR-AUTH-08). Details must never contain passwords, tokens or addresses.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::types::Json;
use sqlx::{FromRow, PgExecutor, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::auth::jwt::Principal;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::users::Role;

const PAGE_MAX: i64 = 10_000;
const SIZE_MAX: i64 = 100;
const SIZE_DEFAULT: i64 = 20;

/// Kind of an audited action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Login,
    PasswordReset,
    RoleChanged,
    UserEnabled,
    UserDisabled,
    UsersListed,
    Import,
    ReportGenerated,
    ModelParametersChanged,
}

impl Action {
    /// Every action, in the order of the published contract.
    pub const ALL: [Self; 9] = [
        Self::Login,
        Self::PasswordReset,
        Self::RoleChanged,
        Self::UserEnabled,
        Self::UserDisabled,
        Self::UsersListed,
        Self::Import,
        Self::ReportGenerated,
        Self::ModelParametersChanged,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Login => "LOGIN",
            Self::PasswordReset => "PASSWORD_RESET",
            Self::RoleChanged => "ROLE_CHANGED",
            Self::UserEnabled => "USER_ENABLED",
            Self::UserDisabled => "USER_DISABLED",
            Self::UsersListed => "USERS_LISTED",
            Self::Import => "IMPORT",
            Self::ReportGenerated => "REPORT_GENERATED",
            Self::ModelParametersChanged => "MODEL_PARAMETERS_CHANGED",
        }
    }
}

/// What an action was applied to.
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    pub kind: &'a str,
    pub id: &'a str,
}

/// One journal entry.
#[derive(Debug, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub details: Json<Map<String, Value>>,
}

/// One page of the journal, newest first.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub content: Vec<Event>,
    pub page: i64,
    pub size: i64,
    pub total_elements: i64,
    pub total_pages: i64,
}

/// Validated filters for one page of the journal.
#[derive(Debug)]
pub struct Filter {
    pub action: Option<Action>,
    pub actor_id: Option<Uuid>,
    /// Entries created at this moment or later.
    pub from: Option<DateTime<Utc>>,
    /// Entries created before this moment.
    pub to: Option<DateTime<Utc>>,
    pub page: i64,
    pub size: i64,
}

/// A query parameter that does not match the published contract.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Violation {
    pub field: &'static str,
    pub message: String,
}

impl Filter {
    /// Reads the query parameters without silently changing an out-of-range value.
    pub fn parse(query: &HashMap<String, String>) -> Result<Self, Vec<Violation>> {
        let mut errors = Vec::new();
        let mut reject = |field, message: String| errors.push(Violation { field, message });

        let action = query.get("action").and_then(|raw| {
            let found = Action::ALL
                .into_iter()
                .find(|action| action.as_str() == raw);
            if found.is_none() {
                let names = Action::ALL.map(Action::as_str).join(", ");
                reject("action", format!("must be one of [{names}]"));
            }
            found
        });
        let actor_id = query.get("actorId").and_then(|raw| {
            let parsed = Uuid::parse_str(raw).ok();
            if parsed.is_none() {
                reject("actorId", "must be a UUID".into());
            }
            parsed
        });
        let mut moment = |field: &'static str| {
            query.get(field).and_then(|raw| {
                let parsed = DateTime::parse_from_rfc3339(raw).ok();
                if parsed.is_none() {
                    reject(field, "must be a date-time".into());
                }
                parsed.map(|moment| moment.with_timezone(&Utc))
            })
        };
        let from = moment("from");
        let to = moment("to");
        if let (Some(from), Some(to)) = (from, to)
            && from > to
        {
            reject("from", "must not be later than to".into());
        }
        let mut number = |field: &'static str, default: i64, minimum: i64, maximum: i64| {
            let Some(raw) = query.get(field).filter(|raw| !raw.is_empty()) else {
                return default;
            };
            match raw.parse::<i64>() {
                Ok(value) if (minimum..=maximum).contains(&value) => value,
                Ok(_) => {
                    reject(field, format!("must be between {minimum} and {maximum}"));
                    default
                }
                Err(_) => {
                    reject(field, "must be a number".into());
                    default
                }
            }
        };
        let page = number("page", 0, 0, PAGE_MAX);
        let size = number("size", SIZE_DEFAULT, 1, SIZE_MAX);

        if errors.is_empty() {
            Ok(Self {
                action,
                actor_id,
                from,
                to,
                page,
                size,
            })
        } else {
            Err(errors)
        }
    }

    /// Appends the WHERE clause.
    fn apply(&self, query: &mut QueryBuilder<Postgres>) {
        query.push(" WHERE true");
        if let Some(action) = self.action {
            query.push(" AND action = ").push_bind(action.as_str());
        }
        if let Some(actor_id) = self.actor_id {
            query.push(" AND actor_id = ").push_bind(actor_id);
        }
        if let Some(from) = self.from {
            query.push(" AND created_at >= ").push_bind(from);
        }
        if let Some(to) = self.to {
            query.push(" AND created_at < ").push_bind(to);
        }
    }
}

/// Appends an entry.
pub async fn record(
    executor: impl PgExecutor<'_>,
    actor_id: Option<Uuid>,
    action: Action,
    target: Option<Target<'_>>,
    details: Map<String, Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_log (actor_id, action, target_type, target_id, details) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(actor_id)
    .bind(action.as_str())
    .bind(target.map(|target| target.kind))
    .bind(target.map(|target| target.id))
    .bind(Json(details))
    .execute(executor)
    .await?;
    Ok(())
}

/// Returns a page, newest first. Only an administrator may read the journal.
pub async fn list(pool: &PgPool, actor: &Principal, filter: &Filter) -> ApiResult<Page> {
    if actor.role != Role::Admin {
        return Err(ApiError::new(
            403,
            ErrorCode::Forbidden,
            "Access is denied.",
        ));
    }
    let mut count = QueryBuilder::new("SELECT count(*) FROM audit_log");
    filter.apply(&mut count);
    let total_elements: i64 = count.build_query_scalar().fetch_one(pool).await?;

    let mut select = QueryBuilder::new(
        "SELECT id, created_at, actor_id, action, target_type, target_id, details FROM audit_log",
    );
    filter.apply(&mut select);
    select
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(filter.size)
        .push(" OFFSET ")
        .push_bind(filter.page * filter.size);
    let content = select.build_query_as().fetch_all(pool).await?;

    Ok(Page {
        content,
        page: filter.page,
        size: filter.size,
        total_elements,
        total_pages: (total_elements + filter.size - 1) / filter.size,
    })
}

/// Deletes entries older than the retention period, including their actor identifiers (NFR-SEC-07).
pub async fn delete_expired(pool: &PgPool, retention: Duration) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM audit_log WHERE created_at < $1")
        .bind(Utc::now() - retention)
        .execute(pool)
        .await?;
    Ok(())
}
