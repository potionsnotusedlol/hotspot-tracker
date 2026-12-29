//! The files themselves.

mod common;

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{cell, data, generate, number, options, parse};
use testdata_generator::dataset::Dataset;
use testdata_generator::generator::{self, Summary};
use testdata_generator::rows::houses::{FAR_REGIONS, MOSCOW, MOSCOW_ADDRESS};

const ROWS: u64 = 300;

/// Whether the line is quoted fields, each followed by `;`.
fn every_field_is_quoted(line: &str) -> bool {
    let mut chars = line.chars().peekable();
    while chars.next() == Some('"') {
        loop {
            match chars.next() {
                Some('"') if chars.peek() == Some(&'"') => {
                    chars.next();
                }
                Some('"') => break,
                Some(_) => {}
                None => return false,
            }
        }
        if chars.next() != Some(';') {
            return false;
        }
        if chars.peek().is_none() {
            return true;
        }
    }
    false
}

/// Longitude and latitude of a geoData value.
fn geo_point(value: &str) -> (f64, f64) {
    let inside = value
        .strip_prefix("{coordinates=[")
        .and_then(|rest| rest.strip_suffix("], type=Point}"))
        .unwrap_or_else(|| panic!("not a point: {value}"));
    let (lon, lat) = inside.split_once(", ").unwrap();
    (number(lon), number(lat))
}

/// Digits with a space between thousands.
fn is_grouped(value: &str) -> bool {
    value.split(' ').enumerate().all(|(index, group)| {
        let width = if index == 0 { 1..=3 } else { 3..=3 };
        width.contains(&group.len()) && group.bytes().all(|b| b.is_ascii_digit())
    })
}

/// A Moscow house as the import must select it: a Moscow address and coordinates inside Moscow.
fn is_moscow_house(row: &[String]) -> bool {
    let houses = Dataset::Houses;
    cell(houses, row, "full_address").starts_with(MOSCOW_ADDRESS)
        && !FAR_REGIONS.contains(&cell(houses, row, "region"))
}

fn houses(rows: u64, moscow_share: &str) -> Vec<Vec<String>> {
    let text = generate(Dataset::Houses, rows, &["--moscow-share", moscow_share]);
    data(Dataset::Houses, &text)
}

#[test]
fn the_seed_decides_the_file() {
    for dataset in Dataset::ALL {
        let with_seed = |seed| generate(dataset, ROWS, &["--seed", seed]);
        assert_eq!(with_seed("42"), with_seed("42"));
        assert_ne!(with_seed("1"), with_seed("2"));
    }
}

/// The files are used from separate runs of the program, so the seed must hold between processes.
#[test]
fn separate_runs_give_the_same_dirty_file() {
    let directory = common::scratch("runs");
    let run = |name: &str| {
        let output = directory.join(name);
        let status = Command::new(env!("CARGO_BIN_EXE_testdata-generator"))
            .args(["--dataset", "stops", "--rows", "2000", "--seed", "42"])
            .args(["--dirty-rate", "0.5", "--output"])
            .arg(&output)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        fs::read(output).unwrap()
    };
    let first = run("first.csv");
    assert_eq!(run("second.csv"), first);
    assert_eq!(run("third.csv"), first);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn data_mos_ru_files_quote_every_field_and_end_rows_with_a_delimiter() {
    for dataset in Dataset::ALL.into_iter().filter(|d| d.is_data_mos_ru()) {
        let text = generate(dataset, ROWS, &[]);
        assert!(!text.contains('\r'), "data.mos.ru files use LF");
        assert!(text.ends_with('\n'));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len() as u64, ROWS + 2, "two header rows and the data");
        for line in lines {
            assert!(every_field_is_quoted(line), "{line}");
        }
    }
}

#[test]
fn the_header_rows_are_the_real_ones_and_every_row_has_their_columns() {
    for dataset in Dataset::ALL {
        let text = generate(dataset, ROWS, &[]);
        let records = parse(&text, dataset.default_delimiter()).unwrap();
        let trailing = usize::from(dataset.is_data_mos_ru());
        for (found, expected) in records.iter().zip(dataset.header()) {
            assert_eq!(found[..found.len() - trailing], **expected);
        }
        let width = dataset.header()[0].len() + trailing;
        for row in data(dataset, &text) {
            assert_eq!(row.len(), width, "{row:?}");
            if dataset.is_data_mos_ru() {
                assert_eq!(row[width - 1], "");
            }
        }
    }
}

#[test]
fn coordinates_are_around_moscow_and_repeated_in_geo_data() {
    for dataset in Dataset::ALL {
        let columns = dataset.columns();
        for row in data(dataset, &generate(dataset, ROWS, &[])) {
            if dataset == Dataset::Houses && !is_moscow_house(&row) {
                continue;
            }
            let lat = cell(dataset, &row, columns.latitude);
            let lon = cell(dataset, &row, columns.longitude);
            assert!(common::in_moscow_region(lat, lon), "{row:?}");
            for column in columns.geo {
                assert_eq!(
                    geo_point(cell(dataset, &row, column)),
                    (number(lon), number(lat))
                );
            }
        }
    }
}

#[test]
fn identifiers_are_unique() {
    for dataset in Dataset::ALL {
        let mut seen = HashSet::new();
        for row in data(dataset, &generate(dataset, ROWS, &[])) {
            let id = cell(dataset, &row, dataset.columns().id).to_owned();
            assert!(seen.insert(id), "{row:?}");
        }
    }
}

