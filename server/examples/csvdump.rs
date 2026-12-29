//! Prints how every file of a directory is read; used to compare with another implementation.
//!
//! Usage: `csvdump <directory> <max field> <max record> <probe bytes> <sample records>`

use std::fs::{self, File};
use std::io::{self, Write};

use hotspot_server::importing::format::{self, FormatError};
use hotspot_server::importing::reader::{self, Limits, ReadError};

fn escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\\' => "\\\\".to_owned(),
            '\n' => "\\n".to_owned(),
            '\r' => "\\r".to_owned(),
            '\t' => "\\t".to_owned(),
            '|' => "\\p".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let directory = args.next().expect("directory");
    let numbers: Vec<usize> = args.map(|a| a.parse().expect("number")).collect();
    let limits = Limits {
        max_field: numbers[0],
        max_record: numbers[1],
    };
    let mut paths: Vec<_> = fs::read_dir(directory)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    paths.sort();
    let out = &mut io::BufWriter::new(io::stdout().lock());
    for path in paths {
        writeln!(
            out,
            "## {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        )?;
        let options = format::Options {
            charset: None,
            delimiter: None,
            max_probe_bytes: numbers[2],
            max_sample_records: numbers[3],
        };
        let (charset, delimiter) = match format::resolve(&path, options) {
            Ok(found) => {
                writeln!(
                    out,
                    "FORMAT {} {}",
                    found.charset.name(),
                    escape(&found.delimiter.to_string())
                )?;
                (found.charset, found.delimiter)
            }
            Err(error) => {
                let name = match error {
                    FormatError::UnsupportedBom => "UNSUPPORTED_BOM".to_owned(),
                    FormatError::InvalidEncoding { line } => format!("INVALID_ENCODING {line}"),
                    FormatError::InsufficientSample => "INSUFFICIENT_SAMPLE".to_owned(),
                    FormatError::AmbiguousDelimiter => "AMBIGUOUS_DELIMITER".to_owned(),
                    other => other.to_string(),
                };
                writeln!(out, "FORMAT-ERROR {name}")?;
                (reader::Charset::Utf8, ';')
            }
        };
        let mut lines = Vec::new();
        let mut rejections = Vec::new();
        let result: Result<u64, ReadError> = reader::read(
            File::open(&path)?,
            charset,
            delimiter,
            limits,
            |record| {
                let fields: Vec<String> = record.fields.iter().map(|f| escape(f)).collect();
                lines.push((
                    record.number,
                    format!(
                        "R {} {} {}",
                        record.number,
                        record.source_line,
                        fields.join("|")
                    ),
                ));
                Ok(())
            },
            |rejection, text| {
                let text: String = text.collect::<Result<_, _>>()?;
                let reason = format!("{:?}", rejection.reason);
                rejections.push((
                    rejection.number,
                    format!(
                        "X {} {} {} {} {}",
                        rejection.number,
                        rejection.source_line,
                        rejection.error_line,
                        reason.to_lowercase(),
                        escape(&text)
                    ),
                ));
                Ok(())
            },
        );
        lines.append(&mut rejections);
        lines.sort_by_key(|line| line.0);
        for (_, line) in lines {
            writeln!(out, "{line}")?;
        }
        match result {
            Ok(accepted) => writeln!(out, "DONE {accepted}")?,
            Err(ReadError::InvalidEncoding { line, .. }) => writeln!(out, "BAD-ENCODING {line}")?,
            Err(error) => writeln!(out, "ERROR {error}")?,
        }
    }
    Ok(())
}
