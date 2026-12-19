//! Real track of a trip when the very run is not known, and distance of every trip.
//!
//! Tracks come from Transitous, for today's timetable: a direct train, else a trip with
//! connections; the road for coaches. Without any of them, the distance is estimated.

use chrono::{DateTime, Datelike, Days, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::error::{AppError, AppResult};
use crate::models::family::{family, Family};
use crate::models::trip::Trip;
use crate::services::transitous::{read_cache, train_type, write_cache, Transitous};
use crate::services::trips::get_trip;

/// A route that does not exist today may come back with the next timetable.
const NOTHING_FOUND_DAYS: i32 = 7;

/// How much longer than the straight line a track can be, plus 15 km for short trips.
const MAX_DETOUR: f64 = 3.0;
/// With connections, a longer way is another route than the one taken.
const MAX_CONNECTION_DETOUR: f64 = 1.9;

#[derive(Debug, Deserialize)]
struct Plan {
    #[serde(default)]
    direct: Vec<PlanItinerary>,
    #[serde(default)]
    itineraries: Vec<PlanItinerary>,
}

#[derive(Debug, Deserialize)]
struct PlanItinerary {
    legs: Vec<PlanLeg>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanLeg {
    mode: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    agency_name: Option<String>,
    leg_geometry: PlanPolyline,
}

#[derive(Debug, Deserialize)]
struct PlanPolyline {
    points: String,
    precision: i32,
}

/// A route must start and end this close to the stations.
const MAX_GAP_KM: f64 = 5.0;

/// Longitude, latitude.
type Point = [f64; 2];

/// Route between two stations, as kept in the cache. No points: nothing was found.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Route {
    source: String,
    points: Vec<Point>,
}

#[derive(Debug, sqlx::FromRow)]
struct Ends {
    from_station_id: i64,
    to_station_id: i64,
    mode: String,
    train_type: Option<String>,
    track_source: String,
    from_lon: f64,
    from_lat: f64,
    to_lon: f64,
    to_lat: f64,
    straight_km: f64,
}

async fn ends(pool: &PgPool, trip_id: i64) -> AppResult<Ends> {
    sqlx::query_as(
        "SELECT tr.from_station_id, tr.to_station_id, tr.mode, tr.train_type, tr.track_source,
                ST_X(f.position::geometry) AS from_lon, ST_Y(f.position::geometry) AS from_lat,
                ST_X(t.position::geometry) AS to_lon, ST_Y(t.position::geometry) AS to_lat,
                ST_Distance(f.position, t.position) / 1000 AS straight_km
         FROM trips tr
         JOIN stations f ON f.id = tr.from_station_id
         JOIN stations t ON t.id = tr.to_station_id
         WHERE tr.id = $1",
    )
    .bind(trip_id)
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::NotFound)
}

/// Usual length of the tracks (or roads) compared with the straight line.
fn detour_factor(family: Family) -> f64 {
    match family {
        Family::HighSpeed => 1.15,
        Family::Regional => 1.3,
        Family::Night => 1.35,
        Family::Bus => 1.2,
    }
}

/// Sets the distance of a trip: typed by the user, else length of its track, else estimate.
pub async fn update_distance(pool: &PgPool, trip_id: i64) -> AppResult<()> {
    let trip = ends(pool, trip_id).await?;
    let factor = detour_factor(family(&trip.mode, trip.train_type.as_deref()));
    sqlx::query(
        "UPDATE trips SET distance_km = coalesce(distance_manual_km,
             CASE WHEN track_source = 'straight' THEN $2 ELSE ST_Length(track) / 1000 END)
         WHERE id = $1",
    )
    .bind(trip_id)
    .bind(trip.straight_km * factor)
    .execute(pool)
    .await?;
    Ok(())
}

/// Finds a real track for a trip that only has a straight line, and updates its distance.
/// Nothing found: the trip is marked as searched and keeps its estimate.
pub async fn find_track(
    pool: &PgPool,
    client: &Transitous,
    trip_id: i64,
    today: NaiveDate,
) -> AppResult<Trip> {
    let trip = ends(pool, trip_id).await?;
    if trip.track_source == "straight" {
        let route = route(pool, client, &trip, today).await?;
        if route.points.len() < 2 {
            sqlx::query("UPDATE trips SET track_searched_at = now() WHERE id = $1")
                .bind(trip_id)
                .execute(pool)
                .await?;
        } else {
            let line = serde_json::json!({ "type": "LineString", "coordinates": route.points });
            // The trip may have been edited during the search: then this track is not its own.
            sqlx::query(
                "UPDATE trips tr SET
                     track = ST_Simplify(ST_MakeLine(ARRAY[f.position::geometry,
                         ST_SetSRID(ST_GeomFromGeoJSON($2), 4326), t.position::geometry]),
                         0.0001)::geography,
                     track_source = $3, track_searched_at = now()
                 FROM stations f, stations t
                 WHERE tr.id = $1 AND f.id = tr.from_station_id AND t.id = tr.to_station_id
                   AND f.id = $4 AND t.id = $5 AND tr.mode = $6 AND tr.track_source = 'straight'",
            )
            .bind(trip_id)
            .bind(line.to_string())
            .bind(&route.source)
            .bind(trip.from_station_id)
            .bind(trip.to_station_id)
            .bind(&trip.mode)
            .execute(pool)
            .await?;
        }
        update_distance(pool, trip_id).await?;
    }
    get_trip(pool, trip_id).await
}