#[test]
fn houses_use_commas_crlf_and_the_value_formats_of_the_real_file() {
    let houses = Dataset::Houses;
    let text = generate(houses, ROWS, &[]);
    assert_eq!(text.matches("\r\n").count() as u64, ROWS + 1);
    assert!(!text.replace("\r\n", "").contains('\n'));
    for row in data(houses, &text) {
        let square = cell(houses, &row, "square");
        let hundredths = square
            .split_once('.')
            .is_some_and(|(whole, part)| is_grouped(whole) && part.len() == 2);
        assert!(square == "—" || hundredths, "{row:?}");
        let population = cell(houses, &row, "population");
        assert!(
            ["—", ""].contains(&population) || is_grouped(population),
            "{row:?}"
        );
        let year = cell(houses, &row, "maintenance_year");
        let digits = year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit());
        assert!(
            digits || ["1", "—", "до 1945", ""].contains(&year),
            "{row:?}"
        );
        let service = cell(houses, &row, "communal_service_id");
        assert!(service.ends_with(".0"), "{row:?}");
        number(cell(houses, &row, "latitude"));
        number(cell(houses, &row, "longitude"));
    }
}

#[test]
fn the_moscow_share_of_houses_can_be_changed() {
    let moscow = houses(2_000, "0.5")
        .iter()
        .filter(|row| cell(Dataset::Houses, row, "full_address").starts_with(MOSCOW_ADDRESS))
        .count();
    assert!((851..1_150).contains(&moscow), "{moscow}");
}

/// About 6 % of the Moscow addresses in houses.csv carry another region or none, so an import
/// that selects Moscow by region loses them.
#[test]
fn moscow_addresses_carry_other_regions_as_in_the_real_file() {
    let houses_set = Dataset::Houses;
    let rows = houses(20_000, "1");
    assert!(
        rows.iter()
            .all(|row| cell(houses_set, row, "full_address").starts_with(MOSCOW_ADDRESS))
    );
    let other: Vec<_> = rows
        .iter()
        .filter(|row| cell(houses_set, row, "region") != MOSCOW)
        .collect();
    let share = other.len() as f64 / rows.len() as f64;
    assert!(share > 0.04 && share < 0.08, "{share}");
    for locality in ["Зеленоград", "Щербинка", "Троицк"] {
        assert!(
            other
                .iter()
                .any(|row| cell(houses_set, row, "locality_name") == locality),
            "{locality}"
        );
    }
    assert!(
        other
            .iter()
            .any(|row| cell(houses_set, row, "full_address").contains("Коммунарка"))
    );
    assert!(
        other
            .iter()
            .any(|row| cell(houses_set, row, "region").is_empty())
    );
}

/// A few Moscow addresses have coordinates in another region: the import has to check the
/// coordinates too.
#[test]
fn some_moscow_addresses_have_coordinates_outside_moscow() {
    let houses_set = Dataset::Houses;
    let rows = houses(20_000, "1");
    let outside: Vec<_> = rows
        .iter()
        .filter(|row| {
            !common::in_moscow_region(
                cell(houses_set, row, "latitude"),
                cell(houses_set, row, "longitude"),
            )
        })
        .collect();
    assert!(!outside.is_empty());
    assert!(outside.len() < rows.len() / 100, "{}", outside.len());
    assert!(outside.iter().all(|row| !is_moscow_house(row)));
}

/// The Moscow `region` alone does not make a Moscow house: a few such rows are in Moscow Oblast.
#[test]
fn a_moscow_region_without_a_moscow_address_is_not_in_moscow() {
    let houses_set = Dataset::Houses;
    let moscow_region: Vec<_> = houses(30_000, "0")
        .into_iter()
        .filter(|row| cell(houses_set, row, "region") == MOSCOW)
        .collect();
    assert!(!moscow_region.is_empty());
    assert!(
        moscow_region
            .iter()
            .all(|row| !cell(houses_set, row, "full_address").starts_with(MOSCOW_ADDRESS))
    );
}

#[test]
fn the_delimiter_and_the_line_ending_can_be_changed() {
    let text = generate(
        Dataset::Wifi,
        10,
        &["--delimiter", "tab", "--line-ending", "crlf"],
    );
    let records = parse(&text, '\t').unwrap();
    assert_eq!(records.len(), 12);
    assert_eq!(records[2].len(), Dataset::Wifi.header()[0].len() + 1);
    assert!(text.ends_with("\t\r\n"));
}

/// Every Wi-Fi row has a word in Russian, so the two encodings differ.
#[test]
fn a_windows_1251_file_is_written_in_windows_1251() {
    let options = options(Dataset::Wifi, 20, &["--charset", "windows-1251"]);
    let mut bytes = Vec::new();
    generator::generate(&options, &mut bytes).unwrap();
    assert!(std::str::from_utf8(&bytes).is_err());
    let (text, errors) = encoding_rs::WINDOWS_1251.decode_without_bom_handling(&bytes);
    assert!(!errors);
    assert!(text.contains("действует"));
}

#[test]
fn the_bom_starts_the_file_only_when_requested() {
    assert!(generate(Dataset::Mcd, 5, &["--bom"]).starts_with('\u{FEFF}'));
    assert!(generate(Dataset::Mcd, 5, &[]).starts_with('"'));
}

#[test]
fn output_directories_are_created() {
    let directory = common::scratch("directories");
    let file = directory.join("a/b/stops.csv");
    let output = file.to_str().unwrap();
    let options = options(Dataset::Stops, 7, &["--output", output]);
    let summary = generator::generate_file(&options).unwrap();
    assert_eq!(
        summary,
        Summary {
            rows: 7,
            dirty_rows: 0
        }
    );
    assert_eq!(
        fs::read_to_string(Path::new(output))
            .unwrap()
            .lines()
            .count(),
        9
    );
    fs::remove_dir_all(directory).unwrap();
}
