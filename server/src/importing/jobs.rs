//! Contracts of the import jobs: accepting a file (FR-IMP-10), the journal (FR-IMP-12), reports
//! (FR-IMP-08), recovery after an interruption (FR-IMP-09) and publication (FR-IMP-11). They are
//! implemented by [`super::launcher`], [`super::journal`], [`super::report`] and
//! [`super::worker`].

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use tokio::io::{AsyncRead, AsyncWrite};
use uuid::Uuid;

use crate::auth::jwt::Principal;
use crate::error::ApiResult;
use crate::importing::dataset::Dataset;
use crate::importing::reader::Charset;

/// Input shared by the admin API, the command line and the scheduler.
pub struct Submission<'a> {
    pub dataset: Dataset,
    /// Base name without directories, 1 to 255 characters.
    pub file_name: String,
    /// Raw CSV bytes, read once; the launcher does not keep the reader.
    pub content: &'a mut (dyn AsyncRead + Unpin + Send),
    /// UTF-8 or Windows-1251, detected when absent.
    pub encoding: Option<Charset>,
    /// Semicolon, comma, vertical bar or tab, detected when absent.
    pub delimiter: Option<char>,
}

/// An accepted job, its status is `PENDING`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub id: Uuid,
    pub dataset: Dataset,
    pub file_name: String,
    pub created_at: DateTime<Utc>,
}

/// Accepts one CSV file for the import worker. Only the admission is synchronous: rows are
/// parsed, merged and recalculated by the worker.
///
/// The order of the checks after authorization, the same for every entry point:
/// 1. a file over 5 368 709 120 bytes is 413 `file-too-large`, checked on the real stream, which
///    is never held in memory as a whole;
/// 2. a missing or path-bearing file name, unsupported parameters and archives are 400;
/// 3. a `PENDING` or `RUNNING` job of the same data set is 409 `import-in-progress`;
/// 4. an empty file, an incompatible or undetectable format and missing required columns are 400
///    with field diagnostics.
///
/// Before returning, the input, the resolved format, the header records, the mapping snapshot and
/// the source identity are stored durably, and one `PENDING` job is registered atomically: of two
/// submissions of a data set only one wins. Other data sets wait for the single worker. Merging
/// is partial by default, a full snapshot is never inferred from a file name, size or date.
///
/// A refused file is not queued and its temporary copy is removed once the failure is certain.
/// Rows, local paths and credentials are not logged. The command line and the scheduler are
/// local adapters that no request parameter can select.
#[async_trait]
pub trait ImportLauncher: Send + Sync {
    /// From the admin interface: authorization (401, 403) comes before looking at the input, the
    /// actor is recorded.
    async fn submit_admin(
        &self,
        actor: Option<&Principal>,
        submission: Submission<'_>,
    ) -> ApiResult<Receipt>;

    /// From a trusted command line process, without an actor. It prints the id and does not wait
    /// for the worker.
    async fn submit_cli(&self, submission: Submission<'_>) -> ApiResult<Receipt>;

    /// One occurrence of a configured schedule, without an actor. A conflict skips the
    /// occurrence and leaves the active job alone.
    async fn submit_scheduled(&self, submission: Submission<'_>) -> ApiResult<Receipt>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStatus {
    Pending,
    Running,
    Done,
    Failed,
}

impl JobStatus {
    /// The name in the REST contract and in the journal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Running => "RUNNING",
            Self::Done => "DONE",
            Self::Failed => "FAILED",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Pending, Self::Running, Self::Done, Self::Failed]
            .into_iter()
            .find(|value| value.as_str() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Reading,
    Merging,
    Recalculating,
}

impl Stage {
    /// The name in the REST contract and in the journal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "READING",
            Self::Merging => "MERGING",
            Self::Recalculating => "RECALCULATING",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Reading, Self::Merging, Self::Recalculating]
            .into_iter()
            .find(|value| value.as_str() == name)
    }
}

/// Absolute counts without header records. Locations outside Moscow are not rejections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub rows_read: u64,
    pub rejected: u64,
    pub skipped_outside_moscow: u64,
}

/// Every key that already existed counts as updated, unchanged rows included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeCounts {
    pub inserted: u64,
    pub updated: u64,
}

