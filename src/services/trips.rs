//! Trips and journeys: validation, local times, straight track and distance.
//!
//! Times are typed as local times of the station concerned (departure time in the zone of the
//! departure station, arrival time in the zone of the arrival station) and stored as timestamptz.

use std::path::Path;

use chrono::{DateTime, Days, NaiveDateTime, NaiveTime, Utc};
// Dynamic SQL here only joins constants of this file: never user input.
use sqlx::{AssertSqlSafe, PgPool};

use crate::error::{AppError, AppResult};
use crate::models::trip::{Journey, JourneyInput, Trip, TripInput};
use crate::services::photos::remove_files;
use crate::services::tracks::update_distance;
use crate::services::transitous::run_key;

const DEFAULT_TIME_ZONE: &str = "Europe/Paris";
const MAX_TEXT: usize = 120;
const MAX_NOTE: usize = 4_000;

/// Trip input after validation: trimmed texts, local date-times resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidTrip {
    pub journey_id: Option<i64>,
    pub from_station_id: i64,
    pub to_station_id: i64,
    /// Local time at the departure station (noon when the time is unknown).
    pub departure_local: NaiveDateTime,
    pub departure_time_known: bool,
    /// Local time at the arrival station, before the night-train correction.
    pub arrival_local: Option<NaiveDateTime>,
    /// True when the arrival date was given: no automatic shift to the next day.
    pub arrival_date_given: bool,
    pub mode: String,
    pub train_type: Option<String>,
    pub operator: Option<String>,
    pub number: Option<String>,
    pub price_cents: Option<i32>,
    pub note: Option<String>,
    pub distance_manual_km: Option<f64>,
}

fn clean(value: Option<&str>, max: usize, label: &str) -> Result<Option<String>, String> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > max {
        return Err(format!("{label} : {max} caractères au plus."));
    }
    Ok(Some(value.to_owned()))
}

pub fn validate_trip(input: &TripInput) -> Result<ValidTrip, String> {
    if input.from_station_id == input.to_station_id {
        return Err("Les gares de départ et d'arrivée doivent être différentes.".into());
    }
    if !matches!(input.mode.as_str(), "train" | "bus") {
        return Err("Le mode doit être « train » ou « car ».".into());
    }
    if input.price_cents.is_some_and(|p| p < 0) {
        return Err("Le prix ne peut pas être négatif.".into());
    }
    if input
        .distance_manual_km
        .is_some_and(|km| !(0.1..=20_000.0).contains(&km))
    {
        return Err("La distance doit être comprise entre 0,1 et 20 000 km.".into());
    }
    let (departure_local, departure_time_known) = match input.departure_time {
        Some(time) => (input.departure_date.and_time(time), true),
        None => (
            input
                .departure_date
                .and_time(NaiveTime::MIN + chrono::Duration::hours(12)),
            false,
        ),
    };
    let arrival_local = match (input.arrival_time, departure_time_known) {
        (None, _) => {
            if input.arrival_date.is_some() {
                return Err("Indique l'heure d'arrivée, ou laisse la date d'arrivée vide.".into());
            }
            None
        }
        (Some(_), false) => {
            return Err("Une heure d'arrivée demande aussi l'heure de départ.".into());
        }
        (Some(time), true) => Some(
            input
                .arrival_date
                .unwrap_or(input.departure_date)
                .and_time(time),
        ),
    };
    Ok(ValidTrip {
        journey_id: input.journey_id,
        from_station_id: input.from_station_id,
        to_station_id: input.to_station_id,
        departure_local,
        departure_time_known,
        arrival_local,
        arrival_date_given: input.arrival_date.is_some(),
        mode: input.mode.clone(),
        train_type: clean(input.train_type.as_deref(), 40, "Type")?,
        operator: clean(input.operator.as_deref(), MAX_TEXT, "Opérateur")?,
        number: clean(input.number.as_deref(), 20, "Numéro")?,
        price_cents: input.price_cents,
        note: clean(input.note.as_deref(), MAX_NOTE, "Note")?,
        distance_manual_km: input.distance_manual_km,
    })
}

pub fn validate_journey(input: &JourneyInput) -> Result<(String, Option<String>), String> {
    let title = clean(Some(&input.title), MAX_TEXT, "Titre")?
        .ok_or_else(|| "Le titre du voyage est obligatoire.".to_owned())?;
    let note = clean(input.note.as_deref(), MAX_NOTE, "Note")?;
    Ok((title, note))
}

