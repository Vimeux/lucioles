//! /api/imports: trips read from ticket mails, waiting for the user.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;

use crate::error::AppResult;
use crate::models::import::Import;
use crate::models::trip::{Trip, TripInput};
use crate::routes::trips::search_track_later;
use crate::routes::AppState;
use crate::services::imports;

pub async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<Import>>> {
    Ok(Json(imports::pending(&state.pool).await?))
}

pub async fn get(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<Import>> {
    Ok(Json(imports::get(&state.pool, id).await?))
}

/// Without a body, the trip is saved as proposed.
pub async fn accept(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    corrected: Option<Json<TripInput>>,
) -> AppResult<(StatusCode, Json<Trip>)> {
    let trip = imports::accept(&state.pool, id, corrected.map(|Json(input)| input)).await?;
    search_track_later(&state, &trip);
    Ok((StatusCode::CREATED, Json(trip)))
}

pub async fn ignore(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    imports::ignore(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn restore(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    imports::restore(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
