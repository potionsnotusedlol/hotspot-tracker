//! Counts of a job, the export of its rejected rows and their expiry (FR-IMP-08).

use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, Utc};
use futures_util::TryStreamExt as _;
use sqlx::PgPool;
use tokio::io::{AsyncWrite, AsyncWriteExt as _};
use uuid::Uuid;

use crate::importing::jobs::{
    CsvContent, Download, ImportJobJournal as _, ImportReportService, Report,
};
use crate::importing::journal::PostgresImportJournal;
use crate::importing::schedule::moscow;

/// Deletes the raw rows of jobs that ended more than 30 days ago; counts and diagnostics stay.
pub async fn expire(pool: &PgPool) -> sqlx::Result<()> {
    let mut transaction = pool.begin().await?;
    sqlx::query(
        "UPDATE import_rejection SET source_row = NULL WHERE source_row IS NOT NULL \
         AND job_id IN (SELECT id FROM import_job WHERE finished_at < now() - interval '720 hours')",
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "UPDATE import_job SET source_headers = NULL WHERE source_headers IS NOT NULL \
         AND finished_at < now() - interval '720 hours'",
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await
}

/// The reports over the journal.
pub struct PostgresImportReport {
    pool: PgPool,
}

impl PostgresImportReport {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

type Finished = (String, DateTime<Utc>, Option<DateTime<Utc>>, Option<bool>);

#[async_trait]
impl ImportReportService for PostgresImportReport {
    async fn report(&self, job_id: Uuid) -> anyhow::Result<Option<Report>> {
        let mut connection = self.pool.acquire().await?;
        let found = PostgresImportJournal.find(&mut connection, job_id).await?;
        Ok(found.map(|details| {
            let summary = details.summary;
            Report {
                rows_read: summary.progress.rows_read,
                inserted: summary.counts.map(|counts| counts.inserted),
                updated: summary.counts.map(|counts| counts.updated),
                rejected: summary.progress.rejected,
                skipped_outside_moscow: summary.progress.skipped_outside_moscow,
                errors: details.errors,
            }
        }))
    }

    async fn rejected(&self, job_id: Uuid) -> anyhow::Result<Download> {
        let found: Option<Finished> = sqlx::query_as(
            "SELECT dataset, created_at, finished_at, \
             clock_timestamp() > finished_at + interval '720 hours' FROM import_job WHERE id = $1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some((dataset, created_at, finished_at, expired)) = found else {
            return Ok(Download::UnknownJob);
        };
        if finished_at.is_none() {
            return Ok(Download::NotFinished);
        }
        if expired == Some(true) {
            return Ok(Download::Expired);
        }
        let date = created_at
            .with_timezone::<FixedOffset>(&moscow())
            .date_naive();
        let dataset = dataset.to_ascii_lowercase().replace('_', "-");
        Ok(Download::Ready {
            file_name: format!("rejected-{dataset}-{date}.csv"),
            content: Box::new(Rejections {
                pool: self.pool.clone(),
                job_id,
            }),
        })
    }
}

/// The export of one job, read from one snapshot of the database.
struct Rejections {
    pool: PgPool,
    job_id: Uuid,
}

#[async_trait]
impl CsvContent for Rejections {
    async fn write_to(
        &mut self,
        output: &mut (dyn AsyncWrite + Unpin + Send),
    ) -> anyhow::Result<()> {
        let mut transaction = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let source: Option<(Option<Vec<String>>, String)> = sqlx::query_as(
            "SELECT source_headers, source_delimiter FROM import_job \
             WHERE id = $1 AND clock_timestamp() <= finished_at + interval '720 hours'",
        )
        .bind(self.job_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((Some(headers), delimiter)) = source else {
            anyhow::bail!("Export is unavailable");
        };
        output.write_all("\u{feff}".as_bytes()).await?;
        for header in headers {
            let line = format!("import_line{delimiter}import_error{delimiter}{header}\r\n");
            output.write_all(line.as_bytes()).await?;
        }
        {
            let mut rows = sqlx::query_as::<_, (i64, String, Option<String>)>(
                "SELECT source_line, message, source_row FROM import_rejection WHERE job_id = $1 \
                 ORDER BY source_line",
            )
            .bind(self.job_id)
            .fetch(&mut *transaction);
            while let Some((line, message, source_row)) = rows.try_next().await? {
                let message = message.replace('"', "\"\"");
                let source_row = source_row.unwrap_or_default();
                let line = format!("{line}{delimiter}\"{message}\"{delimiter}{source_row}\r\n");
                output.write_all(line.as_bytes()).await?;
            }
        }
        output.flush().await?;
        transaction.rollback().await?;
        Ok(())
    }
}
