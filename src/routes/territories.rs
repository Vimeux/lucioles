//! /api/territories: countries and regions visited or crossed.

use axum::extract::{Query, State};
use axum::http::header::CACHE_CONTROL;
use axum::response::IntoResponse;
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

/// Never changes between two versions of the app: a day in the browser cache is harmless.
pub async fn outlines(State(state): State<AppState>) -> AppResult<impl IntoResponse> {
    let outlines = territories::outlines(&state.pool).await?;
    Ok(([(CACHE_CONTROL, "private, max-age=86400")], Json(outlines)))
}
