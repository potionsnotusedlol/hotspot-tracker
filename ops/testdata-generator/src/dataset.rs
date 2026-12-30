//! The datasets the generator can produce, with the columns of the real files.

use crate::dictionaries::{
    HOUSES_HEADER, MCD_CAPTIONS, MCD_CODES, METRO_CAPTIONS, METRO_CODES, STOPS_CAPTIONS,
    STOPS_CODES, WIFI_CAPTIONS, WIFI_CODES,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dataset {
    /// City Wi-Fi access points, data.mos.ru dataset 2756.
    Wifi,
    /// Ground transport stops, data.mos.ru dataset 752.
    Stops,
    /// Metro and MCC exits, data.mos.ru dataset 624.
    Metro,
    /// MCD exits, data.mos.ru dataset 62207.
    Mcd,
    /// Residential houses of Russia, houses.csv.
    Houses,
}

/// Columns the broken rows change.
#[derive(Clone, Copy, Debug)]
pub struct Columns {
    pub id: &'static str,
    pub latitude: &'static str,
    pub longitude: &'static str,
    /// Columns with the coordinates as `{coordinates=[lon, lat], type=Point}`.
    pub geo: &'static [&'static str],
    /// Free text column for payloads and line breaks.
    pub name: &'static str,
    /// Numeric column for a dash.
    pub number: &'static str,
}

const BOTH_GEO: &[&str] = &["geoData", "geodata_center"];

const fn data_mos_ru_columns(
    geo: &'static [&'static str],
    name: &'static str,
    number: &'static str,
) -> Columns {
    Columns {
        id: "global_id",
        latitude: "Latitude_WGS84",
        longitude: "Longitude_WGS84",
        geo,
        name,
        number,
    }
}

impl Dataset {
    pub const ALL: [Self; 5] = [
        Self::Wifi,
        Self::Stops,
        Self::Metro,
        Self::Mcd,
        Self::Houses,
    ];

    /// Name used on the command line.
    pub fn option(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Stops => "stops",
            Self::Metro => "metro",
            Self::Mcd => "mcd",
            Self::Houses => "houses",
        }
    }

    pub fn from_option(value: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|dataset| dataset.option() == value)
            .ok_or_else(|| format!("Unknown dataset: {value}"))
    }

    /// Header rows, the column codes first.
    pub fn header(self) -> &'static [&'static [&'static str]] {
        match self {
            Self::Wifi => &[WIFI_CODES, WIFI_CAPTIONS],
            Self::Stops => &[STOPS_CODES, STOPS_CAPTIONS],
            Self::Metro => &[METRO_CODES, METRO_CAPTIONS],
            Self::Mcd => &[MCD_CODES, MCD_CAPTIONS],
            Self::Houses => &[HOUSES_HEADER],
        }
    }

    pub fn columns(self) -> Columns {
        match self {
            Self::Wifi => data_mos_ru_columns(BOTH_GEO, "Location", "NumberOfAccessPoints"),
            Self::Stops => data_mos_ru_columns(BOTH_GEO, "Name", "ID"),
            Self::Metro => data_mos_ru_columns(BOTH_GEO, "Name", "BPAAmount"),
            Self::Mcd => data_mos_ru_columns(&["geoData"], "Name", "global_id"),
            Self::Houses => Columns {
                id: "house_id",
                latitude: "latitude",
                longitude: "longitude",
                geo: &[],
                name: "address",
                number: "square",
            },
        }
    }

    /// Whether the file follows data.mos.ru: two header rows, all fields quoted, a trailing
    /// delimiter.
    pub fn is_data_mos_ru(self) -> bool {
        self != Self::Houses
    }

    pub fn default_delimiter(self) -> char {
        if self.is_data_mos_ru() { ';' } else { ',' }
    }

    /// The line ending of the real file: LF for data.mos.ru, CRLF for houses.csv.
    pub fn default_line_ending(self) -> &'static str {
        if self.is_data_mos_ru() { "\n" } else { "\r\n" }
    }

    /// Index of a column by its code in the first header row.
    ///
    /// # Panics
    /// If the dataset has no such column.
    pub fn column(self, name: &str) -> usize {
        self.header()[0]
            .iter()
            .position(|column| *column == name)
            .unwrap_or_else(|| panic!("{} has no column {name}", self.option()))
    }
}