/// Route between the two stations of the trip, from the cache (either way) or Transitous.
async fn route(
    pool: &PgPool,
    client: &Transitous,
    trip: &Ends,
    today: NaiveDate,
) -> AppResult<Route> {
    let wanted = family(&trip.mode, trip.train_type.as_deref());
    let key = |a: i64, b: i64| format!("route:{a}:{b}:{wanted:?}");
    let there = key(trip.from_station_id, trip.to_station_id);
    let back = key(trip.to_station_id, trip.from_station_id);

    let _turn = client.turn().await;
    if let Some(known) = read_cache::<Route>(pool, &there, None).await? {
        if !known.points.is_empty() {
            return Ok(known);
        }
    }
    if let Some(mut known) = read_cache::<Route>(pool, &back, None).await? {
        if !known.points.is_empty() {
            known.points.reverse();
            return Ok(known);
        }
    }
    if let Some(nothing) = read_cache::<Route>(pool, &there, Some(NOTHING_FOUND_DAYS)).await? {
        return Ok(nothing);
    }
    let found = if wanted == Family::Bus {
        search_road(client, trip).await?
    } else {
        search_rail(pool, client, trip, wanted, today).await?
    }
    .unwrap_or_default();
    write_cache(pool, &there, &found).await?;
    Ok(found)
}

