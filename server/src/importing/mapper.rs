//! Mapping of named CSV columns to target fields (FR-IMP-03).
//!
//! The plan is resolved once from the header of a file and applied to its data records.
//! Values stay as written: no trimming, conversion or validation happens here.

use std::collections::{HashMap, HashSet};

use crate::importing::reader::Record;

/// One source column, matched exactly by name, and the field it fills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnMapping {
    pub source_column: String,
    pub target_field: String,
}

/// Why options were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OptionsError {
    #[error("names must not be blank")]
    BlankName,
    #[error("columns must not be empty")]
    NoColumns,
    #[error("duplicate target field")]
    DuplicateTarget,
    #[error("header records must be 1 or 2")]
    HeaderRecords,
}

/// Configuration of a data set, independent of the order of its columns.
#[derive(Clone, Debug)]
pub struct Options {
    dataset_id: String,
    columns: Vec<ColumnMapping>,
    header_records: u64,
    trailing_technical_column: bool,
}

impl Options {
    /// `trailing_technical_column` says that the last column has no name and no values.
    pub fn new(
        dataset_id: impl Into<String>,
        columns: Vec<ColumnMapping>,
        header_records: u64,
        trailing_technical_column: bool,
    ) -> Result<Self, OptionsError> {
        let dataset_id = dataset_id.into();
        let blank = |name: &str| name.trim().is_empty();
        if blank(&dataset_id)
            || columns
                .iter()
                .any(|c| blank(&c.source_column) || blank(&c.target_field))
        {
            return Err(OptionsError::BlankName);
        }
        if columns.is_empty() {
            return Err(OptionsError::NoColumns);
        }
        if !matches!(header_records, 1 | 2) {
            return Err(OptionsError::HeaderRecords);
        }
        let mut targets = HashSet::new();
        if !columns.iter().all(|c| targets.insert(&c.target_field)) {
            return Err(OptionsError::DuplicateTarget);
        }
        Ok(Self {
            dataset_id,
            columns,
            header_records,
            trailing_technical_column,
        })
    }

    pub fn header_records(&self) -> u64 {
        self.header_records
    }

    /// Builds the plan from the first header record. All header problems are checked first.
    ///
    /// # Panics
    /// If the record is not the first one of the file.
    pub fn resolve(self, header: &Record) -> Result<Mapping, ConfigurationError> {
        assert_eq!(header.number, 1, "the header is the first record");
        let failed = |reason| ConfigurationError {
            dataset_id: self.dataset_id.clone(),
            reason,
        };
        let names = &header.fields;
        let named = names
            .len()
            .saturating_sub(usize::from(self.trailing_technical_column));
        if named == 0 || names[..named].iter().any(|name| name.trim().is_empty()) {
            return Err(failed(ConfigurationFailure::InvalidHeader));
        }
        if self.trailing_technical_column && names.last().is_some_and(|name| !name.is_empty()) {
            return Err(failed(ConfigurationFailure::InvalidTechnicalColumn));
        }
        let mut positions = HashMap::new();
        for (index, name) in names[..named].iter().enumerate() {
            if positions.insert(name.as_str(), index).is_some() {
                return Err(failed(ConfigurationFailure::DuplicateHeader));
            }
        }
        let indexes = self
            .columns
            .iter()
            .map(|column| positions.get(column.source_column.as_str()).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| failed(ConfigurationFailure::MissingSourceColumn))?;
        Ok(Mapping {
            width: names.len(),
            options: self,
            indexes,
        })
    }
}

/// Why a header does not fit the configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigurationFailure {
    InvalidHeader,
    InvalidTechnicalColumn,
    DuplicateHeader,
    MissingSourceColumn,
}

/// A header that stops the import of the file. The message carries no data values.
#[derive(Debug, thiserror::Error)]
#[error("dataset {dataset_id}: {reason:?}")]
pub struct ConfigurationError {
    pub dataset_id: String,
    pub reason: ConfigurationFailure,
}

/// Why one record was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordFailure {
    FieldCountMismatch,
    NonEmptyTechnicalColumn,
}

/// A rejected record; the caller may report it and continue.
#[derive(Debug, thiserror::Error)]
#[error("dataset {dataset_id}: record {number}, source line {source_line}: {reason:?}")]
pub struct RecordError {
    pub dataset_id: String,
    pub number: u64,
    pub source_line: u64,
    pub reason: RecordFailure,
}

/// Target fields and their values, in configuration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappedRecord {
    pub number: u64,
    pub source_line: u64,
    pub values: Vec<(String, String)>,
}

/// The plan for one file.
#[derive(Debug)]
pub struct Mapping {
    options: Options,
    width: usize,
    indexes: Vec<usize>,
}

impl Mapping {
    /// Maps one data record. Header records must be skipped by the caller.
    ///
    /// # Panics
    /// If the record is one of the header records.
    pub fn map(&self, record: &Record) -> Result<MappedRecord, RecordError> {
        let failed = |reason| RecordError {
            dataset_id: self.options.dataset_id.clone(),
            number: record.number,
            source_line: record.source_line,
            reason,
        };
        assert!(
            record.number > self.options.header_records,
            "header records are not mapped"
        );
        if record.fields.len() != self.width {
            return Err(failed(RecordFailure::FieldCountMismatch));
        }
        if self.options.trailing_technical_column
            && record.fields.last().is_some_and(|value| !value.is_empty())
        {
            return Err(failed(RecordFailure::NonEmptyTechnicalColumn));
        }
        let values = self
            .options
            .columns
            .iter()
            .zip(&self.indexes)
            .map(|(column, index)| (column.target_field.clone(), record.fields[*index].clone()))
            .collect();
        Ok(MappedRecord {
            number: record.number,
            source_line: record.source_line,
            values,
        })
    }
}