/// Local time at a station -> instant, using the station's time zone.
async fn to_instant(
    pool: &PgPool,
    station_id: i64,
    local: NaiveDateTime,
) -> AppResult<DateTime<Utc>> {
    sqlx::query_scalar(
        "SELECT $2::timestamp AT TIME ZONE coalesce(time_zone, $3) FROM stations WHERE id = $1",
    )
    .bind(station_id)
    .bind(local)
    .bind(DEFAULT_TIME_ZONE)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::bad_request("Gare introuvable."))
}

/// Departure and arrival instants. Without an arrival date, an arrival earlier than the
/// departure means the next day (night trains, late evening trips).
async fn resolve_instants(
    pool: &PgPool,
    trip: &ValidTrip,
) -> AppResult<(DateTime<Utc>, Option<DateTime<Utc>>)> {
    let departed_at = to_instant(pool, trip.from_station_id, trip.departure_local).await?;
    let Some(arrival_local) = trip.arrival_local else {
        // Still check that the arrival station exists.
        to_instant(pool, trip.to_station_id, trip.departure_local).await?;
        return Ok((departed_at, None));
    };
    let mut arrived_at = to_instant(pool, trip.to_station_id, arrival_local).await?;
    if arrived_at < departed_at && !trip.arrival_date_given {
        let next_day = arrival_local
            .checked_add_days(Days::new(1))
            .ok_or_else(|| AppError::bad_request("Date invalide."))?;
        arrived_at = to_instant(pool, trip.to_station_id, next_day).await?;
    }
    if arrived_at < departed_at {
        return Err(AppError::bad_request("L'arrivée est avant le départ."));
    }
    Ok((departed_at, Some(arrived_at)))
}

fn map_foreign_key(error: sqlx::Error) -> AppError {
    match &error {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23503") => {
            AppError::bad_request("Voyage ou gare introuvable.")
        }
        _ => AppError::Database(error),
    }
}

