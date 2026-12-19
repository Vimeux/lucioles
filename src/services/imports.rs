//! Queue of trips read from ticket mails: nothing enters the journal before the user accepts it.
//!
//! The mails are read elsewhere: the server has no access to the mailbox, and only receives the
//! trip data.

use std::collections::HashMap;

use chrono::NaiveDate;
// Dynamic SQL here only joins constants of this file: never user input.
use sqlx::{AssertSqlSafe, PgPool};

use crate::error::{AppError, AppResult};
use crate::models::import::{Import, ProposalFile, ProposedTrip, QueueSummary, StationRef};
use crate::models::station::ManualStationInput;
use crate::models::trip::{JourneyInput, Trip, TripInput};
use crate::services::{stations, trips};

const IMPORT_SELECT: &str = "
    SELECT i.id, i.source, i.status, i.proposal,
           f.name AS from_name, f.country AS from_country,
           t.name AS to_name, t.country AS to_country,
           i.journey_title, i.warning,
           (SELECT j.id FROM journeys j WHERE j.title = i.journey_title ORDER BY j.id LIMIT 1)
               AS journey_id,
           (SELECT tr.id FROM trips tr
            WHERE tr.from_station_id = f.id AND tr.to_station_id = t.id
              AND (tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'))::date
                  = (i.proposal->>'departure_date')::date
              AND (NOT tr.departure_time_known OR i.proposal->>'departure_time' IS NULL
                   OR abs(extract(epoch FROM
                          (tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'))::time
                          - (i.proposal->>'departure_time')::time)) < 1800)
            ORDER BY tr.id LIMIT 1) AS duplicate_trip_id
    FROM imports i
    JOIN stations f ON f.id = (i.proposal->>'from_station_id')::bigint
    JOIN stations t ON t.id = (i.proposal->>'to_station_id')::bigint";

/// Adds the trips of a file to the queue. Running it again is harmless: pending trips are
/// refreshed, accepted and ignored ones are left alone. Any error leaves the queue untouched.
pub async fn queue(pool: &PgPool, file: &ProposalFile) -> AppResult<QueueSummary> {
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Europe/Paris')::date")
        .fetch_one(pool)
        .await?;
    let mut summary = QueueSummary::default();
    let mut manual = HashMap::new();
    for stop in &file.stations {
        let (id, created) = manual_station(pool, stop).await?;
        manual.insert(stop.name.trim(), id);
        summary.new_stations += u32::from(created);
    }
    let mut ready = Vec::new();
    for (index, trip) in file.trips.iter().enumerate() {
        if trip.departure_date > today {
            summary.upcoming += 1;
            continue;
        }
        let input = resolve(pool, &manual, trip).await.map_err(|error| {
            AppError::bad_request(format!(
                "Trajet n° {} du fichier ({}) : {error}",
                index + 1,
                trip.departure_date
            ))
        })?;
        ready.push((trip, input));
    }
    let mut tx = pool.begin().await?;
    for (trip, input) in ready {
        let proposal = serde_json::to_value(&input).map_err(anyhow::Error::from)?;
        let result = sqlx::query(
            "INSERT INTO imports (source, message_id, position, status, proposal, journey_title,
                                  warning)
             VALUES ($1, $2, $3, 'pending', $4, $5, $6)
             ON CONFLICT (message_id, position) DO UPDATE SET
                 source = excluded.source, proposal = excluded.proposal,
                 journey_title = excluded.journey_title, warning = excluded.warning,
                 updated_at = now()
             WHERE imports.status = 'pending'",
        )
        .bind(&trip.source)
        .bind(&trip.message_id)
        .bind(trip.position)
        .bind(proposal)
        .bind(&trip.journey)
        .bind(&trip.warning)
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() == 1 {
            summary.queued += 1;
        } else {
            summary.already_handled += 1;
        }
    }
    tx.commit().await?;
    Ok(summary)
}

/// Finds the stop created by a previous run (same name, less than 300 m away), or creates it.
async fn manual_station(pool: &PgPool, stop: &ManualStationInput) -> AppResult<(i64, bool)> {
    let known: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM stations
         WHERE source = 'manual' AND name = $1
           AND ST_DWithin(position, ST_SetSRID(ST_MakePoint($2, $3), 4326)::geography, 300)
         ORDER BY id LIMIT 1",
    )
    .bind(stop.name.trim())
    .bind(stop.longitude)
    .bind(stop.latitude)
    .fetch_optional(pool)
    .await?;
    match known {
        Some(id) => Ok((id, false)),
        None => Ok((stations::create_manual(pool, stop).await?.id, true)),
    }
}

async fn station_id(
    pool: &PgPool,
    manual: &HashMap<&str, i64>,
    station: &StationRef,
) -> AppResult<i64> {
    let found = match station {
        StationRef::Trainline(source_ref) => {
            sqlx::query_scalar(
                "SELECT id FROM stations WHERE source = 'trainline' AND source_ref = $1",
            )
            .bind(source_ref.to_string())
            .fetch_optional(pool)
            .await?
        }
        StationRef::Manual(name) => manual.get(name.trim()).copied(),
    };
    found.ok_or_else(|| AppError::bad_request(format!("gare inconnue ({station:?}).")))
}

