//! Countries and regions: visited (got on or off there) or only crossed by a real track.
//!
//! Outlines come from Natural Earth (public domain), prepared by `dev/territories.py`.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::error::AppResult;

const OUTLINES: &str = include_str!("../data/territories.json");
/// Outlines are simplified: below this, a track may just be following a border.
const MIN_CROSSED_KM: f64 = 2.0;
/// A station this far from every territory belongs to none.
const MAX_STATION_GAP_METERS: f64 = 30_000.0;
/// The country written on the station wins over an outline that is slightly off.
const BORDER_GAP_METERS: f64 = 10_000.0;

#[derive(Debug, Deserialize)]
struct Outline {
    kind: String,
    country: String,
    code: String,
    name: String,
    geometry: Value,
}

#[derive(Debug, Default, Deserialize)]
pub struct TerritoryFilter {
    pub year: Option<i32>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Territory {
    pub kind: String,
    pub code: String,
    pub country: String,
    pub name: String,
    pub visited: bool,
    pub distance_km: f64,
    /// Trips that stopped there or crossed it.
    pub trips: i64,
}

#[derive(Debug, Serialize)]
pub struct Territories {
    pub countries: Vec<Territory>,
    pub regions: Vec<Territory>,
    /// Number of French regions on the map.
    pub french_regions: i64,
}

/// Loads the outlines that come with the app, when they are new.
pub async fn load(pool: &PgPool) -> anyhow::Result<()> {
    let mut hasher = DefaultHasher::new();
    OUTLINES.hash(&mut hasher);
    let version = format!("{:x}", hasher.finish());
    let mut tx = pool.begin().await?;
    let known: Option<String> =
        sqlx::query_scalar("SELECT version FROM data_versions WHERE name = 'territories'")
            .fetch_optional(&mut *tx)
            .await?;
    if known.as_ref() == Some(&version) {
        return Ok(());
    }
    let outlines: Vec<Outline> = serde_json::from_str(OUTLINES)?;
    sqlx::query("DELETE FROM territories")
        .execute(&mut *tx)
        .await?;
    for outline in &outlines {
        sqlx::query(
            "INSERT INTO territories (kind, country, code, name, geom)
             VALUES ($1, $2, $3, $4, ST_Multi(ST_CollectionExtract(ST_MakeValid(
                 ST_SetSRID(ST_GeomFromGeoJSON($5), 4326)), 3))::geography)",
        )
        .bind(&outline.kind)
        .bind(&outline.country)
        .bind(&outline.code)
        .bind(&outline.name)
        .bind(outline.geometry.to_string())
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE trips SET territories_ready = false WHERE territories_ready")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO data_versions (name, version) VALUES ('territories', $1)
         ON CONFLICT (name) DO UPDATE SET version = excluded.version",
    )
    .bind(&version)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(count = outlines.len(), "territories loaded");
    Ok(())
}

/// Computes the territories of new and modified trips. To call before reading them.
pub async fn refresh(pool: &PgPool) -> AppResult<()> {
    let stale: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM trips WHERE NOT territories_ready ORDER BY id")
            .fetch_all(pool)
            .await?;
    for trip_id in stale {
        let mut tx = pool.begin().await?;
        // Locked: the track cannot change meanwhile, and two readers do not do it twice.
        let locked: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM trips WHERE id = $1 AND NOT territories_ready FOR UPDATE",
        )
        .bind(trip_id)
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            continue;
        }
        sqlx::query("DELETE FROM trip_territories WHERE trip_id = $1")
            .bind(trip_id)
            .execute(&mut *tx)
            .await?;
        // A straight line crosses the wrong places: only the two ends count then.
        sqlx::query(
            "WITH trip AS (
                 SELECT tr.track::geometry AS track, tr.track_source <> 'straight' AS real,
                        ARRAY[tr.from_station_id, tr.to_station_id] AS stations
                 FROM trips tr WHERE tr.id = $1),
             home AS (
                 SELECT DISTINCT r.code, r.country
                 FROM trip JOIN stations s ON s.id = ANY (trip.stations)
                 CROSS JOIN LATERAL (
                     SELECT t.code, t.country FROM territories t
                     WHERE t.kind = 'region' AND ST_DWithin(t.geom, s.position, $2)
                     ORDER BY t.country IS NOT DISTINCT FROM s.country
                                  AND ST_DWithin(t.geom, s.position, $3) DESC,
                              ST_Distance(t.geom, s.position), t.code
                     LIMIT 1) AS r),
             touched AS (
                 SELECT t.id, t.kind,
                        CASE t.kind WHEN 'region' THEN t.code IN (SELECT code FROM home)
                                    ELSE t.code IN (SELECT country FROM home) END AS visited,
                        trip.real,
                        coalesce(ST_Length(ST_Intersection(trip.track, t.geom::geometry)::geography)
                                 / 1000, 0) AS km
                 FROM territories t, trip
                 WHERE ST_Intersects(trip.track, t.geom::geometry)
                    OR (t.kind = 'region' AND t.code IN (SELECT code FROM home))
                    OR (t.kind = 'country' AND t.code IN (SELECT country FROM home))),
             kept AS (
                 -- Never zero: a trip always shares its distance between its territories.
                 SELECT id, kind, visited, greatest(km, 0.001) AS km FROM touched
                 WHERE visited OR (real AND km >= $4))
             INSERT INTO trip_territories (trip_id, territory_id, visited, share)
             SELECT $1, id, visited, km / sum(km) OVER (PARTITION BY kind) FROM kept",
        )
        .bind(trip_id)
        .bind(MAX_STATION_GAP_METERS)
        .bind(BORDER_GAP_METERS)
        .bind(MIN_CROSSED_KM)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE trips SET territories_ready = true WHERE id = $1")
            .bind(trip_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

/// Territories of the trips (of one year), visited ones first, then by distance.
pub async fn list(pool: &PgPool, filter: &TerritoryFilter) -> AppResult<Territories> {
    refresh(pool).await?;
    let all: Vec<Territory> = sqlx::query_as(
        "SELECT t.kind, t.code, t.country, t.name, bool_or(tt.visited) AS visited,
                sum(tt.share * coalesce(tr.distance_km, 0))::float8 AS distance_km,
                count(*) AS trips
         FROM trip_territories tt
         JOIN territories t ON t.id = tt.territory_id
         JOIN trips tr ON tr.id = tt.trip_id
         JOIN stations f ON f.id = tr.from_station_id
         WHERE $1::int IS NULL OR extract(year FROM
             tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'))::int = $1
         GROUP BY t.id
         ORDER BY visited DESC, distance_km DESC, t.name",
    )
    .bind(filter.year)
    .fetch_all(pool)
    .await?;
    let french_regions = sqlx::query_scalar(
        "SELECT count(*) FROM territories WHERE kind = 'region' AND country = 'FR'",
    )
    .fetch_one(pool)
    .await?;
    let (countries, regions) = all.into_iter().partition(|t| t.kind == "country");
    Ok(Territories {
        countries,
        regions,
        french_regions,
    })
}

/// Regions to light up on the map, with the trips that stopped there or crossed them: the map
/// applies its own filters.
pub async fn map(pool: &PgPool) -> AppResult<Value> {
    refresh(pool).await?;
    let features: Vec<Value> = sqlx::query_scalar(
        "SELECT json_build_object('type', 'Feature',
                    'geometry', ST_AsGeoJSON(t.geom, 3)::json,
                    'properties', json_build_object('code', t.code, 'name', t.name,
                        'country', t.country,
                        'visited_by', coalesce(json_agg(tt.trip_id) FILTER (WHERE tt.visited), '[]'),
                        'crossed_by', coalesce(json_agg(tt.trip_id) FILTER (WHERE NOT tt.visited),
                                               '[]')))
         FROM territories t JOIN trip_territories tt ON tt.territory_id = t.id
         WHERE t.kind = 'region'
         GROUP BY t.id ORDER BY t.code",
    )
    .fetch_all(pool)
    .await?;
    Ok(json!({ "type": "FeatureCollection", "features": features }))
}

/// Every country, very simplified: background of the maps drawn by the app itself.
/// Outer rings only: holes are slivers between merged regions, or enclaves drawn on their own.
pub async fn outlines(pool: &PgPool) -> AppResult<Value> {
    let features: Vec<Value> = sqlx::query_scalar(
        "SELECT json_build_object('type', 'Feature', 'geometry',
                    ST_AsGeoJSON(ST_SimplifyPreserveTopology(
                        ST_Collect(ST_MakePolygon(ST_ExteriorRing(part.geom))), 0.04), 2)::json,
                    'properties', json_build_object('code', code))
         FROM territories, LATERAL ST_Dump(territories.geom::geometry) AS part
         WHERE kind = 'country' GROUP BY territories.id, code ORDER BY code",
    )
    .fetch_all(pool)
    .await?;
    Ok(json!({ "type": "FeatureCollection", "features": features }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test]
    async fn outlines_have_no_holes(pool: PgPool) {
        load(&pool).await.expect("load");
        let outlines = outlines(&pool).await.expect("outlines");
        let features = outlines["features"].as_array().expect("features");
        assert!(features.len() > 40);
        for feature in features {
            let coordinates = feature["geometry"]["coordinates"].as_array();
            let coordinates = coordinates.expect("coordinates");
            // Rings of a lone polygon, or of each polygon.
            if feature["geometry"]["type"] == "Polygon" {
                assert_eq!(coordinates.len(), 1);
            } else {
                for polygon in coordinates {
                    assert_eq!(polygon.as_array().map(Vec::len), Some(1));
                }
            }
        }
    }

    async fn station(pool: &PgPool, name: &str, country: &str, lon: f64, lat: f64) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO stations (name, kind, position, country, time_zone, source)
             VALUES ($1, 'train', ST_MakePoint($2, $3)::geography, $4, 'Europe/Paris', 'manual')
             RETURNING id",
        )
        .bind(name)
        .bind(lon)
        .bind(lat)
        .bind(country)
        .fetch_one(pool)
        .await
        .expect("station")
    }

    /// `via`: points of a real track between the two stations.
    async fn trip(pool: &PgPool, from: i64, to: i64, date: &str, via: Option<&str>) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO trips (from_station_id, to_station_id, departed_at, mode, distance_km,
                                track, track_source)
             SELECT f.id, t.id, $3::timestamptz, 'train', 1000,
                    ST_MakeLine(ARRAY[f.position::geometry, ST_GeomFromText($4, 4326),
                                      t.position::geometry])::geography,
                    CASE WHEN $4 IS NULL THEN 'straight' ELSE 'direct' END
             FROM stations f, stations t WHERE f.id = $1 AND t.id = $2 RETURNING id",
        )
        .bind(from)
        .bind(to)
        .bind(date)
        .bind(via)
        .fetch_one(pool)
        .await
        .expect("trip")
    }

    fn names(list: &[Territory], visited: bool) -> Vec<&str> {
        let mut names: Vec<&str> = list
            .iter()
            .filter(|t| t.visited == visited)
            .map(|t| t.name.as_str())
            .collect();
        names.sort_unstable();
        names
    }

    #[sqlx::test]
    async fn outlines_load_once(pool: PgPool) {
        load(&pool).await.expect("load");
        let first: i64 = sqlx::query_scalar("SELECT max(id) FROM territories")
            .fetch_one(&pool)
            .await
            .expect("id");
        load(&pool).await.expect("load again");
        let second: i64 = sqlx::query_scalar("SELECT max(id) FROM territories")
            .fetch_one(&pool)
            .await
            .expect("id");
        assert_eq!(first, second);
        let list = list(&pool, &TerritoryFilter::default())
            .await
            .expect("list");
        assert_eq!(list.french_regions, 13);
        assert!(list.countries.is_empty());
    }

    #[sqlx::test]
    async fn real_track_crosses_and_straight_line_does_not(pool: PgPool) {
        load(&pool).await.expect("load");
        let paris = station(&pool, "Paris", "FR", 2.359, 48.877).await;
        let vienna = station(&pool, "Wien", "AT", 16.376, 48.185).await;
        let straight = trip(&pool, paris, vienna, "2024-05-25T18:00:00Z", None).await;
        let all = TerritoryFilter::default();
        let before = list(&pool, &all).await.expect("list");
        assert_eq!(names(&before.countries, true), ["Autriche", "France"]);
        assert!(names(&before.countries, false).is_empty());
        assert_eq!(names(&before.regions, true), ["Vienne", "Île-de-France"]);

        // The real track is found later: the territories follow.
        sqlx::query(
            "UPDATE trips SET track_source = 'direct', track = ST_GeomFromText(
                 'LINESTRING(2.359 48.877, 7.73 48.58, 11.56 48.14, 16.376 48.185)', 4326)::geography
             WHERE id = $1",
        )
        .bind(straight)
        .execute(&pool)
        .await
        .expect("update");
        let after = list(&pool, &all).await.expect("list");
        assert_eq!(names(&after.countries, false), ["Allemagne"]);
        assert!(names(&after.regions, false).contains(&"Bavière"));
        let total: f64 = after.countries.iter().map(|c| c.distance_km).sum();
        assert!((total - 1000.0).abs() < 0.01, "{total}");
        let other = list(&pool, &TerritoryFilter { year: Some(2023) })
            .await
            .expect("list");
        assert!(other.countries.is_empty());
    }

    #[sqlx::test]
    async fn border_station_keeps_its_country(pool: PgPool) {
        load(&pool).await.expect("load");
        // Wissembourg and Kehl, a few hundred metres to a few kilometres from the border.
        let a = station(&pool, "Wissembourg", "FR", 7.951, 49.032).await;
        let b = station(&pool, "Kehl", "DE", 7.807, 48.576).await;
        trip(
            &pool,
            a,
            b,
            "2024-05-25T18:00:00Z",
            Some("POINT(7.74 48.6)"),
        )
        .await;
        let list = list(&pool, &TerritoryFilter::default())
            .await
            .expect("list");
        assert_eq!(names(&list.regions, true), ["Bade-Wurtemberg", "Grand Est"]);
    }

    #[sqlx::test]
    async fn map_tells_which_trips_lit_a_region(pool: PgPool) {
        load(&pool).await.expect("load");
        let nantes = station(&pool, "Nantes", "FR", -1.542, 47.217).await;
        let angers = station(&pool, "Angers", "FR", -0.556, 47.464).await;
        let id = trip(&pool, nantes, angers, "2024-05-25T18:00:00Z", None).await;
        let map = map(&pool).await.expect("map");
        assert_eq!(map["features"].as_array().expect("array").len(), 1);
        let region = &map["features"][0]["properties"];
        assert_eq!(region["name"], "Pays de la Loire");
        assert_eq!(region["visited_by"], json!([id]));
    }
}
