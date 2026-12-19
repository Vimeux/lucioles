//! /api/territories: countries and regions visited or crossed.

use axum::extract::{Query, State};
use axum::Json;
use serde_json::Value;

use crate::error::AppResult;
use crate::routes::AppState;
use crate::services::territories::{self, Territories, TerritoryFilter};

pub async fn list(
    State(state): State<AppState>,
    Query(filter): Query<TerritoryFilter>,
) -> AppResult<Json<Territories>> {
    Ok(Json(territories::list(&state.pool, &filter).await?))
}

pub async fn map(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(territories::map(&state.pool).await?))
}
