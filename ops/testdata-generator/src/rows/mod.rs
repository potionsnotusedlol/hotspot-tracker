//! The data rows of each dataset.

pub mod houses;
mod mcd;
mod metro;
mod stops;
mod wifi;

use crate::dataset::Dataset;
use crate::values::Values;

/// Produces the data rows of one dataset.
pub trait RowSource {
    /// A new row with one value per column of the first header row. `index` counts the data rows
    /// from 0.
    fn next(&mut self, index: u64, values: &mut Values) -> Vec<String>;
}

/// The source of a dataset; `moscow_share` matters for houses only.
pub fn source(dataset: Dataset, moscow_share: f64) -> Box<dyn RowSource> {
    match dataset {
        Dataset::Wifi => Box::new(wifi::WifiRows),
        Dataset::Stops => Box::new(stops::StopRows),
        Dataset::Metro => Box::new(metro::MetroRows),
        Dataset::Mcd => Box::new(mcd::McdRows),
        Dataset::Houses => Box::new(houses::HouseRows::new(moscow_share)),
    }
}
