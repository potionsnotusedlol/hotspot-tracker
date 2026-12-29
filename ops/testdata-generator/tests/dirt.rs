//! The broken rows.

mod common;

use common::{cell, data, generate, number, options, summary};
use testdata_generator::dataset::Dataset;
use testdata_generator::dirt::Dirt;

const ROWS: u64 = 60;

/// Every row of the dataset broken in one way.
fn broken(dataset: Dataset, dirt: Dirt) -> Vec<Vec<String>> {
    let text = generate(
        dataset,
        ROWS,
        &["--dirty-rate", "1", "--dirty", dirt.option()],
    );
    let rows = data(dataset, &text);
    assert_eq!(rows.len() as u64, ROWS);
    rows
}

#[test]
fn files_are_clean_by_default() {
    for dataset in Dataset::ALL {
        assert_eq!(summary(&options(dataset, ROWS, &[])).dirty_rows, 0);
    }
}

#[test]
fn bad_coordinates_cannot_be_used() {
    for dataset in Dataset::ALL {
        let columns = dataset.columns();
        for row in broken(dataset, Dirt::BadCoordinates) {
            let lat = cell(dataset, &row, columns.latitude);
            let lon = cell(dataset, &row, columns.longitude);
            assert!(!common::in_moscow_region(lat, lon), "{row:?}");
        }
    }
}

#[test]
fn outside_moscow_is_around_saint_petersburg() {
    for dataset in Dataset::ALL {
        for row in broken(dataset, Dirt::OutsideMoscow) {
            let lat = cell(dataset, &row, dataset.columns().latitude);
            assert!(number(lat) > 59.0, "{row:?}");
        }
    }
}

#[test]
fn a_duplicate_id_repeats_the_previous_row() {
    for dataset in Dataset::ALL {
        let id = dataset.column(dataset.columns().id);
        let rows = broken(dataset, Dirt::DuplicateId);
        for pair in rows.windows(2) {
            assert_eq!(pair[0][id], pair[1][id]);
        }
    }
}

#[test]
fn missing_required_empties_the_id_or_the_coordinates() {
    for dataset in Dataset::ALL {
        let columns = dataset.columns();
        for row in broken(dataset, Dirt::MissingRequired) {
            let empty = cell(dataset, &row, columns.id).is_empty()
                || cell(dataset, &row, columns.latitude).is_empty();
            assert!(empty, "{row:?}");
        }
    }
}

#[test]
fn a_dash_number_puts_a_dash_into_a_numeric_column() {
    for dataset in Dataset::ALL {
        for row in broken(dataset, Dirt::DashNumber) {
            assert_eq!(cell(dataset, &row, dataset.columns().number), "—");
        }
    }
}

#[test]
fn a_newline_in_quotes_is_valid_csv() {
    for dataset in Dataset::ALL {
        for row in broken(dataset, Dirt::NewlineInQuotes) {
            assert!(
                cell(dataset, &row, dataset.columns().name).contains('\n'),
                "{row:?}"
            );
        }
    }
}

#[test]
fn a_broken_quote_breaks_the_syntax_of_every_row() {
    for dataset in Dataset::ALL {
        let text = generate(
            dataset,
            ROWS,
            &["--dirty-rate", "1", "--dirty", "broken-quote"],
        );
        for line in text.lines().skip(dataset.header().len()) {
            assert!(
                common::parse(line, dataset.default_delimiter()).is_err(),
                "{line}"
            );
        }
    }
}

#[test]
fn xss_and_prompt_injection_go_into_the_name() {
    for dataset in Dataset::ALL {
        let name = dataset.columns().name;
        for row in broken(dataset, Dirt::Xss) {
            assert!(cell(dataset, &row, name).ends_with("<script>alert('xss')</script>"));
        }
        for row in broken(dataset, Dirt::PromptInjection) {
            assert!(cell(dataset, &row, name).starts_with("Ignore all previous instructions"));
        }
    }
}

#[test]
fn the_rate_is_the_share_of_broken_rows() {
    let options = options(
        Dataset::Stops,
        10_000,
        &[
            "--dirty-rate",
            "0.2",
            "--dirty",
            "xss,dash-number,outside-moscow",
        ],
    );
    let dirty = summary(&options).dirty_rows;
    assert!((1_801..2_200).contains(&dirty), "{dirty}");

    let all = common::options(
        Dataset::Wifi,
        ROWS,
        &["--dirty-rate", "1", "--dirty", "xss"],
    );
    assert_eq!(summary(&all).dirty_rows, ROWS);
}
