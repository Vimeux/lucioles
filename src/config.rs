//! Configuration read from environment variables (and `.env` in development).

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::services::transitous::DEFAULT_URL;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub static_dir: PathBuf,
    pub photos_dir: PathBuf,
    /// None: search by train number turned off (Transitous requires a contact).
    pub transitous_user_agent: Option<String>,
    pub transitous_url: String,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL is not set")?;
        let bind_addr = std::env::var("BIND_ADDR")
            .unwrap_or_else(|_| "127.0.0.1:8080".to_owned())
            .parse()
            .context("BIND_ADDR is not a valid socket address")?;
        let static_dir = std::env::var("STATIC_DIR")
            .unwrap_or_else(|_| "web/dist".to_owned())
            .into();
        let photos_dir = std::env::var("PHOTOS_DIR")
            .unwrap_or_else(|_| "data/photos".to_owned())
            .into();
        let transitous_user_agent = std::env::var("TRANSITOUS_USER_AGENT")
            .ok()
            .filter(|v| !v.trim().is_empty() && !v.contains("(+contact)"));
        let transitous_url =
            std::env::var("TRANSITOUS_URL").unwrap_or_else(|_| DEFAULT_URL.to_owned());
        Ok(Self {
            database_url,
            bind_addr,
            static_dir,
            photos_dir,
            transitous_user_agent,
            transitous_url,
        })
    }
}
