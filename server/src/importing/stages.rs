//! Contracts of the stages a mapped row goes through: normalization (FR-IMP-06,
//! [`super::normalizer`]), validation (FR-IMP-05, [`super::validator`]), enrichment with
//! administrative areas (FR-IMP-07, [`super::areas`]) and loading (FR-IMP-04, [`super::loader`]).
//!
//! Diagnostics must be safe to show: no raw data in messages.

use async_trait::async_trait;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::importing::dataset::Dataset;
use crate::importing::mapper::MappedRecord;

/// What a value error refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldError {
    /// Target key of the field, absent for an error of the whole row. The journal names the
    /// column of the source instead.
    pub field: Option<String>,
    pub message: String,
}

/// Dataset-specific normalization before staging. No database writes and no row accounting.
pub trait CsvValueNormalizer: Send + Sync {
    /// Normalizes one mapped row.
    ///
    /// Number, source line, key order and external id are kept. Names and addresses lose
    /// surrounding whitespace and get runs of whitespace collapsed to one space; case,
    /// punctuation, house numbers and letters such as U+0451 stay. SSIDs and coordinates are
    /// unchanged. Applying the normalization again changes nothing.
    ///
    /// The `FunctionFlag` of an operating Wi-Fi location becomes `ACTIVE`. Transport aliases are
    /// mapped through the dictionary of the data set to `BUS`, `TRAM`, `ELECTRIC_BUS`, `MCC`,
    /// `MCD` or `METRO`, canonical values are kept. An unknown value is a [`FieldError`], never a
    /// guess; the caller rejects the row and keeps the original.
    ///
    /// The outer error means that a required dictionary is unavailable.
    fn normalize(
        &self,
        dataset: Dataset,
        row: &MappedRecord,
    ) -> anyhow::Result<Result<MappedRecord, FieldError>>;
}

/// What happens to a row. Exactly one outcome per data row counts in the final accounting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Accept,
    Reject(FieldError),
    SkipOutsideMoscow,
}

/// Validation of mapped rows, in source order, by the rules of the data set of the job.
#[async_trait]
pub trait CsvRowValidator: Send + Sync {
    /// Checks required fields, a finite WGS 84 longitude within [-180, 180] and latitude within
    /// [-90, 90], that the location is in Moscow and that the external id is not repeated in the
    /// job. A Wi-Fi location needs a nonblank external id, name and address, at least one device
    /// and a nonnegative coverage radius in meters. Empty administrative labels may be resolved
    /// from the coordinates. Mandatory text is checked again if normalization can blank it.
    ///
    /// Later occurrences of a key in the file are rejected. A key that is already in the database
    /// is an update, not a duplicate. The duplicates seen belong to one job and one replay of it,
    /// in bounded memory. Valid locations outside Moscow are counted apart and are not written to
    /// the file of rejected rows.
    ///
    /// An error means that the boundary rules or the storage of the validation are unavailable,
    /// and aborts the job.
    async fn validate(
        &self,
        connection: &mut PgConnection,
        job_id: Uuid,
        row: &MappedRecord,
    ) -> anyhow::Result<Decision>;
}

/// A validated location with its physical start line in the file (headers included, from 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub source_line: u64,
    pub longitude: f64,
    pub latitude: f64,
}

/// The most specific level found, or why a level is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaMatch {
    District,
    AdmAreaOnly,
    NoMatch,
    Ambiguous,
}

/// Administrative ids of one input point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub source_line: u64,
    /// Present when the administrative okrug is uniquely known.
    pub adm_area_id: Option<i32>,
    /// Present for [`AreaMatch::District`] only.
    pub district_id: Option<i32>,
    pub outcome: AreaMatch,
}

/// Spatial join of locations with the `adm_area` and `district` multipolygons. A missing id
/// alone does not prove that a point is outside Moscow, [`CsvRowValidator`] decides that.
#[async_trait]
pub trait AdministrativeAreaResolver: Send + Sync {
    /// Resolves one batch in SRID 4326: one result per point, in input order, repeated
    /// coordinates included. Every part of a multipolygon counts and holes are respected.
    ///
    /// A point on a boundary is inside. A district must belong to the only matching okrug.
    /// Without a district a single okrug gives [`AreaMatch::AdmAreaOnly`], nothing gives
    /// [`AreaMatch::NoMatch`]. Several districts keep a common parent at most; conflicting
    /// parents, a broken hierarchy and several okrugs keep no id. Both are
    /// [`AreaMatch::Ambiguous`]. The order of database rows never picks a polygon.
    ///
    /// Errors: a nonpositive line or a coordinate out of range, missing or unusable reference
    /// data (a failed job, not a batch without matches), a failed query.
    async fn resolve(
        &self,
        connection: &mut PgConnection,
        points: &[Point],
    ) -> anyhow::Result<Vec<Area>>;
}

/// Counts of one merge. An existing external id counts as updated even if nothing changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeResult {
    pub inserted: u64,
    pub updated: u64,
}

/// Prepared rows of a job, read once, owned by the caller.
pub trait RowSource: Send {
    /// The next row in file order, `None` at the end.
    fn next_row(&mut self) -> anyhow::Result<Option<MappedRecord>>;
}

/// Loading of prepared access point rows. The caller has mapped, validated, normalized and
/// enriched them; the loader does not parse CSV, pick a winner among duplicates, schedule jobs or
/// recalculate anything.
#[async_trait]
pub trait WifiImportLoader: Send + Sync {
    /// Streams the rows into `wifi_access_point_stage` with `COPY ... FROM STDIN` through bounded
    /// buffers. The columns are `job_id, record_number, source_line, external_id, name, address,
    /// longitude, latitude, status, access_point_count, coverage_radius_m, network_name,
    /// access_type, source_updated_at, adm_area_id, district_id`; the first three come from the
    /// arguments and the record, the rest are read by key. The last three may be missing and are
    /// then NULL; an empty string stays an empty string.
    ///
    /// Only the rows of this job are merged, with one `INSERT ... SELECT ... ON CONFLICT
    /// (external_id) DO UPDATE` that keeps internal ids; the point is (longitude, latitude) in
    /// WGS 84. Absent locations stay unless the caller has verified a full snapshot. The staging
    /// rows of the job are removed.
    ///
    /// Everything runs in the transaction of the caller, together with recording the counts; the
    /// caller rolls back on an error and publishes the counts after the commit. A missing
    /// required key, a failed read or a failed statement is an error.
    async fn load(
        &self,
        transaction: &mut PgConnection,
        job_id: Uuid,
        rows: &mut dyn RowSource,
    ) -> anyhow::Result<MergeResult>;
}
