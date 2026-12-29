//! Spreads the residents of houses and the passengers of stops between the locations nearby and
//! gives the result in people per physical access point by hour (FR-LOAD-01 to FR-LOAD-03).
//!
//! The calculation is a pure function of its input, so a scenario with other parameters
//! (FR-LOAD-05) is the same call whose result is not stored.

use std::collections::BTreeMap;

use crate::domain::{AccessPointStatus, LoadLevel, TransportType};
use crate::load::violations;
use crate::services::load::{DayShares, HourLoad, LoadThresholds, ModelParamValues};

const HOURS: usize = 24;
const MEDIAN: f64 = 0.5;

/// A location with one or more physical access points.
#[derive(Clone, Copy, Debug)]
pub struct Location {
    pub id: i64,
    /// Number of devices, at least 1.
    pub access_point_count: i32,
    pub status: AccessPointStatus,
}

/// A residential house. Distances are straight-line meters to locations, keyed by their id; a
/// location that is not a key is farther than the radius.
#[derive(Clone, Debug)]
pub struct House {
    /// Residents, absent if the data has none.
    pub population: Option<i32>,
    pub distances: BTreeMap<i64, f64>,
}

/// A public transport stop or station.
#[derive(Clone, Debug)]
pub struct Stop {
    pub kind: TransportType,
    /// Routes of a bus, tram or electric bus stop, exits of a metro, MCD or MCC station.
    pub units: i32,
    pub distances: BTreeMap<i64, f64>,
}

/// Everything one calculation reads (FR-LOAD-02).
#[derive(Clone, Debug)]
pub struct Input {
    /// Every location a distance refers to, each id once.
    pub locations: Vec<Location>,
    /// All houses, also those without a known population.
    pub houses: Vec<House>,
    pub stops: Vec<Stop>,
    pub params: ModelParamValues,
    /// Version of the parameters, returned with the result.
    pub version: String,
}

/// 24 hours of each day type in ascending order.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub weekday: Vec<HourLoad>,
    pub weekend: Vec<HourLoad>,
}

/// Result of one calculation. When it was made is known to the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct Calculation {
    /// Load by the id of the location; inactive locations are absent.
    pub profiles: BTreeMap<i64, Profile>,
    /// Boundaries of the levels, the same for every location.
    pub thresholds: LoadThresholds,
    pub model_version: String,
    /// Houses with no location within the house radius.
    pub skipped_houses: usize,
    /// Stops with no location within the stop radius.
    pub skipped_stops: usize,
    /// Houses without a population, for which the median of the known ones was taken.
    pub estimated_houses: usize,
}

/// The input contradicts itself or a parameter is out of bounds.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InputError(pub String);

struct Place {
    location: Location,
    weekday: [f64; HOURS],
    weekend: [f64; HOURS],
}

/// Calculates the loads of all locations.
///
/// A house or a stop is shared by the locations within its radius, the radius included, in inverse
/// proportion to the distance, which counts as not less than the minimum distance. The shares of
/// one source add up to one. Inactive locations get nothing. A location with several devices
/// attracts no more people than a location with one, its devices only share them.
///
/// Loads are rounded to one decimal place. The thresholds are the quantiles of the rounded loads
/// of both day types of all active locations, with linear interpolation, rounded to two decimal
/// places. Locations of unknown status get loads and levels but do not move the thresholds.
/// Without any active location both thresholds are zero.
pub fn calculate(input: &Input) -> Result<Calculation, InputError> {
    let params = &input.params;
    let wrong = violations(params);
    if !wrong.is_empty() {
        return Err(InputError(format!("Unusable model parameters: {wrong:?}")));
    }
    let mut places = places(&input.locations)?;
    let median = median_population(&input.houses)?;
    let (mut skipped_houses, mut estimated_houses, mut skipped_stops) = (0, 0, 0);
    for house in &input.houses {
        if house.population.is_none() {
            estimated_houses += 1;
        }
        let people = house.population.map_or(median, f64::from);
        let near = shares(&house.distances, params.house_radius, params, &places)?;
        if near.is_empty() {
            skipped_houses += 1;
        }
        spread(&mut places, people, &params.resident_share, &near);
    }
    for stop in &input.stops {
        if stop.units < 0 {
            return Err(InputError(format!(
                "A stop cannot have {} routes or exits",
                stop.units
            )));
        }
        // The rules require a flow for every kind.
        let flow = f64::from(params.daily_flow[&stop.kind]) * f64::from(stop.units);
        let near = shares(&stop.distances, params.stop_radius, params, &places)?;
        if near.is_empty() {
            skipped_stops += 1;
        }
        spread(&mut places, flow, &params.transit_share, &near);
    }
    for place in places.values_mut() {
        let devices = f64::from(place.location.access_point_count);
        for load in place.weekday.iter_mut().chain(&mut place.weekend) {
            *load = round(*load / devices, 1);
        }
    }
    let thresholds = thresholds(&places, params);
    let profiles = places
        .iter()
        .filter(|(_, place)| place.location.status != AccessPointStatus::Inactive)
        .map(|(id, place)| {
            let profile = Profile {
                weekday: hours(&place.weekday, thresholds),
                weekend: hours(&place.weekend, thresholds),
            };
            (*id, profile)
        })
        .collect();
    Ok(Calculation {
        profiles,
        thresholds,
        model_version: input.version.clone(),
        skipped_houses,
        skipped_stops,
        estimated_houses,
    })
}