const TRIP_SELECT: &str = "
    SELECT tr.id, tr.journey_id, j.title AS journey_title,
           tr.from_station_id, f.name AS from_name, f.country AS from_country,
           tr.to_station_id, t.name AS to_name, t.country AS to_country,
           to_char(tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'), 'YYYY-MM-DD')
               AS departure_date,
           CASE WHEN tr.departure_time_known THEN
               to_char(tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'), 'HH24:MI')
           END AS departure_time,
           to_char(tr.arrived_at AT TIME ZONE coalesce(t.time_zone, 'Europe/Paris'), 'YYYY-MM-DD')
               AS arrival_date,
           to_char(tr.arrived_at AT TIME ZONE coalesce(t.time_zone, 'Europe/Paris'), 'HH24:MI')
               AS arrival_time,
           (extract(epoch FROM tr.arrived_at - tr.departed_at) / 60)::bigint AS duration_minutes,
           tr.mode, tr.train_type, tr.operator, tr.number, tr.price_cents, tr.distance_km,
           tr.distance_manual_km IS NULL AND tr.track_source = 'straight' AS distance_estimated,
           tr.distance_manual_km, tr.track_source,
           tr.track_searched_at IS NOT NULL AS track_searched, tr.note,
           (SELECT count(*) FROM photos p WHERE p.trip_id = tr.id) AS photo_count,
           (SELECT p.file_path FROM photos p WHERE p.trip_id = tr.id
            ORDER BY p.taken_at NULLS LAST, p.id LIMIT 1) AS cover_photo
    FROM trips tr
    JOIN stations f ON f.id = tr.from_station_id
    JOIN stations t ON t.id = tr.to_station_id
    LEFT JOIN journeys j ON j.id = tr.journey_id";

/// All trips, most recent first (a personal log holds a few hundred trips at most).
pub async fn list_trips(pool: &PgPool) -> AppResult<Vec<Trip>> {
    let sql = format!("{TRIP_SELECT} ORDER BY tr.departed_at DESC, tr.id DESC");
    let trips: Vec<Trip> = sqlx::query_as(AssertSqlSafe(sql)).fetch_all(pool).await?;
    Ok(trips.into_iter().map(Trip::with_family).collect())
}

pub async fn get_trip(pool: &PgPool, id: i64) -> AppResult<Trip> {
    let sql = format!("{TRIP_SELECT} WHERE tr.id = $1");
    let trip: Option<Trip> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    trip.map(Trip::with_family).ok_or(AppError::NotFound)
}

/// Creates (id = None) or updates a trip. The track is the one of the run found by number, if any,
/// otherwise a straight line until `tracks::find_track` finds better. A known track is kept as long
/// as it still fits: same stations and mode, and same number (exact run) or type (similar train).
pub async fn save_trip(pool: &PgPool, id: Option<i64>, input: &TripInput) -> AppResult<Trip> {
    let trip = validate_trip(input).map_err(AppError::BadRequest)?;
    let (departed_at, arrived_at) = resolve_instants(pool, &trip).await?;
    let sql = match id {
        None => {
            "INSERT INTO trips (journey_id, from_station_id, to_station_id, departed_at, arrived_at,
                                departure_time_known, mode, train_type, operator, number,
                                price_cents, note, track, track_source,
                                distance_manual_km)
             SELECT $1, f.id, t.id, $4, $5, $6, $7, $8, $9, $10, $11, $12,
                    ST_MakeLine(f.position::geometry, t.position::geometry)::geography, 'straight',
                    $13
             FROM stations f, stations t
             WHERE f.id = $2 AND t.id = $3
             RETURNING id"
        }
        Some(_) => {
            "UPDATE trips tr SET
                 journey_id = $1, from_station_id = f.id, to_station_id = t.id,
                 departed_at = $4, arrived_at = $5, departure_time_known = $6, mode = $7,
                 train_type = $8, operator = $9, number = $10, price_cents = $11, note = $12,
                 track = CASE WHEN kept.ok THEN tr.track
                         ELSE ST_MakeLine(f.position::geometry, t.position::geometry)::geography
                         END,
                 track_source = CASE WHEN kept.ok THEN tr.track_source ELSE 'straight' END,
                 track_searched_at = CASE WHEN kept.ok THEN tr.track_searched_at END,
                 distance_manual_km = $13, updated_at = now()
             FROM trips old
             CROSS JOIN LATERAL (SELECT
                 old.from_station_id = $2 AND old.to_station_id = $3 AND old.mode = $7
                 AND CASE WHEN old.track_source = 'transitous'
                          THEN old.number IS NOT DISTINCT FROM $10
                          ELSE old.train_type IS NOT DISTINCT FROM $8 END AS ok) kept,
             stations f, stations t
             WHERE f.id = $2 AND t.id = $3 AND tr.id = $14 AND old.id = tr.id
             RETURNING tr.id"
        }
    };
    let saved: Option<i64> = sqlx::query_scalar(sql)
        .bind(trip.journey_id)
        .bind(trip.from_station_id)
        .bind(trip.to_station_id)
        .bind(departed_at)
        .bind(arrived_at)
        .bind(trip.departure_time_known)
        .bind(&trip.mode)
        .bind(&trip.train_type)
        .bind(&trip.operator)
        .bind(&trip.number)
        .bind(trip.price_cents)
        .bind(&trip.note)
        .bind(trip.distance_manual_km)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(map_foreign_key)?;
    let saved = saved.ok_or(AppError::NotFound)?;
    if let Some(track_ref) = &input.track_ref {
        // The trip is saved either way: without a usable track it keeps its straight line.
        match apply_run_track(pool, saved, track_ref).await {
            Ok(true) => {}
            Ok(false) => tracing::warn!(trip = saved, track_ref, "run track not usable"),
            Err(error) => tracing::error!(trip = saved, track_ref, %error, "run track failed"),
        }
    }
    update_distance(pool, saved).await?;
    get_trip(pool, saved).await
}

/// Cuts the track of a run between the two stations of the trip. Refused (false) when the run
/// does not pass near both stations in this order, or when the detour makes no sense.
async fn apply_run_track(pool: &PgPool, trip_id: i64, track_ref: &str) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "WITH run AS (
             SELECT ST_LineFromEncodedPolyline(payload->>'points', (payload->>'precision')::int)
                        AS line
             FROM transitous_cache WHERE key = $2),
         ends AS (
             SELECT run.line, f.position::geometry AS a, t.position::geometry AS b,
                    ST_LineLocatePoint(run.line, f.position::geometry) AS start,
                    ST_LineLocatePoint(run.line, t.position::geometry) AS stop,
                    ST_Distance(f.position, t.position) AS straight
             FROM run, trips tr
             JOIN stations f ON f.id = tr.from_station_id
             JOIN stations t ON t.id = tr.to_station_id
             WHERE tr.id = $1
               AND ST_DWithin(run.line::geography, f.position, 2000)
               AND ST_DWithin(run.line::geography, t.position, 2000)),
         cut AS (
             SELECT a, b, straight,
                    CASE WHEN start < stop THEN ST_LineSubstring(line, start, stop) END AS part
             FROM ends)
         UPDATE trips SET
             track = ST_Simplify(ST_MakeLine(ARRAY[a, part, b]), 0.0001)::geography,
             track_source = 'transitous'
         FROM cut
         WHERE id = $1 AND part IS NOT NULL
           AND ST_Length(part::geography) BETWEEN straight * 0.9 - 2000 AND straight * 3 + 2000",
    )
    .bind(trip_id)
    .bind(run_key(track_ref))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Deletes a trip and its photos (the screen asks for confirmation, with their number).
