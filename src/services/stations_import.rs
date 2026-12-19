//! Import of the Trainline open data stations file (`stations.csv`, `;` separated, ODbL).
//!
//! Idempotent: rows are upserted on (source = 'trainline', source_ref = Trainline id).
//! Cities (groups of stations), airports and rows without coordinates are skipped. Some real stations
//! are flagged as cities (Nevers, Dax, Poitiers): they are kept, see `is_group`.
//! Nothing is ever deleted.

use std::collections::HashMap;
use std::io::Read;

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;

use crate::models::station::{NewStation, StationKind};

pub const SOURCE: &str = "trainline";
const BATCH_SIZE: usize = 2_000;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub upserted: usize,
    pub skipped_city: usize,
    pub skipped_airport: usize,
    pub skipped_no_position: usize,
}

/// The columns we use from the Trainline file. Every other column is ignored.
#[derive(Debug, Deserialize)]
struct Row {
    id: String,
    name: String,
    #[serde(default)]
    uic: String,
    #[serde(default)]
    parent_station_id: String,
    #[serde(default)]
    latitude: String,
    #[serde(default)]
    longitude: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    time_zone: String,
    #[serde(default, deserialize_with = "flag")]
    is_city: bool,
    #[serde(default, deserialize_with = "flag")]
    is_main_station: bool,
    #[serde(default, deserialize_with = "flag")]
    is_airport: bool,
    #[serde(default, deserialize_with = "flag")]
    is_suggestable: bool,
    // Rail operators.
    #[serde(default)]
    sncf_id: String,
    #[serde(default)]
    db_id: String,
    #[serde(default)]
    obb_id: String,
    #[serde(default)]
    cff_id: String,
    #[serde(default)]
    trenitalia_id: String,
    #[serde(default)]
    renfe_id: String,
    #[serde(default)]
    atoc_id: String,
    #[serde(default)]
    benerail_id: String,
    #[serde(default)]
    ntv_id: String,
    #[serde(default)]
    westbahn_id: String,
    #[serde(default)]
    entur_id: String,
    // Bus operators.
    #[serde(default)]
    flixbus_id: String,
    #[serde(default)]
    busbud_id: String,
    #[serde(default)]
    distribusion_id: String,
}

fn flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(String::deserialize(d)? == "t")
}

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

impl Row {
    /// Bus only when a bus operator knows the stop and no rail operator does.
    fn kind(&self) -> StationKind {
        let rail = [
            &self.uic,
            &self.sncf_id,
            &self.db_id,
            &self.obb_id,
            &self.cff_id,
            &self.trenitalia_id,
            &self.renfe_id,
            &self.atoc_id,
            &self.benerail_id,
            &self.ntv_id,
            &self.westbahn_id,
            &self.entur_id,
        ]
        .iter()
        .any(|s| !s.trim().is_empty());
        let bus = [&self.flixbus_id, &self.busbud_id, &self.distribusion_id]
            .iter()
            .any(|s| !s.trim().is_empty());
        if bus && !rail {
            StationKind::Bus
        } else {
            StationKind::Train
        }
    }

    /// A city that only groups stations. With its own railway code (UIC) and less than two
    /// coded stations attached (Poitiers only has its coach station), it is the station itself.
    fn is_group(&self, attached: &HashMap<String, usize>) -> bool {
        self.is_city
            && (self.uic.trim().is_empty() || attached.get(self.id.trim()).is_some_and(|n| *n >= 2))
    }

    fn position(&self) -> Option<(f64, f64)> {
        let lat: f64 = self.latitude.trim().parse().ok()?;
        let lon: f64 = self.longitude.trim().parse().ok()?;
        let valid = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        valid.then_some((lat, lon))
    }
}

