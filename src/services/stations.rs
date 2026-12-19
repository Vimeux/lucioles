//! Station search (autocomplete) and stops created by hand.

// Dynamic SQL here only joins constants of this file: never user input.
use sqlx::{AssertSqlSafe, PgPool};

use crate::error::{AppError, AppResult};
use crate::models::station::{ManualStationInput, StationSummary};

pub const MAX_RESULTS: i64 = 10;
const SUMMARY_COLUMNS: &str = "id, name, country, kind, time_zone, \
     ST_Y(position::geometry) AS latitude, ST_X(position::geometry) AS longitude, source";

/// Accent- and case-insensitive search. Every typed word must appear in the name; when nothing
/// matches, falls back to trigram similarity (typos). Ranking: names starting with the query,
/// then stations Trainline suggests, main stations, closest names, shortest names.
pub async fn search(pool: &PgPool, query: &str, limit: i64) -> AppResult<Vec<StationSummary>> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 30);
    let exact = search_with(pool, query, limit, false).await?;
    if !exact.is_empty() {
        return Ok(exact);
    }
    search_with(pool, query, limit, true).await
}

/// `fuzzy = false`: every word must appear in the name. `fuzzy = true`: trigram similarity.
async fn search_with(
    pool: &PgPool,
    query: &str,
    limit: i64,
    fuzzy: bool,
) -> AppResult<Vec<StationSummary>> {
    let filter = if fuzzy {
        // Each typed word must look like a word of the name ("marseile" ~ "marseille").
        "search_name % q.q AND NOT EXISTS (
             SELECT 1 FROM unnest(string_to_array(q.q, ' ')) AS w WHERE NOT (w <% search_name))"
    } else {
        "search_name LIKE ALL (SELECT '%' || w || '%' FROM unnest(string_to_array(q.q, ' ')) AS w)"
    };
    let sql = format!(
        "WITH q AS (SELECT normalize_station_name($1) AS q)
         SELECT {SUMMARY_COLUMNS}
         FROM stations, q
         WHERE q.q <> '' AND {filter}
         ORDER BY
           search_name LIKE q.q || '%' DESC,
           is_suggestable DESC,
           is_main DESC,
           similarity(search_name, q.q) DESC,
           length(name)
         LIMIT $2"
    );
    Ok(sqlx::query_as(AssertSqlSafe(sql))
        .bind(query)
        .bind(limit)
        .fetch_all(pool)
        .await?)
}

pub async fn get(pool: &PgPool, id: i64) -> AppResult<StationSummary> {
    let sql = format!("SELECT {SUMMARY_COLUMNS} FROM stations WHERE id = $1");
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound)
}

pub fn validate_manual(input: &ManualStationInput) -> Result<String, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Le nom de l'arrêt est obligatoire.".into());
    }
    if name.chars().count() > 120 {
        return Err("Le nom de l'arrêt est trop long (120 caractères au plus).".into());
    }
    let valid =
        (-90.0..=90.0).contains(&input.latitude) && (-180.0..=180.0).contains(&input.longitude);
    if !valid {
        return Err("Position invalide.".into());
    }
    Ok(name.to_owned())
}

