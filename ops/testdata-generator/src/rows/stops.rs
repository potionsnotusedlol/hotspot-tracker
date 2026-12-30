//! Ground transport stops around the districts of Moscow.

use crate::dictionaries::{STOP_NAMES, STREETS};
use crate::rows::RowSource;
use crate::values::{Values, fixed, geo};

const ID_BASE: u64 = 4_000_000_000;
const ROUTE_PREFIXES: [&str; 7] = ["", "А", "Т", "Тм", "Н", "С", "Ас"];

pub struct StopRows;

impl RowSource for StopRows {
    fn next(&mut self, index: u64, values: &mut Values) -> Vec<String> {
        let area = values.district();
        let (lat, lon) = values.near(area.lat, area.lon, area.spread);
        let decimals = values.between(7, 8);
        let lat = fixed(lat, decimals);
        let lon = fixed(lon, decimals);
        let geo = geo(&lat, &lon);
        let id = (index + 1).to_string();
        let stop_name = *values.pick(STOP_NAMES);
        let street = *values.pick(STREETS);
        let direction = if values.chance(0.5) {
            "от центра"
        } else {
            "в центр"
        };
        let pavilion = values.chance(0.75);
        let routes = routes(values);
        let operator = if pavilion {
            operator(values)
        } else {
            String::new()
        };
        let place = if values.chance(0.065) {
            String::new()
        } else {
            format!("{street}, д.{}", values.between(1, 150))
        };
        vec![
            id.clone(),
            format!("«{stop_name}», {street} ({direction}) ({id})"),
            lon,
            lat,
            area.adm_area.into(),
            area.name.into(),
            routes,
            stop_name.into(),
            direction.into(),
            if pavilion { "да" } else { "нет" }.into(),
            operator,
            "активна".into(),
            (ID_BASE + index).to_string(),
            place,
            "nested data".into(),
            geo.clone(),
            geo,
        ]
    }
}

fn routes(values: &mut Values) -> String {
    let count = values.between(1, 4);
    let routes: Vec<String> = (0..count)
        .map(|_| {
            let prefix = values.pick(&ROUTE_PREFIXES);
            format!("{prefix}{}", values.between(1, 999))
        })
        .collect();
    routes.join("; ")
}

fn operator(values: &mut Values) -> String {
    if values.chance(0.95) {
        "ГУП «Мосгортранс»".into()
    } else {
        "ГУП «Московский Метрополитен»".into()
    }
}
