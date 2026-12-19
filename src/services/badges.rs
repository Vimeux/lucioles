//! Badges: fireflies that light up with the trips. Always computed again from the trips, so a
//! corrected or deleted trip is taken into account; the table only remembers which ones the user
//! has already seen lit.

use std::collections::{HashMap, HashSet};

use chrono::{NaiveDate, NaiveDateTime, Timelike};
use serde::Serialize;
use sqlx::PgPool;

use crate::error::AppResult;
use crate::models::family::{family, Family};
use crate::services::territories;

/// What the rules need to know about a trip, in local time of the departure station.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct BadgeTrip {
    pub id: i64,
    pub journey_id: Option<i64>,
    pub departure: NaiveDateTime,
    pub departure_time_known: bool,
    /// Exact duration only.
    pub duration_minutes: Option<i64>,
    pub distance_km: f64,
    pub mode: String,
    pub train_type: Option<String>,
    pub from_station_id: i64,
    pub to_station_id: i64,
    /// Visited, not just crossed.
    pub countries: Vec<String>,
    pub french_regions: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Badge {
    pub code: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// Where the user stands, up to `target`.
    pub progress: f64,
    pub target: f64,
    pub unlocked_on: Option<NaiveDate>,
    /// The trip that lit it.
    pub trip_id: Option<i64>,
    /// Lit, and not shown to the user yet.
    pub fresh: bool,
}

/// What is measured along the trips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Measure {
    Trips,
    Kilometers,
    LongestKilometers,
    Countries,
    FrenchRegions,
    CountriesInADay,
    Nights,
    Buses,
    EarlyDepartures,
    LongestMinutes,
    SameLine,
    Families,
    Stations,
    JourneyTrips,
}

