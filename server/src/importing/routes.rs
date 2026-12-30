//! `/api/v1/admin/imports`: accepting files (FR-IMP-10), the journal (FR-IMP-12) and the export of
//! rejected rows (FR-IMP-08). Every operation requires the ADMIN role.

use std::collections::HashMap;
use std::path::PathBuf;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::multipart::{Field, MultipartError, MultipartRejection};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use chrono::{DateTime, Utc};
use futures_util::StreamExt as _;
use serde::Serialize;
use tokio::io::AsyncWriteExt as _;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::extract::invalid_parameter;
use crate::importing::dataset::Dataset;
use crate::importing::jobs::{
    CsvContent, Download, ImportJobJournal as _, ImportLauncher as _, ImportReportService as _,
    JobStatus, RejectedRow, Submission, Summary,
};
use crate::importing::journal::PostgresImportJournal;
use crate::importing::reader::Charset;
use crate::importing::report::PostgresImportReport;
use crate::security::AdminUser;
use crate::state::AppState;

/// The largest upload: the file and the other parts of the form.
const REQUEST_LIMIT: usize = 5_370_806_272;
/// The other parts of the form are short words.
const TEXT_LIMIT: usize = 1024;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/imports",
            get(list)
                .post(submit)
                .layer(DefaultBodyLimit::max(REQUEST_LIMIT)),
        )
        .route("/imports/{id}", get(details))
        .route("/imports/{id}/rejected", get(rejected))
}

fn invalid() -> ApiError {
    ApiError::new(
        400,
        ErrorCode::ValidationFailed,
        "Invalid import parameters",
    )
}

fn upload_error(error: MultipartError) -> ApiError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::new(
            413,
            ErrorCode::FileTooLarge,
            "Upload exceeds the size limit",
        )
    } else {
        invalid()
    }
}

/// The uploaded file on disk; removed when the request ends, however it ends.
struct Upload {
    path: PathBuf,
    file_name: String,
}

impl Drop for Upload {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "an uploaded file was not removed");
        }
    }
}

async fn save(state: &AppState, mut field: Field<'_>, file_name: String) -> ApiResult<Upload> {
    let directory = state.launcher.directory();
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(ApiError::internal)?;
    let upload = Upload {
        path: directory.join(format!("upload-{}", Uuid::new_v4().simple())),
        file_name,
    };
    let mut output = tokio::fs::File::create(&upload.path)
        .await
        .map_err(ApiError::internal)?;
    let mut total: u64 = 0;
    while let Some(chunk) = field.chunk().await.map_err(upload_error)? {
        total += chunk.len() as u64;
        if total > state.launcher.limit() {
            return Err(ApiError::new(
                413,
                ErrorCode::FileTooLarge,
                "CSV exceeds the size limit",
            ));
        }
        output.write_all(&chunk).await.map_err(ApiError::internal)?;
    }
    output.flush().await.map_err(ApiError::internal)?;
    Ok(upload)
}

async fn text(mut field: Field<'_>) -> ApiResult<String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(upload_error)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > TEXT_LIMIT {
            return Err(invalid());
        }
    }
    String::from_utf8(bytes).map_err(|_| invalid())
}

/// The names the contract allows for the two encodings.
fn charset(name: &str) -> Option<Charset> {
    match name.to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => Some(Charset::Utf8),
        "windows-1251" | "cp1251" => Some(Charset::Windows1251),
        _ => None,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Accepted {
    id: Uuid,
    dataset: &'static str,
    file_name: String,
    status: &'static str,
    created_at: DateTime<Utc>,
}

async fn submit(
    AdminUser(actor): AdminUser,
    State(state): State<AppState>,
    multipart: Result<Multipart, MultipartRejection>,
) -> ApiResult<Response> {
    let mut multipart = multipart.map_err(|_| invalid())?;
    let mut upload = None;
    let mut parts: HashMap<&'static str, String> = HashMap::new();
    while let Some(field) = multipart.next_field().await.map_err(upload_error)? {
        let name = match field.name() {
            Some("dataset") => "dataset",
            Some("encoding") => "encoding",
            Some("delimiter") => "delimiter",
            Some("file") => {
                if let Some(file_name) = field.file_name().map(str::to_owned) {
                    upload = Some(save(&state, field, file_name).await?);
                }
                continue;
            }
            _ => continue,
        };
        parts.insert(name, text(field).await?);
    }
    let upload = upload.ok_or_else(invalid)?;
    let delimiter = match parts.get("delimiter") {
        None => None,
        Some(value) => {
            let mut characters = value.chars();
            match (characters.next(), characters.next()) {
                (Some(delimiter), None) if delimiter.len_utf16() == 1 => Some(delimiter),
                _ => return Err(invalid()),
            }
        }
    };
    let dataset = parts
        .get("dataset")
        .and_then(|name| Dataset::parse(name))
        .ok_or_else(|| {
            ApiError::new(
                400,
                ErrorCode::ValidationFailed,
                "Invalid import parameters or CSV header",
            )
        })?;
    let encoding = parts
        .get("encoding")
        .map(|name| {
            charset(name)
                .ok_or_else(|| ApiError::new(400, ErrorCode::ValidationFailed, "Invalid CSV"))
        })
        .transpose()?;
    let mut content = tokio::fs::File::open(&upload.path)
        .await
        .map_err(ApiError::internal)?;
    let submission = Submission {
        dataset,
        file_name: upload.file_name.clone(),
        content: &mut content,
        encoding,
        delimiter,
    };
    let receipt = state
        .launcher
        .submit_admin(Some(&actor), submission)
        .await?;
    let location = [(
        header::LOCATION,
        format!("/api/v1/admin/imports/{}", receipt.id),
    )];
    let body = Accepted {
        id: receipt.id,
        dataset: receipt.dataset.as_str(),
        file_name: receipt.file_name,
        status: JobStatus::Pending.as_str(),
        created_at: receipt.created_at,
    };
    Ok((StatusCode::ACCEPTED, location, Json(body)).into_response())
}

/// A journal entry as the API shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: Uuid,
    file_name: String,
    dataset: &'static str,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
    started_by: Option<String>,
    status: &'static str,
    stage: Option<&'static str>,
    failure_reason: Option<String>,
    rows_read: u64,
    rejected: u64,
    skipped_outside_moscow: u64,
    inserted: Option<u64>,
    updated: Option<u64>,
}

