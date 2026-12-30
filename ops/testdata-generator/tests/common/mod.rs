//! Helpers to generate files in memory.

// Every test file uses its own part of these helpers.
#![allow(dead_code)]

use std::path::PathBuf;

use testdata_generator::dataset::Dataset;
use testdata_generator::generator::{self, Summary};
use testdata_generator::options::Options;

/// The area of Moscow with the MCD stations around it.
const LATITUDES: std::ops::RangeInclusive<f64> = 55.0..=56.2;
const LONGITUDES: std::ops::RangeInclusive<f64> = 36.5..=38.5;

/// Options of a run. Adds `--output unused.csv` unless the extra arguments have an output: the
/// option is required, but the in-memory generation does not write the file.
pub fn options(dataset: Dataset, rows: u64, extra: &[&str]) -> Options {
    let rows = rows.to_string();
    let mut args = vec!["--dataset", dataset.option(), "--rows", rows.as_str()];
    args.extend_from_slice(extra);
    if !args.contains(&"--output") {
        args.extend_from_slice(&["--output", "unused.csv"]);
    }
    Options::parse(&args).unwrap()
}

pub fn summary(options: &Options) -> Summary {
    generator::generate(options, std::io::sink()).unwrap()
}

/// A generated UTF-8 file.
pub fn generate(dataset: Dataset, rows: u64, extra: &[&str]) -> String {
    let mut out = Vec::new();
    generator::generate(&options(dataset, rows, extra), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// Data rows of a generated file, without the header rows.
pub fn data(dataset: Dataset, text: &str) -> Vec<Vec<String>> {
    let mut records = parse(text, dataset.default_delimiter()).unwrap();
    records.split_off(dataset.header().len())
}

/// The value of a column, named by its code.
pub fn cell<'a>(dataset: Dataset, row: &'a [String], column: &str) -> &'a str {
    &row[dataset.column(column)]
}

pub fn number(value: &str) -> f64 {
    value
        .parse()
        .unwrap_or_else(|_| panic!("not a number: {value:?}"))
}

pub fn in_moscow_region(lat: &str, lon: &str) -> bool {
    match (lat.parse(), lon.parse()) {
        (Ok(lat), Ok(lon)) => LATITUDES.contains(&lat) && LONGITUDES.contains(&lon),
        _ => false,
    }
}

/// A new directory for the files of one test.
pub fn scratch(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("testdata-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A strict CSV parser: RFC 4180 quotes, LF or CRLF, no recovery.
pub fn parse(text: &str, delimiter: char) -> Result<Vec<Vec<String>>, String> {
    #[derive(PartialEq)]
    enum State {
        FieldStart,
        Unquoted,
        Quoted,
        AfterQuote,
    }
    let mut records = Vec::new();
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut state = State::FieldStart;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if state == State::Quoted {
            if c == '"' {
                state = State::AfterQuote;
            } else {
                field.push(c);
            }
        } else if state == State::AfterQuote && c == '"' {
            field.push('"');
            state = State::Quoted;
        } else if c == delimiter {
            fields.push(std::mem::take(&mut field));
            state = State::FieldStart;
        } else if c == '\r' && chars.peek() == Some(&'\n') {
            continue;
        } else if c == '\n' {
            fields.push(std::mem::take(&mut field));
            records.push(std::mem::take(&mut fields));
            state = State::FieldStart;
        } else if c == '"' {
            if state != State::FieldStart {
                return Err("quote inside an unquoted field".into());
            }
            state = State::Quoted;
        } else {
            if state == State::AfterQuote {
                return Err("character after a closing quote".into());
            }
            field.push(c);
            state = State::Unquoted;
        }
    }
    if state == State::Quoted {
        return Err("unclosed quote".into());
    }
    if !fields.is_empty() || !field.is_empty() {
        fields.push(field);
        records.push(fields);
    }
    Ok(records)
}
