//! Trips read from ticket mails, waiting to be accepted.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::station::ManualStationInput;

/// File given to `lucioles import-proposals`.
#[derive(Debug, Clone, Deserialize)]
pub struct ProposalFile {
    /// Stops missing from the Trainline data, created once.
    #[serde(default)]
    pub stations: Vec<ManualStationInput>,
    pub trips: Vec<ProposedTrip>,
}

/// A station of the file: its Trainline id, or the name of a stop of `stations`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum StationRef {
    Trainline(i64),
    Manual(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProposedTrip {
    pub source: String,
    pub message_id: String,
    /// Rank of the trip in the mail.
    #[serde(default)]
    pub position: i32,
    pub from: StationRef,
    pub to: StationRef,
    pub departure_date: NaiveDate,
    pub departure_time: Option<NaiveTime>,
    pub arrival_date: Option<NaiveDate>,
    pub arrival_time: Option<NaiveTime>,
    pub mode: String,
    pub train_type: Option<String>,
    pub operator: Option<String>,
    pub number: Option<String>,
    pub price_cents: Option<i32>,
    pub note: Option<String>,
    pub journey: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct QueueSummary {
    pub queued: u32,
    /// Already accepted or ignored: left alone.
    pub already_handled: u32,
    /// Not travelled yet: the app only holds past trips.
    pub upcoming: u32,
    pub new_stations: u32,
}

/// A proposal as shown on screen.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Import {
    pub id: i64,
    pub source: String,
    pub status: String,
    /// Fields of the trip form (`TripInput`).
    pub proposal: Value,
    pub from_name: String,
    pub from_country: Option<String>,
    pub to_name: String,
    pub to_country: Option<String>,
    pub journey_title: Option<String>,
    /// Journey that already has this title.
    pub journey_id: Option<i64>,
    pub warning: Option<String>,
    /// A trip already in the journal looks like this one.
    pub duplicate_trip_id: Option<i64>,
}
