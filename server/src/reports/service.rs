//! The report queue, access to reports and their retention (FR-REP-05..07).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Days, Local, NaiveTime, TimeZone, Utc};
use sqlx::PgPool;
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use super::excel::ReportWriter;
use super::job::{self, ReportJob};
use super::params::ReportParams;
use super::{ReportStatus, ReportType};
use crate::ports::PortError;

/// Jobs waiting for a worker; one more is rejected.
pub const QUEUE_CAPACITY: usize = 50;
/// Reports made at the same time.
pub const WORKERS: usize = 4;

const QUEUE_FULL: &str = "Очередь отчётов заполнена, попробуйте через несколько минут";
const GENERATION_FAILED: &str = "Не удалось сформировать отчёт, попробуйте позже";
const NOT_FOUND: &str = "Отчёт не найден";
const NOT_READY: &str = "Отчёт ещё не готов";

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    /// The user may not have this report.
    #[error("{0}")]
    Denied(&'static str),
    /// The parameters are wrong.
    #[error("{0}")]
    Invalid(&'static str),
    /// There is no such report, it belongs to someone else or is not ready.
    #[error("{0}")]
    NotFound(&'static str),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// The receiving end of the queue, to be given to [`spawn_workers`].
pub type ReportQueue = mpsc::Receiver<Uuid>;

pub struct ReportService {
    pool: PgPool,
    queue: mpsc::Sender<Uuid>,
}

impl ReportService {
    pub fn new(pool: PgPool) -> (Self, ReportQueue) {
        let (queue, receiver) = mpsc::channel(QUEUE_CAPACITY);
        (Self { pool, queue }, receiver)
    }

    /// Saves the job and queues it. A job that does not fit into the queue is failed at once.
    pub async fn request(
        &self,
        kind: ReportType,
        params: &ReportParams,
        owner: Uuid,
        admin: bool,
    ) -> Result<ReportJob, ReportError> {
        if kind.admin_only() && !admin {
            return Err(ReportError::Denied(
                "Этот отчёт доступен только администратору",
            ));
        }
        params.validate(kind).map_err(ReportError::Invalid)?;
        let mut job = ReportJob::new(kind, params.to_query(), owner);
        job::insert(&self.pool, &job).await?;
        self.enqueue(&mut job).await?;
        Ok(job)
    }

    async fn enqueue(&self, job: &mut ReportJob) -> Result<(), sqlx::Error> {
        if self.queue.try_send(job.id).is_err() {
            tracing::warn!(job = %job.id, "report queue is full, job rejected");
            job.mark_failed(QUEUE_FULL, Utc::now());
            job::update(&self.pool, job).await?;
        }
        Ok(())
    }

    /// Queues the jobs a restart has interrupted.
    pub async fn requeue_unfinished(&self) -> Result<(), sqlx::Error> {
        for mut job in job::unfinished(&self.pool).await? {
            job.status = ReportStatus::Pending;
            job::update(&self.pool, &job).await?;
            self.enqueue(&mut job).await?;
        }
        Ok(())
    }

    /// The newest reports of a user.
    pub async fn list_for(&self, owner: Uuid) -> Result<Vec<ReportJob>, sqlx::Error> {
        job::latest_for(&self.pool, owner).await
    }

    /// The owner sees own reports and an admin sees all. A foreign report looks like a missing one.
    pub async fn find(&self, id: Uuid, user: Uuid, admin: bool) -> Result<ReportJob, ReportError> {
        job::find(&self.pool, id)
            .await?
            .filter(|job| admin || job.user_id == user)
            .ok_or(ReportError::NotFound(NOT_FOUND))
    }

    /// The file of a finished report.
    pub async fn ready_file(
        &self,
        id: Uuid,
        user: Uuid,
        admin: bool,
    ) -> Result<PathBuf, ReportError> {
        let job = self.find(id, user, admin).await?;
        match (job.status, job.file_path) {
            (ReportStatus::Done, Some(path)) => Ok(PathBuf::from(path)),
            _ => Err(ReportError::NotFound(NOT_READY)),
        }
    }

    /// Deletes expired jobs together with their files.
    pub async fn remove_expired(&self) -> Result<(), sqlx::Error> {
        for job in job::expired(&self.pool, Utc::now()).await? {
            if let Some(path) = &job.file_path {
                delete_file(Path::new(path)).await;
            }
            job::delete(&self.pool, job.id).await?;
        }
        Ok(())
    }
}

async fn delete_file(path: &Path) {
    match tokio::fs::remove_file(path).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "could not delete report file")
        }
    }
}

/// Makes the file of one queued job.
pub struct ReportWorker {
    pool: PgPool,
    writer: ReportWriter,
    storage_dir: PathBuf,
}

