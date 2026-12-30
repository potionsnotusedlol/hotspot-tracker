//! One reading of the source file of an access point import: mapping, validation, normalization,
//! enrichment and progress. A replay after an interruption verifies what was already recorded and
//! adds nothing twice (FR-IMP-09).

use std::io::BufReader;
use std::path::Path;

use sqlx::{Connection as _, PgConnection, PgPool};
use tokio::sync::mpsc;

use crate::importing::areas::PostgresAreaResolver;
use crate::importing::jobs::{ImportJobJournal as _, Progress, Summary};
use crate::importing::journal::PostgresImportJournal;
use crate::importing::launcher::{RECORD_LIMITS, WIFI_COLUMNS, csv, original};
use crate::importing::mapper::{ColumnMapping, MappedRecord, Mapping, Options, RecordFailure};
use crate::importing::normalizer::DefaultCsvValueNormalizer;
use crate::importing::reader::{self, Charset, ReadError, Record, Rejection, RejectionReason};
use crate::importing::spool::PreparedRows;
use crate::importing::stages::{
    AdministrativeAreaResolver as _, CsvRowValidator as _, CsvValueNormalizer as _, Decision, Point,
};
use crate::importing::validator::{PostgresRowValidator, is_number};

/// A transaction covers at most this many records or characters.
const BATCH_RECORDS: usize = 100;
const BATCH_CHARACTERS: usize = 1_000_000;

/// Why an attempt stopped.
#[derive(Debug, thiserror::Error)]
pub enum AttemptError {
    /// The stored input cannot be processed, so trying again cannot help.
    #[error("{0}")]
    Input(anyhow::Error),
    /// Something around the input failed; the job stays running and is retried.
    #[error("{0}")]
    Failed(anyhow::Error),
}

impl From<sqlx::Error> for AttemptError {
    fn from(error: sqlx::Error) -> Self {
        Self::Failed(error.into())
    }
}

impl From<anyhow::Error> for AttemptError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

/// What the reading thread hands over.
enum Item {
    Record(Record),
    Rejected(Rejection, String),
    Broken(ReadError),
}

/// Why the reading thread stops.
enum Stop {
    Read(ReadError),
    /// Nobody takes the records any more.
    Closed,
}

impl From<ReadError> for Stop {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

/// One rejection as the journal keeps it.
struct Refused {
    line: u64,
    field: Option<&'static str>,
    message: String,
    source: String,
}

pub struct WifiAttempt<'a> {
    pool: &'a PgPool,
    job: &'a Summary,
    rows: &'a mut PreparedRows,
    validator: PostgresRowValidator,
    mapping: Option<Mapping>,
    /// The input is a corrected file of rejected rows.
    corrected: bool,
    delimiter: char,
    progress: Progress,
}

impl<'a> WifiAttempt<'a> {
    pub fn new(pool: &'a PgPool, job: &'a Summary, rows: &'a mut PreparedRows) -> Self {
        Self {
            pool,
            job,
            rows,
            validator: PostgresRowValidator {
                dataset: job.dataset,
                generation: job.generation,
            },
            mapping: None,
            corrected: false,
            delimiter: ';',
            progress: Progress::default(),
        }
    }

