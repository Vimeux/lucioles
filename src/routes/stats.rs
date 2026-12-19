//! /api/stats: totals and breakdowns, optionally for one year and one mode.

use axum::extract::{Query, State};
use axum::Json;

use crate::error::AppResult;
use crate::routes::AppState;
use crate::services::stats::{self, Stats, StatsFilter};

pub async fn stats(
    State(state): State<AppState>,
    Query(filter): Query<StatsFilter>,
) -> AppResult<Json<Stats>> {
    Ok(Json(stats::stats(&state.pool, &filter).await?))
}
