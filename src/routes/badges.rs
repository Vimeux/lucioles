//! /api/badges: every badge, lit or not.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;

use crate::error::AppResult;
use crate::routes::AppState;
use crate::services::badges::{self, Badge};

pub async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<Badge>>> {
    Ok(Json(badges::list(&state.pool).await?))
}

pub async fn seen(State(state): State<AppState>) -> AppResult<StatusCode> {
    badges::mark_seen(&state.pool).await?;
    Ok(StatusCode::NO_CONTENT)
}
