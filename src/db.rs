//! Database pool, PostGIS check and migrations.

use anyhow::{bail, Context, Result};
use sqlx::postgres::{PgPool, PgPoolOptions};

pub async fn connect(database_url: &str) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await
        .context("cannot connect to PostgreSQL")?;
    ensure_postgis_available(&pool).await?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("database migrations failed")?;
    Ok(pool)
}

/// Fails early with a clear message when the server has no PostGIS extension.
async fn ensure_postgis_available(pool: &PgPool) -> Result<()> {
    let available: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'postgis')",
    )
    .fetch_one(pool)
    .await?;
    if !available {
        bail!(
            "the PostGIS extension is not available on this PostgreSQL server \
             (use the postgis/postgis image)"
        );
    }
    Ok(())
}

pub async fn postgis_version(pool: &PgPool) -> Result<String> {
    Ok(sqlx::query_scalar("SELECT postgis_lib_version()")
        .fetch_one(pool)
        .await?)
}
