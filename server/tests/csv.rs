//! Contract of the CSV reader, format detection and column mapping (FR-IMP-01..03).

use std::path::{Path, PathBuf};

use hotspot_server::importing::format::{self, FormatError, Source};
use hotspot_server::importing::mapper::{
    ColumnMapping, ConfigurationFailure, Options, OptionsError, RecordFailure,
};
use hotspot_server::importing::reader::{
    self, Charset, Limits, ReadError, Record, Rejection, RejectionReason,
};

struct Output {
    records: Vec<Record>,
    rejected: Vec<(Rejection, String)>,
    result: Result<u64, ReadError>,
}

fn read_limited(input: &[u8], max_field: usize, max_record: usize) -> Output {
    let mut records = Vec::new();
    let mut rejected = Vec::new();
    let result = reader::read(
        input,
        Charset::Utf8,
        ';',
        Limits {
            max_field,
            max_record,
        },
        |record| {
            records.push(record);
            Ok(())
        },
        |rejection, text| {
            rejected.push((rejection, text.collect::<Result<String, _>>()?));
            Ok(())
        },
    );
    Output {
        records,
        rejected,
        result,
    }
}

fn read(input: &str) -> Output {
    read_limited(input.as_bytes(), 1000, 10_000)
}

fn fields(output: &Output) -> Vec<Vec<&str>> {
    output
        .records
        .iter()
        .map(|record| record.fields.iter().map(String::as_str).collect())
        .collect()
}

#[test]
fn quotes_line_ends_and_the_trailing_delimiter_are_read() {
    let output = read("\u{FEFF}a;\"b;\"\"c\"\"\r\nd\";\r\n\ne;f\rg;h");
    assert_eq!(
        fields(&output),
        vec![vec!["a", "b;\"c\"\nd", ""], vec!["e", "f"], vec!["g", "h"]]
    );
    let lines: Vec<u64> = output.records.iter().map(|r| r.source_line).collect();
    assert_eq!(lines, [1, 4, 5]);
    assert_eq!(output.result.unwrap(), 3);
}

#[test]
fn broken_records_are_reported_with_their_text_and_reading_continues() {
    let output = read("a;b\"c;d\r\nok;1\n\"x\"y\n\"open;\nlast");
    assert_eq!(fields(&output), vec![vec!["ok", "1"]]);
    let reasons: Vec<_> = output
        .rejected
        .iter()
        .map(|(r, text)| (r.number, r.reason, text.as_str()))
        .collect();
    assert_eq!(
        reasons,
        [
            (1, RejectionReason::InvalidQuote, "a;b\"c;d\r\n"),
            (3, RejectionReason::InvalidQuote, "\"x\"y\n"),
            (4, RejectionReason::UnclosedQuote, "\"open;\nlast"),
        ]
    );
}

#[test]
fn limits_are_counted_in_utf16_units() {
    let exact = read_limited("😀😀;ab".as_bytes(), 4, 8);
    assert_eq!(exact.records.len(), 1);
    let long_field = read_limited("😀😀a\nok".as_bytes(), 4, 100);
    assert_eq!(
        long_field.rejected[0].0.reason,
        RejectionReason::FieldTooLong
    );
    assert_eq!(fields(&long_field), vec![vec!["ok"]]);
    // The first half of the pair fits the record, the second exceeds the field.
    let both = read_limited("aaaa😀".as_bytes(), 5, 6);
    assert_eq!(both.rejected[0].0.reason, RejectionReason::FieldTooLong);
}

#[test]
fn a_skipped_rejected_text_does_not_disturb_the_next_record() {
    let mut records = 0;
    let result: Result<u64, ReadError> = reader::read(
        "abcdefgh;i\nok".as_bytes(),
        Charset::Utf8,
        ';',
        Limits {
            max_field: 3,
            max_record: 100,
        },
        |record| {
            assert_eq!(record.number, 2);
            records += 1;
            Ok(())
        },
        |_, _| Ok(()),
    );
    assert_eq!((result.unwrap(), records), (1, 1));
}

#[test]
fn a_malformed_byte_stops_reading_after_the_records_before_it() {
    let output = read_limited(b"a;b\nc;\xff\n", 10, 10);
    assert_eq!(fields(&output), vec![vec!["a", "b"]]);
    assert!(matches!(
        output.result,
        Err(ReadError::InvalidEncoding { line: 2, .. })
    ));
}

