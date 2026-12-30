//! Streaming CSV reader with bounded memory (FR-IMP-01).
//!
//! Lines end with LF, CR or CRLF. A quote opens a quoted field only at its start and is escaped by
//! doubling. A broken record is reported with its raw text, and reading continues from the next
//! line. Field and record limits are counted in UTF-16 code units.

use std::io::{self, Read};

use encoding_rs::{DecoderResult, Encoding, UTF_8, WINDOWS_1251};

/// The only byte that Windows-1251 leaves undefined.
pub(crate) const UNDEFINED_1251_BYTE: u8 = 0x98;
const BYTE_BUFFER: usize = 8192;

/// Supported encodings of source files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Windows1251,
}

impl Charset {
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Windows1251 => "windows-1251",
        }
    }

    pub(crate) fn encoding(self) -> &'static Encoding {
        match self {
            Self::Utf8 => UTF_8,
            Self::Windows1251 => WINDOWS_1251,
        }
    }
}

/// One accepted record. Numbering starts at 1 and counts every nonblank record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub number: u64,
    pub source_line: u64,
    pub fields: Vec<String>,
}

/// Why a record was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectionReason {
    InvalidQuote,
    UnclosedQuote,
    FieldTooLong,
    RecordTooLong,
}

/// Position and cause of a rejected record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejection {
    pub number: u64,
    pub source_line: u64,
    pub error_line: u64,
    pub reason: RejectionReason,
}

/// A failure that stops reading.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("invalid delimiter")]
    InvalidDelimiter,
    #[error("require 0 < max field length <= max record length")]
    InvalidLimits,
    #[error("invalid {charset} at line {line}")]
    InvalidEncoding { charset: &'static str, line: u64 },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Size limits of a field and of a record.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_field: usize,
    pub max_record: usize,
}

/// The raw text of a rejected record, up to and including its line end.
///
/// It is available only inside the rejection handler; whatever is left unread is skipped.
pub type RejectedText<'a> = dyn Iterator<Item = Result<char, ReadError>> + 'a;

/// Decodes bytes and reports a malformed sequence only after the characters before it.
struct Chars<R> {
    source: R,
    charset: Charset,
    decoder: encoding_rs::Decoder,
    bytes: Box<[u8]>,
    start: usize,
    end: usize,
    decoded: String,
    position: usize,
    eof: bool,
    finished: bool,
    failed: bool,
}

impl<R: Read> Chars<R> {
    fn new(source: R, charset: Charset) -> Self {
        Self {
            source,
            charset,
            decoder: charset.encoding().new_decoder_without_bom_handling(),
            bytes: vec![0; BYTE_BUFFER].into_boxed_slice(),
            start: 0,
            end: 0,
            decoded: String::with_capacity(BYTE_BUFFER * 3),
            position: 0,
            eof: false,
            finished: false,
            failed: false,
        }
    }

    /// Makes sure that `decoded` has an unread character unless the input has ended.
    fn fill(&mut self) -> io::Result<bool> {
        while self.position >= self.decoded.len() && !self.finished && !self.failed {
            if self.start == self.end && !self.eof {
                self.start = 0;
                self.end = self.source.read(&mut self.bytes)?;
                self.eof = self.end == 0;
            }
            self.decoded.clear();
            self.position = 0;
            let mut input = &self.bytes[self.start..self.end];
            if self.charset == Charset::Windows1251
                && let Some(bad) = input.iter().position(|b| *b == UNDEFINED_1251_BYTE)
            {
                if bad == 0 {
                    self.failed = true;
                    break;
                }
                input = &input[..bad];
            }
            let last = self.eof && self.start + input.len() == self.end;
            let (result, read) =
                self.decoder
                    .decode_to_string_without_replacement(input, &mut self.decoded, last);
            self.start += read;
            match result {
                DecoderResult::Malformed(..) => self.failed = true,
                DecoderResult::InputEmpty if last => self.finished = true,
                DecoderResult::InputEmpty | DecoderResult::OutputFull => {}
            }
        }
        Ok(self.position < self.decoded.len())
    }

    fn peek(&mut self) -> io::Result<Option<char>> {
        Ok(if self.fill()? {
            self.decoded[self.position..].chars().next()
        } else {
            None
        })
    }

    fn next(&mut self, line: u64) -> Result<Option<char>, ReadError> {
        match self.peek()? {
            Some(c) => {
                self.position += c.len_utf8();
                Ok(Some(c))
            }
            None if self.failed => Err(ReadError::InvalidEncoding {
                charset: self.charset.name(),
                line,
            }),
            None => Ok(None),
        }
    }
}

/// A character with any line end normalised to LF; the raw form is kept for rejected text.
#[derive(Clone, Copy)]
struct Unit {
    value: char,
    raw: char,
    raw_has_lf: bool,
    line: u64,
}

struct Lines<R> {
    chars: Chars<R>,
    line: u64,
}

impl<R: Read> Lines<R> {
    fn next(&mut self) -> Result<Option<Unit>, ReadError> {
        let line = self.line;
        let Some(c) = self.chars.next(line)? else {
            return Ok(None);
        };
        let mut unit = Unit {
            value: c,
            raw: c,
            raw_has_lf: false,
            line,
        };
        if c == '\r' {
            self.line += 1;
            unit.value = '\n';
            // The CR is returned even if looking for the LF finds a decoding failure.
            if self.chars.peek()? == Some('\n') {
                self.chars.next(line)?;
                unit.raw_has_lf = true;
            }
        } else if c == '\n' {
            self.line += 1;
        }
        Ok(Some(unit))
    }
}