impl ReportWorker {
    pub fn new(pool: PgPool, writer: ReportWriter, storage_dir: PathBuf) -> Self {
        Self {
            pool,
            writer,
            storage_dir,
        }
    }

    /// The job is RUNNING while the file is written, then DONE, or FAILED with the partial file
    /// removed. Only an error written for the user is shown to them.
    pub async fn generate(&self, id: Uuid) -> Result<(), sqlx::Error> {
        let Some(mut job) = job::find(&self.pool, id).await? else {
            tracing::warn!(job = %id, "queued report job does not exist");
            return Ok(());
        };
        job.status = ReportStatus::Running;
        job::update(&self.pool, &job).await?;

        let target = self.target(id);
        let outcome = match ReportParams::from_query(&job.parameters) {
            Ok(params) => self.writer.write(job.report_type, &params, &target).await,
            Err(error) => Err(PortError::Failed(error.into())),
        };
        match outcome {
            Ok(()) => job.mark_done(target.to_string_lossy().into_owned(), Utc::now()),
            Err(PortError::Rejected(message)) => {
                delete_file(&target).await;
                job.mark_failed(&message, Utc::now());
            }
            Err(error) => {
                tracing::error!(job = %id, ?error, "could not generate report");
                delete_file(&target).await;
                job.mark_failed(GENERATION_FAILED, Utc::now());
            }
        }
        job::update(&self.pool, &job).await
    }

    fn target(&self, id: Uuid) -> PathBuf {
        self.storage_dir.join(format!("{id}.xlsx"))
    }

    /// Ends a job whose generation crashed, so that the page does not poll it forever.
    async fn abandon(&self, id: Uuid) -> Result<(), sqlx::Error> {
        delete_file(&self.target(id)).await;
        if let Some(mut job) = job::find(&self.pool, id).await? {
            job.mark_failed(GENERATION_FAILED, Utc::now());
            job::update(&self.pool, &job).await?;
        }
        Ok(())
    }
}

/// Starts [`WORKERS`] tasks that take jobs from the queue until the service is dropped.
pub fn spawn_workers(queue: ReportQueue, worker: Arc<ReportWorker>) {
    let queue = Arc::new(Mutex::new(queue));
    for _ in 0..WORKERS {
        let queue = Arc::clone(&queue);
        let worker = Arc::clone(&worker);
        tokio::spawn(async move {
            loop {
                let next = queue.lock().await.recv().await;
                let Some(id) = next else {
                    break;
                };
                // A separate task keeps the worker alive if the generation panics.
                let job_worker = Arc::clone(&worker);
                let outcome = tokio::spawn(async move { job_worker.generate(id).await }).await;
                let outcome = match outcome {
                    Ok(outcome) => outcome,
                    Err(panic) => {
                        tracing::error!(job = %id, %panic, "report generation crashed");
                        worker.abandon(id).await
                    }
                };
                if let Err(error) = outcome {
                    tracing::error!(job = %id, %error, "could not store the report job");
                }
            }
        });
    }
}

/// Removes expired reports every night at 03:30 local time.
pub async fn run_retention_forever(service: Arc<ReportService>) {
    loop {
        let now = Local::now();
        let wait = (next_run(&now) - now.to_utc())
            .to_std()
            .unwrap_or(Duration::from_secs(60));
        tokio::time::sleep(wait).await;
        if let Err(error) = service.remove_expired().await {
            tracing::warn!(%error, "could not remove expired reports");
        }
    }
}

/// The next 03:30 after `now` in its time zone.
fn next_run<Z: TimeZone>(now: &DateTime<Z>) -> DateTime<Utc> {
    let at = NaiveTime::from_hms_opt(3, 30, 0).expect("03:30 is a valid time");
    let zone = now.timezone();
    let today = now.date_naive();
    (0..3)
        .filter_map(|days| today.checked_add_days(Days::new(days)))
        .filter_map(|date| zone.from_local_datetime(&date.and_time(at)).earliest())
        .map(|run| run.to_utc())
        .find(|run| *run > now.to_utc())
        .unwrap_or_else(|| now.to_utc() + chrono::TimeDelta::days(1))
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    #[test]
    fn expired_reports_are_removed_at_half_past_three() {
        let moscow = FixedOffset::east_opt(3 * 3600).unwrap();
        let at = |day, hour, minute| {
            moscow
                .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
                .unwrap()
        };
        assert_eq!(next_run(&at(29, 1, 0)), at(29, 3, 30));
        assert_eq!(next_run(&at(29, 3, 30)), at(30, 3, 30));
        assert_eq!(next_run(&at(29, 23, 59)), at(30, 3, 30));
    }
}
