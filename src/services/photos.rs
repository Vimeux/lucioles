//! Photos: JPEG files on disk (compressed by the browser), details in the database.
//!
//! Each photo has two files in PHOTOS_DIR, named by the server: `<id>-<timestamp>.jpg` and
//! `<id>-<timestamp>-thumb.jpg`. A name is never reused, so browsers can cache files for ever.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context;
use chrono::{DateTime, NaiveDateTime, Utc};
use sqlx::{AssertSqlSafe, PgPool};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};
use crate::models::photo::Photo;

/// The browser sends 2048 px images, well under 2 MB: this only stops mistakes.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_THUMB_BYTES: usize = 512 * 1024;
const MAX_SIDE: u16 = 4096;
const MAX_CAPTION: usize = 300;

#[derive(Debug, Default)]
pub struct NewPhoto {
    pub upload_id: String,
    pub image: Vec<u8>,
    pub thumb: Vec<u8>,
    /// From the EXIF data: "2025-07-20T18:30:00+02:00", or without offset (local time).
    pub taken_at: Option<String>,
}

/// Creates the directory if needed and checks that it is writable, to fail at startup rather
/// than at the first upload.
pub async fn prepare_dir(dir: &Path) -> anyhow::Result<()> {
    tokio::fs::create_dir_all(dir)
        .await
        .with_context(|| format!("cannot create {}", dir.display()))?;
    let probe = dir.join(".write-test");
    tokio::fs::write(&probe, b"")
        .await
        .with_context(|| format!("{} is not writable", dir.display()))?;
    tokio::fs::remove_file(&probe).await?;
    Ok(())
}

/// Width and height of a JPEG, read from its headers. `None`: not a (complete) JPEG.
fn jpeg_size(data: &[u8]) -> Option<(u16, u16)> {
    if !data.starts_with(&[0xFF, 0xD8]) || !data.ends_with(&[0xFF, 0xD9]) {
        return None;
    }
    let mut at = 2;
    loop {
        // Segment: FF, marker, length (2 bytes, including themselves), content.
        if *data.get(at)? != 0xFF {
            return None;
        }
        let marker = *data.get(at + 1)?;
        if marker == 0xFF {
            at += 1; // padding
            continue;
        }
        let length = usize::from(u16::from_be_bytes([*data.get(at + 2)?, *data.get(at + 3)?]));
        match marker {
            // Start of frame (C4, C8 and CC are other segments).
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let height = u16::from_be_bytes([*data.get(at + 5)?, *data.get(at + 6)?]);
                let width = u16::from_be_bytes([*data.get(at + 7)?, *data.get(at + 8)?]);
                return (width > 0 && height > 0).then_some((width, height));
            }
            // Image data before any frame header: broken file.
            0xDA | 0xD9 => return None,
            _ if length < 2 => return None,
            _ => at += 2 + length,
        }
    }
}

fn check_image(data: &[u8], max_bytes: usize) -> Result<(u16, u16), String> {
    if data.len() > max_bytes {
        return Err("Photo trop lourde.".into());
    }
    let (width, height) =
        jpeg_size(data).ok_or_else(|| "Ce fichier n'est pas une image JPEG valide.".to_owned())?;
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err("Photo trop grande.".into());
    }
    Ok((width, height))
}

fn valid_upload_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[derive(Debug, PartialEq)]
enum TakenAt {
    Instant(DateTime<Utc>),
    Local(NaiveDateTime),
}

/// An unreadable date is ignored: it must not prevent keeping the photo.
fn parse_taken_at(text: &str) -> Option<TakenAt> {
    if let Ok(instant) = DateTime::parse_from_rfc3339(text) {
        return Some(TakenAt::Instant(instant.with_timezone(&Utc)));
    }
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(TakenAt::Local)
}

fn thumb_name(file: &str) -> String {
    format!("{}-thumb.jpg", file.trim_end_matches(".jpg"))
}

/// Written under a temporary name first: a file with its final name is always complete.
async fn write_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("part");
    let mut file = tokio::fs::File::create(&temporary).await?;
    file.write_all(data).await?;
    file.sync_all().await?;
    tokio::fs::rename(&temporary, path).await
}

