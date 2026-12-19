//! /api/trips and /api/journeys.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;

use crate::error::AppResult;
use crate::models::trip::{Journey, JourneyInput, Trip, TripInput};
use crate::routes::AppState;
use crate::services::trips;

pub async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<Trip>>> {
    Ok(Json(trips::list_trips(&state.pool).await?))
}

pub async fn get(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Json<Trip>> {
    Ok(Json(trips::get_trip(&state.pool, id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    Json(input): Json<TripInput>,
) -> AppResult<(StatusCode, Json<Trip>)> {
    let trip = trips::save_trip(&state.pool, None, &input).await?;
    Ok((StatusCode::CREATED, Json(trip)))
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<TripInput>,
) -> AppResult<Json<Trip>> {
    Ok(Json(trips::save_trip(&state.pool, Some(id), &input).await?))
}

pub async fn delete(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    trips::delete_trip(&state.pool, &state.photos_dir, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_journeys(State(state): State<AppState>) -> AppResult<Json<Vec<Journey>>> {
    Ok(Json(trips::list_journeys(&state.pool).await?))
}

pub async fn get_journey(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Journey>> {
    Ok(Json(trips::get_journey(&state.pool, id).await?))
}

pub async fn create_journey(
    State(state): State<AppState>,
    Json(input): Json<JourneyInput>,
) -> AppResult<(StatusCode, Json<Journey>)> {
    let journey = trips::save_journey(&state.pool, None, &input).await?;
    Ok((StatusCode::CREATED, Json(journey)))
}

pub async fn update_journey(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<JourneyInput>,
) -> AppResult<Json<Journey>> {
    Ok(Json(
        trips::save_journey(&state.pool, Some(id), &input).await?,
    ))
}

pub async fn delete_journey(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<StatusCode> {
    trips::delete_journey(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
