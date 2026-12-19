//! HTTP router: JSON API under `/api`, the front (web/dist) for everything else.

mod badges;
mod imports;
mod map;
mod photos;
mod recap;
mod stations;
mod stats;
mod status;
mod territories;
mod trains;
mod trips;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::error::AppResult;
use crate::services::photos::MAX_IMAGE_BYTES;
use crate::services::transitous::Transitous;

#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub photos_dir: PathBuf,
    pub transitous: Option<Arc<Transitous>>,
}

pub fn router(
    pool: PgPool,
    static_dir: &Path,
    photos_dir: &Path,
    transitous: Option<Transitous>,
) -> Router {
    let api = Router::new()
        .route("/health", get(status::health))
        .route("/status", get(status::status))
        .route("/map", get(map::data))
        .route("/stats", get(stats::stats))
        .route("/badges", get(badges::list))
        .route("/badges/seen", post(badges::seen))
        .route("/recaps/{year}", get(recap::get))
        .route("/territories/outlines", get(territories::outlines))
        .route("/territories", get(territories::list))
        .route("/territories/map", get(territories::map))
        .route("/stations", get(stations::search).post(stations::create))
        .route("/stations/{id}", get(stations::get))
        .route("/trains", get(trains::search))
        .route("/trips", get(trips::list).post(trips::create))
        .route(
            "/trips/{id}",
            get(trips::get).put(trips::update).delete(trips::delete),
        )
        .route(
            "/journeys",
            get(trips::list_journeys).post(trips::create_journey),
        )
        .route(
            "/journeys/{id}",
            get(trips::get_journey)
                .put(trips::update_journey)
                .delete(trips::delete_journey),
        )
        .route(
            "/trips/{id}/photos",
            get(photos::of_trip)
                .post(photos::add)
                // Image, thumbnail and form overhead.
                .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 1024 * 1024)),
        )
        .route("/imports", get(imports::list))
        .route("/imports/{id}", get(imports::get))
        .route("/imports/{id}/accept", post(imports::accept))
        .route("/imports/{id}/ignore", post(imports::ignore))
        .route("/imports/{id}/restore", post(imports::restore))
        .route("/trips/{id}/track", post(trips::find_track))
        .route("/journeys/{id}/photos", get(photos::of_journey))
        .route("/photos/{id}", put(photos::update).delete(photos::delete))
        .route("/photos/files/{name}", get(photos::file))
        .fallback(api_not_found);
    let front = ServeDir::new(static_dir).fallback(ServeFile::new(static_dir.join("index.html")));
    Router::new()
        .nest("/api", api)
        .fallback_service(front)
        .layer(TraceLayer::new_for_http())
        .with_state(AppState {
            pool,
            photos_dir: photos_dir.to_owned(),
            transitous: transitous.map(Arc::new),
        })
}

/// Today in France.
async fn current_date(pool: &PgPool) -> AppResult<NaiveDate> {
    Ok(
        sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Europe/Paris')::date")
            .fetch_one(pool)
            .await?,
    )
}

async fn api_not_found() -> (StatusCode, Json<Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "Introuvable." })),
    )
}
