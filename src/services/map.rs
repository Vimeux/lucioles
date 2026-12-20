//! Data for the map: trips as GeoJSON lines, visited stations as points.

use serde_json::{json, Value};
use sqlx::PgPool;

use crate::error::AppResult;
use crate::models::family::family;

/// Track points every ~50 km along the great circle: long straight trips draw a gentle arc.
const SEGMENT_METERS: f64 = 50_000.0;
/// Real tracks are lightened for the map (~30 m, invisible at the closest zoom we use).
const MAP_TOLERANCE_DEGREES: f64 = 0.0003;

#[derive(Debug, sqlx::FromRow)]
struct TripRow {
    id: i64,
    from_station_id: i64,
    to_station_id: i64,
    mode: String,
    train_type: Option<String>,
    number: Option<String>,
    departure_date: String,
    from_name: String,
    to_name: String,
    pair_count: i64,
    distance_km: f64,
    distance_estimated: bool,
    geometry: String,
}

#[derive(Debug, sqlx::FromRow)]
struct StationRow {
    id: i64,
    name: String,
    kind: String,
    visits: i64,
    first_departure_date: String,
    longitude: f64,
    latitude: f64,
}

fn collection(features: Vec<Value>) -> Value {
    json!({ "type": "FeatureCollection", "features": features })
}

