//! Contract of the load model (FR-LOAD-01 to FR-LOAD-04).

use std::collections::BTreeMap;

use hotspot_server::domain::{AccessPointStatus, LoadLevel, TransportType};
use hotspot_server::load::{
    Calculation, House, Input, Location, Stop, calculate, defaults, violations,
};
use hotspot_server::services::load::{DayShares, HourLoad, LoadThresholds, ModelParamValues};

use AccessPointStatus::{Active, Inactive, Unknown};

fn flows(flow: impl Fn(TransportType) -> i32) -> BTreeMap<TransportType, i32> {
    TransportType::ALL
        .into_iter()
        .map(|kind| (kind, flow(kind)))
        .collect()
}

fn days(weekday: f64, weekend: f64) -> DayShares {
    DayShares {
        weekday: vec![weekday; 24],
        weekend: vec![weekend; 24],
    }
}

/// Every hour takes a tenth; the flows are those of the default configuration.
fn params() -> ModelParamValues {
    ModelParamValues {
        resident_share: days(0.1, 0.1),
        transit_share: days(0.1, 0.1),
        ..defaults()
    }
}

/// The share of hour `n` is `n` hundredths.
fn growing() -> DayShares {
    let day: Vec<f64> = (0..24).map(|hour| f64::from(hour) / 100.0).collect();
    DayShares {
        weekday: day.clone(),
        weekend: day,
    }
}

fn location(id: i64, access_point_count: i32, status: AccessPointStatus) -> Location {
    Location {
        id,
        access_point_count,
        status,
    }
}

fn active(id: i64) -> Location {
    location(id, 1, Active)
}

fn house(population: Option<i32>, distances: &[(i64, f64)]) -> House {
    House {
        population,
        distances: distances.iter().copied().collect(),
    }
}

fn stop(kind: TransportType, units: i32, distances: &[(i64, f64)]) -> Stop {
    Stop {
        kind,
        units,
        distances: distances.iter().copied().collect(),
    }
}

fn input(locations: &[Location], houses: &[House], stops: &[Stop]) -> Input {
    Input {
        locations: locations.to_vec(),
        houses: houses.to_vec(),
        stops: stops.to_vec(),
        params: params(),
        version: "7".into(),
    }
}

fn run(locations: &[Location], houses: &[House], stops: &[Stop]) -> Calculation {
    calculate(&input(locations, houses, stops)).unwrap()
}

/// The load of the first weekday hour.
fn load(result: &Calculation, id: i64) -> f64 {
    result.profiles[&id].weekday[0].load
}

#[test]
fn a_house_is_shared_in_inverse_proportion_to_the_distance() {
    let near = house(Some(100), &[(1, 100.0), (2, 200.0)]);
    let result = run(&[active(1), active(2)], std::slice::from_ref(&near), &[]);
    assert_eq!((load(&result, 1), load(&result, 2)), (6.7, 3.3));
    assert_eq!(result.model_version, "7");
    assert_eq!(result.skipped_houses, 0);

    // The devices of a location share its people.
    let result = run(&[location(1, 2, Active), active(2)], &[near], &[]);
    assert_eq!((load(&result, 1), load(&result, 2)), (3.3, 3.3));

    // A distance below the minimum counts as the minimum.
    let close = house(Some(100), &[(1, 0.0), (2, 10.0)]);
    let result = run(&[active(1), active(2)], &[close], &[]);
    assert_eq!((load(&result, 1), load(&result, 2)), (5.0, 5.0));
}

#[test]
fn the_radius_is_included_and_sources_without_a_location_are_counted() {
    let houses = [
        house(Some(100), &[(1, 300.0)]),
        house(Some(100), &[(2, 300.1)]),
    ];
    let result = run(&[active(1), active(2)], &houses, &[]);
    assert_eq!((load(&result, 1), load(&result, 2)), (10.0, 0.0));
    assert_eq!(result.skipped_houses, 1);

    let result = run(
        &[active(1)],
        &[house(Some(100), &[])],
        &[stop(TransportType::Metro, 4, &[(1, 900.0)])],
    );
    assert_eq!(load(&result, 1), 0.0);
    assert_eq!((result.skipped_houses, result.skipped_stops), (1, 1));
}

#[test]
fn a_stop_brings_its_daily_flow_for_every_route_or_exit() {
    let stops = [
        stop(TransportType::Metro, 4, &[(1, 50.0)]),
        stop(TransportType::Bus, 3, &[(2, 50.0)]),
    ];
    let result = run(&[active(1), active(2)], &[], &stops);
    assert_eq!((load(&result, 1), load(&result, 2)), (2000.0, 90.0));
}