pub async fn delete_trip(pool: &PgPool, photos_dir: &Path, id: i64) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    // Locked first: no photo can be added meanwhile.
    sqlx::query("SELECT id FROM trips WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let files: Vec<String> =
        sqlx::query_scalar("DELETE FROM photos WHERE trip_id = $1 RETURNING file_path")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    sqlx::query("DELETE FROM trips WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    remove_files(photos_dir, &files).await;
    Ok(())
}

const JOURNEY_SELECT: &str = "
    SELECT j.id, j.title, j.started_on, j.note,
           count(tr.id) AS trip_count,
           coalesce(sum(tr.distance_km), 0)::float8 AS distance_km,
           count(tr.id) FILTER (WHERE tr.distance_manual_km IS NULL
                                  AND tr.track_source = 'straight') AS estimated_distances,
           sum(tr.price_cents)::bigint AS price_cents,
           coalesce(to_char(min(tr.departed_at) AT TIME ZONE 'Europe/Paris', 'YYYY-MM-DD'),
                    to_char(j.started_on, 'YYYY-MM-DD')) AS first_date
    FROM journeys j
    LEFT JOIN trips tr ON tr.journey_id = j.id";

pub async fn list_journeys(pool: &PgPool) -> AppResult<Vec<Journey>> {
    let sql = format!(
        "{JOURNEY_SELECT} GROUP BY j.id
         ORDER BY coalesce(min(tr.departed_at), j.started_on::timestamptz, j.created_at) DESC"
    );
    Ok(sqlx::query_as(AssertSqlSafe(sql)).fetch_all(pool).await?)
}

pub async fn get_journey(pool: &PgPool, id: i64) -> AppResult<Journey> {
    let sql = format!("{JOURNEY_SELECT} WHERE j.id = $1 GROUP BY j.id");
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn save_journey(
    pool: &PgPool,
    id: Option<i64>,
    input: &JourneyInput,
) -> AppResult<Journey> {
    let (title, note) = validate_journey(input).map_err(AppError::BadRequest)?;
    let saved: Option<i64> =
        match id {
            None => sqlx::query_scalar(
                "INSERT INTO journeys (title, started_on, note) VALUES ($1, $2, $3) RETURNING id",
            )
            .bind(&title)
            .bind(input.started_on)
            .bind(&note)
            .fetch_optional(pool)
            .await?,
            Some(id) => {
                sqlx::query_scalar(
                    "UPDATE journeys SET title = $1, started_on = $2, note = $3, updated_at = now()
                 WHERE id = $4 RETURNING id",
                )
                .bind(&title)
                .bind(input.started_on)
                .bind(&note)
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
    get_journey(pool, saved.ok_or(AppError::NotFound)?).await
}

/// Deletes a journey; its trips are kept, without journey (ON DELETE SET NULL).
pub async fn delete_journey(pool: &PgPool, id: i64) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM journeys WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    fn time(s: &str) -> NaiveTime {
        NaiveTime::parse_from_str(s, "%H:%M").expect("time")
    }

    fn input() -> TripInput {
        TripInput {
            journey_id: None,
            from_station_id: 1,
            to_station_id: 2,
            departure_date: date("2026-07-14"),
            departure_time: Some(time("10:13")),
            arrival_date: None,
            arrival_time: Some(time("12:35")),
            mode: "train".into(),
            train_type: Some(" TGV INOUI ".into()),
            operator: Some("   ".into()),
            number: Some("6107".into()),
            price_cents: Some(4_590),
            note: None,
            track_ref: None,
            distance_manual_km: None,
        }
    }

    #[test]
    fn valid_trip_is_cleaned() {
        let trip = validate_trip(&input()).expect("valid");
        assert_eq!(trip.train_type.as_deref(), Some("TGV INOUI"));
        assert_eq!(trip.operator, None);
        assert_eq!(
            trip.departure_local,
            date("2026-07-14").and_time(time("10:13"))
        );
        assert_eq!(
            trip.arrival_local,
            Some(date("2026-07-14").and_time(time("12:35")))
        );
        assert!(trip.departure_time_known);
    }

    #[test]
    fn date_only_trip_is_stored_at_noon_without_arrival() {
        let mut i = input();
        i.departure_time = None;
        i.arrival_time = None;
        let trip = validate_trip(&i).expect("valid");
        assert_eq!(
            trip.departure_local,
            date("2026-07-14").and_time(time("12:00"))
        );
        assert!(!trip.departure_time_known);
        assert_eq!(trip.arrival_local, None);

        i.arrival_time = Some(time("15:00"));
        assert!(
            validate_trip(&i).is_err(),
            "arrival time without departure time"
        );
    }

    #[test]
    fn rejects_same_stations_negative_price_and_unknown_mode() {
        let mut i = input();
        i.to_station_id = 1;
        assert!(validate_trip(&i).is_err());
        let mut i = input();
        i.price_cents = Some(-1);
        assert!(validate_trip(&i).is_err());
        let mut i = input();
        i.mode = "plane".into();
        assert!(validate_trip(&i).is_err());
        let mut i = input();
        i.number = Some("x".repeat(21));
        assert!(validate_trip(&i).is_err());
    }

    #[test]
    fn journey_needs_a_title() {
        let journey = JourneyInput {
            title: "  Week-end à Lyon ".into(),
            started_on: None,
            note: Some(String::new()),
        };
        assert_eq!(
            validate_journey(&journey),
            Ok(("Week-end à Lyon".to_owned(), None))
        );
        let empty = JourneyInput {
            title: " ".into(),
            ..journey
        };
        assert!(validate_journey(&empty).is_err());
    }

    async fn stations(pool: &PgPool) -> (i64, i64, i64) {
        let ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ('Paris Gare du Nord', 'train', ST_MakePoint(2.3553, 48.8809)::geography, 'FR',
                     'Europe/Paris', 'test', 'pno'),
                    ('London St Pancras', 'train', ST_MakePoint(-0.1253, 51.5320)::geography, 'GB',
                     'Europe/London', 'test', 'stp'),
                    ('Marseille St-Charles', 'train', ST_MakePoint(5.3803, 43.3027)::geography,
                     'FR', 'Europe/Paris', 'test', 'msc')
             RETURNING id",
        )
        .fetch_all(pool)
        .await
        .expect("insert stations");
        (ids[0], ids[1], ids[2])
    }

    #[sqlx::test]
    async fn local_times_follow_each_station_time_zone(pool: PgPool) {
        let (paris, london, _) = stations(&pool).await;
        let mut i = input();
        i.from_station_id = paris;
        i.to_station_id = london;
        i.departure_time = Some(time("10:13"));
        i.arrival_time = Some(time("11:30"));
        let trip = save_trip(&pool, None, &i).await.expect("save");
        assert_eq!(trip.departure_time.as_deref(), Some("10:13"));
        assert_eq!(trip.arrival_time.as_deref(), Some("11:30"));
        // 10:13 Paris (UTC+2 in July) -> 11:30 London (UTC+1): 2 h 17 min.
        assert_eq!(trip.duration_minutes, Some(137));
        let km = trip.distance_km.expect("distance");
        // 344 km in a straight line, 1.15 times as much by high-speed train.
        assert!((390.0..400.0).contains(&km), "{km}");
        assert!(trip.distance_estimated);
        assert_eq!(trip.track_source, "straight");
    }

    #[sqlx::test]
    async fn night_train_arrives_the_next_day(pool: PgPool) {
        let (paris, _, marseille) = stations(&pool).await;
        let mut i = input();
        i.from_station_id = paris;
        i.to_station_id = marseille;
        i.departure_time = Some(time("22:40"));
        i.arrival_time = Some(time("07:05"));
        let trip = save_trip(&pool, None, &i).await.expect("save");
        assert_eq!(trip.arrival_date.as_deref(), Some("2026-07-15"));
        assert_eq!(trip.duration_minutes, Some(8 * 60 + 25));

        // An explicit arrival date before the departure is an error, not a shift.
        i.arrival_date = Some(date("2026-07-14"));
        assert!(save_trip(&pool, None, &i).await.is_err());
    }

    #[sqlx::test]
    async fn trips_are_updated_listed_and_deleted(pool: PgPool) {
        let (paris, london, marseille) = stations(&pool).await;
        let journey = save_journey(
            &pool,
            None,
            &JourneyInput {
                title: "Londres".into(),
                started_on: None,
                note: None,
            },
        )
        .await
        .expect("journey");
        let mut i = input();
        i.from_station_id = paris;
        i.to_station_id = london;
        i.journey_id = Some(journey.id);
        let trip = save_trip(&pool, None, &i).await.expect("save");

        i.to_station_id = marseille;
        i.price_cents = Some(1_900);
        let updated = save_trip(&pool, Some(trip.id), &i).await.expect("update");
        assert_eq!(updated.to_name, "Marseille St-Charles");
        assert_eq!(updated.journey_title.as_deref(), Some("Londres"));

        let journey = get_journey(&pool, journey.id).await.expect("journey");
        assert_eq!(journey.trip_count, 1);
        assert_eq!(journey.price_cents, Some(1_900));
        assert_eq!(journey.first_date.as_deref(), Some("2026-07-14"));

        // Deleting the journey keeps the trip.
        delete_journey(&pool, journey.id)
            .await
            .expect("delete journey");
        assert_eq!(
            get_trip(&pool, trip.id).await.expect("trip").journey_id,
            None
        );

        assert_eq!(list_trips(&pool).await.expect("list").len(), 1);
        delete_trip(&pool, Path::new("unused"), trip.id)
            .await
            .expect("delete");
        assert!(matches!(
            delete_trip(&pool, Path::new("unused"), trip.id).await,
            Err(AppError::NotFound)
        ));
    }

    #[sqlx::test]
    async fn unknown_station_or_journey_is_a_bad_request(pool: PgPool) {
        let (paris, london, _) = stations(&pool).await;
        let mut i = input();
        i.from_station_id = paris;
        i.to_station_id = 999_999;
        assert!(matches!(
            save_trip(&pool, None, &i).await,
            Err(AppError::BadRequest(_))
        ));
        i.to_station_id = london;
        i.journey_id = Some(999_999);
        assert!(matches!(
            save_trip(&pool, None, &i).await,
            Err(AppError::BadRequest(_))
        ));
    }

    async fn track(pool: &PgPool, id: i64) -> (f64, i64) {
        sqlx::query_as(
            "SELECT ST_Length(track) / 1000, ST_NPoints(track::geometry)::bigint
             FROM trips WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("track")
    }

    #[sqlx::test]
    async fn a_run_found_by_number_gives_the_real_track(pool: PgPool) {
        use crate::services::transitous::tests::{add_stations, cached_run};
        let ids = add_stations(&pool).await;
        let track_ref = cached_run(&pool, ids[0]).await;
        let mut i = input();
        i.from_station_id = ids[0];
        i.to_station_id = ids[1]; // gets off at Avignon, before the terminus
        i.track_ref = Some(track_ref.clone());
        let trip = save_trip(&pool, None, &i).await.expect("save");
        assert_eq!(trip.track_source, "transitous");
        let (km, points) = track(&pool, trip.id).await;
        assert!(
            (600.0..720.0).contains(&km),
            "577 km in a straight line: {km}"
        );
        assert!((trip.distance_km.expect("distance") - km).abs() < 0.001);
        assert!(points > 20, "{points} points");

        // Changing the price keeps the track, changing the station does not.
        i.track_ref = None;
        i.price_cents = Some(4_500);
        let same = save_trip(&pool, Some(trip.id), &i).await.expect("update");
        assert_eq!(same.track_source, "transitous");
        assert_eq!(track(&pool, trip.id).await, (km, points));
        i.to_station_id = ids[3];
        let moved = save_trip(&pool, Some(trip.id), &i).await.expect("update");
        assert_eq!(moved.track_source, "straight");
        assert_eq!(track(&pool, trip.id).await.1, 2);

        // Wrong way, or unknown run: the trip is saved with its straight line.
        i.from_station_id = ids[3];
        i.to_station_id = ids[0];
        i.track_ref = Some(track_ref);
        let back = save_trip(&pool, None, &i).await.expect("save");
        assert_eq!(back.track_source, "straight");
        i.track_ref = Some("unknown".into());
        let unknown = save_trip(&pool, None, &i).await.expect("save");
        assert_eq!(unknown.track_source, "straight");
    }
}