/// `{ trips, stations }`, two GeoJSON feature collections. Trips are in chronological order
/// (the map lights them up one by one); `pair_count` is the number of trips between the same
/// two stations, in either direction.
pub async fn map_data(pool: &PgPool) -> AppResult<Value> {
    let trips: Vec<TripRow> = sqlx::query_as(
        "SELECT tr.id, tr.from_station_id, tr.to_station_id, tr.mode, tr.train_type, tr.number,
                to_char(tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'),
                        'YYYY-MM-DD') AS departure_date,
                f.name AS from_name, t.name AS to_name,
                count(*) OVER (PARTITION BY least(tr.from_station_id, tr.to_station_id),
                                            greatest(tr.from_station_id, tr.to_station_id))
                    AS pair_count,
                coalesce(tr.distance_km, 0) AS distance_km,
                (tr.track_source = 'straight' AND tr.distance_manual_km IS NULL)
                    AS distance_estimated,
                ST_AsGeoJSON(CASE WHEN tr.track_source = 'straight'
                    THEN ST_Segmentize(tr.track, $1)
                    ELSE ST_Simplify(tr.track::geometry, $2)::geography END, 4) AS geometry
         FROM trips tr
         JOIN stations f ON f.id = tr.from_station_id
         JOIN stations t ON t.id = tr.to_station_id
         WHERE tr.track IS NOT NULL
         ORDER BY tr.departed_at, tr.id",
    )
    .bind(SEGMENT_METERS)
    .bind(MAP_TOLERANCE_DEGREES)
    .fetch_all(pool)
    .await?;

    let stations: Vec<StationRow> = sqlx::query_as(
        "WITH stops AS (
             SELECT from_station_id AS station_id, departed_at FROM trips
             UNION ALL
             SELECT to_station_id, departed_at FROM trips)
         SELECT s.id, s.name, s.kind, count(*) AS visits,
                to_char(min(stops.departed_at) AT TIME ZONE coalesce(s.time_zone, 'Europe/Paris'),
                        'YYYY-MM-DD') AS first_departure_date,
                ST_X(s.position::geometry) AS longitude, ST_Y(s.position::geometry) AS latitude
         FROM stops JOIN stations s ON s.id = stops.station_id
         GROUP BY s.id
         ORDER BY min(stops.departed_at), count(*) DESC, s.id",
    )
    .fetch_all(pool)
    .await?;

    let trip_features = trips
        .into_iter()
        .map(|t| {
            let geometry: Value = serde_json::from_str(&t.geometry)?;
            Ok(json!({
                "type": "Feature",
                "id": t.id,
                "geometry": geometry,
                "properties": {
                    "id": t.id,
                    "from_id": t.from_station_id,
                    "to_id": t.to_station_id,
                    "family": family(&t.mode, t.train_type.as_deref()),
                    "mode": t.mode,
                    "train_type": t.train_type,
                    "number": t.number,
                    "date": t.departure_date,
                    "from": t.from_name,
                    "to": t.to_name,
                    "pair_count": t.pair_count,
                    "km": t.distance_km,
                    "km_estimated": t.distance_estimated,
                },
            }))
        })
        .collect::<Result<Vec<_>, serde_json::Error>>()
        .map_err(anyhow::Error::from)?;

    let station_features = stations
        .into_iter()
        .map(|s| {
            json!({
                "type": "Feature",
                "id": s.id,
                "geometry": { "type": "Point", "coordinates": [s.longitude, s.latitude] },
                "properties": {
                    "id": s.id,
                    "name": s.name,
                    "kind": s.kind,
                    "visits": s.visits,
                    "first_date": s.first_departure_date,
                    // Spreads the twinkling of the stations over three rhythms.
                    "phase": s.id % 3,
                },
            })
        })
        .collect();

    Ok(json!({
        "trips": collection(trip_features),
        "stations": collection(station_features),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::trip::TripInput;
    use crate::services::trips::save_trip;
    use chrono::{NaiveDate, NaiveTime};

    fn trip(from: i64, to: i64, date: &str, train_type: &str) -> TripInput {
        TripInput {
            journey_id: None,
            from_station_id: from,
            to_station_id: to,
            departure_date: NaiveDate::parse_from_str(date, "%Y-%m-%d").expect("date"),
            departure_time: Some(NaiveTime::from_hms_opt(10, 0, 0).expect("time")),
            arrival_date: None,
            arrival_time: None,
            mode: "train".into(),
            train_type: Some(train_type.into()),
            operator: None,
            number: None,
            price_cents: None,
            note: None,
            track_ref: None,
            distance_manual_km: None,
        }
    }

    #[sqlx::test]
    async fn trips_are_chronological_with_pair_counts_and_arcs(pool: PgPool) {
        let ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ('Paris', 'train', ST_MakePoint(2.3735, 48.8449)::geography, 'FR',
                     'Europe/Paris', 'test', 'p'),
                    ('Marseille', 'train', ST_MakePoint(5.3803, 43.3027)::geography, 'FR',
                     'Europe/Paris', 'test', 'm'),
                    ('Lyon', 'train', ST_MakePoint(4.8594, 45.7606)::geography, 'FR',
                     'Europe/Paris', 'test', 'l')
             RETURNING id",
        )
        .fetch_all(&pool)
        .await
        .expect("stations");
        let (paris, marseille, lyon) = (ids[0], ids[1], ids[2]);
        // Inserted out of order on purpose.
        save_trip(
            &pool,
            None,
            &trip(marseille, paris, "2026-03-02", "TGV INOUI"),
        )
        .await
        .expect("trip");
        save_trip(&pool, None, &trip(paris, marseille, "2026-03-01", "Ouigo"))
            .await
            .expect("trip");
        save_trip(&pool, None, &trip(paris, lyon, "2026-04-10", "Nuit"))
            .await
            .expect("trip");

        let data = map_data(&pool).await.expect("map data");
        let trips = data["trips"]["features"].as_array().expect("trips");
        let dates: Vec<&str> = trips
            .iter()
            .map(|f| f["properties"]["date"].as_str().expect("date"))
            .collect();
        assert_eq!(dates, ["2026-03-01", "2026-03-02", "2026-04-10"]);
        let counts: Vec<i64> = trips
            .iter()
            .map(|f| f["properties"]["pair_count"].as_i64().expect("count"))
            .collect();
        assert_eq!(
            counts,
            [2, 2, 1],
            "Paris-Marseille counted in both directions"
        );
        assert_eq!(trips[2]["properties"]["family"], "night");
        assert!(trips[0]["properties"]["km"].as_f64().expect("km") > 600.0);
        assert_eq!(trips[0]["properties"]["km_estimated"], true);
        // ~660 km cut every 50 km: more than two points.
        let points = trips[0]["geometry"]["coordinates"]
            .as_array()
            .expect("line")
            .len();
        assert!(points > 10, "{points} points");

        let stations = data["stations"]["features"].as_array().expect("stations");
        let visits: Vec<(&str, i64)> = stations
            .iter()
            .map(|f| {
                (
                    f["properties"]["name"].as_str().expect("name"),
                    f["properties"]["visits"].as_i64().expect("visits"),
                )
            })
            .collect();
        assert_eq!(visits, [("Paris", 3), ("Marseille", 2), ("Lyon", 1)]);
    }
}