#[test]
fn a_house_without_a_population_gets_the_median_of_the_known_ones() {
    let places = [active(1), active(2)];
    let known = |population| house(Some(population), &[(1, 20.0)]);
    let unknown = house(None, &[(2, 20.0)]);
    let odd = [known(100), known(200), known(600), unknown.clone()];
    let result = run(&places, &odd, &[]);
    assert_eq!(load(&result, 2), 20.0);
    assert_eq!(result.estimated_houses, 1);

    let even = [known(100), known(200), unknown];
    assert_eq!(load(&run(&places, &even, &[]), 2), 15.0);

    let result = run(&[active(1)], &[house(None, &[(1, 20.0)])], &[]);
    assert_eq!(load(&result, 1), 0.0);
    assert_eq!(result.estimated_houses, 1);
}

#[test]
fn inactive_locations_take_nobody() {
    let result = run(
        &[location(1, 1, Inactive), active(2)],
        &[house(Some(100), &[(1, 50.0), (2, 200.0)])],
        &[],
    );
    assert_eq!(load(&result, 2), 10.0);
    assert_eq!(result.profiles.keys().collect::<Vec<_>>(), [&2]);
}

#[test]
fn unknown_locations_have_loads_but_do_not_move_the_thresholds() {
    let near = house(Some(100), &[(1, 20.0)]);
    let without = run(&[active(1)], std::slice::from_ref(&near), &[]);
    let with = run(
        &[active(1), location(2, 1, Unknown)],
        &[near, house(Some(100_000), &[(2, 20.0)])],
        &[],
    );
    assert_eq!(with.thresholds, without.thresholds);
    let first = HourLoad {
        hour: 0,
        load: 10_000.0,
        level: LoadLevel::High,
    };
    assert_eq!(with.profiles[&2].weekday[0], first);

    let none = run(
        &[location(1, 1, Unknown)],
        &[house(Some(100), &[(1, 20.0)])],
        &[],
    );
    let zero = LoadThresholds {
        low_max: 0.0,
        medium_max: 0.0,
    };
    assert_eq!(none.thresholds, zero);
    assert_eq!(none.profiles[&1].weekday[0].level, LoadLevel::High);

    let empty = run(&[], &[], &[]);
    assert!(empty.profiles.is_empty());
    assert_eq!(empty.thresholds, zero);
}

#[test]
fn the_shares_of_a_source_add_up_to_one() {
    let places: Vec<Location> = (1..=7).map(active).collect();
    let distances: Vec<(i64, f64)> = (1..=7).map(|id| (id, 37.0 * id as f64)).collect();
    let result = run(&places, &[house(Some(1_000_000), &distances)], &[]);
    let total: f64 = (1..=7).map(|id| load(&result, id)).sum();
    assert!((total - 100_000.0).abs() <= 0.5, "{total}");
}

#[test]
fn thresholds_are_quantiles_of_all_hours_of_both_day_types() {
    let mut input = input(&[active(1)], &[house(Some(100), &[(1, 20.0)])], &[]);
    input.params.resident_share = growing();
    let result = calculate(&input).unwrap();
    assert_eq!(
        result.thresholds,
        LoadThresholds {
            low_max: 7.51,
            medium_max: 15.02,
        }
    );
    let weekday = &result.profiles[&1].weekday;
    let hours: Vec<u32> = weekday.iter().map(|hour| hour.hour).collect();
    assert_eq!(hours, (0..24).collect::<Vec<_>>());
    let levels = [7, 8, 15, 16].map(|hour| weekday[hour].level);
    use LoadLevel::{High, Low, Medium};
    assert_eq!(levels, [Low, Medium, Medium, High]);
}

#[test]
fn weekdays_and_weekends_have_their_own_shares() {
    let mut input = input(&[active(1)], &[house(Some(100), &[(1, 20.0)])], &[]);
    input.params.resident_share = days(0.1, 0.2);
    let profile = &calculate(&input).unwrap().profiles[&1];
    assert_eq!(
        (profile.weekday[12].load, profile.weekend[12].load),
        (10.0, 20.0)
    );
}