/// Parses the file and keeps the rows worth importing.
pub fn parse(reader: impl Read) -> Result<(Vec<NewStation>, ImportSummary)> {
    let mut csv = csv::ReaderBuilder::new()
        .delimiter(b';')
        .flexible(true)
        .from_reader(reader);
    let rows = csv
        .deserialize::<Row>()
        .enumerate()
        // +2: header line, and lines are numbered from 1.
        .map(|(index, row)| row.with_context(|| format!("invalid row at line {}", index + 2)))
        .collect::<Result<Vec<_>>>()?;
    let mut attached: HashMap<String, usize> = HashMap::new();
    for row in rows.iter().filter(|row| !row.uic.trim().is_empty()) {
        if let Some(parent) = non_empty(&row.parent_station_id) {
            *attached.entry(parent).or_default() += 1;
        }
    }
    let mut stations = Vec::new();
    let mut summary = ImportSummary::default();
    for row in rows {
        if row.is_group(&attached) {
            summary.skipped_city += 1;
            continue;
        }
        if row.is_airport {
            summary.skipped_airport += 1;
            continue;
        }
        let Some((latitude, longitude)) = row.position() else {
            summary.skipped_no_position += 1;
            continue;
        };
        let Some(name) = non_empty(&row.name) else {
            summary.skipped_no_position += 1;
            continue;
        };
        stations.push(NewStation {
            source_ref: row.id.trim().to_owned(),
            name,
            uic_code: non_empty(&row.uic),
            country: non_empty(&row.country).map(|c| c.to_uppercase()),
            kind: row.kind(),
            latitude,
            longitude,
            time_zone: non_empty(&row.time_zone),
            is_main: row.is_main_station,
            is_suggestable: row.is_suggestable,
        });
    }
    Ok((stations, summary))
}

/// Parses the file and upserts every kept station, in one transaction.
pub async fn import(pool: &PgPool, reader: impl Read) -> Result<ImportSummary> {
    let (stations, mut summary) = parse(reader)?;
    let mut tx = pool.begin().await?;
    for batch in stations.chunks(BATCH_SIZE) {
        upsert_batch(&mut tx, batch).await?;
        summary.upserted += batch.len();
    }
    tx.commit().await?;
    Ok(summary)
}

