//! /api/recaps/{year}

use axum::extract::{Path, State};
use axum::Json;

use crate::error::AppResult;
use crate::routes::AppState;
use crate::services::recap::{self, Recap};

pub async fn get(State(state): State<AppState>, Path(year): Path<i32>) -> AppResult<Json<Recap>> {
    Ok(Json(recap::recap(&state.pool, year).await?))
}
