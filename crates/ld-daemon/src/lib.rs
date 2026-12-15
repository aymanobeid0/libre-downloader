//! `ld-daemon`: the Libre Downloader background service.
//!
//! Owns the download queue and exposes it on a local API. The desktop app,
//! the `ld` CLI and the browser extension are all clients of it.

pub mod api;
pub mod manager;
pub mod media;
mod power;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use anyhow::{Context, Result};
use ld_protocol::config::DataDir;
use tokio::net::TcpListener;
use tracing::info;

pub use manager::Manager;

/// A started daemon. Dropping it does not stop it; call [`Daemon::shutdown`].
pub struct Daemon {
    pub addr: SocketAddr,
    pub manager: Arc<Manager>,
    server: tokio::task::JoinHandle<std::io::Result<()>>,
    scheduler: tokio::task::JoinHandle<()>,
    stop: Arc<tokio::sync::Notify>,
}

impl Daemon {
    /// Start on 127.0.0.1. `port` overrides the configured one (0 = any free port).
    pub async fn start(data: DataDir, port: Option<u16>) -> Result<Self> {
        std::fs::create_dir_all(data.path()).with_context(|| format!("creating {}", data.path().display()))?;
        let settings = data.load_settings()?;
        let token = ensure_token(&data)?;
        let manager = Manager::new(data.clone(), settings.clone()).await?;

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port.unwrap_or(settings.port)))
            .await
            .context("binding the API port (is another daemon already running?)")?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(tokio::sync::Notify::new());
        let app = api::router(api::AppState {
            manager: manager.clone(),
            token: token.into(),
            stop: stop.clone(),
        });
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let scheduler = tokio::spawn(manager.clone().run_scheduler());
        info!(%addr, data = %data.path().display(), version = env!("CARGO_PKG_VERSION"), "daemon listening");
        Ok(Self {
            addr,
            manager,
            server,
            scheduler,
            stop,
        })
    }

    /// Resolves when a client asks the service to stop (`POST /v1/shutdown`).
    pub async fn stop_requested(&self) {
        self.stop.notified().await
    }

    /// Stop the API and every download; running downloads resume on next start.
    pub async fn shutdown(self) {
        self.server.abort();
        self.scheduler.abort();
        self.manager.shutdown().await;
    }
}

/// Read the API token, creating a random one on first start.
pub fn ensure_token(data: &DataDir) -> Result<String> {
    let path = data.token_file();
    if let Ok(t) = std::fs::read_to_string(&path)
        && t.trim().len() >= 32
    {
        return Ok(t.trim().to_owned());
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no system randomness: {e}"))?;
    let token = hex::encode(bytes);
    std::fs::write(&path, &token)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(token)
}
