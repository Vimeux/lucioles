//! /api/trips and /api/journeys.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;

use crate::error::{AppError, AppResult};
use crate::models::trip::{Journey, JourneyInput, Trip, TripInput};
use crate::routes::{current_date, AppState};
use crate::services::{tracks, trips};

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
    search_track_later(&state, &trip);
    Ok((StatusCode::CREATED, Json(trip)))
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<TripInput>,
) -> AppResult<Json<Trip>> {
    let trip = trips::save_trip(&state.pool, Some(id), &input).await?;
    search_track_later(&state, &trip);
    Ok(Json(trip))
}

/// Saving never waits for Transitous: the real track arrives a few seconds later.
pub(super) fn search_track_later(state: &AppState, trip: &Trip) {
    if trip.track_source != "straight" || trip.track_searched {
        return;
    }
    let (Some(client), pool, id) = (state.transitous.clone(), state.pool.clone(), trip.id) else {
        return;
    };
    tokio::spawn(async move {
        let found = async {
            let today = current_date(&pool).await?;
            tracks::find_track(&pool, &client, id, today).await
        };
        // Not lost: the journal offers to search again.
        if let Err(error) = found.await {
            tracing::warn!(trip = id, %error, "track search failed");
        }
    });
}

/// POST: searches the real track now, and answers with the trip.
pub async fn find_track(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Trip>> {
    let client = state.transitous.as_ref().ok_or_else(|| {
        AppError::Unavailable("La recherche de tracés n'est pas configurée.".into())
    })?;
    let today = current_date(&state.pool).await?;
    Ok(Json(
        tracks::find_track(&state.pool, client, id, today).await?,
    ))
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
