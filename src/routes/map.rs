//! /api/map: everything the map draws, in one request.

use axum::extract::State;
use axum::Json;
use serde_json::Value;

use crate::error::AppResult;
use crate::routes::AppState;
use crate::services::map;

pub async fn data(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(map::map_data(&state.pool).await?))
}