/// What the admission stores with a new job, so that a restart reads the same file the same way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredInput {
    /// Where the immutable copy of the file is.
    pub reference: String,
    /// SHA-256 of the copy in hexadecimal.
    pub version: String,
    pub encoding: String,
    pub delimiter: char,
    /// The header records as CSV lines.
    pub headers: Vec<String>,
    /// JSON snapshot of the column mapping.
    pub mapping: String,
}

/// A journal entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub id: Uuid,
    /// Changes with every owner of the job; a stale worker cannot write.
    pub generation: i64,
    pub dataset: Dataset,
    pub file_name: String,
    /// Absent for command line and scheduled imports.
    pub actor_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub status: JobStatus,
    /// Absent for pending and done jobs; a failed one keeps the stage of the failure.
    pub stage: Option<Stage>,
    pub progress: Progress,
    /// Absent until the data is committed.
    pub counts: Option<MergeCounts>,
    /// Failed jobs only.
    pub failure_reason: Option<String>,
}

/// One rejected row: its physical start line (headers included, from 1), the source column if
/// there is one and a safe reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedRow {
    pub line: u64,
    pub field: Option<String>,
    pub message: String,
}

/// An entry with its first 100 rejections in file order; the total is in the summary.
#[derive(Clone, Debug)]
pub struct Details {
    pub summary: Summary,
    pub errors: Vec<RejectedRow>,
}

/// Entries by descending creation time, then descending id.
#[derive(Clone, Debug)]
pub struct JournalPage {
    pub content: Vec<Summary>,
    pub total_elements: u64,
}

/// Persistence of `import_job` and `import_rejection`. Callers check for ADMIN and keep raw rows
/// out of diagnostics.
///
/// Every change is atomic and takes part in the transaction of the caller. Invalid bounds, a
/// transition that is not allowed, an unknown job and a generation that no longer owns the job
/// are errors.
#[async_trait]
pub trait ImportJobJournal: Send + Sync {
    /// Registers an accepted file. `None` if the data set already has an unfinished job (409).
    async fn enqueue(
        &self,
        connection: &mut PgConnection,
        dataset: Dataset,
        file_name: &str,
        actor_id: Option<Uuid>,
        input: &StoredInput,
    ) -> anyhow::Result<Option<Uuid>>;

    /// Starts the oldest pending job in the reading stage, `None` if a job runs or none waits.
    async fn claim_next(&self, connection: &mut PgConnection) -> anyhow::Result<Option<Summary>>;

    /// Sets the counts of the reading stage, which never go down. During a replay the published
    /// counts stay until the worker reaches them again; the same snapshot twice changes nothing.
    async fn record_progress(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
        progress: Progress,
    ) -> anyhow::Result<()>;

    /// Moves a running job from reading to merging after the last record.
    async fn begin_merge(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
    ) -> anyhow::Result<()>;

    /// Records the counts and enters the recalculation, in the transaction of the upsert.
    async fn record_merge(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
        counts: MergeCounts,
    ) -> anyhow::Result<()>;

    /// Marks a job done after the recalculation, only if the rows read equal inserted plus
    /// updated plus rejected plus skipped.
    async fn complete(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
    ) -> anyhow::Result<()>;

    /// Marks a running job failed after the rollback; the stage and committed counts stay.
    async fn fail(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
        generation: i64,
        safe_reason: &str,
    ) -> anyhow::Result<()>;

    /// Counts and safe diagnostics are kept after the rejected rows themselves expire.
    async fn find(
        &self,
        connection: &mut PgConnection,
        id: Uuid,
    ) -> anyhow::Result<Option<Details>>;

    /// Entries matching the filters, newest first. `page` is 0 to 10000, `size` 1 to 100; a page
    /// beyond the end is empty but carries the total.
    async fn list(
        &self,
        connection: &mut PgConnection,
        dataset: Option<Dataset>,
        status: Option<JobStatus>,
        page: u32,
        size: u32,
    ) -> anyhow::Result<JournalPage>;
}

/// Counts of a job from one snapshot of the journal, header records excluded. Inserted and
/// updated are absent until the merge commits. For a done job the rows read equal the sum of all
/// the other counts.
#[derive(Clone, Debug)]
pub struct Report {
    pub rows_read: u64,
    pub inserted: Option<u64>,
    pub updated: Option<u64>,
    pub rejected: u64,
    pub skipped_outside_moscow: u64,
    /// The first 100 rejections in source order.
    pub errors: Vec<RejectedRow>,
}