fn places(trip: &Ends) -> [(&'static str, String); 2] {
    [
        ("fromPlace", format!("{},{}", trip.from_lat, trip.from_lon)),
        ("toPlace", format!("{},{}", trip.to_lat, trip.to_lon)),
    ]
}

async fn search_road(client: &Transitous, trip: &Ends) -> AppResult<Option<Route>> {
    let mut query = places(trip).to_vec();
    query.extend([
        ("transitModes", String::new()),
        ("directModes", "CAR".into()),
        ("maxDirectTime", "86400".into()),
    ]);
    let Some(plan) = client.ask::<Plan>("/v6/plan", &query).await? else {
        return Ok(None);
    };
    Ok(shortest(plan.direct.iter(), trip, MAX_DETOUR, "road"))
}

async fn search_rail(
    pool: &PgPool,
    client: &Transitous,
    trip: &Ends,
    wanted: Family,
    today: NaiveDate,
) -> AppResult<Option<Route>> {
    // A whole ordinary day, from four in the morning: day trains and night trains.
    let start: DateTime<Utc> = sqlx::query_scalar(
        "SELECT ($1::date + time '04:00') AT TIME ZONE coalesce(time_zone, 'Europe/Paris')
         FROM stations WHERE id = $2",
    )
    .bind(next_tuesday(today))
    .bind(trip.from_station_id)
    .fetch_one(pool)
    .await?;
    for (transfers, max_detour, source) in [
        ("0", MAX_DETOUR, "direct"),
        ("3", MAX_CONNECTION_DETOUR, "connection"),
    ] {
        let mut query = places(trip).to_vec();
        query.extend([
            ("time", start.to_rfc3339_opts(SecondsFormat::Secs, true)),
            ("searchWindow", "72000".into()),
            ("numItineraries", "3".into()),
            ("maxTransfers", transfers.into()),
            ("transitModes", "RAIL".into()),
            ("directModes", String::new()),
            ("maxPreTransitTime", "900".into()),
            ("maxPostTransitTime", "900".into()),
        ]);
        let Some(plan) = client.ask::<Plan>("/v6/plan", &query).await? else {
            continue;
        };
        let same_family = plan
            .itineraries
            .iter()
            .filter(|i| i.legs.iter().any(|l| leg_family(l) == Some(wanted)));
        let found = shortest(same_family, trip, max_detour, source)
            .or_else(|| shortest(plan.itineraries.iter(), trip, max_detour, source));
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

fn leg_family(leg: &PlanLeg) -> Option<Family> {
    if leg.mode == "WALK" {
        return None;
    }
    let found = train_type(
        &leg.mode,
        leg.display_name.as_deref().unwrap_or(""),
        leg.agency_name.as_deref().unwrap_or(""),
    );
    Some(family("train", found))
}

/// Shortest believable itinerary. Walks are left out: the gaps they leave are drawn straight.
fn shortest<'a>(
    itineraries: impl Iterator<Item = &'a PlanItinerary>,
    trip: &Ends,
    max_detour: f64,
    source: &str,
) -> Option<Route> {
    itineraries
        .filter_map(|itinerary| {
            let points: Vec<Point> = itinerary
                .legs
                .iter()
                .filter(|leg| leg.mode != "WALK")
                .map(|leg| decode_polyline(&leg.leg_geometry.points, leg.leg_geometry.precision))
                .collect::<Option<Vec<_>>>()?
                .concat();
            let km: f64 = points.windows(2).map(|w| km_between(w[0], w[1])).sum();
            let (first, last) = (*points.first()?, *points.last()?);
            (km_between(first, [trip.from_lon, trip.from_lat]) <= MAX_GAP_KM
                && km_between(last, [trip.to_lon, trip.to_lat]) <= MAX_GAP_KM
                && km >= trip.straight_km * 0.9 - 5.0
                && km <= trip.straight_km * max_detour + 15.0)
                .then_some((km, points))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, points)| Route {
            source: source.to_owned(),
            points,
        })
}

fn next_tuesday(today: NaiveDate) -> NaiveDate {
    let shift = (8 - today.weekday().num_days_from_monday()) % 7;
    let shift = if shift == 0 { 7 } else { shift };
    today
        .checked_add_days(Days::new(shift.into()))
        .unwrap_or(today)
}

fn km_between(a: Point, b: Point) -> f64 {
    let (lat_a, lat_b) = (a[1].to_radians(), b[1].to_radians());
    let half = |x: f64| (x / 2.0).sin().powi(2);
    let h = half(lat_b - lat_a) + lat_a.cos() * lat_b.cos() * half((b[0] - a[0]).to_radians());
    2.0 * 6371.0 * h.sqrt().min(1.0).asin()
}

/// Google encoded polyline. None when the text is damaged.
fn decode_polyline(text: &str, precision: i32) -> Option<Vec<Point>> {
    let scale = 10_f64.powi(precision);
    let mut bytes = text.bytes();
    let mut next = || -> Option<Option<i64>> {
        let (mut value, mut shift) = (0_i64, 0);
        loop {
            let Some(byte) = bytes.next() else {
                return (shift == 0).then_some(None);
            };
            let chunk = i64::from(byte.checked_sub(63)?);
            value |= (chunk & 31).checked_shl(shift)?;
            shift += 5;
            if chunk < 32 {
                return Some(Some(if value & 1 == 1 {
                    !(value >> 1)
                } else {
                    value >> 1
                }));
            }
            if shift > 40 {
                return None;
            }
        }
    };
    let (mut lat, mut lon) = (0_i64, 0_i64);
    let mut points = Vec::new();
    while let Some(step) = next()? {
        lat += step;
        lon += next()??;
        let point = [lon as f64 / scale, lat as f64 / scale];
        if !(-180.0..=180.0).contains(&point[0]) || !(-90.0..=90.0).contains(&point[1]) {
            return None;
        }
        points.push(point);
    }
    Some(points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::trip::TripInput;
    use crate::services::transitous::tests::{add_stations, planner};
    use crate::services::trips::save_trip;
    use std::sync::atomic::Ordering;

    const DIRECT: &str = include_str!("fixtures/transitous_plan_direct.json");
    const CONNECTION: &str = include_str!("fixtures/transitous_plan_connection.json");
    const ROAD: &str = include_str!("fixtures/transitous_plan_road.json");
    const NOTHING: &str = r#"{"direct":[],"itineraries":[]}"#;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("date")
    }

    fn input(from: i64, to: i64, mode: &str, train_type: &str) -> TripInput {
        TripInput {
            journey_id: None,
            from_station_id: from,
            to_station_id: to,
            departure_date: date("2024-04-15"),
            departure_time: None,
            arrival_date: None,
            arrival_time: None,
            mode: mode.into(),
            train_type: Some(train_type.into()),
            operator: None,
            number: None,
            price_cents: None,
            note: None,
            track_ref: None,
            distance_manual_km: None,
        }
    }

    async fn saved(pool: &PgPool, input: &TripInput) -> Trip {
        save_trip(pool, None, input).await.expect("save")
    }

    async fn station(pool: &PgPool, name: &str, lon: f64, lat: f64) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ($1, 'train', ST_MakePoint($2, $3)::geography, 'FR', 'Europe/Paris', 'test', $1)
             RETURNING id",
        )
        .bind(name)
        .bind(lon)
        .bind(lat)
        .fetch_one(pool)
        .await
        .expect("station")
    }

    #[sqlx::test]
    async fn a_direct_train_gives_the_track_both_ways_with_one_call(pool: PgPool) {
        let ids = add_stations(&pool).await;
        let (client, calls) = planner(DIRECT, NOTHING, NOTHING).await;
        let today = date("2026-12-19");

        let trip = saved(&pool, &input(ids[0], ids[3], "train", "TGV INOUI")).await;
        assert!(trip.distance_estimated);
        let km = trip.distance_km.expect("distance");
        assert!((750.0..765.0).contains(&km), "658 km x 1.15: {km}");

        let trip = find_track(&pool, &client, trip.id, today)
            .await
            .expect("track");
        assert_eq!(trip.track_source, "direct");
        assert!(!trip.distance_estimated);
        let km = trip.distance_km.expect("distance");
        assert!((700.0..755.0).contains(&km), "{km}");

        let back = saved(&pool, &input(ids[3], ids[0], "train", "Ouigo")).await;
        let back = find_track(&pool, &client, back.id, today)
            .await
            .expect("track");
        assert_eq!(back.track_source, "direct");
        let difference = back.distance_km.expect("distance") - km;
        assert!(difference.abs() < 1.0, "{difference}");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[sqlx::test]
    async fn connections_and_roads_are_the_fallbacks(pool: PgPool) {
        let bordeaux = station(&pool, "Bordeaux", -0.5560, 44.8264).await;
        let lyon = station(&pool, "Lyon", 4.8597, 45.7605).await;
        let geneva = station(&pool, "Genève", 6.1424, 46.2102).await;
        let (client, calls) = planner(NOTHING, CONNECTION, ROAD).await;
        let today = date("2026-12-19");

        let trip = saved(&pool, &input(bordeaux, lyon, "train", "Intercités")).await;
        let trip = find_track(&pool, &client, trip.id, today)
            .await
            .expect("track");
        assert_eq!(trip.track_source, "connection");
        let km = trip.distance_km.expect("distance");
        assert!(
            (740.0..830.0).contains(&km),
            "shortest way, not Paris: {km}"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        let coach = saved(&pool, &input(lyon, geneva, "bus", "FlixBus")).await;
        let coach = find_track(&pool, &client, coach.id, today)
            .await
            .expect("track");
        assert_eq!(coach.track_source, "road");
        let km = coach.distance_km.expect("distance");
        assert!((125.0..155.0).contains(&km), "{km}");

        // The same answer does not fit a trip between other stations.
        let dijon = station(&pool, "Dijon", 5.0272, 47.3234).await;
        let other = saved(&pool, &input(dijon, geneva, "bus", "FlixBus")).await;
        let other = find_track(&pool, &client, other.id, today)
            .await
            .expect("search");
        assert_eq!(other.track_source, "straight");
    }

    #[sqlx::test]
    async fn without_any_track_the_distance_is_estimated_or_typed(pool: PgPool) {
        let ids = add_stations(&pool).await;
        let (client, calls) = planner(NOTHING, NOTHING, NOTHING).await;
        let today = date("2026-12-19");
        let mut i = input(ids[0], ids[3], "train", "TER");
        let trip = saved(&pool, &i).await;
        assert!(!trip.track_searched);
        for _ in 0..2 {
            let trip = find_track(&pool, &client, trip.id, today)
                .await
                .expect("search");
            assert_eq!(trip.track_source, "straight");
            assert!(trip.track_searched && trip.distance_estimated);
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "not asked again for a while"
        );

        i.distance_manual_km = Some(812.0);
        let typed = save_trip(&pool, Some(trip.id), &i).await.expect("update");
        assert_eq!(typed.distance_km, Some(812.0));
        assert!(!typed.distance_estimated);
        i.distance_manual_km = Some(-1.0);
        assert!(matches!(
            save_trip(&pool, Some(trip.id), &i).await,
            Err(AppError::BadRequest(_))
        ));
    }

    #[test]
    fn polylines_are_decoded() {
        // Example of the format's documentation.
        let points = decode_polyline("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5).expect("points");
        assert_eq!(
            points,
            [[-120.2, 38.5], [-120.95, 40.7], [-126.453, 43.252]]
        );
        assert_eq!(decode_polyline("", 6), Some(Vec::new()));
        assert_eq!(decode_polyline("_p~iF", 5), None, "latitude alone");
        assert_eq!(decode_polyline("_p~i", 5), None, "cut in the middle");
    }

    #[test]
    fn searches_use_an_ordinary_day() {
        assert_eq!(next_tuesday(date("2026-12-19")), date("2026-12-22"));
        assert_eq!(next_tuesday(date("2026-12-22")), date("2026-12-29"));
    }
}
