//! Writing rows in the layout of the real files. Keeps nothing in memory but the current row.

use std::io::{self, Write};

use encoding_rs::WINDOWS_1251;

use crate::options::Charset;

/// How a file is written.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub charset: Charset,
    pub delimiter: char,
    /// Whether every field is quoted (data.mos.ru) or only those that need it (houses.csv).
    pub quote_all: bool,
    /// Whether each row ends with a delimiter (data.mos.ru).
    pub trailing_delimiter: bool,
    pub line_ending: &'static str,
}

pub struct CsvWriter<W> {
    out: W,
    layout: Layout,
    line: String,
}

impl<W: Write> CsvWriter<W> {
    pub fn new(out: W, layout: Layout) -> Self {
        Self {
            out,
            layout,
            line: String::new(),
        }
    }

    /// Writes one row. The field `raw_field` is written without escaping its quotes: this is how
    /// a row with broken CSV syntax is produced.
    ///
    /// A character that the charset does not have fails the run instead of being replaced.
    pub fn write<S: AsRef<str>>(
        &mut self,
        fields: &[S],
        raw_field: Option<usize>,
    ) -> io::Result<()> {
        self.line.clear();
        for (index, field) in fields.iter().enumerate() {
            let value = field.as_ref();
            if index > 0 {
                self.line.push(self.layout.delimiter);
            }
            let quote =
                self.layout.quote_all || (raw_field != Some(index) && self.needs_quotes(value));
            if quote {
                self.line.push('"');
            }
            if quote && raw_field != Some(index) && value.contains('"') {
                self.line.push_str(&value.replace('"', "\"\""));
            } else {
                self.line.push_str(value);
            }
            if quote {
                self.line.push('"');
            }
        }
        if self.layout.trailing_delimiter {
            self.line.push(self.layout.delimiter);
        }
        self.line.push_str(self.layout.line_ending);
        self.flush_line()
    }

    /// Writes the byte order mark of UTF-8.
    pub fn write_bom(&mut self) -> io::Result<()> {
        self.out.write_all("\u{FEFF}".as_bytes())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    fn flush_line(&mut self) -> io::Result<()> {
        match self.layout.charset {
            Charset::Utf8 => self.out.write_all(self.line.as_bytes()),
            Charset::Windows1251 => {
                let (bytes, _, unmappable) = WINDOWS_1251.encode(&self.line);
                if unmappable {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "a character does not exist in windows-1251",
                    ));
                }
                self.out.write_all(&bytes)
            }
        }
    }

    fn needs_quotes(&self, value: &str) -> bool {
        value.contains([self.layout.delimiter, '"', '\n', '\r'])
    }
}
