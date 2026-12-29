//! Writes a file row by row; memory does not depend on the number of rows.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};

use crate::csv::{CsvWriter, Layout};
use crate::dirt::DirtApplier;
use crate::options::Options;
use crate::rows;
use crate::values::Values;

/// Result of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub rows: u64,
    pub dirty_rows: u64,
}

/// Writes the file of the options, creating its directories.
pub fn generate_file(options: &Options) -> io::Result<Summary> {
    if let Some(parent) = options.output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(&options.output)?;
    generate(options, BufWriter::with_capacity(1 << 16, file))
}

/// Writes the header and the rows of the options.
pub fn generate(options: &Options, out: impl Write) -> io::Result<Summary> {
    let dataset = options.dataset;
    let mut csv = CsvWriter::new(
        out,
        Layout {
            charset: options.charset,
            delimiter: options.delimiter,
            quote_all: dataset.is_data_mos_ru(),
            trailing_delimiter: dataset.is_data_mos_ru(),
            line_ending: options.line_ending,
        },
    );
    if options.bom {
        csv.write_bom()?;
    }
    for header in dataset.header() {
        csv.write(header, None)?;
    }
    let mut values = Values::new(options.seed);
    let mut source = rows::source(dataset, options.moscow_share);
    let mut dirt = DirtApplier::new(options);
    let mut dirty_rows = 0;
    for index in 0..options.rows {
        let fields = source.next(index, &mut values);
        let row = dirt.apply(fields, &mut values);
        csv.write(&row.fields, row.raw_field)?;
        dirty_rows += u64::from(row.dirty);
    }
    csv.flush()?;
    Ok(Summary {
        rows: options.rows,
        dirty_rows,
    })
}