async fn view(state: &AppState, job: Summary) -> ApiResult<Job> {
    let started_by = match job.actor_id {
        Some(actor) => {
            sqlx::query_scalar("SELECT email FROM app_user WHERE id = $1")
                .bind(actor)
                .fetch_optional(&state.pool)
                .await?
        }
        None => None,
    };
    Ok(Job {
        id: job.id,
        file_name: job.file_name,
        dataset: job.dataset.as_str(),
        created_at: job.created_at,
        started_at: job.started_at,
        finished_at: job.finished_at,
        started_by,
        status: job.status.as_str(),
        stage: job.stage.map(|stage| stage.as_str()),
        failure_reason: job.failure_reason,
        rows_read: job.progress.rows_read,
        rejected: job.progress.rejected,
        skipped_outside_moscow: job.progress.skipped_outside_moscow,
        inserted: job.counts.map(|counts| counts.inserted),
        updated: job.counts.map(|counts| counts.updated),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JobPage {
    content: Vec<Job>,
    page: u32,
    size: u32,
    total_elements: u64,
    total_pages: u64,
}

async fn list(
    _admin: AdminUser,
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Json<JobPage>> {
    let number = |name: &str, default: u32| match query.get(name).filter(|v| !v.is_empty()) {
        None => Ok(default),
        Some(value) => value.parse::<u32>().map_err(|_| invalid()),
    };
    let page = number("page", 0)?;
    let size = number("size", 20)?;
    let dataset = query
        .get("dataset")
        .map(|name| Dataset::parse(name).ok_or_else(invalid))
        .transpose()?;
    let status = query
        .get("status")
        .filter(|name| !name.is_empty())
        .map(|name| JobStatus::parse(name).ok_or_else(invalid))
        .transpose()?;
    if page > 10_000 || !(1..=100).contains(&size) {
        return Err(invalid());
    }
    let mut connection = state.pool.acquire().await?;
    let result = PostgresImportJournal
        .list(&mut connection, dataset, status, page, size)
        .await
        .map_err(ApiError::internal)?;
    drop(connection);
    let mut content = Vec::with_capacity(result.content.len());
    for job in result.content {
        content.push(view(&state, job).await?);
    }
    Ok(Json(JobPage {
        content,
        page,
        size,
        total_elements: result.total_elements,
        total_pages: result.total_elements.div_ceil(u64::from(size)),
    }))
}

#[derive(Serialize)]
struct ErrorEntry {
    line: u64,
    field: Option<String>,
    message: String,
}

impl From<RejectedRow> for ErrorEntry {
    fn from(row: RejectedRow) -> Self {
        Self {
            line: row.line,
            field: row.field,
            message: row.message,
        }
    }
}

#[derive(Serialize)]
struct JobDetails {
    #[serde(flatten)]
    job: Job,
    errors: Vec<ErrorEntry>,
}

fn job_id(id: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(id).map_err(|_| invalid_parameter("id"))
}

fn missing() -> ApiError {
    ApiError::new(404, ErrorCode::NotFound, "Unknown import")
}

async fn details(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<JobDetails>> {
    let id = job_id(&id)?;
    let mut connection = state.pool.acquire().await?;
    let found = PostgresImportJournal
        .find(&mut connection, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(missing)?;
    drop(connection);
    Ok(Json(JobDetails {
        job: view(&state, found.summary).await?,
        errors: found.errors.into_iter().map(ErrorEntry::from).collect(),
    }))
}

/// Streams the export; a failure on the way aborts the response, so a cut file is not mistaken
/// for a whole one.
fn stream(mut content: Box<dyn CsvContent>) -> Body {
    let (mut writer, reader) = tokio::io::duplex(64 * 1024);
    let writing = tokio::spawn(async move { content.write_to(&mut writer).await });
    let end = futures_util::stream::once(async move {
        match writing.await {
            Ok(Ok(())) => Ok(Bytes::new()),
            Ok(Err(error)) => {
                tracing::warn!(%error, "an export of rejected rows failed");
                Err(std::io::Error::other("Export failed"))
            }
            Err(error) => Err(std::io::Error::other(error)),
        }
    });
    Body::from_stream(ReaderStream::new(reader).chain(end))
}

async fn rejected(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let id = job_id(&id)?;
    let download = PostgresImportReport::new(state.pool.clone())
        .rejected(id)
        .await
        .map_err(ApiError::internal)?;
    match download {
        Download::UnknownJob => Err(missing()),
        Download::NotFinished => Err(ApiError::new(
            409,
            ErrorCode::ImportNotFinished,
            "Import is running",
        )),
        Download::Expired => Err(ApiError::new(
            410,
            ErrorCode::RejectedFileExpired,
            "Export has expired",
        )),
        Download::Ready { file_name, content } => {
            let headers = [
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{file_name}\""),
                ),
                (header::CONTENT_TYPE, "text/csv;charset=UTF-8".to_owned()),
            ];
            Ok((headers, stream(content)).into_response())
        }
    }
}
