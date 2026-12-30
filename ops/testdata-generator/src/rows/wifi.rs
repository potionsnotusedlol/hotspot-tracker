//! City Wi-Fi access points: around the districts of Moscow, some at metro stations.

use crate::dictionaries::{METRO_STATIONS, STREETS};
use crate::rows::RowSource;
use crate::values::{Values, fixed, geo};

/// Above the real global_id values, so synthetic rows can be loaded next to the real ones.
const ID_BASE: u64 = 3_000_000_000;

pub struct WifiRows;

impl RowSource for WifiRows {
    fn next(&mut self, index: u64, values: &mut Values) -> Vec<String> {
        let station = values.pick(METRO_STATIONS);
        let (adm_area, district, location, point) = if station.in_moscow && values.chance(0.15) {
            let location = format!("Станция метро «{}»", station.name);
            let point = values.near(station.lat, station.lon, 0.0008);
            (station.adm_area, station.district, location, point)
        } else {
            let area = values.district();
            let mut location = format!(
                "город Москва, {}, дом {}",
                values.pick(STREETS),
                values.between(1, 120)
            );
            if values.chance(0.25) {
                location = format!("{location}, корпус {}", values.between(1, 5));
            }
            let point = values.near(area.lat, area.lon, area.spread);
            (area.adm_area, area.name, location, point)
        };
        let decimals = values.between(6, 9);
        let lat = fixed(point.0, decimals);
        let lon = fixed(point.1, decimals);
        let geo = geo(&lat, &lon);
        vec![
            lat,
            "Городской Wi-Fi".into(),
            adm_area.into(),
            district.into(),
            location,
            access_points(values),
            "Moscow_WiFi_Free".into(),
            "50".into(),
            "действует".into(),
            "открытая сеть".into(),
            String::new(),
            lon,
            (ID_BASE + index).to_string(),
            geo.clone(),
            geo,
        ]
    }
}

/// Number of access points with the shares of the real file: 86% one, 12% two, the rest from
/// three to nine.
fn access_points(values: &mut Values) -> String {
    let roll = values.uniform();
    if roll < 0.86 {
        "1".into()
    } else if roll < 0.98 {
        "2".into()
    } else {
        values.between(3, 9).to_string()
    }
}
