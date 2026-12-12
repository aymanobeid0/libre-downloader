use anyhow::Result;
use ld_daemon::Daemon;
use ld_protocol::config::DataDir;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ld_daemon=info,ld_core=warn".into()),
        )
        .init();

    let data = DataDir::default_location()?;
    let daemon = Daemon::start(data, None).await?;
    println!("Libre Downloader daemon on http://{}  (Ctrl+C to stop)", daemon.addr);
    tokio::select! {
        r = tokio::signal::ctrl_c() => r?,
        _ = daemon.stop_requested() => {}
    }
    println!("Stopping; running downloads will resume next time.");
    daemon.shutdown().await;
    Ok(())
}
