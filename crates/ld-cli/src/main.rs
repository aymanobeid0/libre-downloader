//! `ld`: command-line client for Libre Downloader.
//!
//! `ld get` drives the engine directly, without the daemon. The other
//! commands (`add`, `list`, `pause`...) control a running `ld-daemon`.

mod remote;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use indicatif::{HumanBytes, ProgressBar, ProgressStyle};
use ld_core::{DownloadOptions, Downloader, Progress, Target};

#[derive(Parser)]
#[command(name = "ld", version, about = "Libre Downloader command-line client")]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Show detailed logs (or set RUST_LOG=debug)
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Download a file. Run the same command again to resume an interrupted download.
    Get {
        url: String,
        /// Save to this file
        #[arg(short, long, conflicts_with = "dir")]
        output: Option<PathBuf>,
        /// Save into this directory (default: current directory)
        #[arg(short, long)]
        dir: Option<PathBuf>,
        /// Parallel connections (1-32)
        #[arg(short, long, default_value_t = 8, value_parser = clap::value_parser!(u8).range(1..=32))]
        connections: u8,
        /// Retries per segment before giving up
        #[arg(long, default_value_t = 8)]
        retries: u32,
        /// Verify the finished file against this SHA-256 (hex)
        #[arg(long)]
        sha256: Option<String>,
        /// Extra request header, e.g. -H "Cookie: a=b" (repeatable)
        #[arg(short = 'H', long = "header")]
        headers: Vec<String>,
        /// Replace the output file if it already exists
        #[arg(long)]
        overwrite: bool,
    },
    /// Add a download to the daemon's queue
    Add {
        url: String,
        /// Save into this directory (default: the daemon's download folder)
        #[arg(short, long)]
        dir: Option<PathBuf>,
        /// Higher starts first
        #[arg(short, long)]
        priority: Option<i64>,
        /// Parallel connections (1-32)
        #[arg(short, long)]
        connections: Option<u32>,
        /// Add without starting
        #[arg(long)]
        paused: bool,
    },
    /// List the daemon's downloads
    List,
    /// Pause a download
    Pause { id: i64 },
    /// Resume a paused or failed download
    Resume { id: i64 },
    /// Remove a download from the list
    Rm {
        id: i64,
        /// Also delete the file (or the partial file)
        #[arg(long)]
        delete_file: bool,
    },
    /// Show the daemon's settings
    Settings,
    /// Show what the server reports about a URL without downloading it
    Info { url: String },
    /// Print the SHA-256 of a local file
    Hash { file: PathBuf },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let filter = if cli.verbose {
        "ld_core=debug,ld=debug"
    } else {
        "ld_core=warn"
    };
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| filter.into()))
        .with_writer(std::io::stderr)
        .init();

    match run(cli.command).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cmd: Command) -> Result<ExitCode> {
    match cmd {
        Command::Get {
            url,
            output,
            dir,
            connections,
            retries,
            sha256,
            headers,
            overwrite,
        } => {
            let headers = headers
                .iter()
                .map(|h| match h.split_once(':') {
                    Some((k, v)) => Ok((k.trim().to_owned(), v.trim().to_owned())),
                    None => bail!("header must look like \"Name: value\", got {h:?}"),
                })
                .collect::<Result<Vec<_>>>()?;
            let opts = DownloadOptions {
                connections: connections as usize,
                max_retries: retries,
                expected_sha256: sha256,
                overwrite,
                headers,
                ..Default::default()
            };
            let target = match output {
                Some(file) => Target::File(file),
                None => Target::Dir(dir.unwrap_or_else(|| PathBuf::from("."))),
            };
            get(url, target, opts).await
        }
        Command::Add {
            url,
            dir,
            priority,
            connections,
            paused,
        } => {
            let req = ld_protocol::AddDownload {
                url,
                save_dir: dir.map(|d| {
                    std::path::absolute(d)
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
                priority,
                connections,
                paused,
                ..Default::default()
            };
            let d = remote::Remote::connect()?.add(&req).await?;
            println!("Added #{} ({})", d.id, d.status.as_str());
            Ok(ExitCode::SUCCESS)
        }
        Command::List => {
            remote::print_list(&remote::Remote::connect()?.list().await?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Pause { id } => {
            let d = remote::Remote::connect()?.action(id, "pause").await?;
            println!("#{} {}", d.id, d.status.as_str());
            Ok(ExitCode::SUCCESS)
        }
        Command::Resume { id } => {
            let d = remote::Remote::connect()?.action(id, "resume").await?;
            println!("#{} {}", d.id, d.status.as_str());
            Ok(ExitCode::SUCCESS)
        }
        Command::Rm { id, delete_file } => {
            remote::Remote::connect()?.remove(id, delete_file).await?;
            println!("Removed #{id}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Settings => {
            let s = remote::Remote::connect()?.settings().await?;
            println!("{}", serde_json::to_string_pretty(&s)?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Info { url } => {
            let info = Downloader::new(DownloadOptions::default())?.probe(&url).await?;
            println!("URL:          {}", info.final_url);
            println!("File name:    {}", info.filename);
            println!(
                "Size:         {}",
                info.total_size
                    .map_or("unknown".into(), |s| format!("{} ({s} bytes)", HumanBytes(s)))
            );
            println!("Resumable:    {}", if info.accepts_ranges { "yes" } else { "no" });
            println!("ETag:         {}", info.etag.as_deref().unwrap_or("-"));
            println!("Last-Modified: {}", info.last_modified.as_deref().unwrap_or("-"));
            Ok(ExitCode::SUCCESS)
        }
        Command::Hash { file } => {
            println!("{}  {}", ld_core::sha256_file(&file).await?, file.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}

async fn get(url: String, target: Target, opts: DownloadOptions) -> Result<ExitCode> {
    let downloader = Downloader::new(opts)?;
    let progress = Progress::new();
    let bar = ProgressBar::new_spinner();
    let ui = tokio::spawn(draw_progress(bar.clone(), progress.clone()));

    let result = tokio::select! {
        r = downloader.download(&url, target, progress.clone()) => Some(r),
        _ = tokio::signal::ctrl_c() => None,
    };
    ui.abort();
    match result {
        Some(Ok(path)) => {
            bar.finish_and_clear();
            println!("Saved {} ({})", path.display(), HumanBytes(progress.downloaded()));
            Ok(ExitCode::SUCCESS)
        }
        Some(Err(e)) => {
            bar.abandon();
            Err(e)
        }
        None => {
            bar.abandon();
            eprintln!("\nPaused. Run the same command again to resume.");
            Ok(ExitCode::from(130))
        }
    }
}

async fn draw_progress(bar: ProgressBar, progress: Arc<Progress>) {
    let mut sized = false;
    let mut resumed_shown = false;
    loop {
        if !sized && let Some(total) = progress.total() {
            bar.set_length(total);
            bar.set_style(
                ProgressStyle::with_template(
                    "{bar:40.cyan/blue} {bytes}/{total_bytes} {bytes_per_sec} ETA {eta} {msg}",
                )
                .unwrap()
                .progress_chars("=> "),
            );
            sized = true;
        }
        if !resumed_shown && progress.resumed_from() > 0 {
            bar.println(format!("Resuming from {}", HumanBytes(progress.resumed_from())));
            bar.reset_eta();
            resumed_shown = true;
        }
        bar.set_position(progress.downloaded());
        bar.set_message(format!("[{} conn]", progress.connections()));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
