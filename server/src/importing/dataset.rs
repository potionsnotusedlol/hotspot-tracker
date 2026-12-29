//! The data sets that can be imported.

use serde::{Deserialize, Serialize};

/// The `ImportDataset` schema of the REST contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Dataset {
    AccessPoints,
    GroundStops,
    MetroExits,
    McdExits,
    Houses,
}
