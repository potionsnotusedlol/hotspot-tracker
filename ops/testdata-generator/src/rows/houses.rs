//! Houses of Russia in the format of houses.csv: a share of them in Moscow, the rest in other
//! regions. Dashes, empty values and thousands with spaces appear as often as in the real file.
//!
//! A Moscow house is recognised by its address (`full_address` starts with [`MOSCOW_ADDRESS`])
//! together with coordinates inside Moscow, not by `region`. As in the real file, about 6 % of the
//! Moscow addresses carry another `region`: the Central Federal District for Zelenograd,
//! Shcherbinka, Troitsk and the settlements of New Moscow, the Troitsky or Novomoskovsky okrug,
//! Moscow Oblast or nothing at all. A few rows are traps for the import: a Moscow address with
//! coordinates in another region, and `region` equal to [`MOSCOW`] with an address in Moscow
//! Oblast.

use crate::dictionaries::{REGIONS, Region, STREETS};
use crate::rows::RowSource;
use crate::values::{Values, grouped, grouped_hundredths};

/// The region and locality of the city of Moscow.
pub const MOSCOW: &str = "Москва";

/// Start of `full_address` of every house in Moscow.
pub const MOSCOW_ADDRESS: &str = "Москва, ";

/// Regions of the rows with a Moscow address and coordinates far outside Moscow (wrong
/// coordinates).
pub const FAR_REGIONS: [&str; 2] = ["Новосибирская область", "Саратовская область"];

const CENTRAL_DISTRICT: &str = "Центральный федеральный округ";
const COMPANIES: [&str; 5] = ["Жилищник", "Управдом", "Комфорт", "ЖКХ Сервис", "Домострой"];

/// Share of the Moscow addresses with coordinates in another region.
const FAR_COORDINATES: f64 = 0.0006;

/// Share of the rows outside Moscow with `region` equal to [`MOSCOW`] and an address in Moscow
/// Oblast. The real file has only 8 such rows; the share is higher so that a test file has them
/// too.
const MOSCOW_REGION_OUTSIDE: f64 = 0.0002;

/// A settlement of New Moscow or Zelenograd as houses.csv describes it.
struct Settlement {
    region: &'static str,
    locality: &'static str,
    /// The part of the address between [`MOSCOW_ADDRESS`] and the street.
    prefix: &'static str,
    point: (f64, f64),
    spread: f64,
    /// Share among all Moscow addresses.
    share: f64,
}

#[rustfmt::skip]
const SETTLEMENTS: [Settlement; 14] = {
    const fn s(
        region: &'static str,
        locality: &'static str,
        prefix: &'static str,
        point: (f64, f64),
        spread: f64,
        share: f64,
    ) -> Settlement {
        Settlement { region, locality, prefix, point, spread, share }
    }
    const TROITSKY: &str = "Троицкий административный округ";
    const NOVOMOSKOVSKY: &str = "Новомосковский административный округ";
    [
        s(CENTRAL_DISTRICT, "Зеленоград", "г. Зеленоград", (55.991, 37.200), 0.012, 0.0166),
        s(CENTRAL_DISTRICT, "Щербинка", "г. Щербинка", (55.504, 37.551), 0.007, 0.0070),
        s(CENTRAL_DISTRICT, "Троицк", "г. Троицк", (55.483, 37.302), 0.007, 0.0056),
        s(CENTRAL_DISTRICT, "поселок Первомайское", "п. Первомайское", (55.536, 37.158), 0.002, 0.0032),
        s(CENTRAL_DISTRICT, "поселок Внуково", "п. Внуково", (55.611, 37.281), 0.007, 0.0032),
        s(CENTRAL_DISTRICT, "поселок Рублево", "п. Рублево", (55.786, 37.357), 0.003, 0.0021),
        s(CENTRAL_DISTRICT, "поселок Восточный", "п. Восточный", (55.819, 37.868), 0.003, 0.0020),
        s(CENTRAL_DISTRICT, "поселок Коммунарка", "п. Сосенское, п. Коммунарка", (55.570, 37.478), 0.004, 0.0018),
        s(CENTRAL_DISTRICT, "поселок Ватутинки", "п. Десеновское, п. Ватутинки", (55.505, 37.329), 0.003, 0.0018),
        s(TROITSKY, "поселок Первомайское", "п. Первомайское", (55.536, 37.158), 0.002, 0.0014),
        s(TROITSKY, "поселок Киевский", "п. Киевский", (55.425, 36.866), 0.002, 0.0010),
        s(NOVOMOSKOVSKY, "поселок Коммунарка", "п. Сосенское, п. Коммунарка", (55.571, 37.478), 0.004, 0.0005),
        s("Московская область", "поселок Знамя Октября", "п. Рязановское, п. Знамя Октября", (55.473, 37.540), 0.003, 0.0004),
        s("", "", "", (55.570, 37.327), 0.020, 0.0011),
    ]
};

/// Where a generated house is and how houses.csv names it.
struct Place {
    region: &'static str,
    locality: &'static str,
    address: String,
    full_address: String,
    point: (f64, f64),
}

pub struct HouseRows {
    moscow_share: f64,
    other_regions: Vec<&'static Region>,
    other_total: f64,
}