/// The rejected rows of one job, streamed with bounded buffers; nothing is opened before
/// [`CsvContent::write_to`].
#[async_trait]
pub trait CsvContent: Send {
    /// Writes UTF-8 with a byte order mark and the delimiter of the source: the header records and
    /// fields of the source with `import_line` and `import_error` in front. A row that could not
    /// be split goes whole into the first source field. Skips outside Moscow are not included,
    /// without rejections there are headers only.
    ///
    /// A nonnumeric cell that starts with `=`, `+`, `-`, `@`, a tab or a carriage return gets an
    /// apostrophe. A corrected file uploaded again has the two columns ignored and only that
    /// escaping undone. The output is not closed.
    async fn write_to(
        &mut self,
        output: &mut (dyn AsyncWrite + Unpin + Send),
    ) -> anyhow::Result<()>;
}

/// Whether the rejected rows can be downloaded, decided before any byte of the response.
pub enum Download {
    Ready {
        /// Such as `rejected-access-points-2026-12-26.csv`: the data set and the date of the
        /// import in Moscow.
        file_name: String,
        content: Box<dyn CsvContent>,
    },
    /// 404.
    UnknownJob,
    /// 409, pending or running.
    NotFinished,
    /// 410, more than 30 days after the end.
    Expired,
}

/// Reading of the journal and of rejected rows. The caller checks for ADMIN and sends downloads
/// as `text/csv` attachments with `Cache-Control: no-store`, without range requests. No server
/// paths, raw records or internal messages in the output.
#[async_trait]
pub trait ImportReportService: Send + Sync {
    /// `None` for an unknown job; the report stays after the export has expired.
    async fn report(&self, job_id: Uuid) -> anyhow::Result<Option<Report>>;

    /// Done and failed jobs can be exported up to 30 days after their end; after that the raw
    /// rows are deleted. Missing source metadata before that is an error.
    async fn rejected(&self, job_id: Uuid) -> anyhow::Result<Download>;
}

/// The stage that was resumed, or why there was nothing to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryOutcome {
    ReplayedInput,
    ResumedRecalculation,
    Busy,
    NotInterrupted,
    UnknownJob,
}

/// Data derived from the access points, rebuilt when an import is published (FR-IMP-11). The
/// calls take part in the publication transaction and may be repeated. No module implements them
/// yet; until one does, no file is accepted.
#[async_trait]
pub trait Calculations: Send + Sync {
    async fn rebuild_links(
        &self,
        transaction: &mut PgConnection,
        job_id: Uuid,
    ) -> anyhow::Result<()>;

    async fn rebuild_profiles(
        &self,
        transaction: &mut PgConnection,
        job_id: Uuid,
    ) -> anyhow::Result<()>;

    async fn invalidate_caches(
        &self,
        transaction: &mut PgConnection,
        job_id: Uuid,
    ) -> anyhow::Result<()>;
}

/// Recovery of a job left running by a stopped process. The worker looks for such jobs at startup
/// and retries passing infrastructure failures without turning them into rejected rows.
///
/// A later submission of a finished data set is a new job: it matches by the external key of the
/// data set, keeps internal ids and absent records and never reuses the duplicates seen.
#[async_trait]
pub trait ImportRecovery: Send + Sync {
    /// Takes the job over exclusively, respecting the single worker: `Busy` if another owns it,
    /// pending, done and failed jobs are `NotInterrupted`. A stale worker cannot commit after the
    /// owner changes.
    ///
    /// Before the merge commit the stored input is read again from the start with the same data
    /// set, format and mapping, replacing the staging rows, the duplicates seen, the rejections
    /// and the progress of the attempt, without counting anything twice. After that commit only
    /// the recalculation and the publication are repeated. A job is done after a successful
    /// recalculation with reconciled counts. A missing or changed input before the merge fails the
    /// job and leaves the target rows alone; a permanent failure records the stage and a safe
    /// reason, and a failed recalculation keeps the committed rows and the previous results.
    async fn resume(&self, job_id: Uuid) -> anyhow::Result<RecoveryOutcome>;
}
