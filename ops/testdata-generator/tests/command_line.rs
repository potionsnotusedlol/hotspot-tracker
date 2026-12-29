//! The arguments and the entry point.

mod common;

use std::path::Path;

use testdata_generator::dataset::Dataset;
use testdata_generator::dirt::Dirt;
use testdata_generator::options::{Charset, Options, real_moscow_share};

const REQUIRED: [&str; 6] = ["--dataset", "wifi", "--rows", "5", "--output", "out.csv"];

fn with(extra: &[&str]) -> Result<Options, String> {
    Options::parse(&[&REQUIRED[..], extra].concat())
}

/// Exit code, standard output and standard error of a run.
fn run(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = testdata_generator::run(&args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn the_defaults_follow_the_real_files() {
    let wifi = with(&[]).unwrap();
    assert_eq!(wifi.dataset, Dataset::Wifi);
    assert_eq!((wifi.rows, wifi.seed), (5, 1));
    assert_eq!(wifi.output, Path::new("out.csv"));
    assert_eq!((wifi.charset, wifi.bom), (Charset::Utf8, false));
    assert_eq!((wifi.delimiter, wifi.line_ending), (';', "\n"));
    assert!(wifi.dirty_rate.abs() < f64::EPSILON);
    assert_eq!(wifi.dirt, Dirt::ALL);

    let houses =
        Options::parse(&["--dataset", "houses", "--rows", "5", "--output", "h.csv"]).unwrap();
    assert_eq!((houses.delimiter, houses.line_ending), (',', "\r\n"));
    assert!((houses.moscow_share - real_moscow_share()).abs() < f64::EPSILON);
    assert!(houses.moscow_share > 0.04 && houses.moscow_share < 0.05);
}

#[test]
fn every_option_can_be_set() {
    let options = Options::parse(&[
        "--dataset",
        "houses",
        "--rows",
        "1000000",
        "--output",
        "h.csv",
        "--seed",
        "-7",
        "--charset",
        "windows-1251",
        "--delimiter",
        ";",
        "--line-ending",
        "lf",
        "--dirty-rate",
        "0.05",
        "--dirty",
        "xss, duplicate-id",
        "--moscow-share",
        "1",
    ])
    .unwrap();
    assert_eq!((options.rows, options.seed), (1_000_000, -7));
    assert_eq!(options.charset, Charset::Windows1251);
    assert_eq!((options.delimiter, options.line_ending), (';', "\n"));
    assert!((options.dirty_rate - 0.05).abs() < f64::EPSILON);
    assert_eq!(options.dirt, [Dirt::DuplicateId, Dirt::Xss]);
    assert!((options.moscow_share - 1.0).abs() < f64::EPSILON);
    assert_eq!(with(&["--delimiter", "tab"]).unwrap().delimiter, '\t');
    assert!(with(&["--bom"]).unwrap().bom);
}

#[test]
fn wrong_arguments_are_explained() {
    let without_dataset = ["--rows", "5", "--output", "o.csv"];
    let cases: [(Result<Options, String>, &str); 18] = [
        (Options::parse(&without_dataset), "--dataset is required"),
        (
            Options::parse(&["--dataset", "wifi", "--output", "o.csv"]),
            "--rows is required",
        ),
        (
            Options::parse(&["--dataset", "wifi", "--rows", "5"]),
            "--output is required",
        ),
        (
            Options::parse(&["--dataset", "trams", "--rows", "5", "--output", "o.csv"]),
            "Unknown dataset",
        ),
        (with(&["--verbose"]), "Unknown option: --verbose"),
        (with(&["--seed"]), "--seed needs a value"),
        (with(&["--rows", "6"]), "--rows is given twice"),
        (
            Options::parse(&["--dataset", "wifi", "--rows", "0", "--output", "o.csv"]),
            "--rows must be from 1",
        ),
        (
            Options::parse(&["--dataset", "wifi", "--rows", "1e6", "--output", "o.csv"]),
            "whole number",
        ),
        (
            with(&["--charset", "koi8-r"]),
            "--charset must be utf-8 or windows-1251",
        ),
        (
            with(&["--charset", "windows-1251", "--bom"]),
            "--bom is only possible with UTF-8",
        ),
        (
            with(&["--delimiter", "\""]),
            "--delimiter must be one character",
        ),
        (
            with(&["--delimiter", ";;"]),
            "--delimiter must be one character",
        ),
        (
            with(&["--line-ending", "cr"]),
            "--line-ending must be lf or crlf",
        ),
        (
            with(&["--dirty-rate", "1.5"]),
            "--dirty-rate must be from 0 to 1",
        ),
        (
            with(&["--dirty-rate", "NaN"]),
            "--dirty-rate must be from 0 to 1",
        ),
        (with(&["--dirty", "xss,typo"]), "Unknown dirty kind: typo"),
        (
            with(&["--moscow-share", "0.5"]),
            "--moscow-share is only for the houses dataset",
        ),
    ];
    for (result, message) in cases {
        let error = result.unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn a_run_writes_the_file_and_a_summary() {
    let directory = common::scratch("summary");
    let file = directory.join("metro.csv");
    let output = file.to_str().unwrap();
    let (code, out, _) = run(&[
        "--dataset",
        "metro",
        "--rows",
        "10",
        "--output",
        output,
        "--dirty-rate",
        "1",
    ]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Wrote 10 rows (10 broken) of metro to "),
        "{out}"
    );
    assert!(std::fs::metadata(&file).unwrap().len() > 0);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn usage_and_errors_have_their_exit_codes() {
    let (code, out, _) = run(&[]);
    assert_eq!(code, 2);
    assert!(out.starts_with("Usage:"));

    let (code, out, _) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("--dirty KINDS"));

    let (code, _, err) = run(&["--dataset", "wifi"]);
    assert_eq!(code, 2);
    assert!(err.starts_with("Error: --rows is required"), "{err}");

    // A directory as the output cannot be opened as a file.
    let directory = common::scratch("unwritable");
    let output = directory.to_str().unwrap();
    let (code, _, err) = run(&["--dataset", "mcd", "--rows", "1", "--output", output]);
    assert_eq!(code, 1);
    assert!(err.starts_with("Error: cannot write"), "{err}");
    std::fs::remove_dir_all(directory).unwrap();
}
