//! `ld-core`: the download engine of Libre Downloader.
//!
//! Splits a file into segments, downloads them over several connections in
//! parallel, keeps every idle connection busy by splitting the largest
//! remaining segment, saves progress to disk so an interrupted download
//! resumes where it stopped, retries network failures with backoff, and can
//! verify a SHA-256 checksum at the end.
//!
//! ```no_run
//! # async fn run() -> anyhow::Result<()> {
//! use ld_core::{Downloader, DownloadOptions, Progress, Target};
//! let dl = Downloader::new(DownloadOptions::default())?;
//! let progress = Progress::new();
//! let path = dl.download("https://example.com/file.iso", Target::Dir(".".into()), progress).await?;
//! # Ok(()) }
//! ```

pub mod engine;
mod ftp;
pub mod probe;
pub mod ratelimit;
pub mod state;

pub use engine::{ChecksumMismatch, DownloadOptions, Downloader, Paths, Progress, Proxy, Target, sha256_file};
pub use probe::RemoteInfo;
pub use ratelimit::RateLimiter;