    /// Reads the whole file, filling the prepared rows and the journal.
    pub async fn read(
        mut self,
        path: &Path,
        charset: Charset,
        delimiter: char,
    ) -> Result<(), AttemptError> {
        self.delimiter = delimiter;
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|error| AttemptError::Input(error.into()))?
            .into_std()
            .await;
        let (sender, mut receiver) = mpsc::channel(BATCH_RECORDS);
        let reading = tokio::task::spawn_blocking(move || {
            let send = |item| sender.blocking_send(item).map_err(|_| Stop::Closed);
            let result = reader::read(
                BufReader::new(file),
                charset,
                delimiter,
                RECORD_LIMITS,
                |record| send(Item::Record(record)),
                |rejection, text| {
                    let text = text.collect::<Result<String, _>>()?;
                    send(Item::Rejected(rejection, text))
                },
            );
            if let Err(Stop::Read(error)) = result {
                // The receiver may be gone, then nobody needs the error.
                let _ = sender.blocking_send(Item::Broken(error));
            }
        });
        let mut batch = Vec::new();
        let mut characters = 0;
        while let Some(item) = receiver.recv().await {
            match item {
                Item::Record(record) => {
                    characters += record
                        .fields
                        .iter()
                        .map(|field| field.encode_utf16().count())
                        .sum::<usize>();
                    batch.push(record);
                    if batch.len() >= BATCH_RECORDS || characters >= BATCH_CHARACTERS {
                        self.flush(&mut batch).await?;
                        characters = 0;
                    }
                }
                Item::Rejected(rejection, text) => {
                    self.flush(&mut batch).await?;
                    characters = 0;
                    self.malformed(rejection, text).await?;
                }
                Item::Broken(error) => return Err(AttemptError::Input(error.into())),
            }
        }
        // A panic of the reader must not pass for the end of the file.
        reading
            .await
            .map_err(|error| AttemptError::Failed(error.into()))?;
        self.flush(&mut batch).await?;
        if self.progress.rows_read < self.job.progress.rows_read {
            return Err(anyhow::anyhow!("Input shorter than checkpoint").into());
        }
        let mut connection = self.pool.acquire().await?;
        self.checkpoint(&mut connection, None).await
    }

    async fn flush(&mut self, batch: &mut Vec<Record>) -> Result<(), AttemptError> {
        if batch.is_empty() {
            return Ok(());
        }
        let mut transaction = self.pool.begin().await?;
        for record in batch.drain(..) {
            self.process(&mut transaction, record).await?;
        }
        self.checkpoint(&mut transaction, None).await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn process(
        &mut self,
        connection: &mut PgConnection,
        record: Record,
    ) -> Result<(), AttemptError> {
        if record.number == 1 {
            return self.header(record);
        }
        if record.number == 2 {
            return Ok(());
        }
        self.progress.rows_read += 1;
        let source_line = record.source_line;
        let mut fields = record.fields;
        if self.corrected && fields.len() >= 2 {
            fields = fields[2..].iter().map(|field| unescape(field)).collect();
        }
        let record = Record {
            number: record.number,
            source_line,
            fields,
        };
        let mapping = self
            .mapping
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("The header was not read"))?;
        let mapped = match mapping.map(&record) {
            Ok(mapped) => mapped,
            Err(error) => {
                let reason = match error.reason {
                    RecordFailure::FieldCountMismatch => "FIELD_COUNT_MISMATCH",
                    RecordFailure::NonEmptyTechnicalColumn => "NON_EMPTY_TECHNICAL_COLUMN",
                };
                return self
                    .reject(connection, source_line, &record.fields, None, reason)
                    .await;
            }
        };
        match self
            .validator
            .validate(connection, self.job.id, &mapped)
            .await?
        {
            Decision::SkipOutsideMoscow => self.progress.skipped_outside_moscow += 1,
            Decision::Reject(error) => {
                return self
                    .reject(
                        connection,
                        source_line,
                        &record.fields,
                        error.field.as_deref(),
                        &error.message,
                    )
                    .await;
            }
            Decision::Accept => {
                match DefaultCsvValueNormalizer.normalize(self.job.dataset, &mapped)? {
                    Ok(normalized) => self.enrich(connection, normalized).await?,
                    Err(error) => {
                        return self
                            .reject(
                                connection,
                                source_line,
                                &record.fields,
                                error.field.as_deref(),
                                &error.message,
                            )
                            .await;
                    }
                }
            }
        }
        if self.progress.rows_read == self.job.progress.rows_read {
            self.checkpoint(connection, None).await?;
        }
        Ok(())
    }

    fn header(&mut self, record: Record) -> Result<(), AttemptError> {
        let header = original(&record.fields);
        self.corrected = header.len() != record.fields.len();
        let columns = WIFI_COLUMNS
            .map(|(source, target)| ColumnMapping {
                source_column: source.into(),
                target_field: target.into(),
            })
            .to_vec();
        let trailing = header.last().is_some_and(String::is_empty);
        let header = Record {
            number: 1,
            source_line: record.source_line,
            fields: header.to_vec(),
        };
        let mapping = Options::new("ACCESS_POINTS", columns, 2, trailing)
            .map_err(|error| AttemptError::Input(error.into()))?
            .resolve(&header)
            .map_err(|error| AttemptError::Input(error.into()))?;
        self.mapping = Some(mapping);
        Ok(())
    }

    /// Adds the administrative ids and keeps the row for the merge.
    async fn enrich(
        &mut self,
        connection: &mut PgConnection,
        mut row: MappedRecord,
    ) -> Result<(), AttemptError> {
        let mut point = Point {
            source_line: row.source_line,
            longitude: 0.0,
            latitude: 0.0,
        };
        for (key, value) in &mut row.values {
            let coordinate = match key.as_str() {
                "longitude" => &mut point.longitude,
                "latitude" => &mut point.latitude,
                _ => continue,
            };
            *value = value.replace(',', ".");
            *coordinate = value
                .parse()
                .map_err(|_| anyhow::anyhow!("A validated coordinate is not a number"))?;
        }
        for area in PostgresAreaResolver.resolve(connection, &[point]).await? {
            for (key, id) in [
                ("adm_area_id", area.adm_area_id),
                ("district_id", area.district_id),
            ] {
                if let Some(id) = id {
                    row.values.push((key.into(), id.to_string()));
                }
            }
        }
        self.rows.add(&row)?;
        Ok(())
    }

    /// A record that could not be split into fields goes whole into the first field.
    async fn malformed(&mut self, rejection: Rejection, text: String) -> Result<(), AttemptError> {
        if rejection.number <= 2 {
            return Err(AttemptError::Input(anyhow::anyhow!("Malformed header")));
        }
        self.progress.rows_read += 1;
        let reason = match rejection.reason {
            RejectionReason::InvalidQuote => "INVALID_QUOTE",
            RejectionReason::UnclosedQuote => "UNCLOSED_QUOTE",
            RejectionReason::FieldTooLong => "FIELD_TOO_LONG",
            RejectionReason::RecordTooLong => "RECORD_TOO_LONG",
        };
        let mut connection = self.pool.acquire().await?;
        self.reject(
            &mut connection,
            rejection.source_line,
            &[text],
            None,
            reason,
        )
        .await
    }

    /// `field` is a target key; the journal names the column of the source.
    async fn reject(
        &mut self,
        connection: &mut PgConnection,
        line: u64,
        fields: &[String],
        field: Option<&str>,
        message: &str,
    ) -> Result<(), AttemptError> {
        self.progress.rejected += 1;
        let escaped: Vec<String> = fields
            .iter()
            .map(|cell| {
                if is_formula(cell) {
                    format!("'{cell}")
                } else {
                    cell.clone()
                }
            })
            .collect();
        let refused = Refused {
            line,
            field: field.and_then(|key| {
                WIFI_COLUMNS
                    .iter()
                    .find(|(_, target)| *target == key)
                    .map(|(source, _)| *source)
            }),
            message: message.into(),
            source: csv(&escaped, self.delimiter),
        };
        self.checkpoint(connection, Some(refused)).await
    }

    /// Extends the lease and records the progress. While a replay has not reached the recorded
    /// position, it only checks that it finds the same rejections.
    async fn checkpoint(
        &self,
        connection: &mut PgConnection,
        rejection: Option<Refused>,
    ) -> Result<(), AttemptError> {
        let progress = self.progress;
        let recorded = self.job.progress;
        if progress.rows_read == recorded.rows_read && progress != recorded {
            return Err(anyhow::anyhow!("Progress differs from checkpoint").into());
        }
        let mut transaction = connection.begin().await?;
        let owned = sqlx::query(
            "UPDATE import_job SET lease_until = clock_timestamp() + interval '5 minutes' \
             WHERE id = $1 AND worker_generation = $2 AND lease_until > clock_timestamp() \
             AND stage = 'READING'",
        )
        .bind(self.job.id)
        .bind(self.job.generation)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        if owned != 1 {
            return Err(anyhow::anyhow!("Lost ownership").into());
        }
        if let Some(refused) = rejection {
            let line = i64::try_from(refused.line).map_err(anyhow::Error::from)?;
            if progress.rows_read <= recorded.rows_read {
                let known: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT FROM import_rejection WHERE job_id = $1 \
                     AND source_line = $2 AND field IS NOT DISTINCT FROM $3 AND message = $4 \
                     AND source_row = $5)",
                )
                .bind(self.job.id)
                .bind(line)
                .bind(refused.field)
                .bind(&refused.message)
                .bind(&refused.source)
                .fetch_one(&mut *transaction)
                .await?;
                if !known {
                    return Err(anyhow::anyhow!("Rejection differs from checkpoint").into());
                }
            } else {
                sqlx::query(
                    "INSERT INTO import_rejection(job_id, source_line, field, message, source_row) \
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(self.job.id)
                .bind(line)
                .bind(refused.field)
                .bind(&refused.message)
                .bind(&refused.source)
                .execute(&mut *transaction)
                .await?;
            }
        }
        if progress.rows_read >= recorded.rows_read {
            PostgresImportJournal
                .record_progress(&mut transaction, self.job.id, self.job.generation, progress)
                .await?;
        }
        transaction.commit().await?;
        Ok(())
    }
}

/// A cell that a spreadsheet would run as a formula, apart from numbers. The apostrophe is in
/// the list so that the escaping can be undone.
fn is_formula(cell: &str) -> bool {
    cell.starts_with(['=', '+', '-', '@', '\t', '\r', '\'']) && !is_number(cell)
}

/// Removes the apostrophe that the export of rejected rows has added.
fn unescape(cell: &str) -> String {
    match cell.strip_prefix('\'') {
        Some(rest) if is_formula(rest) => rest.into(),
        _ => cell.into(),
    }
}