struct Rule(&'static str, &'static str, &'static str, Measure, f64);

#[rustfmt::skip]
const RULES: [Rule; 22] = [
    Rule("first_trip", "Première lueur", "Noter un premier trajet", Measure::Trips, 1.0),
    Rule("trips_50", "Essaim", "50 trajets", Measure::Trips, 50.0),
    Rule("trips_100", "Nuée", "100 trajets", Measure::Trips, 100.0),
    Rule("km_1000", "Mille bornes", "1 000 km parcourus", Measure::Kilometers, 1_000.0),
    Rule("km_5000", "Au long cours", "5 000 km parcourus", Measure::Kilometers, 5_000.0),
    Rule("km_10000", "Dix mille", "10 000 km parcourus", Measure::Kilometers, 10_000.0),
    Rule("km_earth", "Tour de la Terre", "40 075 km parcourus", Measure::Kilometers, 40_075.0),
    Rule("km_trip", "D'une traite", "Un trajet de 1 000 km", Measure::LongestKilometers, 1_000.0),
    Rule("countries_5", "Passe-frontières", "5 pays visités", Measure::Countries, 5.0),
    Rule("countries_10", "Continental", "10 pays visités", Measure::Countries, 10.0),
    Rule("countries_day", "Saute-frontières", "3 pays dans les trajets d'une même journée", Measure::CountriesInADay, 3.0),
    Rule("regions_5", "Provincial", "5 régions françaises visitées", Measure::FrenchRegions, 5.0),
    Rule("regions_10", "Tour de France", "10 régions françaises visitées", Measure::FrenchRegions, 10.0),
    Rule("regions_13", "Hexagone", "Les 13 régions de métropole visitées", Measure::FrenchRegions, 13.0),
    Rule("stations_50", "Chef de gare", "50 gares différentes", Measure::Stations, 50.0),
    Rule("first_night", "Noctiluque", "Une première nuit en train", Measure::Nights, 1.0),
    Rule("first_bus", "Par la route", "Un premier trajet en car", Measure::Buses, 1.0),
    Rule("early", "Avant l'aube", "Partir entre 3 h et 6 h du matin", Measure::EarlyDepartures, 1.0),
    Rule("long_ride", "Longue veille", "Plus de 12 heures d'affilée à bord", Measure::LongestMinutes, 720.0),
    Rule("same_line", "Habitué", "La même ligne 10 fois, dans un sens ou l'autre", Measure::SameLine, 10.0),
    Rule("families_4", "Arc-en-nuit", "Grande vitesse, régional, nuit et car", Measure::Families, 4.0),
    Rule("journey_10", "Grand voyage", "Un voyage de 10 trajets", Measure::JourneyTrips, 10.0),
];

#[derive(Default)]
struct Progress {
    values: HashMap<Measure, f64>,
    countries: HashSet<String>,
    regions: HashSet<String>,
    stations: HashSet<i64>,
    families: HashSet<Family>,
    lines: HashMap<(i64, i64), u32>,
    journeys: HashMap<i64, u32>,
    days: HashMap<NaiveDate, HashSet<String>>,
}

impl Progress {
    fn raise(&mut self, measure: Measure, value: f64) {
        let current = self.values.entry(measure).or_default();
        *current = current.max(value);
    }

    fn add(&mut self, measure: Measure, value: f64) {
        *self.values.entry(measure).or_default() += value;
    }

    fn get(&self, measure: Measure) -> f64 {
        self.values.get(&measure).copied().unwrap_or(0.0)
    }

    fn take(&mut self, trip: &BadgeTrip) {
        let family = family(&trip.mode, trip.train_type.as_deref());
        self.add(Measure::Trips, 1.0);
        self.add(Measure::Kilometers, trip.distance_km);
        self.raise(Measure::LongestKilometers, trip.distance_km);
        if let Some(minutes) = trip.duration_minutes {
            self.raise(Measure::LongestMinutes, minutes as f64);
        }
        match family {
            Family::Night => self.add(Measure::Nights, 1.0),
            Family::Bus => self.add(Measure::Buses, 1.0),
            _ => {}
        }
        if trip.departure_time_known && (3..6).contains(&trip.departure.hour()) {
            self.add(Measure::EarlyDepartures, 1.0);
        }

        self.families.insert(family);
        self.stations
            .extend([trip.from_station_id, trip.to_station_id]);
        self.countries.extend(trip.countries.iter().cloned());
        self.regions.extend(trip.french_regions.iter().cloned());
        self.raise(Measure::Families, self.families.len() as f64);
        self.raise(Measure::Stations, self.stations.len() as f64);
        self.raise(Measure::Countries, self.countries.len() as f64);
        self.raise(Measure::FrenchRegions, self.regions.len() as f64);

        let day = self.days.entry(trip.departure.date()).or_default();
        day.extend(trip.countries.iter().cloned());
        let in_a_day = day.len() as f64;
        self.raise(Measure::CountriesInADay, in_a_day);

        let (a, b) = (trip.from_station_id, trip.to_station_id);
        let line = self.lines.entry((a.min(b), a.max(b))).or_default();
        *line += 1;
        let same_line = f64::from(*line);
        self.raise(Measure::SameLine, same_line);

        if let Some(journey) = trip.journey_id {
            let count = self.journeys.entry(journey).or_default();
            *count += 1;
            let trips = f64::from(*count);
            self.raise(Measure::JourneyTrips, trips);
        }
    }
}

/// `trips` in chronological order; `seen`: codes the user has already seen lit.
pub fn compute(trips: &[BadgeTrip], seen: &HashSet<String>) -> Vec<Badge> {
    let mut progress = Progress::default();
    let mut lit: HashMap<&str, &BadgeTrip> = HashMap::new();
    for trip in trips {
        progress.take(trip);
        for Rule(code, _, _, measure, target) in &RULES {
            if progress.get(*measure) >= *target {
                lit.entry(code).or_insert(trip);
            }
        }
    }
    RULES
        .iter()
        .map(|Rule(code, title, description, measure, target)| {
            let trip = lit.get(code);
            Badge {
                code,
                title,
                description,
                progress: progress.get(*measure).min(*target),
                target: *target,
                unlocked_on: trip.map(|t| t.departure.date()),
                trip_id: trip.map(|t| t.id),
                fresh: trip.is_some() && !seen.contains(*code),
            }
        })
        .collect()
}

pub async fn list(pool: &PgPool) -> AppResult<Vec<Badge>> {
    territories::refresh(pool).await?;
    let trips: Vec<BadgeTrip> = sqlx::query_as(
        "SELECT tr.id, tr.journey_id, tr.departure_time_known, tr.mode, tr.train_type,
                tr.from_station_id, tr.to_station_id,
                tr.departed_at AT TIME ZONE coalesce(f.time_zone, 'Europe/Paris') AS departure,
                (extract(epoch FROM tr.arrived_at - tr.departed_at) / 60)::bigint
                    AS duration_minutes,
                coalesce(tr.distance_km, 0)::float8 AS distance_km,
                ARRAY(SELECT t.code FROM trip_territories tt
                      JOIN territories t ON t.id = tt.territory_id
                      WHERE tt.trip_id = tr.id AND tt.visited AND t.kind = 'country')
                    AS countries,
                ARRAY(SELECT t.code FROM trip_territories tt
                      JOIN territories t ON t.id = tt.territory_id
                      WHERE tt.trip_id = tr.id AND tt.visited AND t.kind = 'region'
                        AND t.country = 'FR') AS french_regions
         FROM trips tr JOIN stations f ON f.id = tr.from_station_id
         ORDER BY tr.departed_at, tr.id",
    )
    .fetch_all(pool)
    .await?;
    let seen: Vec<String> = sqlx::query_scalar("SELECT code FROM badges")
        .fetch_all(pool)
        .await?;
    Ok(compute(&trips, &seen.into_iter().collect()))
}

/// The user has looked at the badges: the lit ones are no longer new. A badge that went out
/// (deleted trip) will be new again if it lights up later.
pub async fn mark_seen(pool: &PgPool) -> AppResult<()> {
    let lit: Vec<&str> = list(pool)
        .await?
        .iter()
        .filter(|b| b.unlocked_on.is_some())
        .map(|b| b.code)
        .collect();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM badges WHERE NOT code = ANY ($1)")
        .bind(&lit)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO badges (code) SELECT unnest($1::text[]) ON CONFLICT (code) DO NOTHING",
    )
    .bind(&lit)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trip(id: i64, departure: &str, train_type: &str) -> BadgeTrip {
        BadgeTrip {
            id,
            journey_id: None,
            departure: departure.parse().expect("date"),
            departure_time_known: true,
            duration_minutes: Some(120),
            distance_km: 400.0,
            mode: "train".into(),
            train_type: Some(train_type.into()),
            from_station_id: 1,
            to_station_id: 2,
            countries: vec!["FR".into()],
            french_regions: vec!["FR-bretagne".into()],
        }
    }

    fn badge(trips: &[BadgeTrip], code: &str) -> Badge {
        compute(trips, &HashSet::new())
            .into_iter()
            .find(|b| b.code == code)
            .expect("badge")
    }

    #[test]
    fn nothing_is_lit_without_trips() {
        let badges = compute(&[], &HashSet::new());
        assert_eq!(badges.len(), RULES.len());
        assert!(badges
            .iter()
            .all(|b| b.unlocked_on.is_none() && b.progress == 0.0 && !b.fresh));
        let codes: HashSet<&str> = badges.iter().map(|b| b.code).collect();
        assert_eq!(codes.len(), RULES.len());
    }

    #[test]
    fn the_trip_that_reaches_the_target_lights_the_badge() {
        let trips = [
            trip(1, "2024-01-01T08:00:00", "TER"),
            trip(2, "2024-02-01T08:00:00", "TER"),
            trip(3, "2024-03-01T08:00:00", "TER"),
            trip(4, "2024-04-01T08:00:00", "TER"),
        ];
        let km = badge(&trips, "km_1000");
        assert_eq!(km.trip_id, Some(3));
        assert_eq!(km.unlocked_on, NaiveDate::from_ymd_opt(2024, 3, 1));
        assert_eq!(km.progress, 1000.0);
        let more = badge(&trips, "km_5000");
        assert_eq!((more.trip_id, more.progress), (None, 1600.0));
        // Deleting a trip puts the badge out.
        assert_eq!(badge(&trips[..2], "km_1000").trip_id, None);
    }

    #[test]
    fn early_departure_needs_a_known_time() {
        let mut early = trip(1, "2024-01-01T05:08:00", "TER");
        assert!(badge(&[early.clone()], "early").unlocked_on.is_some());
        early.departure_time_known = false;
        assert!(badge(&[early], "early").unlocked_on.is_none());
        // Just after midnight is late, not early.
        let late = trip(1, "2024-01-01T00:08:00", "Nuit");
        assert!(badge(&[late], "early").unlocked_on.is_none());
    }

    #[test]
    fn both_directions_are_the_same_line() {
        let trips: Vec<BadgeTrip> = (1..=10)
            .map(|id| {
                let mut t = trip(id, "2024-01-01T08:00:00", "TER");
                if id % 2 == 0 {
                    (t.from_station_id, t.to_station_id) = (2, 1);
                }
                t
            })
            .collect();
        assert_eq!(badge(&trips, "same_line").trip_id, Some(10));
    }

    #[test]
    fn countries_of_a_day_are_those_of_its_departures() {
        let mut a = trip(1, "2024-01-01T08:00:00", "TER");
        a.countries = vec!["FR".into(), "BE".into()];
        let mut b = trip(2, "2024-01-01T19:00:00", "Nuit");
        b.countries = vec!["BE".into(), "AT".into()];
        assert_eq!(
            badge(&[a.clone(), b.clone()], "countries_day").trip_id,
            Some(2)
        );
        b.departure = "2024-01-02T19:00:00".parse().expect("date");
        assert_eq!(badge(&[a, b], "countries_day").progress, 2.0);
    }

    #[test]
    fn long_rides_need_exact_times() {
        let mut night = trip(1, "2024-01-01T19:00:00", "Nuit");
        night.duration_minutes = Some(900);
        assert!(badge(&[night.clone()], "long_ride").unlocked_on.is_some());
        assert!(badge(&[night.clone()], "first_night").unlocked_on.is_some());
        night.duration_minutes = None;
        assert!(badge(&[night], "long_ride").unlocked_on.is_none());
    }

    #[sqlx::test]
    async fn seen_badges_are_no_longer_fresh(pool: PgPool) {
        sqlx::query(
            "WITH s AS (INSERT INTO stations (name, kind, position, country, time_zone, source)
                 VALUES ('A', 'train', ST_MakePoint(2, 48)::geography, 'FR', 'Europe/Paris', 'manual'),
                        ('B', 'train', ST_MakePoint(5, 45)::geography, 'FR', 'Europe/Paris', 'manual')
                 RETURNING id)
             INSERT INTO trips (from_station_id, to_station_id, departed_at, mode, distance_km)
             SELECT min(id), max(id), now(), 'train', 400 FROM s",
        )
        .execute(&pool)
        .await
        .expect("trip");
        let first = |badges: Vec<Badge>| badges[0].fresh;
        assert!(first(list(&pool).await.expect("list")));
        mark_seen(&pool).await.expect("seen");
        assert!(!first(list(&pool).await.expect("list")));
        // The trip goes away, then comes back: a new light.
        sqlx::query("DELETE FROM trips")
            .execute(&pool)
            .await
            .expect("delete");
        mark_seen(&pool).await.expect("seen");
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM badges")
            .fetch_one(&pool)
            .await
            .expect("count");
        assert_eq!(left, 0);
    }
}