fn file(name: &str, content: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("{name}-{}.csv", std::process::id()));
    std::fs::write(&path, content).unwrap();
    path
}

fn detect(path: &Path) -> Result<format::Format, FormatError> {
    let options = format::Options {
        charset: None,
        delimiter: None,
        max_probe_bytes: 4096,
        max_sample_records: 10,
    };
    format::resolve(path, options)
}

#[test]
fn encoding_and_delimiter_are_detected_from_the_sample() {
    let cp1251 = file("cp1251", b"\xe0;b\n\xe1;d\n");
    let found = detect(&cp1251).unwrap();
    assert_eq!(
        (found.charset, found.delimiter),
        (Charset::Windows1251, ';')
    );

    let bom = file("bom", b"\xef\xbb\xbfa\tb\nc\td\n");
    let found = detect(&bom).unwrap();
    assert_eq!((found.delimiter, found.charset_source), ('\t', Source::Bom));
}

#[test]
fn undetectable_formats_are_explained() {
    let ambiguous = file("ambiguous", b"a;b,c\nd;e,f\n");
    assert!(matches!(
        detect(&ambiguous),
        Err(FormatError::AmbiguousDelimiter)
    ));
    let short = file("short", b"a;b\n");
    assert!(matches!(
        detect(&short),
        Err(FormatError::InsufficientSample)
    ));
    let utf16 = file("utf16", b"\xff\xfea\0");
    assert!(matches!(detect(&utf16), Err(FormatError::UnsupportedBom)));
}

fn record(number: u64, fields: &[&str]) -> Record {
    Record {
        number,
        source_line: number,
        fields: fields.iter().map(|f| (*f).to_owned()).collect(),
    }
}

fn options(technical: bool) -> Options {
    let columns = [("Name", "name"), ("Id", "id"), ("Name", "title")]
        .map(|(source, target)| ColumnMapping {
            source_column: source.into(),
            target_field: target.into(),
        })
        .to_vec();
    Options::new("wifi", columns, 2, technical).unwrap()
}

#[test]
fn columns_are_mapped_by_name_in_configuration_order() {
    let mapping = options(true)
        .resolve(&record(1, &["Id", "Other", "Name", ""]))
        .unwrap();
    let mapped = mapping.map(&record(3, &["7", "x", " a ", ""])).unwrap();
    let values: Vec<_> = mapped
        .values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(values, [("name", " a "), ("id", "7"), ("title", " a ")]);

    let short = mapping.map(&record(4, &["7"])).unwrap_err();
    assert_eq!(short.reason, RecordFailure::FieldCountMismatch);
    let dirty = mapping.map(&record(5, &["7", "x", "a", " "])).unwrap_err();
    assert_eq!(dirty.reason, RecordFailure::NonEmptyTechnicalColumn);
}

#[test]
fn header_problems_are_reported_in_order_of_precedence() {
    use ConfigurationFailure::*;
    let cases: [(&[&str], ConfigurationFailure); 5] = [
        (&[""], InvalidHeader),
        (&[" ", "Id", "Id"], InvalidHeader),
        (&["Id", "Id", "Name", "x"], InvalidTechnicalColumn),
        (&["Id", "Id", ""], DuplicateHeader),
        (&["id", "Name", ""], MissingSourceColumn),
    ];
    for (header, expected) in cases {
        let error = options(true).resolve(&record(1, header)).unwrap_err();
        assert_eq!(error.reason, expected, "{header:?}");
    }
}

#[test]
fn inconsistent_options_are_refused() {
    let column = |target: &str| ColumnMapping {
        source_column: "a".into(),
        target_field: target.into(),
    };
    let new = |columns, headers| Options::new("d", columns, headers, false).unwrap_err();
    assert_eq!(new(vec![], 1), OptionsError::NoColumns);
    assert_eq!(new(vec![column(" ")], 1), OptionsError::BlankName);
    assert_eq!(
        new(vec![column("x"), column("x")], 1),
        OptionsError::DuplicateTarget
    );
    assert_eq!(new(vec![column("x")], 3), OptionsError::HeaderRecords);
}