async fn upsert_batch(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    batch: &[NewStation],
) -> Result<()> {
    let refs: Vec<&str> = batch.iter().map(|s| s.source_ref.as_str()).collect();
    let names: Vec<&str> = batch.iter().map(|s| s.name.as_str()).collect();
    let uics: Vec<Option<&str>> = batch.iter().map(|s| s.uic_code.as_deref()).collect();
    let countries: Vec<Option<&str>> = batch.iter().map(|s| s.country.as_deref()).collect();
    let kinds: Vec<&str> = batch.iter().map(|s| s.kind.as_str()).collect();
    let lons: Vec<f64> = batch.iter().map(|s| s.longitude).collect();
    let lats: Vec<f64> = batch.iter().map(|s| s.latitude).collect();
    let zones: Vec<Option<&str>> = batch.iter().map(|s| s.time_zone.as_deref()).collect();
    let mains: Vec<bool> = batch.iter().map(|s| s.is_main).collect();
    let suggestables: Vec<bool> = batch.iter().map(|s| s.is_suggestable).collect();

    sqlx::query(
        r"
        INSERT INTO stations
            (source, source_ref, name, uic_code, country, kind, position, time_zone, is_main, is_suggestable)
        SELECT $1, r, n, u, c, k, ST_SetSRID(ST_MakePoint(lon, lat), 4326)::geography, tz, m, s
        FROM UNNEST(
            $2::text[], $3::text[], $4::text[], $5::text[], $6::text[],
            $7::float8[], $8::float8[], $9::text[], $10::bool[], $11::bool[]
        ) AS t(r, n, u, c, k, lon, lat, tz, m, s)
        ON CONFLICT (source, source_ref) DO UPDATE SET
            name = EXCLUDED.name,
            uic_code = EXCLUDED.uic_code,
            country = EXCLUDED.country,
            kind = EXCLUDED.kind,
            position = EXCLUDED.position,
            time_zone = EXCLUDED.time_zone,
            is_main = EXCLUDED.is_main,
            is_suggestable = EXCLUDED.is_suggestable,
            updated_at = now()
        ",
    )
    .bind(SOURCE)
    .bind(&refs)
    .bind(&names)
    .bind(&uics)
    .bind(&countries)
    .bind(&kinds)
    .bind(&lons)
    .bind(&lats)
    .bind(&zones)
    .bind(&mains)
    .bind(&suggestables)
    .execute(&mut **tx)
    .await
    .context("stations upsert failed")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "id;name;slug;uic;latitude;longitude;parent_station_id;country;time_zone;is_city;is_main_station;is_airport;is_suggestable;sncf_id;db_id;flixbus_id;busbud_id";

    fn parse_lines(lines: &[&str]) -> (Vec<NewStation>, ImportSummary) {
        let csv = std::iter::once(HEADER)
            .chain(lines.iter().copied())
            .collect::<Vec<_>>()
            .join("\n");
        parse(csv.as_bytes()).expect("valid csv")
    }

    #[test]
    fn keeps_a_regular_station() {
        let (stations, summary) = parse_lines(&[
            "4924;Paris Gare de Lyon;paris-gare-de-lyon;8768600;48.844888;2.373520;4916;FR;Europe/Paris;f;f;f;t;FRPLY;8700012;;",
        ]);
        assert_eq!(summary.skipped_city + summary.skipped_airport, 0);
        assert_eq!(
            stations,
            vec![NewStation {
                source_ref: "4924".into(),
                name: "Paris Gare de Lyon".into(),
                uic_code: Some("8768600".into()),
                country: Some("FR".into()),
                kind: StationKind::Train,
                latitude: 48.844888,
                longitude: 2.373520,
                time_zone: Some("Europe/Paris".into()),
                is_main: false,
                is_suggestable: true,
            }]
        );
    }

    #[test]
    fn skips_cities_airports_and_rows_without_position() {
        let (stations, summary) = parse_lines(&[
            "4916;Paris;paris;;48.85;2.35;;FR;Europe/Paris;t;f;f;t;;;;",
            "8;Roissy CDG Aéroport;cdg;;49.0;2.55;;FR;Europe/Paris;f;f;t;t;;;;",
            "9;Nulle Part;nulle-part;;;;;FR;Europe/Paris;f;f;f;f;FRNUL;;;",
            "10;Hors Limites;hors;;123.0;2.0;;FR;Europe/Paris;f;f;f;f;FRHOR;;;",
        ]);
        assert!(stations.is_empty());
        assert_eq!(
            summary,
            ImportSummary {
                upserted: 0,
                skipped_city: 1,
                skipped_airport: 1,
                skipped_no_position: 2,
            }
        );
    }

    #[test]
    fn keeps_stations_flagged_as_cities() {
        let (stations, summary) = parse_lines(&[
            "4857;Nevers;nevers;;46.989;3.158;;FR;Europe/Paris;t;f;f;f;;;;",
            "4858;Nevers;nevers-gare;8769600;46.987;3.150;4857;FR;Europe/Paris;t;f;f;t;FRNVS;;;",
            "30;Poitiers;poitiers;8757500;46.582;0.333;;FR;Europe/Paris;t;f;f;t;FRPIT;;;",
            "31;Poitiers Gare Routière;p-bus;8757599;46.583;0.333;30;FR;Europe/Paris;f;f;f;t;;;FLX3;",
            "4718;Lyon;lyon;8724853;45.76;4.85;;FR;Europe/Paris;t;f;f;t;FRLYS;;;",
            "4676;Lyon Part-Dieu;lyon-pd;8772320;45.760;4.859;4718;FR;Europe/Paris;f;t;f;t;FRLPD;;;",
            "4677;Lyon Perrache;lyon-p;8772319;45.748;4.825;4718;FR;Europe/Paris;f;f;f;t;FRLPR;;;",
        ]);
        let refs: Vec<_> = stations.iter().map(|s| s.source_ref.as_str()).collect();
        assert_eq!(refs, ["4858", "30", "31", "4676", "4677"]);
        assert_eq!(summary.skipped_city, 2);
    }

    #[test]
    fn bus_only_when_no_rail_operator_knows_the_stop() {
        let (stations, _) = parse_lines(&[
            "20;Lyon Perrache Gare Routière;a;;45.749;4.826;;FR;Europe/Paris;f;f;f;t;;;FLX1;BB1",
            "21;Lyon Perrache;b;8772319;45.748;4.825;;FR;Europe/Paris;f;t;f;t;FRLPR;;FLX2;",
            "22;Gare inconnue;c;;45.0;4.0;;fr;;f;f;f;f;;;;",
        ]);
        let kinds: Vec<_> = stations.iter().map(|s| s.kind).collect();
        assert_eq!(
            kinds,
            [StationKind::Bus, StationKind::Train, StationKind::Train]
        );
        assert_eq!(stations[2].country.as_deref(), Some("FR"));
        assert_eq!(stations[2].time_zone, None);
    }

    #[test]
    fn reports_the_line_of_an_invalid_row() {
        let csv = "id;name\n1;Ok\n\"2;broken";
        let err = parse(csv.as_bytes()).expect_err("must fail");
        assert!(format!("{err:#}").contains("line 3"), "{err:#}");
    }
}
