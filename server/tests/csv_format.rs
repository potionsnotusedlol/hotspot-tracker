//! Contract of the detection of the encoding and the delimiter (FR-IMP-02).

use std::path::{Path, PathBuf};

use hotspot_server::importing::format::{self, Format, FormatError, Options, Source};
use hotspot_server::importing::reader::Charset;

use Charset::{Utf8, Windows1251};
use Source::{Bom, Explicit, Sample};

const PROBE: usize = 64 * 1024;
const BOM: &[u8] = b"\xef\xbb\xbf";
/// The Russian word for "name" in both encodings.
const UTF_8_NAME: &[u8] = "Имя".as_bytes();
const CP1251_NAME: &[u8] = b"\xc8\xec\xff";

struct Sampled(PathBuf);

impl Sampled {
    fn new(parts: &[&[u8]]) -> Self {
        let path = std::env::temp_dir().join(format!("{}.csv", uuid::Uuid::new_v4()));
        std::fs::write(&path, parts.concat()).unwrap();
        Self(path)
    }
}

impl Drop for Sampled {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn automatic() -> Options {
    Options {
        charset: None,
        delimiter: None,
        max_probe_bytes: PROBE,
        max_sample_records: 100,
    }
}

fn with_charset(charset: Charset) -> Options {
    Options {
        charset: Some(charset),
        ..automatic()
    }
}

fn with_delimiter(delimiter: char) -> Options {
    Options {
        delimiter: Some(delimiter),
        ..automatic()
    }
}

fn bounded(max_probe_bytes: usize, max_sample_records: usize) -> Options {
    Options {
        max_probe_bytes,
        max_sample_records,
        ..automatic()
    }
}

fn resolve(content: &[&[u8]], options: Options) -> Result<Format, FormatError> {
    format::resolve(&Sampled::new(content).0, options)
}

fn found(charset: Charset, delimiter: char, from: (Source, Source)) -> Format {
    Format {
        charset,
        delimiter,
        charset_source: from.0,
        delimiter_source: from.1,
    }
}

fn delimiter(content: &str) -> char {
    resolve(&[content.as_bytes()], automatic())
        .unwrap_or_else(|error| panic!("{content:?}: {error}"))
        .delimiter
}

fn is_insufficient(result: Result<Format, FormatError>) -> bool {
    matches!(result, Err(FormatError::InsufficientSample))
}

fn broken_line(result: Result<Format, FormatError>) -> u64 {
    match result {
        Err(FormatError::InvalidEncoding { line }) => line,
        other => panic!("{other:?}"),
    }
}

#[test]
fn unusable_settings_are_refused() {
    let file = Sampled::new(&[b"a;b\nc;d\n"]);
    for delimiter in ['"', '\r', '\n'] {
        assert!(matches!(
            format::resolve(&file.0, with_delimiter(delimiter)),
            Err(FormatError::InvalidDelimiter)
        ));
    }
    for (bytes, records) in [(3, 2), (0, 2), (4, 1), (4, 0)] {
        assert!(matches!(
            format::resolve(&file.0, bounded(bytes, records)),
            Err(FormatError::InvalidSampleLimits)
        ));
    }
    assert!(is_insufficient(format::resolve(&file.0, bounded(4, 2))));
}

#[test]
fn a_file_with_both_settings_given_is_not_opened() {
    let options = Options {
        charset: Some(Windows1251),
        delimiter: Some(':'),
        ..automatic()
    };
    let expected = found(Windows1251, ':', (Explicit, Explicit));
    let missing = Path::new("no-such-file.csv");
    assert_eq!(format::resolve(missing, options).unwrap(), expected);
    assert_eq!(resolve(&[BOM, b"a;b\n"], options).unwrap(), expected);
    assert!(matches!(
        format::resolve(missing, automatic()),
        Err(FormatError::Io(_))
    ));
}

#[test]
fn a_byte_order_mark_decides_the_encoding() {
    let content: &[&[u8]] = &[BOM, b"a;b\nc;d\n"];
    assert_eq!(
        resolve(content, automatic()).unwrap(),
        found(Utf8, ';', (Bom, Sample))
    );
    assert_eq!(
        resolve(content, with_charset(Utf8)).unwrap(),
        found(Utf8, ';', (Explicit, Sample))
    );
    assert!(matches!(
        resolve(content, with_charset(Windows1251)),
        Err(FormatError::BomConflict)
    ));
    for mark in [
        &b"\xff\xfe"[..],
        b"\xfe\xff",
        b"\xff\xfe\0\0",
        b"\0\0\xfe\xff",
    ] {
        for options in [automatic(), with_charset(Utf8)] {
            assert!(
                matches!(
                    resolve(&[mark, b"a;b\nc;d\n"], options),
                    Err(FormatError::UnsupportedBom)
                ),
                "{mark:?}"
            );
        }
    }
}

#[test]
fn utf_8_is_tried_before_windows_1251() {
    for name in [&b"a"[..], UTF_8_NAME] {
        assert_eq!(
            resolve(&[name, b";b\nc;d\n"], automatic()).unwrap(),
            found(Utf8, ';', (Sample, Sample))
        );
    }
    let cp1251: &[&[u8]] = &[CP1251_NAME, b";b\nc;d\n"];
    assert_eq!(
        resolve(cp1251, automatic()).unwrap(),
        found(Windows1251, ';', (Sample, Sample))
    );
    assert_eq!(
        resolve(cp1251, with_charset(Windows1251)).unwrap(),
        found(Windows1251, ';', (Explicit, Sample))
    );
}

#[test]
fn a_byte_of_no_accepted_encoding_is_reported_with_its_line() {
    // 0x98 is valid neither in UTF-8 nor in Windows-1251.
    assert_eq!(
        broken_line(resolve(&[b"a;b\nc;d\ne\x98;f\n"], automatic())),
        3
    );
    assert_eq!(
        broken_line(resolve(
            &[b"a;b\nc;d\n", CP1251_NAME, b";e\n"],
            with_charset(Utf8)
        )),
        3
    );
    assert_eq!(
        broken_line(resolve(&[b"a;b\n\x98;c\n"], with_charset(Windows1251))),
        2
    );
    // A character cut off by the end of the file.
    assert_eq!(
        broken_line(resolve(&[b"a;b\nc;d\n\xd0"], with_charset(Utf8))),
        3
    );
    // The whole sample is checked even when enough records have been seen.
    let options = Options {
        charset: Some(Utf8),
        ..bounded(PROBE, 2)
    };
    assert_eq!(
        broken_line(resolve(&[b"a;b\nc;d\ne;f\ng\x98;h\n"], options)),
        4
    );
    // The encoding is reported before any trouble with the delimiter.
    broken_line(resolve(&[b"a\x98\n"], automatic()));
}

#[test]
fn only_the_sample_is_checked() {
    let expected = found(Utf8, ';', (Sample, Sample));
    let lines = b"a;b\nc;d\n";
    // The limit falls inside the first letter of the name.
    assert_eq!(
        resolve(&[lines, UTF_8_NAME], bounded(lines.len() + 1, 100)).unwrap(),
        expected
    );
    assert_eq!(
        resolve(&[lines, b"\x98"], bounded(lines.len(), 100)).unwrap(),
        expected
    );
}

#[test]
fn each_candidate_delimiter_is_detected() {
    for candidate in [';', ',', '\t', '|'] {
        let content = format!("a{candidate}b\nc{candidate}d\n");
        assert_eq!(delimiter(&content), candidate);
    }
    assert!(is_insufficient(resolve(&[b"a:b\nc:d\n"], automatic())));
    // A given delimiter is not checked against the structure.
    for content in [&b"a;b\nc\n"[..], b"a\n"] {
        assert_eq!(
            resolve(&[content], with_delimiter(':')).unwrap(),
            found(Utf8, ':', (Sample, Explicit))
        );
    }
}

#[test]
fn quotes_line_ends_and_blank_lines_are_read_as_in_the_file() {
    for content in [
        "\"id\";\"Name, full\";\r\n\"Код\";\"Имя\";\r\n\"1\";\"Point; A\";\r\n",
        "a;b\nc;d\n",
        "a;b\r\nc;d\r\n",
        "a;b\rc;d\r",
        "\na;b\n\n\r\nc;d\n\n",
        "a;b\nc;d",
        "\"a,b\";c\n\"d,e\";f\n",
        "\"a\nb\";c\nd;e\n",
        // With a comma the closing quote is followed by a stray character.
        "\"a\";b,c\n\"d\";e,f\n",
    ] {
        assert_eq!(delimiter(content), ';', "{content:?}");
    }
}

#[test]
fn a_sample_without_one_clear_delimiter_is_explained() {
    for content in [
        "",
        "\n\n",
        "a\nb\n",
        "a;b\n",
        "a;b\nc;d;e\n",
        "\"a\",\"b\";c\n\"d\",\"e\";f\n",
        "\u{FEFF}",
    ] {
        assert!(
            is_insufficient(resolve(&[content.as_bytes()], automatic())),
            "{content:?}"
        );
    }
    let ambiguous = resolve(&[b"a;b,c\nd;e,f\n"], automatic());
    assert!(matches!(ambiguous, Err(FormatError::AmbiguousDelimiter)));
    let message = resolve(&[b"marker\nmarker\n"], automatic())
        .unwrap_err()
        .to_string();
    assert!(!message.contains("marker"), "{message}");
}

#[test]
fn the_sample_is_bounded_in_records_and_bytes() {
    let three = b"a;b\nc;d\ne;f;g\n";
    assert_eq!(resolve(&[three], bounded(PROBE, 2)).unwrap().delimiter, ';');
    assert!(is_insufficient(resolve(&[three], bounded(PROBE, 3))));

    let lines = b"a;b\nc;d\n";
    let complete = lines.len();
    // A record cut by the byte limit does not count.
    let cut = resolve(&[lines, b"e;f;g;h;i"], bounded(complete + 3, 100));
    assert_eq!(cut.unwrap().delimiter, ';');
    let broken = b"e;f\"g;h\n";
    let cut = resolve(&[lines, broken], bounded(complete + 6, 100));
    assert_eq!(cut.unwrap().delimiter, ';');
    assert!(is_insufficient(resolve(
        &[lines, broken],
        bounded(complete + broken.len(), 100)
    )));
    assert!(is_insufficient(resolve(&[lines], bounded(5, 100))));
    let unclosed = "x".repeat(1_000_000);
    let cut = resolve(
        &[lines, b"\"", unclosed.as_bytes()],
        bounded(complete + 100, 100),
    );
    assert_eq!(cut.unwrap().delimiter, ';');
    // The byte order mark counts towards the limit.
    let cut = resolve(&[BOM, lines], bounded(BOM.len() + complete, 100));
    assert_eq!(cut.unwrap().delimiter, ';');
    assert!(is_insufficient(resolve(
        &[BOM, lines],
        bounded(BOM.len() + complete - 1, 100)
    )));
}
