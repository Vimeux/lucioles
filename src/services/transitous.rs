//! Train and coach lookup by number, with Transitous (https://transitous.org, MOTIS 2 API).
//!
//! Usage policy: identifiable User-Agent with a contact, few calls. Calls are only made when the
//! user asks for a search, one at a time, and every answer is kept in `transitous_cache`.

use std::time::Duration;

use anyhow::{anyhow, Context};
use chrono::{DateTime, Datelike, Days, NaiveDate, SecondsFormat, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::Instant;

use crate::error::{AppError, AppResult};
use crate::models::train::{Run, RunStop, TrainQuery, TrainSearch};
use crate::services::stations;

pub const DEFAULT_URL: &str = "https://api.transitous.org/api";
/// Platforms of a large station can be a few hundred meters from its position.
const STATION_RADIUS_METERS: u32 = 500;
/// A bit more than a day: covers the day clocks go back. Extra departures are filtered out.
const DAY_WINDOW_SECONDS: u32 = 90_000;
/// Timetables never go back this far: no need to ask.
const OLDEST_TIMETABLE_DAYS: i64 = 31;
const MAX_RUNS: usize = 3;
/// Accepting many trips at once must not flood the service.
const CALL_INTERVAL: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1000 });
const UNAVAILABLE: &str =
    "Transitous ne répond pas. Réessaie plus tard ou remplis le trajet à la main.";

#[derive(Debug)]
pub struct Transitous {
    http: reqwest::Client,
    base_url: String,
    /// One search at a time: a double tap waits, then finds the answer in the cache.
    turn: Mutex<()>,
    last_call: Mutex<Option<Instant>>,
}