impl HouseRows {
    pub fn new(moscow_share: f64) -> Self {
        let other_regions: Vec<&Region> = REGIONS
            .iter()
            .filter(|region| region.name != MOSCOW)
            .collect();
        let other_total = other_regions.iter().map(|region| region.share).sum();
        Self {
            moscow_share,
            other_regions,
            other_total,
        }
    }

    fn other_region(&self, values: &mut Values) -> &'static Region {
        let mut point = values.uniform() * self.other_total;
        for region in &self.other_regions {
            point -= region.share;
            if point < 0.0 {
                return region;
            }
        }
        self.other_regions[self.other_regions.len() - 1]
    }

    /// A house outside Moscow; a few of them have `region` equal to [`MOSCOW`] although they are
    /// in Moscow Oblast.
    fn other_place(&self, street: String, values: &mut Values) -> Place {
        if values.chance(MOSCOW_REGION_OUTSIDE) {
            return Place {
                region: MOSCOW,
                locality: "",
                full_address: format!("Московская область, г. Балашиха, {street}"),
                address: street,
                point: values.near(55.796, 37.938, 0.01),
            };
        }
        let region = self.other_region(values);
        Place {
            region: region.name,
            locality: region.locality,
            full_address: format!("{}, {}, {street}", region.name, region.locality),
            address: street,
            point: values.near(region.lat, region.lon, region.spread),
        }
    }
}

/// A house with a Moscow address: mostly the city itself, sometimes a settlement or wrong
/// coordinates.
fn moscow_place(street: String, values: &mut Values) -> Place {
    let mut roll = values.uniform();
    let city_address = |region, street: &str, point| Place {
        region,
        locality: "",
        address: format!("г. Москва, {street}"),
        full_address: format!("{MOSCOW_ADDRESS}{street}"),
        point,
    };
    if roll < FAR_COORDINATES {
        let far = values.between(0, 1) as usize;
        let point = [(53.862, 79.026), (51.864, 42.871)][far];
        return city_address(FAR_REGIONS[far], &street, point);
    }
    roll -= FAR_COORDINATES;
    for settlement in &SETTLEMENTS {
        if roll < settlement.share {
            let (lat, lon) = settlement.point;
            let point = values.near(lat, lon, settlement.spread);
            if settlement.region.is_empty() {
                return city_address("", &street, point);
            }
            let address = format!("{}, {street}", settlement.prefix);
            return Place {
                region: settlement.region,
                locality: settlement.locality,
                full_address: format!("{MOSCOW_ADDRESS}{address}"),
                address,
                point,
            };
        }
        roll -= settlement.share;
    }
    let area = values.district();
    Place {
        region: MOSCOW,
        locality: MOSCOW,
        full_address: format!("{MOSCOW_ADDRESS}{street}"),
        address: street,
        point: values.near(area.lat, area.lon, area.spread),
    }
}

impl RowSource for HouseRows {
    fn next(&mut self, index: u64, values: &mut Values) -> Vec<String> {
        let mut street = format!("{}, д. {}", values.pick(STREETS), values.between(1, 150));
        if values.chance(0.3) {
            street = format!("{street}, к. {}", values.between(1, 9));
        }
        let place = if values.chance(self.moscow_share) {
            moscow_place(street, values)
        } else {
            self.other_place(street, values)
        };
        let year = year(values);
        let lat = coordinate(place.point.0, values);
        let lon = coordinate(place.point.1, values);
        let square = if values.chance(0.067) {
            "—".to_owned()
        } else {
            grouped_hundredths(u64::from(values.between(2_000, 3_000_000)))
        };
        let population = population(values);
        let service = format!("{}.0", values.between(1, 35_000));
        let in_moscow = if place.full_address.starts_with(MOSCOW_ADDRESS) {
            "Москве"
        } else {
            ""
        };
        let built = if year.len() == 4 {
            format!(", {year} года постройки")
        } else {
            String::new()
        };
        let description = format!(
            "Жилой дом в {in_moscow}, по адресу {}{built}, под управлением УК «{}».",
            place.address,
            values.pick(&COMPANIES)
        );
        vec![
            (index + 1).to_string(),
            lat,
            lon,
            year,
            square,
            population,
            place.region.into(),
            place.locality.into(),
            place.address,
            place.full_address,
            service,
            description,
        ]
    }
}

/// A coordinate as in houses.csv, which keeps floating point noise in some values:
/// `55.76534100000001`.
fn coordinate(value: f64, values: &mut Values) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    let noisy = if values.chance(0.35) {
        rounded.next_up()
    } else {
        rounded
    };
    format!("{noisy:?}")
}

fn year(values: &mut Values) -> String {
    let roll = values.uniform();
    if roll < 0.87 {
        values.between(1890, 2024).to_string()
    } else if roll < 0.98 {
        String::new()
    } else if roll < 0.99 {
        "1".into()
    } else if roll < 0.995 {
        "—".into()
    } else {
        "до 1945".into()
    }
}

fn population(values: &mut Values) -> String {
    let roll = values.uniform();
    if roll < 0.77 {
        grouped(u64::from(values.between(1, 1_500)))
    } else if roll < 0.98 {
        "—".into()
    } else {
        String::new()
    }
}
