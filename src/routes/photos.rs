//! /api/photos, and the photos of a trip or a journey.

use axum::extract::multipart::MultipartError;
use axum::extract::{Multipart, Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::error::{AppError, AppResult};
use crate::models::photo::{Photo, PhotoInput};
use crate::routes::AppState;
use crate::services::photos::{self, NewPhoto};

pub async fn of_trip(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Vec<Photo>>> {
    Ok(Json(photos::trip_photos(&state.pool, id).await?))
}

pub async fn of_journey(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Vec<Photo>>> {
    Ok(Json(photos::journey_photos(&state.pool, id).await?))
}

fn unreadable(error: MultipartError) -> AppError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::bad_request("Photo trop lourde.")
    } else {
        AppError::bad_request("Envoi interrompu ou illisible.")
    }
}

/// Multipart form: `upload_id`, `taken_at` (optional), `image` and `thumb` (JPEG).
pub async fn add(
    State(state): State<AppState>,
    Path(trip_id): Path<i64>,
    mut form: Multipart,
) -> AppResult<(StatusCode, Json<Photo>)> {
    let mut photo = NewPhoto::default();
    while let Some(field) = form.next_field().await.map_err(unreadable)? {
        match field.name().unwrap_or_default() {
            "upload_id" => photo.upload_id = field.text().await.map_err(unreadable)?,
            "taken_at" => photo.taken_at = Some(field.text().await.map_err(unreadable)?),
            "image" => photo.image = field.bytes().await.map_err(unreadable)?.to_vec(),
            "thumb" => photo.thumb = field.bytes().await.map_err(unreadable)?.to_vec(),
            _ => {}
        }
    }
    let saved = photos::add_photo(&state.pool, &state.photos_dir, trip_id, &photo).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<PhotoInput>,
) -> AppResult<Json<Photo>> {
    Ok(Json(
        photos::set_caption(&state.pool, id, input.caption.as_deref()).await?,
    ))
}

pub async fn delete(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    photos::delete_photo(&state.pool, &state.photos_dir, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn file(State(state): State<AppState>, Path(name): Path<String>) -> AppResult<Response> {
    let path = photos::file_path(&state.pool, &state.photos_dir, &name).await?;
    let data = tokio::fs::read(&path).await.map_err(|error| {
        tracing::error!(%error, path = %path.display(), "photo file missing");
        AppError::NotFound
    })?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        data,
    )
        .into_response())
}
