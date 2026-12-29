//! Exits of metro and MCC stations, next to the real stations.

use crate::dictionaries::METRO_STATIONS;
use crate::rows::RowSource;
use crate::values::{Values, fixed, geo};

const ID_BASE: u64 = 5_000_000_000;
const SIDES: [&str; 4] = ["северный", "южный", "восточный", "западный"];

pub struct MetroRows;

impl RowSource for MetroRows {
    fn next(&mut self, index: u64, values: &mut Values) -> Vec<String> {
        let station = values.pick(METRO_STATIONS);
        let (lat, lon) = values.near(station.lat, station.lon, 0.0012);
        let lat = fixed(lat, 8);
        let lon = fixed(lon, 8);
        let geo = geo(&lat, &lon);
        let vestibule = if values.chance(0.6) {
            format!(" в {} вестибюль", values.pick(&SIDES))
        } else {
            String::new()
        };
        let full = if values.chance(0.28) {
            0
        } else {
            values.between(1, 6)
        };
        let little = if values.chance(0.25) {
            0
        } else {
            values.between(1, 8)
        };
        let in_moscow = |value: &str| {
            if station.in_moscow {
                value.to_owned()
            } else {
                String::new()
            }
        };
        let name = format!(
            "{}, вход-выход {}{vestibule}",
            station.name,
            values.between(1, 8)
        );
        let vestibule_type = vestibule_type(values);
        let heritage = heritage(values);
        let weekdays = schedule(values);
        let weekends = schedule(values);
        let total = full + little + if full == 0 && little == 0 { 4 } else { 0 };
        let state = if values.chance(0.996) {
            "действует"
        } else {
            "временно закрыт"
        };
        vec![
            (index + 1).to_string(),
            name,
            if station.in_moscow { "да" } else { "нет" }.into(),
            in_moscow(station.adm_area),
            in_moscow(station.district),
            lon,
            lat,
            vestibule_type.into(),
            station.name.into(),
            station.line.into(),
            heritage.into(),
            weekdays,
            weekends,
            count(full),
            count(little),
            total.to_string(),
            "nested data".into(),
            state.into(),
            (ID_BASE + index).to_string(),
            geo.clone(),
            geo,
        ]
    }
}

fn vestibule_type(values: &mut Values) -> &'static str {
    let roll = values.uniform();
    if roll < 0.76 {
        "подземный"
    } else if roll < 0.97 {
        "наземный отдельностоящий"
    } else {
        "наземный, встроенный в здание"
    }
}

fn heritage(values: &mut Values) -> &'static str {
    let roll = values.uniform();
    if roll < 0.9 {
        "не является объектом культурного наследия"
    } else if roll < 0.96 {
        "выявленный объект культурного наследия"
    } else {
        "объект культурного наследия регионального значения"
    }
}

fn schedule(values: &mut Values) -> String {
    let [first, second] = [values.between(35, 55), values.between(35, 55)];
    let [third, fourth] = [values.between(10, 40), values.between(10, 40)];
    format!(
        "открытие в 05:30:00; закрытие в 01:00:00; первый поезд по 1 пути в 05:{first:02}:00, \
         по 2 пути в 05:{second:02}:00; последний поезд по 1 пути в 01:{third:02}:00, \
         по 2 пути в 01:{fourth:02}:00"
    )
}

/// Cell text of a count: the source leaves the cell empty when there are none.
fn count(value: u32) -> String {
    if value == 0 {
        String::new()
    } else {
        value.to_string()
    }
}
