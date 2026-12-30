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

impl Dataset {
    const ALL: [Self; 5] = [
        Self::AccessPoints,
        Self::GroundStops,
        Self::MetroExits,
        Self::McdExits,
        Self::Houses,
    ];

    /// The name in the REST contract and in the journal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AccessPoints => "ACCESS_POINTS",
            Self::GroundStops => "GROUND_STOPS",
            Self::MetroExits => "METRO_EXITS",
            Self::McdExits => "MCD_EXITS",
            Self::Houses => "HOUSES",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.as_str() == name)
    }
}