/// The database no longer knows these photos: a leftover file is only worth a warning.
pub async fn remove_files(dir: &Path, files: &[String]) {
    for file in files {
        for name in [file.clone(), thumb_name(file)] {
            match tokio::fs::remove_file(dir.join(&name)).await {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    tracing::warn!(%error, name, "photo file not removed");
                }
                _ => {}
            }
        }
    }
}

const PHOTO_SELECT: &str = "
    SELECT p.id, p.trip_id, p.file_path AS file, p.caption, p.width, p.height,
           to_char(p.taken_at AT TIME ZONE coalesce(s.time_zone, 'Europe/Paris'),
                   'YYYY-MM-DD\"T\"HH24:MI') AS taken_at
    FROM photos p
    JOIN trips tr ON tr.id = p.trip_id
    JOIN stations s ON s.id = tr.from_station_id";

async fn get_photo(pool: &PgPool, id: i64) -> AppResult<Photo> {
    let sql = format!("{PHOTO_SELECT} WHERE p.id = $1");
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn trip_photos(pool: &PgPool, trip_id: i64) -> AppResult<Vec<Photo>> {
    let sql = format!("{PHOTO_SELECT} WHERE p.trip_id = $1 ORDER BY p.taken_at NULLS LAST, p.id");
    Ok(sqlx::query_as(AssertSqlSafe(sql))
        .bind(trip_id)
        .fetch_all(pool)
        .await?)
}

/// Photos of every trip of a journey, trip after trip.
pub async fn journey_photos(pool: &PgPool, journey_id: i64) -> AppResult<Vec<Photo>> {
    let sql = format!(
        "{PHOTO_SELECT} WHERE tr.journey_id = $1
         ORDER BY tr.departed_at, tr.id, p.taken_at NULLS LAST, p.id"
    );
    Ok(sqlx::query_as(AssertSqlSafe(sql))
        .bind(journey_id)
        .fetch_all(pool)
        .await?)
}

pub async fn add_photo(
    pool: &PgPool,
    dir: &Path,
    trip_id: i64,
    photo: &NewPhoto,
) -> AppResult<Photo> {
    if !valid_upload_id(&photo.upload_id) {
        return Err(AppError::bad_request("Envoi invalide."));
    }
    let (width, height) =
        check_image(&photo.image, MAX_IMAGE_BYTES).map_err(AppError::BadRequest)?;
    check_image(&photo.thumb, MAX_THUMB_BYTES).map_err(AppError::BadRequest)?;

    let mut tx = pool.begin().await?;
    // Locks the trip: it cannot be deleted meanwhile, and two identical uploads go one by one.
    let time_zone: String = sqlx::query_scalar(
        "SELECT coalesce(s.time_zone, 'Europe/Paris')
         FROM trips tr JOIN stations s ON s.id = tr.from_station_id
         WHERE tr.id = $1 FOR UPDATE OF tr",
    )
    .bind(trip_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;

    // Retry of an upload that had in fact succeeded.
    let existing: Option<(i64, i64)> =
        sqlx::query_as("SELECT id, trip_id FROM photos WHERE upload_id = $1")
            .bind(&photo.upload_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((id, owner)) = existing {
        if owner != trip_id {
            return Err(AppError::bad_request("Envoi invalide."));
        }
        tx.rollback().await?;
        return get_photo(pool, id).await;
    }

    let id: i64 = sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('photos', 'id'))")
        .fetch_one(&mut *tx)
        .await?;
    let file = format!("{id}-{}.jpg", Utc::now().timestamp_millis());
    let (instant, local) = match photo.taken_at.as_deref().and_then(parse_taken_at) {
        Some(TakenAt::Instant(instant)) => (Some(instant), None),
        Some(TakenAt::Local(local)) => (None, Some(local)),
        None => (None, None),
    };

    let stored = async {
        write_file(&dir.join(&file), &photo.image)
            .await
            .context("cannot write the photo")?;
        write_file(&dir.join(thumb_name(&file)), &photo.thumb)
            .await
            .context("cannot write the thumbnail")?;
        sqlx::query(
            "INSERT INTO photos (id, trip_id, file_path, taken_at, width, height, size_bytes,
                                 upload_id)
             OVERRIDING SYSTEM VALUE
             VALUES ($1, $2, $3, coalesce($4, $5::timestamp AT TIME ZONE $6), $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(trip_id)
        .bind(&file)
        .bind(instant)
        .bind(local)
        .bind(&time_zone)
        .bind(i32::from(width))
        .bind(i32::from(height))
        .bind(i32::try_from(photo.image.len()).context("photo too large")?)
        .bind(&photo.upload_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        AppResult::Ok(())
    }
    .await;
    if let Err(error) = stored {
        remove_files(dir, &[file]).await;
        return Err(error);
    }
    get_photo(pool, id).await
}

pub async fn set_caption(pool: &PgPool, id: i64, caption: Option<&str>) -> AppResult<Photo> {
    let caption = caption.map(str::trim).filter(|c| !c.is_empty());
    if caption.is_some_and(|c| c.chars().count() > MAX_CAPTION) {
        return Err(AppError::bad_request(format!(
            "Légende : {MAX_CAPTION} caractères au plus."
        )));
    }
    sqlx::query("UPDATE photos SET caption = $2 WHERE id = $1")
        .bind(id)
        .bind(caption)
        .execute(pool)
        .await?;
    get_photo(pool, id).await
}

pub async fn delete_photo(pool: &PgPool, dir: &Path, id: i64) -> AppResult<()> {
    let file: String = sqlx::query_scalar("DELETE FROM photos WHERE id = $1 RETURNING file_path")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound)?;
    remove_files(dir, &[file]).await;
    Ok(())
}

/// Path of a photo or thumbnail. Only names known to the database are ever opened.
pub async fn file_path(pool: &PgPool, dir: &Path, name: &str) -> AppResult<PathBuf> {
    let thumb = name.ends_with("-thumb.jpg");
    let file: String = sqlx::query_scalar("SELECT file_path FROM photos WHERE file_path = $1")
        .bind(name.replace("-thumb.jpg", ".jpg"))
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(dir.join(if thumb { thumb_name(&file) } else { file }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::trips::delete_trip;

    /// Headers of a JPEG of the given size (enough for the server, which never decodes it).
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00];
        data.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        data.extend(height.to_be_bytes());
        data.extend(width.to_be_bytes());
        data.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        data
    }

    fn new_photo(upload_id: &str, taken_at: Option<&str>) -> NewPhoto {
        NewPhoto {
            upload_id: upload_id.into(),
            image: jpeg(2048, 1536),
            thumb: jpeg(480, 360),
            taken_at: taken_at.map(Into::into),
        }
    }

    async fn setup(pool: &PgPool, name: &str) -> (PathBuf, i64) {
        let dir = std::env::temp_dir().join(format!("lucioles-{name}-{}", std::process::id()));
        prepare_dir(&dir).await.expect("directory");
        let trip = sqlx::query_scalar(
            "WITH s AS (
                 INSERT INTO stations (name, kind, position, country, time_zone, source, source_ref)
                 VALUES ('A', 'train', ST_MakePoint(-0.1, 51.5)::geography, 'GB', 'Europe/London', 'trainline', 'a'),
                        ('B', 'train', ST_MakePoint(2.3, 48.8)::geography, 'FR', 'Europe/Paris', 'trainline', 'b')
                 RETURNING id)
             INSERT INTO trips (from_station_id, to_station_id, departed_at, mode, track_source)
             SELECT min(id), max(id), '2025-07-20T10:00:00Z', 'train', 'straight' FROM s
             RETURNING id",
        )
        .fetch_one(pool)
        .await
        .expect("trip");
        (dir, trip)
    }

    fn files(dir: &Path) -> usize {
        std::fs::read_dir(dir).expect("directory").count()
    }

    #[test]
    fn only_complete_jpegs_are_accepted() {
        assert_eq!(jpeg_size(&jpeg(2048, 1536)), Some((2048, 1536)));
        assert_eq!(jpeg_size(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(jpeg_size(b"<html></html>"), None);
        assert_eq!(jpeg_size(&[]), None);
        let full = jpeg(10, 10);
        assert_eq!(jpeg_size(&full[..full.len() - 2]), None, "truncated");
        assert_eq!(jpeg_size(&[0xFF, 0xD8, 0xFF, 0xD9]), None, "no image");
        assert!(check_image(&jpeg(5000, 10), MAX_IMAGE_BYTES).is_err());
        assert!(check_image(&full, 5).is_err());
    }

    #[test]
    fn taken_at_with_or_without_offset() {
        assert!(matches!(
            parse_taken_at("2025-07-20T18:30:00+02:00"),
            Some(TakenAt::Instant(i)) if i.to_rfc3339() == "2025-07-20T16:30:00+00:00"
        ));
        assert!(matches!(
            parse_taken_at("2025-07-20T18:30:00"),
            Some(TakenAt::Local(_))
        ));
        assert_eq!(parse_taken_at("0000:00:00"), None);
    }

    #[sqlx::test]
    async fn photos_are_sorted_by_time_and_retries_do_not_duplicate(pool: PgPool) {
        let (dir, trip) = setup(&pool, "sorted").await;
        for (upload, taken_at) in [
            ("upload-undated", None),
            ("upload-later", Some("2025-07-20T12:00:00")), // local London time
            ("upload-first", Some("2025-07-20T12:30:00+02:00")), // 11:30 in London
            ("upload-later", Some("2025-07-20T12:00:00")), // retry
        ] {
            add_photo(&pool, &dir, trip, &new_photo(upload, taken_at))
                .await
                .expect("photo");
        }
        let photos = trip_photos(&pool, trip).await.expect("photos");
        let times: Vec<Option<&str>> = photos.iter().map(|p| p.taken_at.as_deref()).collect();
        assert_eq!(
            times,
            [Some("2025-07-20T11:30"), Some("2025-07-20T12:00"), None]
        );
        assert_eq!((photos[0].width, photos[0].height), (2048, 1536));
        assert_eq!(files(&dir), 6, "an image and a thumbnail each");

        let name = &photos[0].file;
        assert!(file_path(&pool, &dir, name).await.expect("path").exists());
        let thumb = file_path(&pool, &dir, &thumb_name(name)).await;
        assert!(thumb.expect("path").exists());
        for unknown in ["../Cargo.toml", "1.jpg", ""] {
            assert!(matches!(
                file_path(&pool, &dir, unknown).await,
                Err(AppError::NotFound)
            ));
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[sqlx::test]
    async fn refused_photos_leave_nothing_behind(pool: PgPool) {
        let (dir, trip) = setup(&pool, "refused").await;
        let mut not_an_image = new_photo("upload-bad", None);
        not_an_image.image = b"hello".to_vec();
        assert!(matches!(
            add_photo(&pool, &dir, trip, &not_an_image).await,
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            add_photo(&pool, &dir, trip + 1, &new_photo("upload-lost", None)).await,
            Err(AppError::NotFound)
        ));
        assert_eq!(files(&dir), 0);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[sqlx::test]
    async fn deleting_a_photo_or_its_trip_removes_the_files(pool: PgPool) {
        let (dir, trip) = setup(&pool, "deleted").await;
        let first = add_photo(&pool, &dir, trip, &new_photo("upload-one", None))
            .await
            .expect("photo");
        add_photo(&pool, &dir, trip, &new_photo("upload-two", None))
            .await
            .expect("photo");
        let captioned = set_caption(&pool, first.id, Some("  La mer  "))
            .await
            .expect("caption");
        assert_eq!(captioned.caption.as_deref(), Some("La mer"));

        delete_photo(&pool, &dir, first.id).await.expect("delete");
        assert_eq!(files(&dir), 2);
        delete_trip(&pool, &dir, trip).await.expect("delete trip");
        assert_eq!(files(&dir), 0);
        assert!(trip_photos(&pool, trip).await.expect("photos").is_empty());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
