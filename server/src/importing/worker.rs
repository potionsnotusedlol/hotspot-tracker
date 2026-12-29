//! The single worker that processes queued files, resumes interrupted ones (FR-IMP-09) and
//! publishes the result (FR-IMP-11).

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::importing::attempt::{AttemptError, WifiAttempt};
use crate::importing::dataset::Dataset;
use crate::importing::jobs::{
    Calculations, ImportJobJournal as _, ImportRecovery, JobStatus, MergeCounts, RecoveryOutcome,
    Stage, Summary,
};
use crate::importing::journal::PostgresImportJournal;
use crate::importing::loader::PostgresWifiImportLoader;
use crate::importing::reader::Charset;
use crate::importing::spool::PreparedRows;
use crate::importing::stages::WifiImportLoader as _;

/// What the journal keeps about the input of a job that is not merged yet.
struct Source {
    path: PathBuf,
    version: String,
    charset: Charset,
    delimiter: char,
    mapping: Option<String>,
}

pub struct ImportWorker {
    pool: PgPool,
    calculations: Option<Arc<dyn Calculations>>,
}

impl ImportWorker {
    pub fn new(pool: PgPool, calculations: Option<Arc<dyn Calculations>>) -> Self {
        Self { pool, calculations }
    }

    /// Resumes the running job or else takes the next queued one. Without the calculations
    /// nothing is touched.
    pub async fn poll(&self) -> anyhow::Result<()> {
        if self.calculations.is_none() {
            return Ok(());
        }
        let running: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM import_job WHERE status = 'RUNNING'")
                .fetch_optional(&self.pool)
                .await?;
        if let Some(id) = running {
            self.resume(id).await?;
            return Ok(());
        }
        let mut connection = self.pool.acquire().await?;
        let next = PostgresImportJournal.claim_next(&mut connection).await?;
        drop(connection);
        if let Some(job) = next {
            self.run(job).await?;
        }
        Ok(())
    }

    async fn find(&self, id: Uuid) -> anyhow::Result<Option<Summary>> {
        let mut connection = self.pool.acquire().await?;
        let found = PostgresImportJournal.find(&mut connection, id).await?;
        Ok(found.map(|details| details.summary))
    }

    async fn run(&self, job: Summary) -> anyhow::Result<RecoveryOutcome> {
        if job.stage == Some(Stage::Recalculating) {
            self.publish(job.id, job.generation).await?;
            return Ok(RecoveryOutcome::ResumedRecalculation);
        }
        let source = self.source(&job).await?;
        let mut rows = PreparedRows::new()?;
        if let Err(error) = self.read(&job, &source, &mut rows).await {
            if let AttemptError::Input(_) = error {
                let mut connection = self.pool.acquire().await?;
                PostgresImportJournal
                    .fail(
                        &mut connection,
                        job.id,
                        job.generation,
                        "Cannot process the stored input",
                    )
                    .await?;
                drop(connection);
                self.discard(&job, &source.path).await?;
            }
            return Err(error.into());
        }
        let mut connection = self.pool.acquire().await?;
        PostgresImportJournal
            .begin_merge(&mut connection, job.id, job.generation)
            .await?;
        drop(connection);
        let mut transaction = self.pool.begin().await?;
        let counts = PostgresWifiImportLoader
            .load(&mut transaction, job.id, &mut rows)
            .await?;
        PostgresImportJournal
            .record_merge(
                &mut transaction,
                job.id,
                job.generation,
                MergeCounts {
                    inserted: counts.inserted,
                    updated: counts.updated,
                },
            )
            .await?;
        transaction.commit().await?;
        self.discard(&job, &source.path).await?;
        self.publish(job.id, job.generation).await?;
        Ok(RecoveryOutcome::ReplayedInput)
    }

    async fn source(&self, job: &Summary) -> anyhow::Result<Source> {
        type Row = (
            Option<String>,
            Option<String>,
            String,
            String,
            Option<String>,
        );
        let (path, version, encoding, delimiter, mapping): Row = sqlx::query_as(
            "SELECT source_ref, source_version, source_encoding, source_delimiter, \
             mapping_snapshot->>'version' FROM import_job WHERE id = $1 AND worker_generation = $2",
        )
        .bind(job.id)
        .bind(job.generation)
        .fetch_one(&self.pool)
        .await?;
        let missing = || anyhow::anyhow!("The import has no stored input");
        Ok(Source {
            path: path.ok_or_else(missing)?.into(),
            version: version.ok_or_else(missing)?,
            charset: match encoding.as_str() {
                "UTF-8" => Charset::Utf8,
                "windows-1251" => Charset::Windows1251,
                _ => anyhow::bail!("Unknown encoding of the stored input"),
            },
            delimiter: delimiter.chars().next().ok_or_else(missing)?,
            mapping,
        })
    }