/// Creates a stop by hand. Country and time zone come from the nearest known station.
pub async fn create_manual(pool: &PgPool, input: &ManualStationInput) -> AppResult<StationSummary> {
    let name = validate_manual(input).map_err(AppError::BadRequest)?;
    let id: i64 = sqlx::query_scalar(
        "WITH p AS (SELECT ST_SetSRID(ST_MakePoint($3, $2), 4326)::geography AS position),
              nearest AS (
                  SELECT s.country, s.time_zone
                  FROM stations s, p
                  WHERE s.time_zone IS NOT NULL AND s.country IS NOT NULL
                  ORDER BY s.position <-> p.position
                  LIMIT 1)
         INSERT INTO stations (name, kind, position, country, time_zone, source, is_suggestable)
         SELECT $1, $4, p.position, n.country, coalesce(n.time_zone, 'Europe/Paris'), 'manual', true
         FROM p LEFT JOIN nearest n ON true
         RETURNING id",
    )
    .bind(&name)
    .bind(input.latitude)
    .bind(input.longitude)
    .bind(input.kind.as_str())
    .fetch_one(pool)
    .await?;
    get(pool, id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::station::StationKind;

    fn input(name: &str, latitude: f64, longitude: f64) -> ManualStationInput {
        ManualStationInput {
            name: name.into(),
            kind: StationKind::Bus,
            latitude,
            longitude,
        }
    }

    #[test]
    fn manual_station_needs_a_name_and_a_valid_position() {
        assert_eq!(
            validate_manual(&input("  Gare routière  ", 45.0, 4.0)),
            Ok("Gare routière".to_owned())
        );
        assert!(validate_manual(&input("  ", 45.0, 4.0)).is_err());
        assert!(validate_manual(&input("X", 95.0, 4.0)).is_err());
        assert!(validate_manual(&input("X", 45.0, -181.0)).is_err());
    }

    async fn station(pool: &PgPool, name: &str, main: bool, suggestable: bool) {
        sqlx::query(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref,
                                   is_main, is_suggestable)
             VALUES ($1, 'train', ST_MakePoint(2.0, 48.0)::geography, 'FR', 'Europe/Paris',
                     'test', $1, $2, $3)",
        )
        .bind(name)
        .bind(main)
        .bind(suggestable)
        .execute(pool)
        .await
        .expect("insert station");
    }

    async fn names(pool: &PgPool, query: &str) -> Vec<String> {
        search(pool, query, 10)
            .await
            .expect("search")
            .into_iter()
            .map(|s| s.name)
            .collect()
    }

    #[sqlx::test]
    async fn search_ignores_accents_case_and_saint(pool: PgPool) {
        station(&pool, "St-Étienne Châteaucreux", true, true).await;
        station(&pool, "St-Étienne Carnot", false, true).await;
        station(&pool, "Court-Saint-Étienne", false, true).await;
        station(&pool, "Lyon Part-Dieu", true, true).await;

        assert_eq!(
            names(&pool, "saint etienne").await,
            [
                "St-Étienne Châteaucreux",
                "St-Étienne Carnot",
                "Court-Saint-Étienne"
            ]
        );
        assert_eq!(
            names(&pool, "ETIENNE CHAT").await,
            ["St-Étienne Châteaucreux"]
        );
        assert_eq!(names(&pool, "part dieu").await, ["Lyon Part-Dieu"]);
        assert!(names(&pool, "x").await.is_empty());
    }

    #[sqlx::test]
    async fn search_prefers_suggested_stations_and_tolerates_typos(pool: PgPool) {
        station(&pool, "Marseille St-Charles", true, true).await;
        station(&pool, "Marseille St-Charles Bus", false, false).await;
        assert_eq!(
            names(&pool, "marseille").await,
            ["Marseille St-Charles", "Marseille St-Charles Bus"]
        );
        assert_eq!(
            names(&pool, "marseile st charles").await[0],
            "Marseille St-Charles"
        );
    }

    #[sqlx::test]
    async fn manual_stop_takes_country_and_zone_of_the_nearest_station(pool: PgPool) {
        sqlx::query(
            "INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
             VALUES ('Genève', 'train', ST_MakePoint(6.142, 46.210)::geography, 'CH',
                     'Europe/Zurich', 'test', '1'),
                    ('Lyon', 'train', ST_MakePoint(4.859, 45.760)::geography, 'FR',
                     'Europe/Paris', 'test', '2')",
        )
        .execute(&pool)
        .await
        .expect("insert");
        let stop = create_manual(&pool, &input("Genève Gare routière", 46.208, 6.146))
            .await
            .expect("create");
        assert_eq!(stop.country.as_deref(), Some("CH"));
        assert_eq!(stop.time_zone.as_deref(), Some("Europe/Zurich"));
        assert_eq!(stop.kind, "bus");
        assert_eq!(stop.source, "manual");
    }
}
