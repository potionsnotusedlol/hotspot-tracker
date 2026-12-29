//! The import journal in `import_job` and `import_rejection` (FR-IMP-12).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{Connection as _, PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::importing::dataset::Dataset;
use crate::importing::jobs::{
    Details, ImportJobJournal, JobStatus, JournalPage, MergeCounts, Progress, RejectedRow, Stage,
    StoredInput, Summary,
};

const COLUMNS: &str = "id, worker_generation, dataset, file_name, started_by, created_at, \
     started_at, finished_at, status, stage, rows_read, rejected, skipped_outside_moscow, \
     inserted, updated, failure_reason";

/// The journal over PostgreSQL.
pub struct PostgresImportJournal;

#[derive(sqlx::FromRow)]
struct JobRow {
    id: Uuid,
    worker_generation: i64,
    dataset: String,
    file_name: String,
    started_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
    status: String,
    stage: Option<String>,
    rows_read: i64,
    rejected: i64,
    skipped_outside_moscow: i64,
    inserted: Option<i64>,
    updated: Option<i64>,
    failure_reason: Option<String>,
}

impl TryFrom<JobRow> for Summary {
    type Error = anyhow::Error;

    fn try_from(row: JobRow) -> anyhow::Result<Self> {
        let unknown = || anyhow::anyhow!("Unknown value in the import journal");
        let counts = match (row.inserted, row.updated) {
            (Some(inserted), Some(updated)) => Some(MergeCounts {
                inserted: u64::try_from(inserted)?,
                updated: u64::try_from(updated)?,
            }),
            _ => None,
        };
        Ok(Self {
            id: row.id,
            generation: row.worker_generation,
            dataset: Dataset::parse(&row.dataset).ok_or_else(unknown)?,
            file_name: row.file_name,
            actor_id: row.started_by,
            created_at: row.created_at,
            started_at: row.started_at,
            finished_at: row.finished_at,
            status: JobStatus::parse(&row.status).ok_or_else(unknown)?,
            stage: row
                .stage
                .map(|stage| Stage::parse(&stage).ok_or_else(unknown))
                .transpose()?,
            progress: Progress {
                rows_read: u64::try_from(row.rows_read)?,
                rejected: u64::try_from(row.rejected)?,
                skipped_outside_moscow: u64::try_from(row.skipped_outside_moscow)?,
            },
            counts,
            failure_reason: row.failure_reason,
        })
    }
}

/// A change must hit the job it names, otherwise the stage is wrong or the lease has passed.
fn changed_one(rows: u64) -> anyhow::Result<()> {
    anyhow::ensure!(rows == 1, "Invalid stage or expired import lease");
    Ok(())
}

/// A consistent view for reads of several statements, unless the caller has a transaction.
async fn snapshot(connection: &mut PgConnection) -> sqlx::Result<Transaction<'_, Postgres>> {
    if connection.is_in_transaction() {
        connection.begin().await
    } else {
        connection
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await
    }
}

#[async_trait]
impl ImportJobJournal for PostgresImportJournal {
    async fn enqueue(
        &self,
        connection: &mut PgConnection,
        dataset: Dataset,
        file_name: &str,
        actor_id: Option<Uuid>,
        input: &StoredInput,
    ) -> anyhow::Result<Option<Uuid>> {
        anyhow::ensure!(
            !file_name.trim().is_empty()
                && file_name.encode_utf16().count() <= 255
                && !file_name.contains(['/', '\\']),
            "Invalid filename"
        );
        let id = sqlx::query_scalar(
            "INSERT INTO import_job(dataset, file_name, started_by, source_ref, source_version, \
             source_encoding, source_delimiter, source_headers, mapping_snapshot) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb) ON CONFLICT DO NOTHING \
             RETURNING id",
        )
        .bind(dataset.as_str())
        .bind(file_name)
        .bind(actor_id)
        .bind(&input.reference)
        .bind(&input.version)
        .bind(&input.encoding)
        .bind(input.delimiter.to_string())
        .bind(&input.headers)
        .bind(&input.mapping)
        .fetch_optional(connection)
        .await?;
        Ok(id)
    }

