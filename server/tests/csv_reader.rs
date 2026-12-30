//! Contract of the CSV reader (FR-IMP-01) as tables of inputs and of everything the handlers get.

use hotspot_server::importing::reader::{
    self, Charset, Limits, ReadError, Record, Rejection, RejectionReason,
};

use RejectionReason::{FieldTooLong, InvalidQuote, RecordTooLong, UnclosedQuote};

const NO_LIMIT: usize = 10_000_000;

#[derive(Debug, PartialEq)]
enum Event {
    Record(u64, u64, Vec<String>),
    /// Number, source line, error line, reason and the raw text.
    Rejected(u64, u64, u64, RejectionReason, String),
}

fn record(number: u64, line: u64, fields: &[&str]) -> Event {
    Event::Record(
        number,
        line,
        fields.iter().map(|field| (*field).to_owned()).collect(),
    )
}

fn rejected(number: u64, line: u64, error: u64, reason: RejectionReason, text: &str) -> Event {
    Event::Rejected(number, line, error, reason, text.to_owned())
}

struct Read {
    events: Vec<Event>,
    result: Result<u64, ReadError>,
}

fn read_bytes(input: &[u8], charset: Charset, delimiter: char, limits: (usize, usize)) -> Read {
    let events = std::cell::RefCell::new(Vec::new());
    let result = reader::read(
        input,
        charset,
        delimiter,
        Limits {
            max_field: limits.0,
            max_record: limits.1,
        },
        |Record {
             number,
             source_line,
             fields,
         }| {
            events
                .borrow_mut()
                .push(Event::Record(number, source_line, fields));
            Ok::<_, ReadError>(())
        },
        |rejection: Rejection, text| {
            let text = text.collect::<Result<String, _>>()?;
            events.borrow_mut().push(Event::Rejected(
                rejection.number,
                rejection.source_line,
                rejection.error_line,
                rejection.reason,
                text,
            ));
            Ok(())
        },
    );
    Read {
        events: events.into_inner(),
        result,
    }
}

/// Everything read from comma separated text within the limits of a field and of a record.
fn limited(input: &str, max_field: usize, max_record: usize) -> Vec<Event> {
    read_bytes(
        input.as_bytes(),
        Charset::Utf8,
        ',',
        (max_field, max_record),
    )
    .events
}

fn events(input: &str) -> Vec<Event> {
    limited(input, NO_LIMIT, NO_LIMIT)
}

fn reasons(input: &str, max_field: usize, max_record: usize) -> Vec<RejectionReason> {
    limited(input, max_field, max_record)
        .into_iter()
        .filter_map(|event| match event {
            Event::Rejected(_, _, _, reason, _) => Some(reason),
            Event::Record(..) => None,
        })
        .collect()
}

/// The fields of the only record of the input.
fn single(input: &str) -> Vec<String> {
    match events(input).as_slice() {
        [Event::Record(1, 1, fields)] => fields.clone(),
        other => panic!("{input:?}: {other:?}"),
    }
}

#[test]
fn every_delimiter_splits_and_the_others_are_data() {
    for delimiter in [',', ';', '\t', '|'] {
        let input = format!("a{delimiter}b\n");
        let read = read_bytes(input.as_bytes(), Charset::Utf8, delimiter, (10, 10));
        assert_eq!(read.events, [record(1, 1, &["a", "b"])], "{delimiter:?}");
    }
    assert_eq!(single("a;b,c\n"), ["a;b", "c"]);
}

#[test]
fn unusable_delimiters_and_limits_are_refused() {
    for delimiter in ['"', '\r', '\n'] {
        let read = read_bytes(b"a\n", Charset::Utf8, delimiter, (10, 10));
        assert!(
            matches!(read.result, Err(ReadError::InvalidDelimiter)),
            "{delimiter:?}"
        );
    }
    for limits in [(0, 10), (10, 0), (10, 9)] {
        let read = read_bytes(b"a\n", Charset::Utf8, ',', limits);
        assert!(
            matches!(read.result, Err(ReadError::InvalidLimits)),
            "{limits:?}"
        );
        assert!(read.events.is_empty());
    }
    assert_eq!(
        read_bytes(b"a\n", Charset::Utf8, ',', (10, 10))
            .result
            .unwrap(),
        1
    );
}

