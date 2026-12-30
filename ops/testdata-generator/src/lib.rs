//! Writes synthetic CSV files in the formats of the data.mos.ru datasets and houses.csv, for
//! import and load tests.

pub mod csv;
pub mod dataset;
pub mod dictionaries;
pub mod dirt;
pub mod generator;
pub mod options;
pub mod rows;
pub mod values;

use std::io::Write;
use std::time::Instant;

use crate::options::Options;

/// Help of the command line.
pub const USAGE: &str = "\
Usage: testdata-generator --dataset NAME --rows N --output FILE [options]

Writes synthetic CSV files in the formats of the data.mos.ru datasets and houses.csv.

  --dataset NAME       wifi, stops, metro, mcd or houses
  --rows N             number of data rows, without the header
  --output FILE        file to write; an existing file is replaced
  --seed N             seed of the random values (default 1): the same seed gives the same file
  --charset NAME       utf-8 (default) or windows-1251
  --bom                start the file with a UTF-8 byte order mark
  --delimiter C        field delimiter: one character or tab (default: as in the real file)
  --line-ending E      lf or crlf (default: as in the real file)
  --dirty-rate R       share of broken rows, from 0 (default) to 1
  --dirty KINDS        comma-separated kinds of broken rows (default: all):
                       bad-coordinates, outside-moscow, duplicate-id, missing-required,
                       dash-number, newline-in-quotes, broken-quote, xss, prompt-injection
  --moscow-share R     houses only: share of Moscow houses (default: as in the real file)
  --help               show this text
";

/// Runs the generator. Returns 0 on success, 1 if the file cannot be written and 2 if the
/// arguments are wrong.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if args.is_empty() || args.iter().any(|arg| arg == "--help") {
        // A closed standard output is not a reason to fail.
        let _ = out.write_all(USAGE.as_bytes());
        return if args.is_empty() { 2 } else { 0 };
    }
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(message) => {
            let _ = writeln!(err, "Error: {message}\nRun with --help to see the options.");
            return 2;
        }
    };
    let start = Instant::now();
    match generator::generate_file(&options) {
        Ok(summary) => {
            let _ = writeln!(
                out,
                "Wrote {} rows ({} broken) of {} to {} in {:.1} s",
                summary.rows,
                summary.dirty_rows,
                options.dataset.option(),
                options.output.display(),
                start.elapsed().as_secs_f64()
            );
            0
        }
        Err(error) => {
            let _ = writeln!(
                err,
                "Error: cannot write {}: {error}",
                options.output.display()
            );
            1
        }
    }
}
