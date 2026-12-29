//! Normalization of mapped values before staging (FR-IMP-06).

use crate::importing::dataset::Dataset;
use crate::importing::mapper::MappedRecord;
use crate::importing::stages::{CsvValueNormalizer, FieldError};

/// Collapses whitespace in names and addresses and maps statuses and transport types to their
/// canonical values.
pub struct DefaultCsvValueNormalizer;

impl CsvValueNormalizer for DefaultCsvValueNormalizer {
    fn normalize(
        &self,
        dataset: Dataset,
        row: &MappedRecord,
    ) -> anyhow::Result<Result<MappedRecord, FieldError>> {
        let mut values = row.values.clone();
        for (key, value) in &mut values {
            let normalized = match key.as_str() {
                "name" | "address" => Some(collapse(value)),
                "status" if dataset == Dataset::AccessPoints => status(value).map(str::to_owned),
                "transport_type" => transport(value).map(str::to_owned),
                _ => continue,
            };
            let Some(normalized) = normalized else {
                return Ok(Err(FieldError {
                    field: Some(key.clone()),
                    message: "Unrecognized value".into(),
                }));
            };
            *value = normalized;
        }
        Ok(Ok(MappedRecord {
            number: row.number,
            source_line: row.source_line,
            values,
        }))
    }
}

/// Removes surrounding whitespace and the control characters that separate fields. Non-breaking
/// spaces stay.
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(|c: char| {
        matches!(c, '\u{1c}'..='\u{1f}')
            || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
    })
}

/// Every run of Unicode whitespace becomes one space.
fn collapse(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    strip(&joined).to_owned()
}

fn status(value: &str) -> Option<&'static str> {
    match strip(value).to_uppercase().as_str() {
        "ДЕЙСТВУЕТ" | "ACTIVE" => Some("ACTIVE"),
        "INACTIVE" => Some("INACTIVE"),
        "UNKNOWN" => Some("UNKNOWN"),
        _ => None,
    }
}

fn transport(value: &str) -> Option<&'static str> {
    match strip(value).to_uppercase().as_str() {
        "АВТОБУС" | "BUS" => Some("BUS"),
        "ТРАМВАЙ" | "TRAM" => Some("TRAM"),
        "ЭЛЕКТРОБУС" | "ELECTRIC_BUS" => Some("ELECTRIC_BUS"),
        "МЦК" | "MCC" => Some("MCC"),
        "МЦД" | "MCD" => Some("MCD"),
        "МЕТРО" | "METRO" => Some("METRO"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalize(dataset: Dataset, values: &[(&str, &str)]) -> Result<Vec<String>, FieldError> {
        let row = MappedRecord {
            number: 3,
            source_line: 3,
            values: values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        };
        let result = DefaultCsvValueNormalizer.normalize(dataset, &row).unwrap();
        result.map(|row| row.values.into_iter().map(|(_, value)| value).collect())
    }

    #[test]
    fn whitespace_is_collapsed_in_names_and_addresses_only() {
        let values = [
            ("name", "\u{a0} Ёлка \t\n №1\u{2009}"),
            ("address", "  "),
            ("network_name", " Free  Wi-Fi "),
        ];
        assert_eq!(
            normalize(Dataset::AccessPoints, &values).unwrap(),
            ["Ёлка №1", "", " Free  Wi-Fi "]
        );
    }

    #[test]
    fn statuses_and_transport_types_become_canonical() {
        let status = |value| normalize(Dataset::AccessPoints, &[("status", value)]);
        for (value, expected) in [
            ("действует", "ACTIVE"),
            (" Active ", "ACTIVE"),
            ("inactive", "INACTIVE"),
            ("UNKNOWN", "UNKNOWN"),
        ] {
            assert_eq!(status(value).unwrap(), [expected]);
        }
        let error = status("закрыта").unwrap_err();
        assert_eq!(error.field.as_deref(), Some("status"));
        // Only access points have this flag.
        let kept = normalize(Dataset::Houses, &[("status", "any")]);
        assert_eq!(kept.unwrap(), ["any"]);
        for (value, expected) in [
            ("Автобус", "BUS"),
            ("трамвай", "TRAM"),
            ("электробус", "ELECTRIC_BUS"),
            ("МЦК", "MCC"),
            ("мцд", "MCD"),
            ("METRO", "METRO"),
        ] {
            let found = normalize(Dataset::GroundStops, &[("transport_type", value)]);
            assert_eq!(found.unwrap(), [expected]);
        }
        let both = normalize(
            Dataset::GroundStops,
            &[("transport_type", "Автобус, трамвай")],
        );
        assert!(both.is_err());
    }
}
