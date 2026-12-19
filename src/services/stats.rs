//! Statistics: the trips are loaded, then added up by a pure function (`compute`).

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::error::{AppError, AppResult};
use crate::models::family::{family, Family};

const FAMILIES: [Family; 4] = [
    Family::HighSpeed,
    Family::Regional,
    Family::Night,
    Family::Bus,
];

#[derive(Debug, Default, Deserialize)]
pub struct StatsFilter {
    pub year: Option<i32>,
    pub mode: Option<String>,
}

/// What the statistics need to know about a trip.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StatTrip {
    /// Local departure date.
    pub year: i32,
    pub month: i32,
    pub mode: String,
    pub train_type: Option<String>,
    pub from_station_id: i64,
    pub to_station_id: i64,
    pub from_country: Option<String>,
    pub to_country: Option<String>,
    pub distance_km: Option<f64>,
    /// Neither a real track nor a typed distance.
    pub distance_estimated: bool,
    /// Durations are estimated from the straight line, whatever the real distance.
    pub straight_km: f64,
    /// Exact duration, when both times are known.
    pub duration_minutes: Option<i64>,
    pub price_cents: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct Stats {
    pub trips: usize,
    pub distance_km: f64,
    /// Trips whose distance is estimated.
    pub estimated_distances: usize,
    /// Exact durations plus estimates.
    pub duration_minutes: i64,
    /// Trips whose duration is estimated from the distance.
    pub estimated_trips: usize,
    /// `None` when no trip has a price: unknown is not free.
    pub price_cents: Option<i64>,
    pub priced_trips: usize,
    /// Average over the trips that have a price.
    pub cents_per_km: Option<f64>,
    pub stations: usize,
    /// Countries of the stations, most visited first.
    pub countries: Vec<String>,
    pub families: Vec<FamilyStats>,
    /// Years (gaps included), or the twelve months of the chosen year.
    pub periods: Vec<PeriodStats>,
    /// Every year with trips, most recent first, whatever the filter.
    pub years: Vec<i32>,
}

#[derive(Debug, Serialize)]
pub struct FamilyStats {
    pub family: Family,
    pub trips: usize,
    pub distance_km: f64,
    pub duration_minutes: i64,
    pub estimated_trips: usize,
}

#[derive(Debug, Serialize)]
pub struct PeriodStats {
    /// Year (2025) or month (1 to 12).
    pub period: i32,
    pub trips: usize,
    pub distance_km: f64,
}

/// Rough time on board from the straight-line distance: a fixed time
/// (leaving and reaching the cities) plus the distance at the usual speed of the family.
/// Speeds are relative to the straight line, so they are lower than those on the tracks.
fn estimate_minutes(family: Family, km: f64) -> i64 {
    let (fixed_minutes, km_per_hour) = match family {
        Family::HighSpeed => (10.0, 215.0),
        Family::Regional => (5.0, 75.0),
        Family::Night => (0.0, 55.0),
        Family::Bus => (10.0, 62.0),
    };
    (fixed_minutes + km / km_per_hour * 60.0).round() as i64
}