// --- What the API answers (only the fields used here) ---

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopTimes {
    stop_times: Vec<StopTime>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopTime {
    place: Place,
    mode: String,
    trip_id: String,
    #[serde(default)]
    trip_short_name: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    agency_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Itinerary {
    legs: Vec<Leg>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Leg {
    from: Place,
    to: Place,
    #[serde(default)]
    intermediate_stops: Vec<Place>,
    leg_geometry: Polyline,
}

#[derive(Debug, Deserialize)]
struct Polyline {
    points: String,
    precision: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Place {
    name: String,
    #[serde(default)]
    tz: Option<String>,
    lat: f64,
    lon: f64,
    #[serde(default)]
    scheduled_departure: Option<DateTime<Utc>>,
    #[serde(default)]
    scheduled_arrival: Option<DateTime<Utc>>,
}

// --- What is kept in the cache ---

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Departure {
    trip_id: String,
    mode: String,
    short_name: String,
    display_name: String,
    agency: String,
    at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RunDetails {
    stops: Vec<Place>,
    /// Encoded polyline, read by PostGIS when a trip is saved.
    points: String,
    precision: i32,
}

impl Transitous {
    pub fn new(user_agent: &str, base_url: &str) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(user_agent)
            .timeout(Duration::from_secs(20))
            .build()
            .context("cannot build the HTTP client")?;
        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
            turn: Mutex::new(()),
            last_call: Mutex::new(None),
        })
    }

    async fn call<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> AppResult<T> {
        self.ask(path, query)
            .await?
            .ok_or_else(|| AppError::Unavailable(UNAVAILABLE.to_owned()))
    }

    /// Waits for the previous search to end.
    pub async fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().await
    }

    /// None when Transitous answers that it cannot handle this very question.
    pub async fn ask<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> AppResult<Option<T>> {
        {
            let mut last_call = self.last_call.lock().await;
            if let Some(last) = *last_call {
                tokio::time::sleep_until(last + CALL_INTERVAL).await;
            }
            *last_call = Some(Instant::now());
        }
        tracing::info!(path, "calling Transitous");
        let answer = async {
            self.http
                .get(format!("{}{path}", self.base_url))
                .query(query)
                .send()
                .await?
                .error_for_status()?
                .json::<T>()
                .await
        };
        match answer.await {
            Ok(answer) => Ok(Some(answer)),
            Err(error) => {
                tracing::warn!(%error, path, "Transitous call failed");
                match error.status().map(|s| s.as_u16()) {
                    Some(400 | 404 | 422) => Ok(None),
                    _ => Err(AppError::Unavailable(UNAVAILABLE.to_owned())),
                }
            }
        }
    }

    /// Runs with this number leaving the station on this day (local time of the station).
    /// `today` is the current date there.
    pub async fn search(
        &self,
        pool: &PgPool,
        query: &TrainQuery,
        today: NaiveDate,
    ) -> AppResult<TrainSearch> {
        let wanted = number_token(&query.number)
            .ok_or_else(|| AppError::bad_request("Indique le numéro du train ou du car."))?;
        if !matches!(query.mode.as_str(), "train" | "bus") {
            return Err(AppError::bad_request("Mode inconnu."));
        }
        let _turn = self.turn.lock().await;

        let mut timetable_date = query.date;
        let mut found = Vec::new();
        if query.date >= today - chrono::Duration::days(OLDEST_TIMETABLE_DAYS) {
            found = self.matching(pool, query, query.date, &wanted).await?;
        }
        if found.is_empty() && query.date < today {
            timetable_date = same_weekday_from(today, query.date);
            found = self.matching(pool, query, timetable_date, &wanted).await?;
        }

        let mut runs = Vec::new();
        for departure in found.into_iter().take(MAX_RUNS) {
            runs.push(self.run(pool, query, departure, &wanted).await?);
        }
        Ok(TrainSearch {
            timetable_date,
            approximate: timetable_date != query.date,
            runs,
        })
    }

    async fn matching(
        &self,
        pool: &PgPool,
        query: &TrainQuery,
        date: NaiveDate,
        wanted: &str,
    ) -> AppResult<Vec<Departure>> {
        let mut found: Vec<Departure> = self
            .departures(pool, query.station_id, date, &query.mode)
            .await?
            .into_iter()
            .filter(|d| {
                matches_number(&d.short_name, wanted) || matches_number(&d.display_name, wanted)
            })
            .collect();
        // The same train can come from several countries' data: keep the most precise name.
        found.sort_by_key(|d| (d.at, number_token(&d.display_name).is_none()));
        found.dedup_by_key(|d| d.at);
        Ok(found)
    }

    async fn departures(
        &self,
        pool: &PgPool,
        station_id: i64,
        date: NaiveDate,
        mode: &str,
    ) -> AppResult<Vec<Departure>> {
        let key = format!("departures:{station_id}:{date}:{mode}");
        if let Some(cached) = read_cache(pool, &key, Some(1)).await? {
            return Ok(cached);
        }
        let station = stations::get(pool, station_id).await?;
        let (start, end): (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
            "SELECT $1::date::timestamp AT TIME ZONE z, ($1::date + 1)::timestamp AT TIME ZONE z
             FROM (SELECT coalesce($2, 'Europe/Paris') AS z) zone",
        )
        .bind(date)
        .bind(&station.time_zone)
        .fetch_one(pool)
        .await?;
        let modes = if mode == "bus" {
            "COACH"
        } else {
            "HIGHSPEED_RAIL,LONG_DISTANCE,NIGHT_RAIL,REGIONAL_FAST_RAIL,REGIONAL_RAIL"
        };
        let answer: StopTimes = self
            .call(
                "/v6/stoptimes",
                &[
                    (
                        "center",
                        format!("{},{}", station.latitude, station.longitude),
                    ),
                    ("radius", STATION_RADIUS_METERS.to_string()),
                    ("exactRadius", "true".into()),
                    ("time", start.to_rfc3339_opts(SecondsFormat::Secs, true)),
                    ("window", DAY_WINDOW_SECONDS.to_string()),
                    ("n", "1".into()),
                    ("mode", modes.into()),
                    ("realtimeMode", "OFF".into()),
                    ("withAlerts", "false".into()),
                ],
            )
            .await?;
        let departures: Vec<Departure> = answer
            .stop_times
            .into_iter()
            .filter_map(|s| {
                let at = s.place.scheduled_departure?;
                (start <= at && at < end).then(|| Departure {
                    trip_id: s.trip_id,
                    mode: s.mode,
                    short_name: s.trip_short_name.unwrap_or_default(),
                    display_name: s.display_name.unwrap_or_default(),
                    agency: s.agency_name.unwrap_or_default(),
                    at,
                })
            })
            .collect();
        write_cache(pool, &key, &departures).await?;
        Ok(departures)
    }

    async fn run(
        &self,
        pool: &PgPool,
        query: &TrainQuery,
        departure: Departure,
        wanted: &str,
    ) -> AppResult<Run> {
        let details = self.details(pool, &departure.trip_id).await?;
        let boarding = details
            .stops
            .iter()
            .position(|s| s.scheduled_departure == Some(departure.at))
            .unwrap_or(0);
        let stops = locate_stops(pool, &details.stops[boarding + 1..], &query.mode).await?;
        let departure_time: String = sqlx::query_scalar(
            "SELECT to_char($2 AT TIME ZONE coalesce(time_zone, 'Europe/Paris'), 'HH24:MI')
             FROM stations WHERE id = $1",
        )
        .bind(query.station_id)
        .bind(departure.at)
        .fetch_one(pool)
        .await?;
        let number = if departure.short_name.is_empty() {
            number_token(&departure.display_name).unwrap_or_else(|| wanted.to_owned())
        } else {
            departure.short_name.clone()
        };
        let name = if number_token(&departure.display_name).is_some() {
            departure.display_name.clone()
        } else {
            format!("{} {number}", departure.display_name)
                .trim()
                .to_owned()
        };
        Ok(Run {
            train_type: train_type(&departure.mode, &departure.display_name, &departure.agency)
                .map(str::to_owned),
            track_ref: departure.trip_id,
            name,
            number,
            operator: operator(&departure.agency),
            departure_time,
            stops,
        })
    }

    async fn details(&self, pool: &PgPool, trip_id: &str) -> AppResult<RunDetails> {
        let key = run_key(trip_id);
        if let Some(cached) = read_cache(pool, &key, None).await? {
            return Ok(cached);
        }
        let answer: Itinerary = self
            .call("/v6/trip", &[("tripId", trip_id.to_owned())])
            .await?;
        let leg = answer
            .legs
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("Transitous run without a leg: {trip_id}"))?;
        let mut stops = vec![leg.from];
        stops.extend(leg.intermediate_stops);
        stops.push(leg.to);
        let details = RunDetails {
            stops,
            points: leg.leg_geometry.points,
            precision: leg.leg_geometry.precision,
        };
        write_cache(pool, &key, &details).await?;
        Ok(details)
    }
}

