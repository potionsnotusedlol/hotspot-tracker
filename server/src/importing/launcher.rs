//! Admission of one file for the import worker (FR-IMP-10).

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use uuid::Uuid;

use crate::auth::jwt::Principal;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::importing::dataset::Dataset;
use crate::importing::format::{self, FormatError};
use crate::importing::jobs::{
    Calculations, ImportJobJournal as _, ImportLauncher, Receipt, StoredInput, Submission,
};
use crate::importing::journal::PostgresImportJournal;
use crate::importing::normalizer::strip;
use crate::importing::reader::{self, Charset, Limits, ReadError};
use crate::users::Role;

/// The largest accepted file.
pub const LIMIT: u64 = 5_368_709_120;
/// Columns of the Wi-Fi data set and the keys they are loaded into.
pub(crate) const WIFI_COLUMNS: [(&str, &str); 10] = [
    ("global_id", "external_id"),
    ("Name", "name"),
    ("Location", "address"),
    ("Longitude_WGS84", "longitude"),
    ("Latitude_WGS84", "latitude"),
    ("FunctionFlag", "status"),
    ("NumberOfAccessPoints", "access_point_count"),
    ("CoverageArea", "coverage_radius_m"),
    ("WiFiName", "network_name"),
    ("AccessFlag", "access_type"),
];
pub(crate) const RECORD_LIMITS: Limits = Limits {
    max_field: 1_000_000,
    max_record: 4_000_000,
};

/// Header records of a file of rejected rows carry two more columns, which are not data.
pub(crate) fn original(fields: &[String]) -> &[String] {
    match fields {
        [line, error, rest @ ..] if line == "import_line" && error == "import_error" => rest,
        _ => fields,
    }
}