pub fn compute(all: &[StatTrip], filter: &StatsFilter) -> Stats {
    let years: BTreeSet<i32> = all.iter().map(|t| t.year).collect();
    let trips: Vec<&StatTrip> = all
        .iter()
        .filter(|t| filter.year.is_none_or(|y| t.year == y))
        .filter(|t| filter.mode.as_ref().is_none_or(|m| &t.mode == m))
        .collect();

    let mut families: Vec<FamilyStats> = FAMILIES
        .iter()
        .map(|&family| FamilyStats {
            family,
            trips: 0,
            distance_km: 0.0,
            duration_minutes: 0,
            estimated_trips: 0,
        })
        .collect();
    let mut periods: Vec<PeriodStats> = match filter.year {
        Some(_) => (1..=12).collect::<Vec<i32>>(),
        None => match (
            trips.iter().map(|t| t.year).min(),
            trips.iter().map(|t| t.year).max(),
        ) {
            (Some(first), Some(last)) => (first..=last).collect(),
            _ => Vec::new(),
        },
    }
    .into_iter()
    .map(|period| PeriodStats {
        period,
        trips: 0,
        distance_km: 0.0,
    })
    .collect();

    let mut stations = HashSet::new();
    let mut countries: HashMap<&str, usize> = HashMap::new();
    let (mut distance_km, mut priced_km) = (0.0, 0.0);
    let (mut duration_minutes, mut estimated_trips) = (0, 0);
    let (mut price_cents, mut priced_trips) = (0_i64, 0);

    for trip in &trips {
        let km = trip.distance_km.unwrap_or(0.0);
        let family = family(&trip.mode, trip.train_type.as_deref());
        let minutes = trip.duration_minutes.unwrap_or_else(|| {
            estimated_trips += 1;
            estimate_minutes(family, trip.straight_km)
        });
        distance_km += km;
        duration_minutes += minutes;
        if let Some(cents) = trip.price_cents {
            price_cents += i64::from(cents);
            priced_trips += 1;
            priced_km += km;
        }
        stations.extend([trip.from_station_id, trip.to_station_id]);
        for country in [&trip.from_country, &trip.to_country].into_iter().flatten() {
            *countries.entry(country).or_default() += 1;
        }
        if let Some(entry) = families.iter_mut().find(|f| f.family == family) {
            entry.trips += 1;
            entry.distance_km += km;
            entry.duration_minutes += minutes;
            entry.estimated_trips += usize::from(trip.duration_minutes.is_none());
        }
        let period = if filter.year.is_some() {
            trip.month
        } else {
            trip.year
        };
        if let Some(entry) = periods.iter_mut().find(|p| p.period == period) {
            entry.trips += 1;
            entry.distance_km += km;
        }
    }

    families.retain(|f| f.trips > 0);
    let mut countries: Vec<(&str, usize)> = countries.into_iter().collect();
    countries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));

    Stats {
        trips: trips.len(),
        distance_km,
        estimated_distances: trips.iter().filter(|t| t.distance_estimated).count(),
        duration_minutes,
        estimated_trips,
        price_cents: (priced_trips > 0).then_some(price_cents),
        priced_trips,
        cents_per_km: (priced_km > 0.0).then(|| price_cents as f64 / priced_km),
        stations: stations.len(),
        countries: countries.into_iter().map(|(c, _)| c.to_owned()).collect(),
        families,
        periods,
        years: years.into_iter().rev().collect(),
    }
}