/// Cache key of a run, also read by the trip service to cut the track.
pub fn run_key(trip_id: &str) -> String {
    format!("run:{trip_id}")
}

pub async fn read_cache<T: DeserializeOwned>(
    pool: &PgPool,
    key: &str,
    max_age_days: Option<i32>,
) -> AppResult<Option<T>> {
    let payload: Option<String> = sqlx::query_scalar(
        "SELECT payload::text FROM transitous_cache
         WHERE key = $1 AND ($2::int IS NULL OR fetched_at > now() - make_interval(days => $2))",
    )
    .bind(key)
    .bind(max_age_days)
    .fetch_optional(pool)
    .await?;
    // An entry written by an older version of the app is simply asked again.
    Ok(payload.and_then(|p| serde_json::from_str(&p).ok()))
}

pub async fn write_cache<T: Serialize>(pool: &PgPool, key: &str, value: &T) -> AppResult<()> {
    let payload = serde_json::to_string(value).map_err(anyhow::Error::from)?;
    sqlx::query(
        "INSERT INTO transitous_cache (key, payload) VALUES ($1, $2::jsonb)
         ON CONFLICT (key) DO UPDATE SET payload = excluded.payload, fetched_at = now()",
    )
    .bind(key)
    .bind(payload)
    .execute(pool)
    .await?;
    Ok(())
}