#[test]
fn fields_are_kept_as_written() {
    let cases: [(&str, &[&str]); 12] = [
        ("   \n", &["   "]),
        (",\n", &["", ""]),
        ("\"\"\n", &[""]),
        ("a,", &["a", ""]),
        (" a , b \n", &[" a ", " b "]),
        ("\" a \",\" b \"\n", &[" a ", " b "]),
        ("\"a,b\",c\n", &["a,b", "c"]),
        (
            "\"a \"\"quoted\"\" b\",\"\"\"\"\n",
            &["a \"quoted\" b", "\""],
        ),
        ("\"w\r\nx\ry\nz\"\n", &["w\nx\ny\nz"]),
        ("\"a\n\nb\"\n", &["a\n\nb"]),
        ("a,\"b\"", &["a", "b"]),
        ("Имя,😀\n", &["Имя", "😀"]),
    ];
    for (input, fields) in cases {
        assert_eq!(single(input), fields, "{input:?}");
    }
}

#[test]
fn records_keep_their_numbers_and_source_lines() {
    for end in ["\n", "\r\n", "\r"] {
        assert_eq!(
            events(&format!("a{end}b{end}")),
            [record(1, 1, &["a"]), record(2, 2, &["b"])],
            "{end:?}"
        );
    }
    assert_eq!(
        events("a\nb\r\nc\rd"),
        [
            record(1, 1, &["a"]),
            record(2, 2, &["b"]),
            record(3, 3, &["c"]),
            record(4, 4, &["d"]),
        ]
    );
    assert_eq!(
        events("a\n\n\r\nb\n\n"),
        [record(1, 1, &["a"]), record(2, 4, &["b"])]
    );
    assert_eq!(
        events("\"w\r\nx\ry\nz\"\nnext\n"),
        [record(1, 1, &["w\nx\ny\nz"]), record(2, 5, &["next"])]
    );
    assert_eq!(
        events("a,b\nc\nd,e,f\n"),
        [
            record(1, 1, &["a", "b"]),
            record(2, 2, &["c"]),
            record(3, 3, &["d", "e", "f"]),
        ]
    );
}

#[test]
fn only_a_leading_byte_order_mark_is_skipped() {
    assert_eq!(events("\u{FEFF}id,name\n"), [record(1, 1, &["id", "name"])]);
    assert_eq!(
        events("a\n\u{FEFF}b\n"),
        [record(1, 1, &["a"]), record(2, 2, &["\u{FEFF}b"])]
    );
    for input in ["", "\u{FEFF}", "\n", "\r\n\r\n", "\u{FEFF}\n\n"] {
        assert_eq!(events(input), [], "{input:?}");
    }
}

#[test]
fn windows_1251_is_decoded() {
    // Two Russian fields encoded in Windows-1251.
    let read = read_bytes(b"\xc8\xec\xff,\xb8\n", Charset::Windows1251, ',', (10, 10));
    assert_eq!(read.events, [record(1, 1, &["Имя", "ё"])]);
}

#[test]
fn rejections_arrive_in_file_order_and_take_a_number() {
    let read = read_bytes(b"id,name\n\n1,a\"b\n2,ok\n", Charset::Utf8, ',', (100, 100));
    assert_eq!(
        read.events,
        [
            record(1, 1, &["id", "name"]),
            rejected(2, 3, 3, InvalidQuote, "1,a\"b\n"),
            record(3, 4, &["2", "ok"]),
        ]
    );
    assert_eq!(read.result.unwrap(), 2);
}

#[test]
fn a_value_of_exactly_the_limit_is_accepted() {
    let cases: [(&str, usize, usize, &[&str]); 8] = [
        ("abc,de\n", 3, NO_LIMIT, &["abc", "de"]),
        ("abc,def,ghi\n", 3, NO_LIMIT, &["abc", "def", "ghi"]),
        ("\"a\"\"b\"\n", 3, NO_LIMIT, &["a\"b"]),
        ("\"a\r\nb\"\n", 3, 5, &["a\nb"]),
        ("😀\n", 2, NO_LIMIT, &["😀"]),
        ("\"a\",b\n", 2, 5, &["a", "b"]),
        ("\u{FEFF}abc\r\n", 3, 3, &["abc"]),
        (",,,,,\n", 1, 5, &["", "", "", "", "", ""]),
    ];
    for (input, field, total, fields) in cases {
        assert_eq!(
            limited(input, field, total),
            [record(1, 1, fields)],
            "{input:?}"
        );
    }
}

