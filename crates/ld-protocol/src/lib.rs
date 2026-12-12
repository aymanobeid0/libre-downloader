//! `ld-protocol`: the language shared by the daemon and its clients (CLI,
//! desktop app, browser extension): API request/response types, live events,
//! settings, and where the daemon keeps its files.

pub mod config;
pub mod local;

use serde::{Deserialize, Serialize};

pub type DownloadId = i64;

/// API version prefix, e.g. `/v1/downloads`.
pub const API_PREFIX: &str = "/v1";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    /// Waiting for a free slot.
    Queued,
    Running,
    /// Stopped by the user; keeps its progress.
    Paused,
    Completed,
    /// Stopped by an error; can be resumed.
    Failed,
}

impl DownloadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => return None,
        })
    }

    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Download {
    pub id: DownloadId,
    pub url: String,
    pub file_name: Option<String>,
    pub save_dir: String,
    pub status: DownloadStatus,
    /// Higher runs first.
    pub priority: i64,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub connections: u32,
    /// Bytes per second; `None` = no limit for this download.
    pub speed_limit: Option<u64>,
    pub sha256: Option<String>,
    pub error: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
    pub completed_at: Option<i64>,
}

/// `POST /v1/downloads`
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct AddDownload {
    pub url: String,
    /// Defaults to the configured download directory.
    #[serde(default)]
    pub save_dir: Option<String>,
    /// Defaults to the name the server suggests.
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub connections: Option<u32>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub speed_limit: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
    /// Extra request headers, e.g. cookies and referer from the browser.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// Add without starting.
    #[serde(default)]
    pub paused: bool,
}

/// `PATCH /v1/downloads/{id}`. Absent fields are left as they are.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct UpdateDownload {
    #[serde(default)]
    pub priority: Option<i64>,
    /// `Some(0)` removes the limit.
    #[serde(default)]
    pub speed_limit: Option<u64>,
    /// Replace an expired link; the download resumes if size and validators match.
    #[serde(default)]
    pub url: Option<String>,
}

/// Global settings, stored in `config.toml`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Local API port (127.0.0.1 only).
    pub port: u16,
    pub download_dir: String,
    /// Downloads running at the same time.
    pub max_parallel: u32,
    /// Default connections per download.
    pub connections: u32,
    /// Global speed limit in bytes per second; 0 = unlimited.
    pub speed_limit: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            port: 47615,
            download_dir: dirs::download_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| ".".into())
                .to_string_lossy()
                .into_owned(),
            max_parallel: 3,
            connections: 8,
            speed_limit: 0,
        }
    }
}

/// Messages on the `/v1/events` WebSocket.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Added {
        download: Download,
    },
    /// Sent at most twice a second per running download.
    Progress {
        id: DownloadId,
        downloaded: u64,
        total: Option<u64>,
        /// Bytes per second, smoothed.
        speed: u64,
        /// Seconds left, when known.
        eta: Option<u64>,
        connections: u32,
    },
    /// Any change other than progress: status, name, priority, limit.
    Updated {
        download: Download,
    },
    Removed {
        id: DownloadId,
    },
}

/// `GET /v1/downloads/{id}/segments`: one part of the file and how much of
/// it is on disk, for the per-segment progress bar.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SegmentView {
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    /// A connection is working on it right now.
    pub active: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ApiError {
    pub error: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_json_shape() {
        let e = Event::Removed { id: 4 };
        assert_eq!(serde_json::to_string(&e).unwrap(), r#"{"type":"removed","id":4}"#);
    }

    #[test]
    fn status_roundtrip() {
        for s in [
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Paused,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
        ] {
            assert_eq!(DownloadStatus::parse(s.as_str()), Some(s));
        }
    }

    #[test]
    fn add_download_minimal_json() {
        let a: AddDownload = serde_json::from_str(r#"{"url":"https://x/y.zip"}"#).unwrap();
        assert_eq!(a.url, "https://x/y.zip");
        assert!(!a.paused && a.headers.is_empty());
    }
}
