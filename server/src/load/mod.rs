//! The load model (FR-LOAD): its parameters and the calculation itself. Reading the stored results
//! and changing the parameters are the operations of [`crate::services::load`].

mod calculator;
mod rules;

pub use calculator::{Calculation, House, Input, InputError, Location, Profile, Stop, calculate};
pub use rules::violations;

use crate::domain::TransportType;
use crate::services::load::{DayShares, ModelParamValues};

/// Starting values of the model (FR-LOAD-04), in force until an ADMIN changes the parameters.
///
/// Shares are by hour, from 0 to 23, Moscow time. The resident share is a fifth of the one in the
/// example of `model-params` in the REST contract: that one gave hundreds of people per access
/// point on Moscow data.
pub fn defaults() -> ModelParamValues {
    let shares = |weekday: [f64; 24], weekend: [f64; 24]| DayShares {
        weekday: weekday.to_vec(),
        weekend: weekend.to_vec(),
    };
    ModelParamValues {
        house_radius: 300,
        stop_radius: 300,
        min_distance: 10,
        resident_share: shares(
            [
                0.004, 0.002, 0.002, 0.002, 0.002, 0.004, 0.006, 0.01, 0.008, 0.006, 0.006, 0.006,
                0.008, 0.008, 0.006, 0.008, 0.01, 0.012, 0.016, 0.02, 0.02, 0.018, 0.012, 0.006,
            ],
            [
                0.006, 0.004, 0.002, 0.002, 0.002, 0.002, 0.004, 0.004, 0.006, 0.01, 0.012, 0.014,
                0.014, 0.014, 0.014, 0.014, 0.014, 0.016, 0.018, 0.02, 0.02, 0.018, 0.014, 0.01,
            ],
        ),
        transit_share: shares(
            [
                0.001, 0.001, 0.0, 0.0, 0.0, 0.001, 0.003, 0.008, 0.012, 0.008, 0.005, 0.004,
                0.005, 0.005, 0.005, 0.006, 0.007, 0.01, 0.01, 0.006, 0.004, 0.003, 0.002, 0.001,
            ],
            [
                0.001, 0.001, 0.0, 0.0, 0.0, 0.0, 0.001, 0.002, 0.003, 0.005, 0.006, 0.007, 0.007,
                0.007, 0.007, 0.007, 0.007, 0.007, 0.006, 0.005, 0.004, 0.003, 0.002, 0.001,
            ],
        ),
        // Passengers a day: per route of a stop for buses and trams, per exit for metro, MCD and MCC.
        daily_flow: [
            (TransportType::Bus, 300),
            (TransportType::Tram, 400),
            (TransportType::ElectricBus, 300),
            (TransportType::Metro, 5000),
            (TransportType::Mcd, 2000),
            (TransportType::Mcc, 2000),
        ]
        .into(),
        low_quantile: 0.33,
        medium_quantile: 0.66,
    }
}