/// The retained prefix of a rejected record followed by the rest of its line.
struct Rejected<'a, R> {
    lines: &'a mut Lines<R>,
    prefix: std::str::Chars<'a>,
    trailing_lf: bool,
    finished: bool,
}

impl<R: Read> Iterator for Rejected<'_, R> {
    type Item = Result<char, ReadError>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(c) = self.prefix.next() {
            return Some(Ok(c));
        }
        if std::mem::take(&mut self.trailing_lf) {
            return Some(Ok('\n'));
        }
        if self.finished {
            return None;
        }
        match self.lines.next() {
            Ok(Some(unit)) => {
                self.finished = unit.value == '\n';
                self.trailing_lf = unit.raw_has_lf;
                Some(Ok(unit.raw))
            }
            Ok(None) => {
                self.finished = true;
                None
            }
            Err(error) => {
                self.finished = true;
                Some(Err(error))
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    FieldStart,
    Unquoted,
    Quoted,
    AfterQuote,
}

/// Reads every record and returns the number of accepted ones.
///
/// # Errors
/// Invalid arguments, invalid encoding, input failures and errors of the handlers stop reading.
pub fn read<E: From<ReadError>>(
    source: impl Read,
    charset: Charset,
    delimiter: char,
    limits: Limits,
    mut on_record: impl FnMut(Record) -> Result<(), E>,
    mut on_rejected: impl FnMut(Rejection, &mut RejectedText<'_>) -> Result<(), E>,
) -> Result<u64, E> {
    if matches!(delimiter, '"' | '\r' | '\n') {
        return Err(ReadError::InvalidDelimiter.into());
    }
    if limits.max_field == 0 || limits.max_record < limits.max_field {
        return Err(ReadError::InvalidLimits.into());
    }
    let mut lines = Lines {
        chars: Chars::new(source, charset),
        line: 1,
    };
    let mut accepted = 0;
    let mut number = 0;
    let mut current = lines.next()?;
    if current.is_some_and(|unit| unit.value == '\u{FEFF}') {
        current = lines.next()?;
    }
    while let Some(first) = current {
        if first.value == '\n' {
            current = lines.next()?;
            continue;
        }
        number += 1;
        let source_line = first.line;
        let mut fields = Vec::new();
        let mut field = String::new();
        let mut field_length = 0;
        let mut record_length = 0;
        let mut raw = String::new();
        let mut state = State::FieldStart;
        loop {
            let unit = match current {
                Some(unit) if unit.value != '\n' || state == State::Quoted => unit,
                end => {
                    if end.is_none() && state == State::Quoted {
                        let rejection = Rejection {
                            number,
                            source_line,
                            error_line: lines.line,
                            reason: RejectionReason::UnclosedQuote,
                        };
                        report(&mut lines, &raw, true, rejection, &mut on_rejected)?;
                    } else {
                        fields.push(std::mem::take(&mut field));
                        on_record(Record {
                            number,
                            source_line,
                            fields,
                        })?;
                        accepted += 1;
                    }
                    break;
                }
            };
            let c = unit.value;
            let append = match state {
                State::Quoted => c != '"',
                State::AfterQuote => c == '"',
                State::FieldStart | State::Unquoted => c != delimiter && c != '"',
            };
            let invalid_quote = (state == State::Unquoted && c == '"')
                || (state == State::AfterQuote && c != '"' && c != delimiter);
            let width = c.len_utf16();
            // Limits are checked before each UTF-16 unit, so for a surrogate pair the record
            // limit wins only if it is reached no later than the field limit.
            let too_long = (0..width).find_map(|unit| {
                if record_length + unit >= limits.max_record {
                    Some(RejectionReason::RecordTooLong)
                } else if append && field_length + unit >= limits.max_field {
                    Some(RejectionReason::FieldTooLong)
                } else {
                    None
                }
            });
            let reason = too_long.or(invalid_quote.then_some(RejectionReason::InvalidQuote));
            // Only a bounded prefix is kept, including the character that caused the rejection.
            raw.push(unit.raw);
            if unit.raw_has_lf {
                raw.push('\n');
            }
            if let Some(reason) = reason {
                let rejection = Rejection {
                    number,
                    source_line,
                    error_line: unit.line,
                    reason,
                };
                report(&mut lines, &raw, c == '\n', rejection, &mut on_rejected)?;
                break;
            }
            record_length += width;
            if append {
                field.push(c);
                field_length += width;
            }
            if state == State::Quoted {
                if c == '"' {
                    state = State::AfterQuote;
                }
            } else if c == delimiter {
                fields.push(std::mem::take(&mut field));
                field_length = 0;
                state = State::FieldStart;
            } else if c == '"' {
                state = State::Quoted;
            } else {
                state = State::Unquoted;
            }
            current = lines.next()?;
        }
        current = lines.next()?;
    }
    Ok(accepted)
}

/// Hands the rejected text to the handler and skips whatever it did not read.
fn report<R: Read, E: From<ReadError>>(
    lines: &mut Lines<R>,
    prefix: &str,
    boundary_reached: bool,
    rejection: Rejection,
    handler: &mut impl FnMut(Rejection, &mut RejectedText<'_>) -> Result<(), E>,
) -> Result<(), E> {
    let mut text = Rejected {
        lines,
        prefix: prefix.chars(),
        trailing_lf: false,
        finished: boundary_reached,
    };
    handler(rejection, &mut text)?;
    text.prefix = "".chars();
    for skipped in text {
        skipped?;
    }
    Ok(())
}
