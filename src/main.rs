mod config;
mod db;
mod error;
mod models;
mod routes;
mod services;

use anyhow::{bail, Context, Result};
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::services::transitous::Transitous;

#[tokio::main]
async fn main() -> Result<()> {
    // A missing .env is fine (production passes real environment variables).
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("lucioles=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["serve"] => serve(config).await,
        ["import-stations", path] => import_stations(config, path).await,
        ["import-proposals", path] => import_proposals(config, path).await,
        ["healthcheck"] => healthcheck(config).await,
        _ => bail!(
            "usage: lucioles [serve] | lucioles import-stations <stations.csv> \
             | lucioles import-proposals <trips.json | -> | lucioles healthcheck"
        ),
    }
}

async fn serve(config: Config) -> Result<()> {
    let pool = db::connect(&config.database_url).await?;
    services::photos::prepare_dir(&config.photos_dir).await?;
    services::territories::load(&pool).await?;
    let transitous = match &config.transitous_user_agent {
        Some(user_agent) => Some(Transitous::new(user_agent, &config.transitous_url)?),
        None => {
            tracing::warn!("TRANSITOUS_USER_AGENT has no contact: search by train number is off");
            None
        }
    };
    let app = routes::router(pool, &config.static_dir, &config.photos_dir, transitous);
    let listener = tokio::net::TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("cannot listen on {}", config.bind_addr))?;
    tracing::info!(addr = %config.bind_addr, "Lucioles is listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn import_stations(config: Config, path: &str) -> Result<()> {
    let pool = db::connect(&config.database_url).await?;
    let file = std::fs::File::open(path).with_context(|| format!("cannot open {path}"))?;
    let summary = services::stations_import::import(&pool, file).await?;
    tracing::info!(
        upserted = summary.upserted,
        skipped_city = summary.skipped_city,
        skipped_airport = summary.skipped_airport,
        skipped_no_position = summary.skipped_no_position,
        "stations imported"
    );
    Ok(())
}

/// Queues trips read from ticket mails; "-" reads the standard input, so that the list never has
/// to be written on the server.
async fn import_proposals(config: Config, path: &str) -> Result<()> {
    let text = if path == "-" {
        std::io::read_to_string(std::io::stdin()).context("cannot read the standard input")?
    } else {
        std::fs::read_to_string(path).with_context(|| format!("cannot open {path}"))?
    };
    let file = serde_json::from_str(&text).context("invalid proposals")?;
    let pool = db::connect(&config.database_url).await?;
    let summary = services::imports::queue(&pool, &file).await?;
    tracing::info!(
        queued = summary.queued,
        already_handled = summary.already_handled,
        upcoming = summary.upcoming,
        new_stations = summary.new_stations,
        "proposals queued"
    );
    Ok(())
}

/// Docker healthcheck: the final image has neither curl nor a shell, so the binary checks itself
/// by calling `/api/health` on its own port (which also checks the database).
async fn healthcheck(config: Config) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], config.bind_addr.port()));
    let check = async {
        let mut stream = tokio::net::TcpStream::connect(addr).await?;
        stream
            .write_all(b"GET /api/health HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .await?;
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await?;
        anyhow::Ok(response)
    };
    let response = tokio::time::timeout(std::time::Duration::from_secs(3), check)
        .await
        .context("healthcheck timed out")??;
    if response.starts_with(b"HTTP/1.0 200") || response.starts_with(b"HTTP/1.1 200") {
        Ok(())
    } else {
        bail!("unhealthy: {}", String::from_utf8_lossy(&response))
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