    /// Checks that the stored copy is unchanged before and after it is read.
    async fn read(
        &self,
        job: &Summary,
        source: &Source,
        rows: &mut PreparedRows,
    ) -> Result<(), AttemptError> {
        if job.dataset != Dataset::AccessPoints || source.mapping.as_deref() != Some("1") {
            return Err(AttemptError::Input(anyhow::anyhow!(
                "Unsupported import mapping"
            )));
        }
        verify(source).await?;
        WifiAttempt::new(&self.pool, job, rows)
            .read(&source.path, source.charset, source.delimiter)
            .await?;
        verify(source).await
    }

    /// Removes what only the reading needed.
    async fn discard(&self, job: &Summary, input: &Path) -> anyhow::Result<()> {
        sqlx::query("DELETE FROM import_seen WHERE job_id = $1 AND generation <= $2")
            .bind(job.id)
            .bind(job.generation)
            .execute(&self.pool)
            .await?;
        match tokio::fs::remove_file(input).await {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// Rebuilds the derived data and marks the job done, in one transaction.
    async fn publish(&self, id: Uuid, generation: i64) -> anyhow::Result<()> {
        let calculations = self
            .calculations
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No calculations are available"))?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "SELECT id FROM import_job WHERE id = $1 AND worker_generation = $2 \
             AND status = 'RUNNING' AND stage = 'RECALCULATING' \
             AND lease_until > clock_timestamp() FOR UPDATE",
        )
        .bind(id)
        .bind(generation)
        .fetch_one(&mut *transaction)
        .await?;
        calculations.rebuild_links(&mut transaction, id).await?;
        calculations.rebuild_profiles(&mut transaction, id).await?;
        sqlx::query("SELECT public.refresh_wifi_stats()")
            .execute(&mut *transaction)
            .await?;
        calculations.invalidate_caches(&mut transaction, id).await?;
        PostgresImportJournal
            .complete(&mut transaction, id, generation)
            .await?;
        transaction.commit().await?;
        Ok(())
    }
}

/// The SHA-256 of the file must be the one of the admission.
async fn verify(source: &Source) -> Result<(), AttemptError> {
    let path = source.path.clone();
    let digest = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
        let mut file = File::open(path)?;
        let mut digest = Sha256::new();
        let mut buffer = vec![0; 65_536];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                return Ok(digest.finalize());
            }
            digest.update(&buffer[..count]);
        }
    })
    .await
    .map_err(|error| AttemptError::Failed(error.into()))?
    .map_err(|error| AttemptError::Input(error.into()))?;
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    if digest != source.version {
        return Err(AttemptError::Input(anyhow::anyhow!("Input changed")));
    }
    Ok(())
}

#[async_trait]
impl ImportRecovery for ImportWorker {
    async fn resume(&self, job_id: Uuid) -> anyhow::Result<RecoveryOutcome> {
        let Some(old) = self.find(job_id).await? else {
            return Ok(RecoveryOutcome::UnknownJob);
        };
        if old.status != JobStatus::Running {
            return Ok(RecoveryOutcome::NotInterrupted);
        }
        let claimed = sqlx::query(
            "UPDATE import_job SET worker_generation = worker_generation + 1, \
             lease_until = clock_timestamp() + interval '5 minutes', \
             stage = CASE WHEN stage = 'MERGING' THEN 'READING' ELSE stage END \
             WHERE id = $1 AND status = 'RUNNING' AND lease_until <= clock_timestamp() \
             AND worker_generation = $2",
        )
        .bind(job_id)
        .bind(old.generation)
        .execute(&self.pool)
        .await?
        .rows_affected();
        if claimed == 0 {
            return Ok(RecoveryOutcome::Busy);
        }
        match self.find(job_id).await? {
            Some(job) if job.generation == old.generation + 1 => self.run(job).await,
            _ => Ok(RecoveryOutcome::Busy),
        }
    }
}