#[test]
fn the_first_exceeded_limit_or_bad_character_gives_the_reason() {
    let cases = [
        ("\"a\"\"b\"\n", 2, NO_LIMIT, FieldTooLong),
        ("😀\n", 1, NO_LIMIT, FieldTooLong),
        ("\"a\",b\n", 2, 4, RecordTooLong),
        ("\"a\r\nb\"\n", 3, 4, RecordTooLong),
        (",,,,,\n", 1, 4, RecordTooLong),
        ("abcd\n", 3, 3, RecordTooLong),
        ("abc\"\n", 3, 3, RecordTooLong),
        ("ab\"\n", 1, NO_LIMIT, FieldTooLong),
        ("a\"bcd\n", 2, NO_LIMIT, InvalidQuote),
    ];
    for (input, field, total, reason) in cases {
        assert_eq!(reasons(input, field, total), [reason], "{input:?}");
    }
}

#[test]
fn a_rejected_record_is_skipped_to_the_end_of_its_line() {
    assert_eq!(
        limited("abcd\nok\n", 3, NO_LIMIT),
        [
            rejected(1, 1, 1, FieldTooLong, "abcd\n"),
            record(2, 2, &["ok"])
        ]
    );
    assert_eq!(
        limited("\"abcd\"\nok\n", 3, NO_LIMIT),
        [
            rejected(1, 1, 1, FieldTooLong, "\"abcd\"\n"),
            record(2, 2, &["ok"])
        ]
    );
    assert_eq!(
        limited("1,\"aaaaaa\n2,ok\n3,ok\n", 4, NO_LIMIT),
        [
            rejected(1, 1, 1, FieldTooLong, "1,\"aaaaaa\n"),
            record(2, 2, &["2", "ok"]),
            record(3, 3, &["3", "ok"]),
        ]
    );
    assert_eq!(
        limited("\"abcd", 3, NO_LIMIT),
        [rejected(1, 1, 1, FieldTooLong, "\"abcd")]
    );
    // The error is found on a line break, which then is the boundary of the recovery.
    assert_eq!(
        limited("\"abc\ndef\"\nz\n", 3, NO_LIMIT),
        [
            rejected(1, 1, 1, FieldTooLong, "\"abc\n"),
            rejected(2, 2, 2, InvalidQuote, "def\"\n"),
            record(3, 3, &["z"]),
        ]
    );
}

#[test]
fn misplaced_quotes_are_rejected_with_the_line_of_the_error() {
    for content in ["\"a\"b,c\n", "\"a\" ,c\n", " \"a\"\n"] {
        assert_eq!(
            events(content),
            [rejected(1, 1, 1, InvalidQuote, content)],
            "{content:?}"
        );
    }
    assert_eq!(
        events("\"a\nb\"c,d\nok\n"),
        [
            rejected(1, 1, 2, InvalidQuote, "\"a\nb\"c,d\n"),
            record(2, 3, &["ok"])
        ]
    );
    // The recovery ends at the next line break, whatever quotes it passes.
    for first in ["a\"b,\"c\n", "a\"b\"c\"d\"\n"] {
        assert_eq!(
            events(&format!("{first}next\n")),
            [
                rejected(1, 1, 1, InvalidQuote, first),
                record(2, 2, &["next"])
            ],
            "{first:?}"
        );
    }
    assert_eq!(
        events("ok\na\"b"),
        [
            record(1, 1, &["ok"]),
            rejected(2, 2, 2, InvalidQuote, "a\"b")
        ]
    );
}

#[test]
fn an_unclosed_quote_is_reported_at_the_end_of_the_file() {
    assert_eq!(
        events("id,name\n1,\"unclosed\nvalue"),
        [
            record(1, 1, &["id", "name"]),
            rejected(2, 2, 3, UnclosedQuote, "1,\"unclosed\nvalue"),
        ]
    );
    assert_eq!(
        events("1,\"x\n2,ok\n3,ok"),
        [rejected(1, 1, 3, UnclosedQuote, "1,\"x\n2,ok\n3,ok")]
    );
}

