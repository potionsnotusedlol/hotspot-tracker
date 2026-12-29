//! Audit journal (FR-AUTH-08). Details must never contain passwords or tokens.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgExecutor, PgPool};
use uuid::Uuid;

use crate::error::ApiResult;

const DETAIL_MAX: usize = 500;
const PAGE_SIZE_MAX: i64 = 100;

/// Kind of an audited action.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Login,
    RoleChanged,
    Import,
    ReportGenerated,
    ModelParametersChanged,
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Self::Login => "LOGIN",
            Self::RoleChanged => "ROLE_CHANGED",
            Self::Import => "IMPORT",
            Self::ReportGenerated => "REPORT_GENERATED",
            Self::ModelParametersChanged => "MODEL_PARAMETERS_CHANGED",
        }
    }
}

/// One journal entry.
#[derive(Debug, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: Uuid,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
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

/// Appends an entry; details longer than 500 characters are cut.
pub async fn record(
    executor: impl PgExecutor<'_>,
    actor_id: Option<Uuid>,
    action: Action,
    target_type: &str,
    target_id: &str,
    detail: &str,
) -> Result<(), sqlx::Error> {
    let detail: String = detail.chars().take(DETAIL_MAX).collect();
    sqlx::query(
        "INSERT INTO audit_log (actor_id, action, target_type, target_id, detail) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(actor_id)
    .bind(action.as_str())
    .bind(target_type)
    .bind(target_id)
    .bind(detail)
    .execute(executor)
    .await?;
    Ok(())
}

/// Returns a page; the page number and size are clamped to the allowed range.
pub async fn list(pool: &PgPool, page: i64, size: i64) -> ApiResult<Page> {
    let page = page.max(0);
    let size = size.clamp(1, PAGE_SIZE_MAX);
    let total_elements: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log")
        .fetch_one(pool)
        .await?;
    let content = sqlx::query_as(
        "SELECT id, actor_id, action, target_type, target_id, detail, created_at FROM audit_log \
         ORDER BY created_at DESC, id DESC LIMIT $1 OFFSET $2",
    )
    .bind(size)
    .bind(page.saturating_mul(size))
    .fetch_all(pool)
    .await?;
    Ok(Page {
        content,
        page,
        size,
        total_elements,
        total_pages: (total_elements + size - 1) / size,
    })
}
