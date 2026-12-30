//! Values shared by the services and the web pages.

use serde::{Deserialize, Serialize};

/// Status of an access point in the source data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AccessPointStatus {
    Active,
    Inactive,
    Unknown,
}

/// Relative level of the estimated load, on one scale for all access points (FR-LOAD-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoadLevel {
    Low,
    Medium,
    High,
}

impl LoadLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Низкая",
            Self::Medium => "Средняя",
            Self::High => "Высокая",
        }
    }

    /// The suffix of the CSS class of the badge.
    pub fn css_class(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// Kind of public transport, the values of the `TransportType` schema of the REST contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransportType {
    Bus,
    Tram,
    ElectricBus,
    Mcc,
    Mcd,
    Metro,
}

impl TransportType {
    pub const ALL: [Self; 6] = [
        Self::Bus,
        Self::Tram,
        Self::ElectricBus,
        Self::Mcc,
        Self::Mcd,
        Self::Metro,
    ];

    /// The name used in addresses and forms.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bus => "BUS",
            Self::Tram => "TRAM",
            Self::ElectricBus => "ELECTRIC_BUS",
            Self::Mcc => "MCC",
            Self::Mcd => "MCD",
            Self::Metro => "METRO",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bus => "Автобус",
            Self::Tram => "Трамвай",
            Self::ElectricBus => "Электробус",
            Self::Mcc => "МЦК",
            Self::Mcd => "МЦД",
            Self::Metro => "Метро",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}