async fn resolve(
    pool: &PgPool,
    manual: &HashMap<&str, i64>,
    trip: &ProposedTrip,
) -> AppResult<TripInput> {
    let input = TripInput {
        journey_id: None,
        from_station_id: station_id(pool, manual, &trip.from).await?,
        to_station_id: station_id(pool, manual, &trip.to).await?,
        departure_date: trip.departure_date,
        departure_time: trip.departure_time,
        arrival_date: trip.arrival_date,
        arrival_time: trip.arrival_time,
        mode: trip.mode.clone(),
        train_type: trip.train_type.clone(),
        operator: trip.operator.clone(),
        number: trip.number.clone(),
        price_cents: trip.price_cents,
        note: trip.note.clone(),
        track_ref: None,
        distance_manual_km: None,
    };
    trips::validate_trip(&input).map_err(AppError::BadRequest)?;
    Ok(input)
}

/// Trips waiting for the user, oldest first.
pub async fn pending(pool: &PgPool) -> AppResult<Vec<Import>> {
    let sql = format!(
        "{IMPORT_SELECT} WHERE i.status = 'pending'
         ORDER BY i.proposal->>'departure_date', i.proposal->>'departure_time' NULLS LAST, i.id"
    );
    Ok(sqlx::query_as(AssertSqlSafe(sql)).fetch_all(pool).await?)
}

pub async fn get(pool: &PgPool, id: i64) -> AppResult<Import> {
    let sql = format!("{IMPORT_SELECT} WHERE i.id = $1");
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound)
}

/// Saves the trip, as proposed or as corrected by the user. Claimed first: two taps on the button
/// never create two trips.
pub async fn accept(pool: &PgPool, id: i64, corrected: Option<TripInput>) -> AppResult<Trip> {
    let import = get(pool, id).await?;
    set_status(pool, id, "pending", "imported").await?;
    let saved = save(pool, import, corrected).await;
    match &saved {
        Ok(trip) => {
            sqlx::query("UPDATE imports SET trip_id = $2 WHERE id = $1")
                .bind(id)
                .bind(trip.id)
                .execute(pool)
                .await?;
        }
        Err(_) => set_status(pool, id, "imported", "pending").await?,
    }
    saved
}

async fn save(pool: &PgPool, import: Import, corrected: Option<TripInput>) -> AppResult<Trip> {
    let input = match corrected {
        Some(input) => input,
        None => {
            let mut input: TripInput =
                serde_json::from_value(import.proposal).map_err(anyhow::Error::from)?;
            input.journey_id = match (import.journey_id, import.journey_title) {
                (None, Some(title)) => {
                    let journey = JourneyInput {
                        title,
                        started_on: Some(input.departure_date),
                        note: None,
                    };
                    Some(trips::save_journey(pool, None, &journey).await?.id)
                }
                (known, _) => known,
            };
            input
        }
    };
    trips::save_trip(pool, None, &input).await
}

pub async fn ignore(pool: &PgPool, id: i64) -> AppResult<()> {
    set_status(pool, id, "pending", "ignored").await
}

/// Takes back an ignored trip.
pub async fn restore(pool: &PgPool, id: i64) -> AppResult<()> {
    set_status(pool, id, "ignored", "pending").await
}

