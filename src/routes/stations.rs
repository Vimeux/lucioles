//! /api/stations: search (autocomplete), one station, stops created by hand.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;

use crate::error::AppResult;
use crate::models::station::{ManualStationInput, StationSummary};
use crate::routes::AppState;
use crate::services::stations;

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    #[serde(default)]
    q: String,
    limit: Option<i64>,
}

pub async fn search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> AppResult<Json<Vec<StationSummary>>> {
    let limit = params.limit.unwrap_or(stations::MAX_RESULTS);
    Ok(Json(stations::search(&state.pool, &params.q, limit).await?))
}

pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<StationSummary>> {
    Ok(Json(stations::get(&state.pool, id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    Json(input): Json<ManualStationInput>,
) -> AppResult<(StatusCode, Json<StationSummary>)> {
    let station = stations::create_manual(&state.pool, &input).await?;
    Ok((StatusCode::CREATED, Json(station)))
}
