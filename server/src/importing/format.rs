//! Detection of the encoding and delimiter from a bounded sample (FR-IMP-02).

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use encoding_rs::DecoderResult;

use crate::importing::reader::{Charset, UNDEFINED_1251_BYTE};

const DELIMITERS: [char; 4] = [';', ',', '\t', '|'];

/// Settings chosen by the caller; an empty value is detected from the sample.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub charset: Option<Charset>,
    pub delimiter: Option<char>,
    pub max_probe_bytes: usize,
    pub max_sample_records: usize,
}

/// Where a setting came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Explicit,
    Bom,
    Sample,
}

/// The settings to read the file with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub charset: Charset,
    pub delimiter: char,
    pub charset_source: Source,
    pub delimiter_source: Source,
}

/// Why the format could not be resolved.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("invalid delimiter")]
    InvalidDelimiter,
    #[error("sample requires at least 4 bytes and 2 records")]
    InvalidSampleLimits,
    #[error("UNSUPPORTED_BOM. Convert the file to UTF-8 or Windows-1251.")]
    UnsupportedBom,
    #[error("BOM_CONFLICT. Use UTF-8 for a file with a UTF-8 BOM.")]
    BomConflict,
    #[error("INVALID_ENCODING at line {line}. Check the encoding setting or repair the file.")]
    InvalidEncoding { line: u64 },
    #[error("INSUFFICIENT_SAMPLE. Specify the delimiter explicitly or increase the sample limits.")]
    InsufficientSample,
    #[error("AMBIGUOUS_DELIMITER. Specify the delimiter explicitly.")]
    AmbiguousDelimiter,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Resolves the format; a file whose settings are both given is not opened.
pub fn resolve(path: &Path, options: Options) -> Result<Format, FormatError> {
    if options
        .delimiter
        .is_some_and(|d| matches!(d, '"' | '\r' | '\n'))
    {
        return Err(FormatError::InvalidDelimiter);
    }
    if options.max_probe_bytes < 4 || options.max_sample_records < 2 {
        return Err(FormatError::InvalidSampleLimits);
    }
    if let (Some(charset), Some(delimiter)) = (options.charset, options.delimiter) {
        return Ok(Format {
            charset,
            delimiter,
            charset_source: Source::Explicit,
            delimiter_source: Source::Explicit,
        });
    }

    let file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut sample = Vec::new();
    file.take(options.max_probe_bytes as u64)
        .read_to_end(&mut sample)?;
    let complete = sample.len() as u64 == size;

    let bom = detect_bom(&sample)?;
    let body = &sample[bom..];
    let (charset, charset_source, text) = match (bom > 0, options.charset) {
        (true, Some(Charset::Windows1251)) => return Err(FormatError::BomConflict),
        (true, explicit) => {
            let source = if explicit.is_some() {
                Source::Explicit
            } else {
                Source::Bom
            };
            (
                Charset::Utf8,
                source,
                decode(body, Charset::Utf8, complete)?,
            )
        }
        (false, Some(charset)) => (charset, Source::Explicit, decode(body, charset, complete)?),
        (false, None) => match decode(body, Charset::Utf8, complete) {
            Ok(text) => (Charset::Utf8, Source::Sample, text),
            Err(_) => (
                Charset::Windows1251,
                Source::Sample,
                decode(body, Charset::Windows1251, complete)?,
            ),
        },
    };

    let (delimiter, delimiter_source) = match options.delimiter {
        Some(delimiter) => (delimiter, Source::Explicit),
        None => (
            detect_delimiter(&text, complete, options.max_sample_records)?,
            Source::Sample,
        ),
    };
    Ok(Format {
        charset,
        delimiter,
        charset_source,
        delimiter_source,
    })
}

/// Returns the length of a UTF-8 BOM; the BOMs of UTF-16 and UTF-32 are refused.
fn detect_bom(sample: &[u8]) -> Result<usize, FormatError> {
    match sample {
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] | [0, 0, 0xFE, 0xFF, ..] => {
            Err(FormatError::UnsupportedBom)
        }
        [0xEF, 0xBB, 0xBF, ..] => Ok(3),
        _ => Ok(0),
    }
}

/// Decodes the sample; a character cut off by the byte limit is left out.
fn decode(bytes: &[u8], charset: Charset, complete: bool) -> Result<String, FormatError> {
    let mut decoder = charset.encoding().new_decoder_without_bom_handling();
    let capacity = decoder
        .max_utf8_buffer_length_without_replacement(bytes.len())
        .unwrap_or(usize::MAX);
    let mut text = String::with_capacity(capacity);
    let undefined = match charset {
        Charset::Windows1251 => bytes.iter().position(|b| *b == UNDEFINED_1251_BYTE),
        Charset::Utf8 => None,
    };
    let input = &bytes[..undefined.unwrap_or(bytes.len())];
    let (result, _) = decoder.decode_to_string_without_replacement(input, &mut text, complete);
    if undefined.is_some() || matches!(result, DecoderResult::Malformed(..)) {
        let line_ends = text.replace("\r\n", "\n");
        let line = 1 + line_ends.matches(['\r', '\n']).count() as u64;
        return Err(FormatError::InvalidEncoding { line });
    }
    Ok(text)
}

fn detect_delimiter(text: &str, complete: bool, limit: usize) -> Result<char, FormatError> {
    let mut matching = DELIMITERS
        .into_iter()
        .filter(|delimiter| splits_consistently(text, complete, limit, *delimiter));
    match (matching.next(), matching.next()) {
        (Some(delimiter), None) => Ok(delimiter),
        (None, _) => Err(FormatError::InsufficientSample),
        _ => Err(FormatError::AmbiguousDelimiter),
    }
}

/// Whether the delimiter gives at least two records with the same number of fields, above one.
fn splits_consistently(text: &str, complete: bool, limit: usize, delimiter: char) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        FieldStart,
        Unquoted,
        Quoted,
        AfterQuote,
    }
    let mut state = State::FieldStart;
    let (mut fields, mut expected, mut records) = (1, 0, 0);
    let (mut started, mut malformed) = (false, false);
    let mut previous = None;
    // A complete sample ends like a line even without one.
    let end = complete.then_some(None);
    for next in text.chars().map(Some).chain(end) {
        let c = next.unwrap_or('\n');
        let after_cr = previous == Some('\r');
        previous = next;
        // A CRLF pair is processed at its CR, including inside quoted fields.
        if next == Some('\n') && after_cr {
            continue;
        }
        if next.is_none() && state == State::Quoted {
            return false;
        }
        if matches!(c, '\r' | '\n') && state != State::Quoted {
            if started {
                if malformed || fields <= 1 || (expected != 0 && fields != expected) {
                    return false;
                }
                expected = fields;
                records += 1;
                if records == limit {
                    return true;
                }
            }
            state = State::FieldStart;
            fields = 1;
            started = false;
        } else if !malformed {
            started = true;
            if state == State::Quoted {
                if c == '"' {
                    state = State::AfterQuote;
                }
            } else if c == delimiter {
                fields += 1;
                state = State::FieldStart;
            } else if (state == State::Unquoted && c == '"')
                || (state == State::AfterQuote && c != '"')
            {
                // Rejected only at a record boundary, so a tail cut by the byte limit is ignored.
                malformed = true;
            } else if c == '"' {
                state = State::Quoted;
            } else {
                state = State::Unquoted;
            }
        }
    }
    records >= 2
}
