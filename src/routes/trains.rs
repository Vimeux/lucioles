//! GET /api/trains?station_id=&date=&number=&mode=: find a train or coach by its number.

use axum::extract::{Query, State};
use axum::Json;

use crate::error::{AppError, AppResult};
use crate::models::train::{TrainQuery, TrainSearch};
use crate::routes::AppState;

pub async fn search(
    State(state): State<AppState>,
    Query(query): Query<TrainQuery>,
) -> AppResult<Json<TrainSearch>> {
    let client = state.transitous.as_ref().ok_or_else(|| {
        AppError::Unavailable("La recherche par numéro n'est pas configurée.".into())
    })?;
    let today = sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Europe/Paris')::date")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(client.search(&state.pool, &query, today).await?))
}
