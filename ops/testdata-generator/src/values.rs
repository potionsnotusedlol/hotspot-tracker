//! Random values and formatting shared by the datasets.

use crate::dictionaries::{DISTRICTS, District};

/// SplitMix64: small, fast and the same on every platform and in every version of the tool, so a
/// seed keeps giving the same file. One instance per file.
pub struct Values {
    state: u64,
}

impl Values {
    pub fn new(seed: i64) -> Self {
        Self {
            state: seed.cast_unsigned(),
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number from 0 (included) to `bound` (excluded), from the high bits of the product.
    fn below(&mut self, bound: u64) -> u64 {
        ((u128::from(self.next_u64()) * u128::from(bound)) >> 64) as u64
    }

    /// A number from `from` to `to`, both included.
    pub fn between(&mut self, from: u32, to: u32) -> u32 {
        from + self.below(u64::from(to - from) + 1) as u32
    }

    /// A number from 0 (included) to 1 (excluded).
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub fn chance(&mut self, probability: f64) -> bool {
        self.uniform() < probability
    }

    /// Standard normal distribution (Box and Muller).
    pub fn gaussian(&mut self) -> f64 {
        let radius = (-2.0 * (1.0 - self.uniform()).ln()).sqrt();
        radius * (std::f64::consts::TAU * self.uniform()).cos()
    }

    /// One of the items, which must not be empty.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    /// A district of Moscow, as often as it has stops: this keeps the spatial density of the
    /// real city.
    pub fn district(&mut self) -> &'static District {
        let total = DISTRICTS.iter().map(|d| u64::from(d.weight)).sum();
        let mut point = self.below(total);
        for district in DISTRICTS {
            let weight = u64::from(district.weight);
            if point < weight {
                return district;
            }
            point -= weight;
        }
        &DISTRICTS[DISTRICTS.len() - 1]
    }

    /// Latitude and longitude around a centre with a normal distribution, cut at three spreads.
    /// `spread` is in degrees of latitude, the longitude is scaled to the same distance.
    pub fn near(&mut self, lat: f64, lon: f64, spread: f64) -> (f64, f64) {
        let lon_spread = spread / lat.to_radians().cos();
        let north = self.gaussian().clamp(-3.0, 3.0) * spread;
        let east = self.gaussian().clamp(-3.0, 3.0) * lon_spread;
        (lat + north, lon + east)
    }
}

/// A coordinate with a fixed number of decimals, as in the coordinate columns of data.mos.ru.
pub fn fixed(value: f64, decimals: u32) -> String {
    format!("{value:.*}", decimals as usize)
}

/// The geoData value for coordinate columns: longitude first, trailing zeros dropped.
pub fn geo(lat: &str, lon: &str) -> String {
    let plain = |number: &str| {
        if number.contains('.') {
            number
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        } else {
            number.to_owned()
        }
    };
    format!(
        "{{coordinates=[{}, {}], type=Point}}",
        plain(lon),
        plain(lat)
    )
}

/// A whole number with spaces between thousands, as in houses.csv.
pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut result = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            result.push(' ');
        }
        result.push(digit);
    }
    result
}

/// Hundredths as a number with two decimals and spaces between thousands: `2 655.30`.
pub fn grouped_hundredths(hundredths: u64) -> String {
    format!("{}.{:02}", grouped(hundredths / 100), hundredths % 100)
}