/// One CSV line with every field quoted.
pub(crate) fn csv(fields: &[String], delimiter: char) -> String {
    fields
        .iter()
        .map(|field| format!("\"{}\"", field.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(&delimiter.to_string())
}

/// Why the header records were not accepted.
enum HeaderError {
    Invalid,
    /// Stops reading once all header records are there.
    Complete,
    Read(ReadError),
}

impl From<ReadError> for HeaderError {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

/// The header records as CSV lines: one for houses, two for the other data sets. The first one
/// must name every required column once.
fn headers(
    path: &Path,
    charset: Charset,
    delimiter: char,
    dataset: Dataset,
) -> Result<Vec<String>, HeaderError> {
    let count = if dataset == Dataset::Houses { 1 } else { 2 };
    let required: Vec<&str> = match dataset {
        Dataset::AccessPoints => WIFI_COLUMNS.map(|(source, _)| source).to_vec(),
        Dataset::Houses => vec!["house_id", "latitude", "longitude", "address"],
        _ => vec!["global_id", "Latitude_WGS84", "Longitude_WGS84", "Name"],
    };
    let mut rows = Vec::new();
    let file = File::open(path).map_err(ReadError::from)?;
    let read = reader::read(
        BufReader::new(file),
        charset,
        delimiter,
        RECORD_LIMITS,
        |record| {
            let fields = original(&record.fields);
            if rows.is_empty() {
                let distinct = fields.iter().collect::<std::collections::HashSet<_>>();
                if distinct.len() != fields.len()
                    || required
                        .iter()
                        .any(|name| !fields.iter().any(|field| field == name))
                {
                    return Err(HeaderError::Invalid);
                }
            }
            rows.push(csv(fields, delimiter));
            if rows.len() == count {
                return Err(HeaderError::Complete);
            }
            Ok(())
        },
        |_, _| Err(HeaderError::Invalid),
    );
    match read {
        Err(HeaderError::Complete) => Ok(rows),
        Ok(_) => Err(HeaderError::Invalid),
        Err(error) => Err(error),
    }
}

fn invalid() -> ApiError {
    ApiError::new(
        400,
        ErrorCode::ValidationFailed,
        "Invalid import parameters or CSV header",
    )
}

fn invalid_csv() -> ApiError {
    ApiError::new(400, ErrorCode::ValidationFailed, "Invalid CSV")
}

fn conflict() -> ApiError {
    ApiError::new(
        409,
        ErrorCode::ImportInProgress,
        "An import is already active",
    )
}

/// Keeps a durable copy of the input and registers a pending job.
pub struct FileImportLauncher {
    pool: PgPool,
    directory: PathBuf,
    limit: u64,
    calculations: Option<Arc<dyn Calculations>>,
}

impl FileImportLauncher {
    pub fn new(
        pool: PgPool,
        directory: PathBuf,
        limit: u64,
        calculations: Option<Arc<dyn Calculations>>,
    ) -> Self {
        Self {
            pool,
            directory,
            limit,
            calculations,
        }
    }

    /// Where the copies of the accepted files are kept.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The largest file that is accepted.
    pub fn limit(&self) -> u64 {
        self.limit
    }

    async fn submit(&self, actor: Option<Uuid>, submission: Submission<'_>) -> ApiResult<Receipt> {
        tokio::fs::create_dir_all(&self.directory)
            .await
            .map_err(ApiError::internal)?;
        let path = self
            .directory
            .join(format!("source-{}.csv", Uuid::new_v4().simple()));
        let mut retain = false;
        let result = self.admit(&path, actor, submission, &mut retain).await;
        if !retain
            && let Err(error) = tokio::fs::remove_file(&path).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "a refused import file was not removed");
        }
        result
    }

    /// `retain` tells the caller to keep the copy: a job may refer to it.
    async fn admit(
        &self,
        path: &Path,
        actor: Option<Uuid>,
        submission: Submission<'_>,
        retain: &mut bool,
    ) -> ApiResult<Receipt> {
        let Submission {
            dataset,
            file_name: name,
            content,
            encoding,
            delimiter,
        } = submission;
        let version = self.store(path, content).await?;
        let lower = name.to_ascii_lowercase();
        if strip(&name).is_empty()
            || name.encode_utf16().count() > 255
            || name.contains(['/', '\\'])
            || name == "."
            || name == ".."
            || [".zip", ".gz", ".rar", ".7z", ".tar"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
        {
            return Err(invalid());
        }
        let active: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM import_job WHERE dataset = $1 \
             AND status IN ('PENDING','RUNNING'))",
        )
        .bind(dataset.as_str())
        .fetch_one(&self.pool)
        .await?;
        if active {
            return Err(conflict());
        }
        let file = path.to_owned();
        let (format, headers) = tokio::task::spawn_blocking(move || {
            let options = format::Options {
                charset: encoding,
                delimiter,
                max_probe_bytes: 65_536,
                max_sample_records: 20,
            };
            let format = format::resolve(&file, options).map_err(|error| match error {
                FormatError::Io(error) => ApiError::internal(error),
                _ => invalid_csv(),
            })?;
            let headers =
                headers(&file, format.charset, format.delimiter, dataset).map_err(|error| {
                    match error {
                        HeaderError::Read(ReadError::Io(error)) => ApiError::internal(error),
                        _ => invalid_csv(),
                    }
                })?;
            Ok::<_, ApiError>((format, headers))
        })
        .await
        .map_err(ApiError::internal)??;
        let boundaries: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM adm_area) AND EXISTS(SELECT FROM district)",
        )
        .fetch_one(&self.pool)
        .await?;
        if dataset != Dataset::AccessPoints || self.calculations.is_none() || !boundaries {
            return Err(ApiError::new(
                503,
                ErrorCode::ImportUnavailable,
                "Dataset processing is unavailable",
            ));
        }
        let input = StoredInput {
            reference: path
                .to_str()
                .ok_or_else(|| ApiError::internal("the import directory is not valid UTF-8"))?
                .to_owned(),
            version,
            encoding: format.charset.name().into(),
            delimiter: format.delimiter,
            headers,
            mapping: r#"{"version":1}"#.into(),
        };
        let mut connection = self.pool.acquire().await?;
        // From here on the commit may have happened even if it is reported as failed.
        *retain = true;
        let id = PostgresImportJournal
            .enqueue(&mut connection, dataset, &name, actor, &input)
            .await
            .map_err(ApiError::internal)?;
        let Some(id) = id else {
            *retain = false;
            return Err(conflict());
        };
        let job = PostgresImportJournal
            .find(&mut connection, id)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::internal("the queued import is missing"))?;
        Ok(Receipt {
            id,
            dataset,
            file_name: name,
            created_at: job.summary.created_at,
        })
    }

    /// Copies the input while checking its real size; returns its SHA-256.
    async fn store(
        &self,
        path: &Path,
        content: &mut (dyn AsyncRead + Unpin + Send),
    ) -> ApiResult<String> {
        let mut output = tokio::fs::File::create(path)
            .await
            .map_err(ApiError::internal)?;
        let mut digest = Sha256::new();
        let mut total: u64 = 0;
        let mut buffer = vec![0; 65_536];
        loop {
            let count = content
                .read(&mut buffer)
                .await
                .map_err(ApiError::internal)?;
            if count == 0 {
                break;
            }
            total += count as u64;
            if total > self.limit {
                return Err(ApiError::new(
                    413,
                    ErrorCode::FileTooLarge,
                    "CSV exceeds the size limit",
                ));
            }
            digest.update(&buffer[..count]);
            output
                .write_all(&buffer[..count])
                .await
                .map_err(ApiError::internal)?;
        }
        output.sync_all().await.map_err(ApiError::internal)?;
        Ok(digest
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }
}

#[async_trait]
impl ImportLauncher for FileImportLauncher {
    async fn submit_admin(
        &self,
        actor: Option<&Principal>,
        submission: Submission<'_>,
    ) -> ApiResult<Receipt> {
        let Some(actor) = actor else {
            return Err(ApiError::new(
                401,
                ErrorCode::Unauthorized,
                "Sign in required",
            ));
        };
        if actor.role != Role::Admin {
            return Err(ApiError::new(
                403,
                ErrorCode::Forbidden,
                "Administrator required",
            ));
        }
        self.submit(Some(actor.id), submission).await
    }

    async fn submit_cli(&self, submission: Submission<'_>) -> ApiResult<Receipt> {
        self.submit(None, submission).await
    }

    async fn submit_scheduled(&self, submission: Submission<'_>) -> ApiResult<Receipt> {
        self.submit(None, submission).await
    }
}
