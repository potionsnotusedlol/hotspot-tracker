//! Report jobs in the `report_job` table (FR-REP-06, FR-REP-07).

use chrono::{DateTime, TimeDelta, Utc};
use sqlx::postgres::PgRow;
use sqlx::{AssertSqlSafe, PgPool, Row as _};
use uuid::Uuid;

use super::{ReportStatus, ReportType};

/// How long a finished job and its file are kept.
pub const RETENTION: TimeDelta = TimeDelta::days(7);
const MAX_ERROR_CHARS: usize = 1000;

#[derive(Clone, Debug)]
pub struct ReportJob {
    pub id: Uuid,
    pub report_type: ReportType,
    pub parameters: String,
    pub status: ReportStatus,
    pub file_path: Option<String>,
    pub error_message: Option<String>,
    pub user_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
}

impl ReportJob {
    pub fn new(report_type: ReportType, parameters: String, user_id: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            report_type,
            parameters,
            status: ReportStatus::Pending,
            file_path: None,
            error_message: None,
            user_id,
            created_at: Utc::now(),
            finished_at: None,
            expires_at: None,
        }
    }

    pub fn mark_done(&mut self, file_path: String, finished_at: DateTime<Utc>) {
        self.status = ReportStatus::Done;
        self.file_path = Some(file_path);
        self.finish(finished_at);
    }

    /// The message is shown to the owner of the report.
    pub fn mark_failed(&mut self, message: &str, finished_at: DateTime<Utc>) {
        self.status = ReportStatus::Failed;
        self.error_message = Some(message.chars().take(MAX_ERROR_CHARS).collect());
        self.finish(finished_at);
    }

    fn finish(&mut self, finished_at: DateTime<Utc>) {
        self.finished_at = Some(finished_at);
        self.expires_at = Some(finished_at + RETENTION);
    }
}

const SELECT: &str = "SELECT id, report_type, parameters, status, file_path, error_message, \
     user_id, created_at, finished_at, expires_at FROM report_job";

fn read(row: PgRow) -> Result<ReportJob, sqlx::Error> {
    let report_type: String = row.try_get("report_type")?;
    let status: String = row.try_get("status")?;
    let unknown = |column: &str, value: &str| {
        sqlx::Error::Decode(format!("unknown {column}: {value}").into())
    };
    Ok(ReportJob {
        id: row.try_get("id")?,
        report_type: ReportType::parse(&report_type)
            .ok_or_else(|| unknown("report_type", &report_type))?,
        parameters: row.try_get("parameters")?,
        status: ReportStatus::parse(&status).ok_or_else(|| unknown("status", &status))?,
        file_path: row.try_get("file_path")?,
        error_message: row.try_get("error_message")?,
        user_id: row.try_get("user_id")?,
        created_at: row.try_get("created_at")?,
        finished_at: row.try_get("finished_at")?,
        expires_at: row.try_get("expires_at")?,
    })
}

pub async fn insert(pool: &PgPool, job: &ReportJob) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO report_job (id, report_type, parameters, status, user_id, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(job.id)
    .bind(job.report_type.name())
    .bind(&job.parameters)
    .bind(job.status.name())
    .bind(job.user_id)
    .bind(job.created_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Stores the state of the job: its status, file, error and times.
pub async fn update(pool: &PgPool, job: &ReportJob) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE report_job SET status = $2, file_path = $3, error_message = $4, \
         finished_at = $5, expires_at = $6 WHERE id = $1",
    )
    .bind(job.id)
    .bind(job.status.name())
    .bind(&job.file_path)
    .bind(&job.error_message)
    .bind(job.finished_at)
    .bind(job.expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find(pool: &PgPool, id: Uuid) -> Result<Option<ReportJob>, sqlx::Error> {
    sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE id = $1")))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .map(read)
        .transpose()
}

/// The twenty newest jobs of a user.
pub async fn latest_for(pool: &PgPool, user_id: Uuid) -> Result<Vec<ReportJob>, sqlx::Error> {
    sqlx::query(AssertSqlSafe(format!(
        "{SELECT} WHERE user_id = $1 ORDER BY created_at DESC LIMIT 20"
    )))
    .bind(user_id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(read)
    .collect()
}

pub async fn expired(pool: &PgPool, now: DateTime<Utc>) -> Result<Vec<ReportJob>, sqlx::Error> {
    sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE expires_at < $1")))
        .bind(now)
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(read)
        .collect()
}

/// Jobs that are waiting or were being made, oldest first.
pub async fn unfinished(pool: &PgPool) -> Result<Vec<ReportJob>, sqlx::Error> {
    sqlx::query(AssertSqlSafe(format!(
        "{SELECT} WHERE status IN ('PENDING', 'RUNNING') ORDER BY created_at"
    )))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(read)
    .collect()
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM report_job WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
