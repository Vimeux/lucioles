//! Trains and coaches found by number (Transitous).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::models::station::StationSummary;

#[derive(Debug, Clone, Deserialize)]
pub struct TrainQuery {
    pub station_id: i64,
    pub date: NaiveDate,
    pub number: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrainSearch {
    /// Day whose timetable was used. Differs from the requested date when `approximate`.
    pub timetable_date: NaiveDate,
    /// True when the requested date is too old: current timetable, same weekday.
    pub approximate: bool,
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    /// Sent back when saving the trip, to draw its real track.
    pub track_ref: String,
    pub name: String,
    pub number: String,
    pub operator: Option<String>,
    pub train_type: Option<String>,
    /// Local time at the departure station.
    pub departure_time: String,
    /// Stops after the departure station.
    pub stops: Vec<RunStop>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunStop {
    pub name: String,
    /// Local time at this stop.
    pub arrival_time: Option<String>,
    /// Closest known station; None when there is none around.
    pub station: Option<StationSummary>,
}
