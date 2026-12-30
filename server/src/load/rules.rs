//! Bounds of the parameters of the load model, those of `model-params` in the REST contract.

use std::collections::BTreeMap;

use crate::domain::TransportType;
use crate::services::load::{DayShares, ModelParamValues};

const HOURS: usize = 24;
const MIN_RADIUS: i32 = 10;
const MAX_RADIUS: i32 = 1000;
const MAX_DAILY_FLOW: i32 = 100_000;

/// What is wrong, by the name of the field in the contract; empty if the values can be used.
pub fn violations(values: &ModelParamValues) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    between(
        &mut found,
        "houseRadius",
        values.house_radius,
        MIN_RADIUS,
        MAX_RADIUS,
    );
    between(
        &mut found,
        "stopRadius",
        values.stop_radius,
        MIN_RADIUS,
        MAX_RADIUS,
    );
    let smaller = values.house_radius.min(values.stop_radius);
    between(&mut found, "minDistance", values.min_distance, 1, smaller);
    shares(&mut found, "residentShare", &values.resident_share);
    shares(&mut found, "transitShare", &values.transit_share);
    for kind in TransportType::ALL {
        let field = format!("dailyFlow.{}", kind.name());
        match values.daily_flow.get(&kind) {
            Some(flow) => between(&mut found, &field, *flow, 0, MAX_DAILY_FLOW),
            None => {
                found.insert(field, "is required".to_owned());
            }
        }
    }
    let (low, medium) = (values.low_quantile, values.medium_quantile);
    // Written as negations so that NaN is refused too.
    if !(low > 0.0 && low < 1.0) {
        found.insert("lowQuantile".into(), "must be above 0 and below 1".into());
    }
    if !(medium > low && medium < 1.0) {
        found.insert(
            "mediumQuantile".into(),
            "must be above lowQuantile and below 1".into(),
        );
    }
    found
}

fn between(found: &mut BTreeMap<String, String>, field: &str, value: i32, min: i32, max: i32) {
    if value < min || value > max {
        found.insert(field.to_owned(), format!("must be between {min} and {max}"));
    }
}

fn shares(found: &mut BTreeMap<String, String>, field: &str, shares: &DayShares) {
    for (day, values) in [("weekday", &shares.weekday), ("weekend", &shares.weekend)] {
        let usable =
            values.len() == HOURS && values.iter().all(|share| (0.0..=1.0).contains(share));
        if !usable {
            found.insert(
                format!("{field}.{day}"),
                "must be 24 numbers from 0 to 1".into(),
            );
        }
    }
}