pub async fn stats(pool: &PgPool, filter: &StatsFilter) -> AppResult<Stats> {
    if let Some(mode) = &filter.mode {
        if mode != "train" && mode != "bus" {
            return Err(AppError::bad_request("Mode inconnu."));
        }
    }
    let trips: Vec<StatTrip> = sqlx::query_as(
        "SELECT extract(year FROM local.departure)::int AS year,
                extract(month FROM local.departure)::int AS month,
                tr.mode, tr.train_type, tr.from_station_id, tr.to_station_id,
                f.country AS from_country, t.country AS to_country,
                tr.distance_km::float8 AS distance_km,
                tr.distance_manual_km IS NULL AND tr.track_source = 'straight'
                    AS distance_estimated,
                ST_Distance(f.position, t.position) / 1000 AS straight_km,
                (extract(epoch FROM tr.arrived_at - tr.departed_at) / 60)::bigint
                    AS duration_minutes,
                tr.price_cents
         FROM trips tr
         JOIN stations f ON f.id = tr.from_station_id
         JOIN stations t ON t.id = tr.to_station_id
         CROSS JOIN LATERAL (
             SELECT tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris')
                 AS departure) AS local",
    )
    .fetch_all(pool)
    .await?;
    Ok(compute(&trips, filter))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trip(year: i32, month: i32, train_type: &str, km: f64) -> StatTrip {
        StatTrip {
            year,
            month,
            mode: "train".into(),
            train_type: Some(train_type.into()),
            from_station_id: 1,
            to_station_id: 2,
            from_country: Some("FR".into()),
            to_country: Some("FR".into()),
            distance_km: Some(km),
            distance_estimated: false,
            straight_km: km,
            duration_minutes: Some(60),
            price_cents: None,
        }
    }

    fn year(year: i32) -> StatsFilter {
        StatsFilter {
            year: Some(year),
            mode: None,
        }
    }

    #[test]
    fn no_trip_gives_empty_stats() {
        let stats = compute(&[], &StatsFilter::default());
        assert_eq!(stats.trips, 0);
        assert_eq!(stats.price_cents, None);
        assert_eq!(stats.cents_per_km, None);
        assert!(stats.periods.is_empty() && stats.years.is_empty());
    }

    #[test]
    fn exact_durations_win_over_estimates() {
        let mut unknown = trip(2025, 1, "TGV INOUI", 390.0);
        unknown.duration_minutes = None;
        unknown.distance_km = Some(450.0); // along the tracks: no effect on the duration
        unknown.distance_estimated = true;
        let stats = compute(
            &[trip(2025, 1, "TGV INOUI", 390.0), unknown],
            &StatsFilter::default(),
        );
        assert_eq!(stats.estimated_trips, 1);
        assert_eq!(stats.families[0].estimated_trips, 1);
        assert_eq!(stats.duration_minutes, 60 + 119);
        assert_eq!((stats.estimated_distances, stats.distance_km), (1, 840.0));
    }

    #[test]
    fn estimates_are_plausible() {
        // (family, straight-line km, plausible range in minutes)
        for (family, km, min, max) in [
            (Family::HighSpeed, 658.0, 180, 210), // Paris-Marseille
            (Family::HighSpeed, 498.0, 125, 160), // Paris-Bordeaux
            (Family::Regional, 160.0, 120, 165),  // Marseille-Nice
            (Family::Night, 685.0, 660, 780),     // Paris-Nice
            (Family::Bus, 390.0, 360, 420),       // Paris-Lyon
        ] {
            let minutes = estimate_minutes(family, km);
            assert!((min..=max).contains(&minutes), "{family:?} {km}: {minutes}");
        }
    }

    #[test]
    fn missing_prices_are_left_out_of_the_average() {
        let mut paid = trip(2025, 1, "TER", 100.0);
        paid.price_cents = Some(2000);
        let stats = compute(
            &[paid, trip(2025, 2, "TER", 900.0)],
            &StatsFilter::default(),
        );
        assert_eq!(stats.price_cents, Some(2000));
        assert_eq!(stats.priced_trips, 1);
        assert_eq!(stats.cents_per_km, Some(20.0));
    }

    #[test]
    fn stations_and_countries_are_counted_once() {
        let mut abroad = trip(2025, 1, "Eurostar", 344.0);
        abroad.to_station_id = 3;
        abroad.to_country = Some("GB".into());
        let stats = compute(
            &[trip(2025, 1, "TER", 1.0), abroad],
            &StatsFilter::default(),
        );
        assert_eq!(stats.stations, 3);
        assert_eq!(stats.countries, ["FR", "GB"]);
    }

    #[test]
    fn periods_are_years_with_gaps_then_months() {
        let trips = [
            trip(2023, 5, "TER", 10.0),
            trip(2025, 2, "TER", 20.0),
            trip(2025, 2, "Nuit", 30.0),
        ];
        let all = compute(&trips, &StatsFilter::default());
        let km: Vec<(i32, f64)> = all
            .periods
            .iter()
            .map(|p| (p.period, p.distance_km))
            .collect();
        assert_eq!(km, [(2023, 10.0), (2024, 0.0), (2025, 50.0)]);

        let one = compute(&trips, &year(2025));
        assert_eq!(one.trips, 2);
        assert_eq!(one.periods.len(), 12);
        assert_eq!(one.periods[1].distance_km, 50.0);
        assert_eq!(one.families.len(), 2);
        assert_eq!(one.years, [2025, 2023], "every year stays available");
    }

    #[test]
    fn mode_filter_keeps_only_that_mode() {
        let mut bus = trip(2025, 1, "FlixBus", 100.0);
        bus.mode = "bus".into();
        let filter = StatsFilter {
            year: None,
            mode: Some("bus".into()),
        };
        let stats = compute(&[bus, trip(2025, 1, "TER", 5.0)], &filter);
        assert_eq!((stats.trips, stats.distance_km), (1, 100.0));
        assert_eq!(stats.families[0].family, Family::Bus);
    }

    /// 00:30 in Paris on January 1st is still December 31st in UTC: the local date must win.
    #[sqlx::test]
    async fn the_year_is_the_local_one(pool: PgPool) {
        let ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ('A', 'train', ST_MakePoint(2.3, 48.8)::geography, 'FR', 'Europe/Paris', 'trainline', 'a'),
                    ('B', 'train', ST_MakePoint(5.3, 43.3)::geography, 'FR', 'Europe/Paris', 'trainline', 'b')
             RETURNING id",
        )
        .fetch_all(&pool)
        .await
        .expect("stations");
        sqlx::query(
            "INSERT INTO trips (from_station_id, to_station_id, departed_at, arrived_at, mode,
                                distance_km, price_cents, track_source)
             VALUES ($1, $2, '2025-12-31T23:30:00Z', '2026-01-01T02:00:00Z', 'train', 650, 4590,
                     'straight')",
        )
        .bind(ids[0])
        .bind(ids[1])
        .execute(&pool)
        .await
        .expect("trip");

        let stats = stats(&pool, &year(2026)).await.expect("stats");
        assert_eq!((stats.trips, stats.duration_minutes), (1, 150));
        assert_eq!(stats.estimated_trips, 0);
        assert_eq!(stats.price_cents, Some(4590));
        assert_eq!(stats.years, [2026]);
    }
}