/// Closest known station of each stop (a good name beats a few hundred meters), with the local
/// arrival time there.
async fn locate_stops(pool: &PgPool, stops: &[Place], kind: &str) -> AppResult<Vec<RunStop>> {
    let mut located = Vec::with_capacity(stops.len());
    for stop in stops {
        let found: Option<(i64, Option<String>)> = sqlx::query_as(
            "WITH p AS (SELECT ST_SetSRID(ST_MakePoint($2, $3), 4326)::geography AS position)
             SELECT s.id, to_char($5 AT TIME ZONE coalesce(s.time_zone, 'Europe/Paris'), 'HH24:MI')
             FROM stations s, p
             -- Many coach stations are known to rail operators too, hence of kind 'train'.
             WHERE (s.kind = $4 OR $4 = 'bus') AND ST_DWithin(s.position, p.position, 1200)
             ORDER BY similarity(s.search_name, normalize_station_name($1))
                      + CASE WHEN s.is_suggestable THEN 0.5 ELSE 0 END
                      + CASE WHEN s.is_main THEN 0.4 ELSE 0 END
                      + CASE WHEN s.kind = $4 THEN 0.3 ELSE 0 END
                      - ST_Distance(s.position, p.position) / 1000 DESC, s.id
             LIMIT 1",
        )
        .bind(&stop.name)
        .bind(stop.lon)
        .bind(stop.lat)
        .bind(kind)
        .bind(stop.scheduled_arrival)
        .fetch_optional(pool)
        .await?;
        let (station, arrival_time) = match found {
            Some((id, time)) => (Some(stations::get(pool, id).await?), time),
            None => (None, time_at_stop(pool, stop).await?),
        };
        located.push(RunStop {
            name: stop.name.clone(),
            arrival_time,
            station,
        });
    }
    Ok(located)
}

/// Local time at a stop without any known station around.
async fn time_at_stop(pool: &PgPool, stop: &Place) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT to_char($1 AT TIME ZONE coalesce(
             (SELECT name FROM pg_timezone_names WHERE name = $2), 'Europe/Paris'), 'HH24:MI')",
    )
    .bind(stop.scheduled_arrival)
    .bind(&stop.tz)
    .fetch_one(pool)
    .await?)
}

/// Same weekday as `old`, today or in the next six days.
fn same_weekday_from(today: NaiveDate, old: NaiveDate) -> NaiveDate {
    let shift =
        (7 + old.weekday().num_days_from_monday() - today.weekday().num_days_from_monday()) % 7;
    today
        .checked_add_days(Days::new(shift.into()))
        .unwrap_or(today)
}

/// "TGV INOUI 6107" -> "6107", "FlixBus N1335" -> "N1335": last word with a digit.
fn number_token(text: &str) -> Option<String> {
    text.split_whitespace()
        .rev()
        .map(|word| {
            word.chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_uppercase()
        })
        .find(|word| word.chars().any(|c| c.is_ascii_digit()))
        .map(|word| word.trim_start_matches('0').to_owned())
        .filter(|word| !word.is_empty())
}

/// `wanted` comes from `number_token`. Digits alone also match "N1335".
fn matches_number(candidate: &str, wanted: &str) -> bool {
    number_token(candidate).is_some_and(|token| {
        token == wanted || token.trim_start_matches(|c: char| c.is_ascii_alphabetic()) == wanted
    })
}

/// Type shown by the form (see `TYPES` in tripForm.ts), which also gives the colour family.
pub fn train_type(mode: &str, display_name: &str, agency: &str) -> Option<&'static str> {
    let text = format!("{display_name} {agency}").to_lowercase();
    let has = |word: &str| text.split_whitespace().any(|w| w == word);
    if mode == "COACH" {
        return if text.contains("flixbus") {
            Some("FlixBus")
        } else if text.contains("blablacar") {
            Some("BlaBlaCar Bus")
        } else {
            None
        };
    }
    if mode == "NIGHT_RAIL" || has("nuit") || has("nightjet") || has("nj") {
        return Some("Nuit");
    }
    let known = [
        ("ouigo", "Ouigo"),
        ("lyria", "Lyria"),
        ("eurostar", "Eurostar"),
        ("tgv", "TGV INOUI"),
        ("ice", "ICE"),
        ("intercités", "Intercités"),
        ("intercites", "Intercités"),
        ("ter", "TER"),
        ("ave", "AVE"),
    ];
    if let Some((_, label)) = known.iter().find(|(word, _)| has(word)) {
        return Some(label);
    }
    if has("trenitalia") && (mode == "HIGHSPEED_RAIL" || has("fr")) {
        return Some("Frecciarossa");
    }
    if has("sncf") {
        return (mode != "HIGHSPEED_RAIL").then_some("TER");
    }
    Some("Étranger")
}

