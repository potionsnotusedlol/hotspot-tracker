//! Settings of one run, parsed from the command line. Unset values take the defaults of the
//! dataset.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::dataset::Dataset;
use crate::dictionaries::REGIONS;
use crate::dirt::Dirt;
use crate::rows::houses::MOSCOW;

const MAX_ROWS: u64 = 1_000_000_000;
const VALUE_OPTIONS: [&str; 10] = [
    "--dataset",
    "--rows",
    "--output",
    "--seed",
    "--charset",
    "--delimiter",
    "--line-ending",
    "--dirty-rate",
    "--dirty",
    "--moscow-share",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Windows1251,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub dataset: Dataset,
    /// Data rows, without the header.
    pub rows: u64,
    /// An existing file is replaced.
    pub output: PathBuf,
    /// The same seed and settings give the same file.
    pub seed: i64,
    pub charset: Charset,
    /// Whether the file starts with a UTF-8 byte order mark.
    pub bom: bool,
    pub delimiter: char,
    pub line_ending: &'static str,
    /// Share of broken rows, from 0 to 1.
    pub dirty_rate: f64,
    /// Kinds of broken rows to choose from, in declaration order.
    pub dirt: Vec<Dirt>,
    /// Share of Moscow houses (houses only).
    pub moscow_share: f64,
}

/// Share of Moscow in the real houses.csv.
pub fn real_moscow_share() -> f64 {
    REGIONS
        .iter()
        .find(|region| region.name == MOSCOW)
        .map_or(0.0, |region| region.share)
}

impl Options {
    /// Parses the arguments; the error is a message for the user.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Self, String> {
        let mut values: HashMap<&str, &str> = HashMap::new();
        let mut bom = false;
        let mut args = args.iter().map(AsRef::as_ref);
        while let Some(arg) = args.next() {
            if arg == "--bom" {
                bom = true;
            } else if VALUE_OPTIONS.contains(&arg) {
                let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
                if values.insert(arg, value).is_some() {
                    return Err(format!("{arg} is given twice"));
                }
            } else {
                return Err(format!("Unknown option: {arg}"));
            }
        }
        let required = |option: &str| {
            values
                .get(option)
                .copied()
                .ok_or_else(|| format!("{option} is required"))
        };

        let dataset = Dataset::from_option(required("--dataset")?)?;
        let rows = required("--rows")?;
        let rows = number(rows, "--rows")?;
        let rows = u64::try_from(rows)
            .ok()
            .filter(|rows| (1..=MAX_ROWS).contains(rows))
            .ok_or_else(|| format!("--rows must be from 1 to {MAX_ROWS}"))?;
        let output = PathBuf::from(required("--output")?);
        let seed = number(values.get("--seed").unwrap_or(&"1"), "--seed")?;
        let charset = match values
            .get("--charset")
            .unwrap_or(&"utf-8")
            .to_ascii_lowercase()
            .as_str()
        {
            "utf-8" | "utf8" => Charset::Utf8,
            "windows-1251" | "cp1251" => Charset::Windows1251,
            _ => return Err("--charset must be utf-8 or windows-1251".into()),
        };
        if bom && charset != Charset::Utf8 {
            return Err("--bom is only possible with UTF-8".into());
        }
        let delimiter = match values.get("--delimiter") {
            Some(value) => delimiter(value)?,
            None => dataset.default_delimiter(),
        };
        let line_ending = match values.get("--line-ending").copied() {
            Some("lf") => "\n",
            Some("crlf") => "\r\n",
            Some(_) => return Err("--line-ending must be lf or crlf".into()),
            None => dataset.default_line_ending(),
        };
        let dirty_rate = share(values.get("--dirty-rate").unwrap_or(&"0"), "--dirty-rate")?;
        let mut dirt = match values.get("--dirty") {
            Some(kinds) => kinds
                .split(',')
                .map(|kind| Dirt::from_option(kind.trim()))
                .collect::<Result<Vec<_>, _>>()?,
            None => Dirt::ALL.to_vec(),
        };
        dirt.sort_unstable();
        dirt.dedup();
        let moscow_share = match values.get("--moscow-share") {
            Some(_) if dataset != Dataset::Houses => {
                return Err("--moscow-share is only for the houses dataset".into());
            }
            Some(value) => share(value, "--moscow-share")?,
            None => real_moscow_share(),
        };
        Ok(Self {
            dataset,
            rows,
            output,
            seed,
            charset,
            bom,
            delimiter,
            line_ending,
            dirty_rate,
            dirt,
            moscow_share,
        })
    }
}

fn number(value: &str, option: &str) -> Result<i64, String> {
    value
        .parse()
        .map_err(|_| format!("{option} must be a whole number: {value}"))
}

fn share(value: &str, option: &str) -> Result<f64, String> {
    let share: f64 = value
        .parse()
        .map_err(|_| format!("{option} must be a number: {value}"))?;
    if !(0.0..=1.0).contains(&share) {
        return Err(format!("{option} must be from 0 to 1"));
    }
    Ok(share)
}

fn delimiter(value: &str) -> Result<char, String> {
    if value == "tab" {
        return Ok('\t');
    }
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !matches!(c, '"' | '\n' | '\r') => Ok(c),
        _ => Err("--delimiter must be one character (not a quote) or tab".into()),
    }
}
