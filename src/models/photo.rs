//! Photos attached to trips.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Photo {
    pub id: i64,
    pub trip_id: i64,
    /// File name, unique for ever: served at `/api/photos/files/{file}`.
    pub file: String,
    pub caption: Option<String>,
    /// Local date and time at the departure station.
    pub taken_at: Option<String>,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PhotoInput {
    pub caption: Option<String>,
}