    async fn claim_next(&self, connection: &mut PgConnection) -> anyhow::Result<Option<Summary>> {
        let row: Option<JobRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "UPDATE import_job SET status = 'RUNNING', stage = 'READING', started_at = now(), \
             worker_generation = worker_generation + 1, \
             lease_until = clock_timestamp() + interval '5 minutes' \
             WHERE id = (SELECT id FROM import_job WHERE status = 'PENDING' \
                 AND NOT EXISTS (SELECT FROM import_job WHERE status = 'RUNNING') \
                 ORDER BY created_at, id LIMIT 1 FOR UPDATE) \
             AND status = 'PENDING' RETURNING {COLUMNS}"
        )))
        .fetch_optional(connection)
        .await?;
        row.map(Summary::try_from).transpose()
    }

    async fn record_progress(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
        progress: Progress,
    ) -> anyhow::Result<()> {
        let rows = sqlx::query(
            "UPDATE import_job SET rows_read = $3, rejected = $4, skipped_outside_moscow = $5 \
             WHERE id = $1 AND worker_generation = $2 AND status = 'RUNNING' \
             AND lease_until > clock_timestamp() AND stage = 'READING' \
             AND rows_read <= $3 AND rejected <= $4 AND skipped_outside_moscow <= $5",
        )
        .bind(id)
        .bind(generation)
        .bind(i64::try_from(progress.rows_read)?)
        .bind(i64::try_from(progress.rejected)?)
        .bind(i64::try_from(progress.skipped_outside_moscow)?)
        .execute(connection)
        .await?
        .rows_affected();
        changed_one(rows)
    }

    async fn begin_merge(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
    ) -> anyhow::Result<()> {
        let rows = sqlx::query(
            "UPDATE import_job SET stage = 'MERGING' WHERE id = $1 AND worker_generation = $2 \
             AND status = 'RUNNING' AND lease_until > clock_timestamp() AND stage = 'READING'",
        )
        .bind(id)
        .bind(generation)
        .execute(connection)
        .await?
        .rows_affected();
        changed_one(rows)
    }

    async fn record_merge(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
        counts: MergeCounts,
    ) -> anyhow::Result<()> {
        let rows = sqlx::query(
            "UPDATE import_job SET inserted = $3, updated = $4, stage = 'RECALCULATING', \
             source_ref = NULL, source_version = NULL \
             WHERE id = $1 AND worker_generation = $2 AND status = 'RUNNING' \
             AND lease_until > clock_timestamp() AND stage = 'MERGING'",
        )
        .bind(id)
        .bind(generation)
        .bind(i64::try_from(counts.inserted)?)
        .bind(i64::try_from(counts.updated)?)
        .execute(connection)
        .await?
        .rows_affected();
        changed_one(rows)
    }

    async fn complete(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
    ) -> anyhow::Result<()> {
        let rows = sqlx::query(
            "UPDATE import_job SET status = 'DONE', finished_at = clock_timestamp(), \
             lease_until = NULL, stage = NULL \
             WHERE id = $1 AND worker_generation = $2 AND status = 'RUNNING' \
             AND lease_until > clock_timestamp() AND stage = 'RECALCULATING'",
        )
        .bind(id)
        .bind(generation)
        .execute(connection)
        .await?
        .rows_affected();
        changed_one(rows)
    }

    async fn fail(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
        safe_reason: &str,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(!safe_reason.trim().is_empty(), "Empty failure reason");
        let rows = sqlx::query(
            "UPDATE import_job SET status = 'FAILED', finished_at = clock_timestamp(), \
             lease_until = NULL, failure_reason = $3, source_ref = NULL, source_version = NULL \
             WHERE id = $1 AND worker_generation = $2 AND status = 'RUNNING' \
             AND lease_until > clock_timestamp()",
        )
        .bind(id)
        .bind(generation)
        .bind(safe_reason)
        .execute(connection)
        .await?
        .rows_affected();
        changed_one(rows)
    }

    async fn find(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
    ) -> anyhow::Result<Option<Details>> {
        let mut transaction = snapshot(connection).await?;
        let row: Option<JobRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM import_job WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let errors: Vec<(i64, Option<String>, String)> = sqlx::query_as(
            "SELECT source_line, field, message FROM import_rejection WHERE job_id = $1 \
             ORDER BY source_line LIMIT 100",
        )
        .bind(id)
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        let errors = errors
            .into_iter()
            .map(|(line, field, message)| {
                Ok(RejectedRow {
                    line: u64::try_from(line)?,
                    field,
                    message,
                })
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Some(Details {
            summary: row.try_into()?,
            errors,
        }))
    }

    async fn list(
        &self,
        connection: &mut PgConnection,
        dataset: Option<Dataset>,
        status: Option<JobStatus>,
        page: u32,
        size: u32,
    ) -> anyhow::Result<JournalPage> {
        anyhow::ensure!(page <= 10_000 && (1..=100).contains(&size), "Invalid page");
        const FILTER: &str = "FROM import_job WHERE dataset = coalesce($1, dataset) AND status = coalesce($2, status)";
        let dataset = dataset.map(Dataset::as_str);
        let status = status.map(JobStatus::as_str);
        let mut transaction = snapshot(connection).await?;
        let rows: Vec<JobRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} {FILTER} ORDER BY created_at DESC, id DESC LIMIT $3 OFFSET $4"
        )))
        .bind(dataset)
        .bind(status)
        .bind(i64::from(size))
        .bind(i64::from(page) * i64::from(size))
        .fetch_all(&mut *transaction)
        .await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {FILTER}")))
                .bind(dataset)
                .bind(status)
                .fetch_one(&mut *transaction)
                .await?;
        transaction.commit().await?;
        Ok(JournalPage {
            content: rows
                .into_iter()
                .map(Summary::try_from)
                .collect::<anyhow::Result<_>>()?,
            total_elements: u64::try_from(total)?,
        })
    }
}
