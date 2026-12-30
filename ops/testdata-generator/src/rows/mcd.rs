//! Exits of MCD stations, next to the real stations. Some of them are outside Moscow, as in the
//! real file.

use crate::dictionaries::{MCD_STATIONS, METRO_STATIONS};
use crate::rows::RowSource;
use crate::values::{Values, fixed, geo};

const ID_BASE: u64 = 6_000_000_000;

pub struct McdRows;

impl RowSource for McdRows {
    fn next(&mut self, index: u64, values: &mut Values) -> Vec<String> {
        let station = values.pick(MCD_STATIONS);
        let (lat, lon) = values.near(station.lat, station.lon, 0.0008);
        let lat = fixed(lat, 6);
        let lon = fixed(lon, 6);
        let in_moscow = |value: &str| {
            if station.in_moscow {
                value.to_owned()
            } else {
                String::new()
            }
        };
        let name = format!("{} (проход {})", station.name, values.between(1, 6));
        let transfer = if values.chance(0.02) {
            format!(
                "{}, вход-выход 1 в вестибюль",
                values.pick(METRO_STATIONS).name
            )
        } else {
            String::new()
        };
        let geo = geo(&lat, &lon);
        vec![
            name,
            "nested data".into(),
            "Вход-выход".into(),
            if station.in_moscow { "да" } else { "нет" }.into(),
            in_moscow(station.adm_area),
            in_moscow(station.district),
            lat,
            lon,
            transfer,
            "действует".into(),
            (ID_BASE + index).to_string(),
            geo,
            // The geodata_center column is always empty in the real file.
            String::new(),
        ]
    }
}