#[test]
fn a_contradicting_input_is_refused_with_the_reason() {
    let refused = |input: Input, reason: &str| {
        let error = calculate(&input).unwrap_err();
        assert!(error.0.contains(reason), "{error}");
    };
    let with = |locations: &[Location], houses: &[House]| input(locations, houses, &[]);
    let near = |distance| house(Some(10), &[(1, distance)]);
    refused(with(&[active(1), active(1)], &[]), "listed twice");
    refused(with(&[location(1, 0, Active)], &[]), "no access points");
    refused(
        with(&[active(1)], &[house(Some(10), &[(2, 20.0)])]),
        "not listed",
    );
    refused(with(&[active(1)], &[near(-1.0)]), "distance");
    refused(with(&[active(1)], &[near(f64::NAN)]), "distance");
    refused(
        with(&[active(1)], &[house(Some(-10), &[(1, 20.0)])]),
        "population",
    );
    refused(
        input(
            &[active(1)],
            &[],
            &[stop(TransportType::Bus, -1, &[(1, 20.0)])],
        ),
        "routes or exits",
    );
    let mut narrow = input(&[], &[], &[]);
    narrow.params.house_radius = 5;
    refused(narrow, "houseRadius");
}

#[test]
fn the_default_parameters_are_usable_and_as_documented() {
    let values = defaults();
    assert!(violations(&values).is_empty());
    assert_eq!(
        (values.house_radius, values.stop_radius, values.min_distance),
        (300, 300, 10)
    );
    assert_eq!(values.resident_share.weekday[19], 0.02);
    assert_eq!(values.transit_share.weekend[9], 0.005);
    assert_eq!(values.daily_flow.len(), TransportType::ALL.len());
    assert_eq!(values.daily_flow[&TransportType::ElectricBus], 300);
    assert_eq!(values.daily_flow[&TransportType::Metro], 5000);
    assert_eq!((values.low_quantile, values.medium_quantile), (0.33, 0.66));
}

/// Values with everything else usable.
fn valid() -> ModelParamValues {
    ModelParamValues {
        resident_share: days(0.5, 0.5),
        transit_share: days(0.5, 0.5),
        daily_flow: flows(|_| 1),
        ..defaults()
    }
}

fn fields(values: &ModelParamValues) -> Vec<String> {
    violations(values).into_keys().collect()
}

#[test]
fn the_bounds_themselves_are_allowed() {
    for (radius, distance, flow, low, medium) in
        [(10, 1, 0, 0.01, 0.02), (1000, 1000, 100_000, 0.98, 0.99)]
    {
        let values = ModelParamValues {
            house_radius: radius,
            stop_radius: radius,
            min_distance: distance,
            daily_flow: flows(|_| flow),
            low_quantile: low,
            medium_quantile: medium,
            ..valid()
        };
        assert!(violations(&values).is_empty());
    }
}

#[test]
fn every_field_out_of_bounds_is_named() {
    let day = |length, share| vec![share; length];
    let values = ModelParamValues {
        house_radius: 9,
        stop_radius: 1001,
        min_distance: 10,
        resident_share: DayShares {
            weekday: day(23, 0.5),
            weekend: day(24, 1.5),
        },
        transit_share: DayShares {
            weekday: Vec::new(),
            weekend: day(24, f64::NAN),
        },
        daily_flow: BTreeMap::new(),
        low_quantile: 0.0,
        medium_quantile: 1.0,
    };
    assert_eq!(
        fields(&values),
        [
            "dailyFlow.BUS",
            "dailyFlow.ELECTRIC_BUS",
            "dailyFlow.MCC",
            "dailyFlow.MCD",
            "dailyFlow.METRO",
            "dailyFlow.TRAM",
            "houseRadius",
            "lowQuantile",
            "mediumQuantile",
            "minDistance",
            "residentShare.weekday",
            "residentShare.weekend",
            "stopRadius",
            "transitShare.weekday",
            "transitShare.weekend",
        ]
    );
}

#[test]
fn the_minimum_distance_is_not_above_the_smaller_radius() {
    let values = ModelParamValues {
        stop_radius: 100,
        min_distance: 101,
        ..valid()
    };
    assert_eq!(
        violations(&values),
        BTreeMap::from([("minDistance".into(), "must be between 1 and 100".into())])
    );
}

#[test]
fn the_quantiles_go_up() {
    let quantiles = |low, medium| ModelParamValues {
        low_quantile: low,
        medium_quantile: medium,
        ..valid()
    };
    assert_eq!(fields(&quantiles(0.5, 0.5)), ["mediumQuantile"]);
    assert_eq!(
        fields(&quantiles(f64::NAN, f64::NAN)),
        ["lowQuantile", "mediumQuantile"]
    );
}
