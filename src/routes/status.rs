//! Health check and overall status of the app.

use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::db;
use crate::error::AppResult;
use crate::routes::AppState;

/// Liveness and database check (used by the Docker healthcheck).
pub async fn health(State(state): State<AppState>) -> AppResult<&'static str> {
    sqlx::query("SELECT 1").execute(&state.pool).await?;
    Ok("ok")
}

#[derive(Debug, Serialize)]
pub struct Status {
    version: &'static str,
    postgis: String,
    stations: i64,
    stations_train: i64,
    stations_bus: i64,
    countries: i64,
    trips: i64,
}

pub async fn status(State(state): State<AppState>) -> AppResult<Json<Status>> {
    let (stations, stations_train, stations_bus, countries): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*),
                    count(*) FILTER (WHERE kind = 'train'),
                    count(*) FILTER (WHERE kind = 'bus'),
                    count(DISTINCT country)
             FROM stations",
    )
    .fetch_one(&state.pool)
    .await?;
    let trips: i64 = sqlx::query_scalar("SELECT count(*) FROM trips")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(Status {
        version: env!("CARGO_PKG_VERSION"),
        postgis: db::postgis_version(&state.pool).await?,
        stations,
        stations_train,
        stations_bus,
        countries,
        trips,
    }))
}