fn operator(agency: &str) -> Option<String> {
    let agency = agency.trim();
    if agency.is_empty() {
        return None;
    }
    Some(if agency.to_lowercase().starts_with("sncf voyageurs") {
        "SNCF Voyageurs".to_owned()
    } else {
        agency.chars().take(120).collect()
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use axum::routing::get;
    use axum::Router;

    const DEPARTURES: &str = include_str!("fixtures/transitous_departures.json");
    const TRIP: &str = include_str!("fixtures/transitous_trip.json");

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("date")
    }

    /// Local server answering with recorded responses, and the number of calls it received.
    async fn recorded() -> (Transitous, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let answer = |body: &'static str, calls: Arc<AtomicUsize>| {
            get(move || async move {
                calls.fetch_add(1, Ordering::SeqCst);
                body
            })
        };
        let app = Router::new()
            .route("/v6/stoptimes", answer(DEPARTURES, calls.clone()))
            .route("/v6/trip", answer(TRIP, calls.clone()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move { axum::serve(listener, app).await });
        (Transitous::new("test", &url).expect("client"), calls)
    }

    /// Local journey planner: one answer for direct trains, one for connections, one for roads.
    pub async fn planner(
        direct: &'static str,
        connection: &'static str,
        road: &'static str,
    ) -> (Transitous, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let app = Router::new().route(
            "/v6/plan",
            get(move |uri: axum::http::Uri| async move {
                counter.fetch_add(1, Ordering::SeqCst);
                let query = uri.query().unwrap_or("");
                if query.contains("directModes=CAR") {
                    road
                } else if query.contains("maxTransfers=0") {
                    direct
                } else {
                    connection
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move { axum::serve(listener, app).await });
        (Transitous::new("test", &url).expect("client"), calls)
    }

    /// Paris, Avignon, Aix, Marseille. Returns their ids.
    pub async fn add_stations(pool: &PgPool) -> Vec<i64> {
        sqlx::query_scalar(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ('Paris Gare de Lyon', 'train', ST_MakePoint(2.3735, 48.8449)::geography,
                     'FR', 'Europe/Paris', 'test', 'p'),
                    ('Avignon TGV', 'train', ST_MakePoint(4.7861, 43.9219)::geography,
                     'FR', 'Europe/Paris', 'test', 'a'),
                    ('Aix-en-Provence TGV', 'train', ST_MakePoint(5.3175, 43.4552)::geography,
                     'FR', 'Europe/Paris', 'test', 'x'),
                    ('Marseille St-Charles', 'train', ST_MakePoint(5.3803, 43.3027)::geography,
                     'FR', 'Europe/Paris', 'test', 'm')
             RETURNING id",
        )
        .fetch_all(pool)
        .await
        .expect("stations")
    }

    /// Searches TGV 6107 from Paris; its run is then in the cache. Returns its reference.
    pub async fn cached_run(pool: &PgPool, paris: i64) -> String {
        let (client, _) = recorded().await;
        let found = client
            .search(
                pool,
                &query(paris, "2026-12-21", "6107"),
                date("2026-12-22"),
            )
            .await
            .expect("search");
        found.runs[0].track_ref.clone()
    }

    fn query(station_id: i64, day: &str, number: &str) -> TrainQuery {
        TrainQuery {
            station_id,
            date: date(day),
            number: number.into(),
            mode: "train".into(),
        }
    }

    #[sqlx::test]
    async fn a_train_is_found_with_its_stops_and_asked_only_once(pool: PgPool) {
        let ids = add_stations(&pool).await;
        let (client, calls) = recorded().await;
        let q = query(ids[0], "2026-12-21", "TGV 6107");
        let found = client
            .search(&pool, &q, date("2026-12-22"))
            .await
            .expect("search");
        assert!(!found.approximate);
        assert_eq!(found.runs.len(), 1);
        let run = &found.runs[0];
        assert_eq!(run.name, "TGV INOUI 6107");
        assert_eq!(run.number, "6107");
        assert_eq!(run.train_type.as_deref(), Some("TGV INOUI"));
        assert_eq!(run.operator.as_deref(), Some("SNCF Voyageurs"));
        assert_eq!(run.departure_time, "09:38");
        let stops: Vec<_> = run
            .stops
            .iter()
            .map(|s| {
                (
                    s.station.as_ref().map(|s| s.id),
                    s.arrival_time.as_deref().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            stops,
            [
                (Some(ids[1]), "12:18"),
                (Some(ids[2]), "12:41"),
                (Some(ids[3]), "12:56")
            ]
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        client
            .search(&pool, &q, date("2026-12-22"))
            .await
            .expect("search again");
        assert_eq!(calls.load(Ordering::SeqCst), 2, "answered from the cache");
    }

    #[sqlx::test]
    async fn an_old_trip_uses_the_current_timetable_of_the_same_weekday(pool: PgPool) {
        let ids = add_stations(&pool).await;
        let (client, calls) = recorded().await;
        // 15 April 2024 and 21 December 2026 are Mondays.
        let found = client
            .search(
                &pool,
                &query(ids[0], "2024-04-15", "6107"),
                date("2026-12-19"),
            )
            .await
            .expect("search");
        assert!(found.approximate);
        assert_eq!(found.timetable_date, date("2026-12-21"));
        assert_eq!(found.runs.len(), 1);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "no useless call for the old date"
        );
    }

    #[sqlx::test]
    async fn unknown_number_and_unreachable_service(pool: PgPool) {
        let ids = add_stations(&pool).await;
        let (client, _) = recorded().await;
        let today = date("2026-12-21");
        let none = client
            .search(&pool, &query(ids[0], "2026-12-21", "1"), today)
            .await
            .expect("search");
        assert!(none.runs.is_empty());
        assert!(matches!(
            client
                .search(&pool, &query(ids[0], "2026-12-21", "TGV"), today)
                .await,
            Err(AppError::BadRequest(_))
        ));
        let down = Transitous::new("test", "http://127.0.0.1:1").expect("client");
        assert!(matches!(
            down.search(&pool, &query(ids[1], "2026-12-21", "6107"), today)
                .await,
            Err(AppError::Unavailable(_))
        ));
    }

    #[test]
    fn numbers_are_compared_without_their_prefix() {
        assert_eq!(number_token("TGV INOUI 6107").as_deref(), Some("6107"));
        assert_eq!(number_token(" n°6107 ").as_deref(), Some("N6107"));
        assert_eq!(number_token("TGV"), None);
        assert!(matches_number("FlixBus N1335", "1335"));
        assert!(matches_number("FlixBus N1335", "N1335"));
        assert!(!matches_number("TGV INOUI 16107", "6107"));
        assert!(!matches_number("A", "6107"));
    }

    #[test]
    fn types_match_the_form() {
        let sncf = "SNCF VOYAGEURS";
        assert_eq!(
            train_type("HIGHSPEED_RAIL", "OUIGO 7851", sncf),
            Some("Ouigo")
        );
        assert_eq!(
            train_type("HIGHSPEED_RAIL", "TGV Lyria 9763", sncf),
            Some("Lyria")
        );
        assert_eq!(train_type("REGIONAL_RAIL", "TER 839593", sncf), Some("TER"));
        assert_eq!(
            train_type("HIGHSPEED_RAIL", "FR 6647", "TRENITALIA"),
            Some("Frecciarossa")
        );
        assert_eq!(
            train_type("COACH", "FlixBus 752", "FlixBus-eu"),
            Some("FlixBus")
        );
        assert_eq!(train_type("REGIONAL_RAIL", "S 3", "SBB"), Some("Étranger"));
    }

    #[test]
    fn old_dates_move_to_the_same_weekday() {
        let saturday = date("2026-12-19");
        assert_eq!(
            same_weekday_from(saturday, date("2024-04-15")),
            date("2026-12-21")
        );
        assert_eq!(same_weekday_from(saturday, date("2026-12-12")), saturday);
    }
}