async fn set_status(pool: &PgPool, id: i64, from: &str, to: &str) -> AppResult<()> {
    let result = sqlx::query(
        "UPDATE imports SET status = $3, updated_at = now() WHERE id = $1 AND status = $2",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::bad_request("Ce trajet a déjà été traité."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn add_stations(pool: &PgPool) {
        sqlx::query(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ('Alphaville', 'train', ST_MakePoint(2.0, 48.0)::geography, 'FR',
                     'Europe/Paris', 'trainline', '1'),
                    ('Bêtaville', 'train', ST_MakePoint(5.0, 45.0)::geography, 'FR',
                     'Europe/Paris', 'trainline', '2')",
        )
        .execute(pool)
        .await
        .expect("test data");
    }

    /// A made-up round trip, then a night bus to a stop Trainline does not know.
    fn file() -> ProposalFile {
        serde_json::from_value(json!({
            "stations": [{ "name": "Gare routière fictive", "kind": "bus",
                           "latitude": 46.0, "longitude": 6.0 }],
            "trips": [
                { "source": "sncf", "message_id": "m1", "position": 0, "from": 1, "to": 2,
                  "departure_date": "2025-03-01", "departure_time": "08:00:00",
                  "arrival_time": "10:00:00", "mode": "train", "train_type": "TGV INOUI",
                  "number": "1234", "price_cents": 2500, "journey": "Week-end fictif" },
                { "source": "sncf", "message_id": "m1", "position": 1, "from": 2, "to": 1,
                  "departure_date": "2025-03-02", "mode": "train",
                  "journey": "Week-end fictif", "warning": "Horaire absent du mail." },
                { "source": "flixbus", "message_id": "m2", "from": 2,
                  "to": "Gare routière fictive", "departure_date": "2025-04-01",
                  "departure_time": "22:00:00", "arrival_time": "06:00:00", "mode": "bus" }
            ]
        }))
        .expect("test data")
    }

    #[sqlx::test]
    async fn queue_twice_keeps_one_of_each(pool: PgPool) {
        add_stations(&pool).await;
        let first = queue(&pool, &file()).await.expect("test data");
        assert_eq!((first.queued, first.new_stations), (3, 1));
        ignore(&pool, pending(&pool).await.expect("test data")[0].id)
            .await
            .expect("test data");
        let second = queue(&pool, &file()).await.expect("test data");
        assert_eq!(
            (second.queued, second.already_handled, second.new_stations),
            (2, 1, 0)
        );
        assert_eq!(pending(&pool).await.expect("test data").len(), 2);
        assert!(trips::list_trips(&pool)
            .await
            .expect("test data")
            .is_empty());
    }

    #[sqlx::test]
    async fn upcoming_trips_stay_out(pool: PgPool) {
        add_stations(&pool).await;
        let mut file = file();
        file.trips[0].departure_date = NaiveDate::from_ymd_opt(2999, 1, 1).expect("test data");
        let summary = queue(&pool, &file).await.expect("test data");
        assert_eq!((summary.queued, summary.upcoming), (2, 1));
    }

    #[sqlx::test]
    async fn unknown_station_queues_nothing(pool: PgPool) {
        add_stations(&pool).await;
        let mut file = file();
        file.trips[2].from = StationRef::Trainline(999);
        assert!(queue(&pool, &file).await.is_err());
        assert!(pending(&pool).await.expect("test data").is_empty());
    }

    #[sqlx::test]
    async fn accepted_trips_share_one_journey(pool: PgPool) {
        add_stations(&pool).await;
        queue(&pool, &file()).await.expect("test data");
        let waiting = pending(&pool).await.expect("test data");
        let out = accept(&pool, waiting[0].id, None).await.expect("test data");
        let back = accept(&pool, waiting[1].id, None).await.expect("test data");
        assert_eq!(out.price_cents, Some(2500));
        assert_eq!(out.journey_title.as_deref(), Some("Week-end fictif"));
        assert_eq!(out.journey_id, back.journey_id);
        assert_eq!((back.price_cents, back.departure_time), (None, None));
        // A second tap changes nothing.
        assert!(accept(&pool, waiting[0].id, None).await.is_err());
        assert_eq!(trips::list_trips(&pool).await.expect("test data").len(), 2);
    }

    #[sqlx::test]
    async fn correction_replaces_the_proposal_and_failure_keeps_it(pool: PgPool) {
        add_stations(&pool).await;
        queue(&pool, &file()).await.expect("test data");
        let waiting = pending(&pool).await.expect("test data");
        let mut input: TripInput =
            serde_json::from_value(waiting[0].proposal.clone()).expect("test data");
        input.price_cents = Some(-1);
        assert!(accept(&pool, waiting[0].id, Some(input.clone()))
            .await
            .is_err());
        assert_eq!(pending(&pool).await.expect("test data").len(), 3);
        input.price_cents = Some(990);
        let trip = accept(&pool, waiting[0].id, Some(input))
            .await
            .expect("test data");
        assert_eq!((trip.price_cents, trip.journey_id), (Some(990), None));
    }

    #[sqlx::test]
    async fn known_trip_is_flagged(pool: PgPool) {
        add_stations(&pool).await;
        queue(&pool, &file()).await.expect("test data");
        let mut waiting = pending(&pool).await.expect("test data");
        assert!(waiting.iter().all(|i| i.duplicate_trip_id.is_none()));
        let mut typed: TripInput =
            serde_json::from_value(waiting.remove(0).proposal).expect("test data");
        typed.departure_time = chrono::NaiveTime::from_hms_opt(8, 10, 0);
        let trip = trips::save_trip(&pool, None, &typed)
            .await
            .expect("test data");
        assert_eq!(
            pending(&pool).await.expect("test data")[0].duplicate_trip_id,
            Some(trip.id)
        );
        // Two hours later: another train.
        typed.departure_time = chrono::NaiveTime::from_hms_opt(10, 10, 0);
        typed.arrival_time = chrono::NaiveTime::from_hms_opt(12, 0, 0);
        trips::save_trip(&pool, Some(trip.id), &typed)
            .await
            .expect("test data");
        assert_eq!(
            pending(&pool).await.expect("test data")[0].duplicate_trip_id,
            None
        );
    }

    #[sqlx::test]
    async fn ignored_trip_can_come_back(pool: PgPool) {
        add_stations(&pool).await;
        queue(&pool, &file()).await.expect("test data");
        let id = pending(&pool).await.expect("test data")[0].id;
        ignore(&pool, id).await.expect("test data");
        assert!(accept(&pool, id, None).await.is_err());
        restore(&pool, id).await.expect("test data");
        assert_eq!(pending(&pool).await.expect("test data").len(), 3);
    }
}