#[test]
fn the_rejected_text_is_the_source_text() {
    let text = |input: &str| match events(input).first() {
        Some(Event::Rejected(_, _, _, _, text)) => text.clone(),
        other => panic!("{input:?}: {other:?}"),
    };
    assert_eq!(text("1,\"x\",a\"b,c\r\nnext\r\n"), "1,\"x\",a\"b,c\r\n");
    assert_eq!(text("a\"b\rnext"), "a\"b\r");
    assert_eq!(text("\"a\r\nb\rc\"d\n"), "\"a\r\nb\rc\"d\n");
    assert_eq!(text("\u{FEFF}a\"b\n"), "a\"b\n");
    assert_eq!(
        events("a\"\nb\"\nnext\n"),
        [
            rejected(1, 1, 1, InvalidQuote, "a\"\n"),
            rejected(2, 2, 2, InvalidQuote, "b\"\n"),
            record(3, 3, &["next"]),
        ]
    );
    // The text may be far longer than the limits.
    let long = "x".repeat(100_000);
    assert_eq!(
        limited(&format!("{long}\nnext\n"), 10, 10),
        [
            rejected(1, 1, 1, RecordTooLong, &format!("{long}\n")),
            record(2, 2, &["next"]),
        ]
    );
}

#[test]
fn a_handler_may_read_only_part_of_the_rejected_text() {
    let mut records = Vec::new();
    let mut prefix = String::new();
    let count: Result<u64, ReadError> = reader::read(
        "a\"bcdef\nnext\n".as_bytes(),
        Charset::Utf8,
        ',',
        Limits {
            max_field: 100,
            max_record: 100,
        },
        |record| {
            records.push(record.fields);
            Ok(())
        },
        |_, text| {
            prefix = text.take(3).collect::<Result<_, _>>()?;
            Ok(())
        },
    );
    assert_eq!((count.unwrap(), prefix.as_str()), (1, "a\"b"));
    assert_eq!(records, [["next"]]);
}

#[test]
fn an_error_of_a_handler_stops_reading() {
    #[derive(Debug, PartialEq)]
    enum Failure {
        Stop,
        Read,
    }
    impl From<ReadError> for Failure {
        fn from(_: ReadError) -> Self {
            Self::Read
        }
    }
    let limits = Limits {
        max_field: 10,
        max_record: 10,
    };

    let mut seen = 0;
    let result = reader::read(
        "a\nb\n".as_bytes(),
        Charset::Utf8,
        ',',
        limits,
        |_| {
            seen += 1;
            Err(Failure::Stop)
        },
        |_, _| Ok(()),
    );
    assert_eq!((result, seen), (Err(Failure::Stop), 1));

    let mut seen = 0;
    let result = reader::read(
        "a\"b\nnext\n".as_bytes(),
        Charset::Utf8,
        ',',
        limits,
        |_| {
            seen += 1;
            Ok(())
        },
        |_, _| Err(Failure::Stop),
    );
    assert_eq!((result, seen), (Err(Failure::Stop), 0));
}

/// The line on which reading has stopped because of a byte of another encoding.
fn broken_line(read: &Read) -> u64 {
    match read.result {
        Err(ReadError::InvalidEncoding { line, .. }) => line,
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn an_invalid_byte_stops_reading_and_names_the_line() {
    let read = read_bytes(b"a\nb\nc\xffd\ne\n", Charset::Utf8, ',', (10, 10));
    assert_eq!(read.events, [record(1, 1, &["a"]), record(2, 2, &["b"])]);
    assert_eq!(broken_line(&read), 3);
    let message = read.result.unwrap_err().to_string();
    assert!(message.contains("UTF-8"), "{message}");

    // Records ended by a lone CR are delivered before the failure.
    let read = read_bytes(b"x\ra,b\r\xffc\r", Charset::Utf8, ',', (10, 10));
    assert_eq!(
        read.events,
        [record(1, 1, &["x"]), record(2, 2, &["a", "b"])]
    );
    assert_eq!(broken_line(&read), 3);

    let read = read_bytes(b"a\n\x98\nb\n", Charset::Windows1251, ',', (10, 10));
    assert_eq!(broken_line(&read), 2);

    // Also inside the skipped rest of a rejected record.
    let read = read_bytes(b"a\"b\xff\nnext\n", Charset::Utf8, ',', (10, 10));
    assert!(read.events.is_empty());
    assert_eq!(broken_line(&read), 1);
}

#[test]
fn buffering_does_not_shift_the_reported_line() {
    let mut input = "line\n".repeat(100_000).into_bytes();
    input.extend_from_slice(b"\xff\nafter\n");
    let read = read_bytes(&input, Charset::Utf8, ',', (10, 10));
    assert_eq!(broken_line(&read), 100_001);
}
