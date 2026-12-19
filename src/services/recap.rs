//! Yearly recap: the statistics of the year, its highlights and the badges it lit.

use serde::Serialize;
use sqlx::PgPool;

use crate::error::{AppError, AppResult};
use crate::services::badges::{self, Badge};
use crate::services::stats::{self, Stats, StatsFilter};
use crate::services::territories::{self, TerritoryFilter};

/// Trips of the year `$1`, with their local departure.
const YEAR_TRIPS: &str = "
    SELECT tr.*, f.name AS from_name, t.name AS to_name,
           f.country AS from_country, t.country AS to_country,
           to_char(local.departure, 'YYYY-MM-DD') AS departure_date
    FROM trips tr
    JOIN stations f ON f.id = tr.from_station_id
    JOIN stations t ON t.id = tr.to_station_id
    CROSS JOIN LATERAL (
        SELECT tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris') AS departure
    ) AS local
    WHERE extract(year FROM local.departure)::int = $1";

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Highlight {
    pub id: i64,
    pub from_name: String,
    pub from_country: Option<String>,
    pub to_name: String,
    pub to_country: Option<String>,
    pub departure_date: String,
    pub distance_km: Option<f64>,
    pub distance_estimated: bool,
    /// Exact duration, when both times are known.
    pub duration_minutes: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TopStation {
    pub name: String,
    pub country: Option<String>,
    pub visits: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TopLine {
    pub a: String,
    pub b: String,
    pub trips: i64,
}

#[derive(Debug, Serialize)]
pub struct VisitedCountry {
    pub code: String,
    pub name: String,
    /// Never visited before this year.
    pub first_time: bool,
}

#[derive(Debug, Serialize)]
pub struct Recap {
    pub year: i32,
    /// The year is not over yet.
    pub ongoing: bool,
    pub stats: Stats,
    /// Distance of the year before, when it has trips.
    pub previous_km: Option<f64>,
    pub countries: Vec<VisitedCountry>,
    pub regions: usize,
    pub farthest: Option<Highlight>,
    pub longest: Option<Highlight>,
    pub station: Option<TopStation>,
    /// Only a line taken several times.
    pub line: Option<TopLine>,
    pub badges: Vec<Badge>,
}

// Dynamic SQL here only joins constants of this file: never user input.
async fn highlight(pool: &PgPool, year: i32, order: &'static str) -> AppResult<Option<Highlight>> {
    let sql = format!(
        "SELECT id, from_name, from_country, to_name, to_country, departure_date,
                distance_km::float8 AS distance_km,
                distance_manual_km IS NULL AND track_source = 'straight' AS distance_estimated,
                (extract(epoch FROM arrived_at - departed_at) / 60)::bigint AS duration_minutes
         FROM ({YEAR_TRIPS}) AS trip WHERE {order} IS NOT NULL
         ORDER BY {order} DESC, departed_at LIMIT 1"
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(year)
        .fetch_optional(pool)
        .await?)
}

pub async fn recap(pool: &PgPool, year: i32) -> AppResult<Recap> {
    let of_year = |year| StatsFilter {
        year: Some(year),
        mode: None,
    };
    let year_stats = stats::stats(pool, &of_year(year)).await?;
    if year_stats.trips == 0 {
        return Err(AppError::NotFound);
    }
    let previous = stats::stats(pool, &of_year(year - 1)).await?;
    let ongoing: bool = sqlx::query_scalar(
        "SELECT extract(year FROM now() AT TIME ZONE 'Europe/Paris')::int <= $1",
    )
    .bind(year)
    .fetch_one(pool)
    .await?;

    let territories = territories::list(pool, &TerritoryFilter { year: Some(year) }).await?;
    let known: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT t.code FROM trip_territories tt
         JOIN territories t ON t.id = tt.territory_id
         JOIN trips tr ON tr.id = tt.trip_id
         JOIN stations f ON f.id = tr.from_station_id
         WHERE tt.visited AND t.kind = 'country' AND extract(year FROM
             tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris'))::int < $1",
    )
    .bind(year)
    .fetch_all(pool)
    .await?;
    let countries = territories
        .countries
        .into_iter()
        .filter(|c| c.visited)
        .map(|c| VisitedCountry {
            first_time: !known.contains(&c.code),
            code: c.code,
            name: c.name,
        })
        .collect();

    let station = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT s.name, s.country, count(*) AS visits
         FROM ({YEAR_TRIPS}) AS trip
         JOIN stations s ON s.id IN (trip.from_station_id, trip.to_station_id)
         GROUP BY s.id ORDER BY visits DESC, min(trip.departed_at), s.id LIMIT 1"
    )))
    .bind(year)
    .fetch_optional(pool)
    .await?;
    let line = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.name AS a, b.name AS b, count(*) AS trips
         FROM ({YEAR_TRIPS}) AS trip
         JOIN stations a ON a.id = least(trip.from_station_id, trip.to_station_id)
         JOIN stations b ON b.id = greatest(trip.from_station_id, trip.to_station_id)
         GROUP BY a.id, b.id HAVING count(*) > 1
         ORDER BY trips DESC, min(trip.departed_at) LIMIT 1"
    )))
    .bind(year)
    .fetch_optional(pool)
    .await?;
    let badges = badges::list(pool)
        .await?
        .into_iter()
        .filter(|b| {
            b.unlocked_on
                .is_some_and(|date| chrono::Datelike::year(&date) == year)
        })
        .collect();

    Ok(Recap {
        year,
        ongoing,
        previous_km: (previous.trips > 0).then_some(previous.distance_km),
        countries,
        regions: territories.regions.iter().filter(|r| r.visited).count(),
        farthest: highlight(pool, year, "distance_km").await?,
        longest: highlight(pool, year, "(arrived_at - departed_at)").await?,
        station,
        line,
        badges,
        stats: year_stats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn add_trips(pool: &PgPool) {
        territories::load(pool).await.expect("load");
        sqlx::query(
            "WITH s AS (INSERT INTO stations (name, kind, position, country, time_zone, source)
                 VALUES ('Nantes', 'train', ST_MakePoint(-1.54, 47.21)::geography, 'FR', 'Europe/Paris', 'manual'),
                        ('Paris', 'train', ST_MakePoint(2.32, 48.84)::geography, 'FR', 'Europe/Paris', 'manual'),
                        ('Wien', 'train', ST_MakePoint(16.37, 48.18)::geography, 'AT', 'Europe/Vienna', 'manual')
                 RETURNING id, name, position)
             INSERT INTO trips (from_station_id, to_station_id, departed_at, arrived_at, mode,
                                distance_km, track)
             SELECT f.id, t.id, v.departed::timestamptz, v.arrived::timestamptz, 'train', v.km,
                    ST_MakeLine(f.position::geometry, t.position::geometry)::geography
             FROM (VALUES ('Nantes', 'Paris', '2023-03-01T08:00Z', '2023-03-01T10:00Z', 390),
                          ('Nantes', 'Paris', '2024-03-01T08:00Z', '2024-03-01T10:00Z', 390),
                          ('Paris', 'Nantes', '2024-03-05T08:00Z', '2024-03-05T13:00Z', 395),
                          -- 00:30 on 1 January 2025 in Paris.
                          ('Paris', 'Wien', '2024-12-31T23:30Z', NULL, 1400),
                          ('Paris', 'Wien', '2024-06-01T18:00Z', NULL, 1400))
                  AS v (f, t, departed, arrived, km)
             JOIN s f ON f.name = v.f JOIN s t ON t.name = v.t",
        )
        .execute(pool)
        .await
        .expect("trips");
    }

    #[sqlx::test]
    async fn recap_keeps_to_its_year(pool: PgPool) {
        add_trips(&pool).await;
        let recap = recap(&pool, 2024).await.expect("recap");
        assert_eq!(recap.stats.trips, 3);
        assert_eq!(recap.previous_km, Some(390.0));
        assert!(!recap.ongoing);
        let countries: Vec<(&str, bool)> = recap
            .countries
            .iter()
            .map(|c| (c.code.as_str(), c.first_time))
            .collect();
        assert!(countries.contains(&("AT", true)) && countries.contains(&("FR", false)));
        assert_eq!(recap.farthest.expect("farthest").to_name, "Wien");
        // Only exact durations compete.
        assert_eq!(recap.longest.expect("longest").duration_minutes, Some(300));
        assert_eq!(recap.station.expect("station").visits, 3);
        assert_eq!(recap.line.expect("line").trips, 2);
        // 1,000 km in all: lit in 2024, by the third trip.
        assert!(recap.badges.iter().any(|b| b.code == "km_1000"));
        assert!(!recap.badges.iter().any(|b| b.code == "first_trip"));
    }

    #[sqlx::test]
    async fn year_without_trips_has_no_recap(pool: PgPool) {
        add_trips(&pool).await;
        assert!(recap(&pool, 2020).await.is_err());
        assert_eq!(recap(&pool, 2025).await.expect("recap").stats.trips, 1);
    }
}
