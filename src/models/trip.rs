//! Trips (one leg between two stations) and journeys (groups of trips).

use crate::models::family::{family, Family};
use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};

/// A trip as sent by the form. Times are local times of the station concerned.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TripInput {
    pub journey_id: Option<i64>,
    pub from_station_id: i64,
    pub to_station_id: i64,
    pub departure_date: NaiveDate,
    /// None when only the date is known.
    pub departure_time: Option<NaiveTime>,
    /// Defaults to the departure date, or the next day when the arrival time is earlier
    /// than the departure (night trains).
    pub arrival_date: Option<NaiveDate>,
    pub arrival_time: Option<NaiveTime>,
    pub mode: String,
    pub train_type: Option<String>,
    pub operator: Option<String>,
    pub number: Option<String>,
    pub price_cents: Option<i32>,
    pub note: Option<String>,
    /// Run found by number (`Run::track_ref`): the trip gets its real track.
    #[serde(default)]
    pub track_ref: Option<String>,
    /// Distance typed by the user, when they know better.
    #[serde(default)]
    pub distance_manual_km: Option<f64>,
}

/// A trip as shown by the app, with local dates and times of each station.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Trip {
    pub id: i64,
    pub journey_id: Option<i64>,
    pub journey_title: Option<String>,
    pub from_station_id: i64,
    pub from_name: String,
    pub from_country: Option<String>,
    pub to_station_id: i64,
    pub to_name: String,
    pub to_country: Option<String>,
    pub departure_date: String,
    pub departure_time: Option<String>,
    pub arrival_date: Option<String>,
    pub arrival_time: Option<String>,
    pub duration_minutes: Option<i64>,
    pub mode: String,
    pub train_type: Option<String>,
    pub operator: Option<String>,
    pub number: Option<String>,
    pub price_cents: Option<i32>,
    pub distance_km: Option<f64>,
    /// No track and no typed distance: straight line times a detour factor.
    pub distance_estimated: bool,
    pub distance_manual_km: Option<f64>,
    pub track_source: String,
    /// False: no search has been made yet for a real track.
    pub track_searched: bool,
    pub note: Option<String>,
    pub photo_count: i64,
    /// File name of the first photo.
    pub cover_photo: Option<String>,
    /// Colour family, worked out from the mode and the train type.
    #[sqlx(skip)]
    pub family: Option<Family>,
}

impl Trip {
    pub fn with_family(mut self) -> Self {
        self.family = Some(family(&self.mode, self.train_type.as_deref()));
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct JourneyInput {
    pub title: String,
    pub started_on: Option<NaiveDate>,
    pub note: Option<String>,
}

/// A journey with totals computed from its trips.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Journey {
    pub id: i64,
    pub title: String,
    pub started_on: Option<NaiveDate>,
    pub note: Option<String>,
    pub trip_count: i64,
    pub distance_km: f64,
    /// Trips whose distance is estimated.
    pub estimated_distances: i64,
    pub price_cents: Option<i64>,
    /// Date of the first trip (local time), or started_on.
    pub first_date: Option<String>,
}
