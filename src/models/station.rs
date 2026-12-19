//! Stations (train stations and bus stops).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StationKind {
    Train,
    Bus,
}

impl StationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Bus => "bus",
        }
    }
}

/// A station ready to be upserted, identified by its source and its id in that source.
#[derive(Debug, Clone, PartialEq)]
pub struct NewStation {
    pub source_ref: String,
    pub name: String,
    pub uic_code: Option<String>,
    pub country: Option<String>,
    pub kind: StationKind,
    pub latitude: f64,
    pub longitude: f64,
    pub time_zone: Option<String>,
    pub is_main: bool,
    pub is_suggestable: bool,
}

/// A station as shown in search results and forms.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StationSummary {
    pub id: i64,
    pub name: String,
    pub country: Option<String>,
    pub kind: String,
    pub time_zone: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub source: String,
}

/// A stop created by hand (bus stops missing from the Trainline data).
#[derive(Debug, Clone, Deserialize)]
pub struct ManualStationInput {
    pub name: String,
    pub kind: StationKind,
    pub latitude: f64,
    pub longitude: f64,
}