fn places(locations: &[Location]) -> Result<BTreeMap<i64, Place>, InputError> {
    let mut places = BTreeMap::new();
    for location in locations {
        if location.access_point_count < 1 {
            return Err(InputError(format!(
                "Location {} has no access points",
                location.id
            )));
        }
        let place = Place {
            location: *location,
            weekday: [0.0; HOURS],
            weekend: [0.0; HOURS],
        };
        if places.insert(location.id, place).is_some() {
            return Err(InputError(format!(
                "Location {} is listed twice",
                location.id
            )));
        }
    }
    Ok(places)
}

/// Zero if no house has a known population: there is nothing to take the median of.
fn median_population(houses: &[House]) -> Result<f64, InputError> {
    let mut known: Vec<f64> = houses
        .iter()
        .filter_map(|house| house.population.map(f64::from))
        .collect();
    known.sort_by(f64::total_cmp);
    match known.first() {
        Some(&smallest) if smallest < 0.0 => Err(InputError(
            "A house cannot have a negative population".into(),
        )),
        Some(_) => Ok(quantile(&known, MEDIAN)),
        None => Ok(0.0),
    }
}

/// The share of one source that each location within the radius gets.
fn shares(
    distances: &BTreeMap<i64, f64>,
    radius: i32,
    params: &ModelParamValues,
    places: &BTreeMap<i64, Place>,
) -> Result<Vec<(i64, f64)>, InputError> {
    let mut near = Vec::new();
    for (&id, &distance) in distances {
        let place = places
            .get(&id)
            .ok_or_else(|| InputError(format!("Location {id} is not listed")))?;
        if distance.is_nan() || distance < 0.0 {
            return Err(InputError(format!("A distance cannot be {distance}")));
        }
        if place.location.status != AccessPointStatus::Inactive && distance <= f64::from(radius) {
            near.push((id, 1.0 / distance.max(f64::from(params.min_distance))));
        }
    }
    let total: f64 = near.iter().map(|(_, pull)| pull).sum();
    for (_, pull) in &mut near {
        *pull /= total;
    }
    Ok(near)
}

fn spread(
    places: &mut BTreeMap<i64, Place>,
    people: f64,
    by_hour: &DayShares,
    near: &[(i64, f64)],
) {
    for (id, weight) in near {
        if let Some(place) = places.get_mut(id) {
            for (load, share) in place.weekday.iter_mut().zip(&by_hour.weekday) {
                *load += people * share * weight;
            }
            for (load, share) in place.weekend.iter_mut().zip(&by_hour.weekend) {
                *load += people * share * weight;
            }
        }
    }
}

fn thresholds(places: &BTreeMap<i64, Place>, params: &ModelParamValues) -> LoadThresholds {
    let mut values: Vec<f64> = places
        .values()
        .filter(|place| place.location.status == AccessPointStatus::Active)
        .flat_map(|place| place.weekday.iter().chain(&place.weekend).copied())
        .collect();
    if values.is_empty() {
        return LoadThresholds {
            low_max: 0.0,
            medium_max: 0.0,
        };
    }
    values.sort_by(f64::total_cmp);
    LoadThresholds {
        low_max: round(quantile(&values, params.low_quantile), 2),
        medium_max: round(quantile(&values, params.medium_quantile), 2),
    }
}

/// Linear interpolation between the two nearest values, as `percentile_cont` of PostgreSQL does.
fn quantile(sorted: &[f64], share: f64) -> f64 {
    let position = share * (sorted.len() - 1) as f64;
    let below = position as usize;
    let above = (below + 1).min(sorted.len() - 1);
    sorted[below] + (position - below as f64) * (sorted[above] - sorted[below])
}

fn hours(loads: &[f64; HOURS], thresholds: LoadThresholds) -> Vec<HourLoad> {
    (0..)
        .zip(loads)
        .map(|(hour, &load)| HourLoad {
            hour,
            load,
            level: if load <= thresholds.low_max {
                LoadLevel::Low
            } else if load <= thresholds.medium_max {
                LoadLevel::Medium
            } else {
                LoadLevel::High
            },
        })
        .collect()
}

/// Rounds half up the shortest decimal that prints the value, not its binary expansion, so that
/// 2.675 becomes 2.68. The value is not negative.
fn round(value: f64, places: usize) -> f64 {
    let text = value.to_string();
    let Some((whole, fraction)) = text.split_once('.') else {
        return value;
    };
    if fraction.len() <= places {
        return value;
    }
    let kept = format!("{whole}{}", &fraction[..places]);
    let Ok(mut digits) = kept.parse::<u128>() else {
        return value;
    };
    if fraction.as_bytes()[places] >= b'5' {
        digits += 1;
    }
    format!("{digits}e-{places}").parse().unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::round;

    #[test]
    fn halves_of_the_printed_decimal_go_up() {
        for (value, places, expected) in [
            (2.675, 2, 2.68),
            (0.05, 1, 0.1),
            (9.95, 1, 10.0),
            (6.666666666666667, 1, 6.7),
            (15.0, 1, 15.0),
            (7.5, 2, 7.5),
            (0.0, 1, 0.0),
        ] {
            assert_eq!(round(value, places), expected, "{value}");
        }
    }
}
