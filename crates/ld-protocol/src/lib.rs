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
    /// Set for video/audio from a web page, fetched with yt-dlp: the chosen
    /// quality (see [`MediaOption::format`]).
    #[serde(default)]
    pub media_format: Option<String>,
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
    /// Fetch a video/audio page with yt-dlp in this quality
    /// ([`MediaOption::format`] from `POST /v1/media/probe`). `file_name`
    /// should then be the option's suggested name.
    #[serde(default)]
    pub media_format: Option<String>,
}

/// `POST /v1/media/probe`: what a video page offers.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ProbeMedia {
    pub url: String,
    /// Cookies, referer and user agent from the browser, when the page needs them.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}

/// The answer to [`ProbeMedia`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MediaInfo {
    pub title: String,
    pub thumbnail: Option<String>,
    /// Seconds.
    pub duration: Option<f64>,
    /// Site name as yt-dlp knows it, e.g. "youtube".
    pub site: String,
    /// Best first.
    pub options: Vec<MediaOption>,
}

/// One quality to choose from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MediaOption {
    /// "1080p", "720p60", "Audio"...
    pub label: String,
    pub kind: MediaKind,
    /// Opaque; pass back as [`AddDownload::media_format`].
    pub format: String,
    /// Extension of the file it produces ("mp4", "m4a", "mp3").
    pub ext: String,
    /// Suggested file name (title + extension).
    pub file_name: String,
    /// Estimated size in bytes, when the site says.
    pub size: Option<u64>,
    pub height: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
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
    /// When the queue may run (off by default).
    pub schedule: Schedule,
    /// How HTTP(S) downloads reach the internet.
    pub proxy: ProxySettings,
}

/// A daily time window for the queue. Outside it, queued downloads wait;
/// when it ends, running ones go back to the queue (and continue next time).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Schedule {
    pub enabled: bool,
    /// Local time the window opens, "HH:MM".
    pub start: String,
    /// Local time it closes, "HH:MM". Before `start` means the next day;
    /// empty or equal to `start` means 24 hours.
    pub stop: String,
    /// Days it may open, 0 = Monday … 6 = Sunday. Empty = every day.
    pub days: Vec<u8>,
    /// What to do once the queue is empty after a scheduled run.
    pub when_done: WhenDone,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            enabled: false,
            start: "02:00".into(),
            stop: "08:00".into(),
            days: Vec::new(),
            when_done: WhenDone::Nothing,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhenDone {
    #[default]
    Nothing,
    Sleep,
    Shutdown,
}

/// "HH:MM" → minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl Schedule {
    /// Is the queue allowed to run at this local time? `weekday` is 0 = Monday,
    /// `minute` is minutes after midnight. Always true when disabled.
    pub fn allows(&self, weekday: u8, minute: u32) -> bool {
        if !self.enabled {
            return true;
        }
        let Some(start) = parse_hhmm(&self.start) else {
            return true;
        };
        let len = match parse_hhmm(&self.stop) {
            Some(stop) if stop != start => (stop + 1440 - start) % 1440,
            _ => 1440,
        };
        let day_ok = |d: u8| self.days.is_empty() || self.days.contains(&d);
        // A window that opened today, or yesterday and runs past midnight.
        (day_ok(weekday) && minute >= start && minute - start < len)
            || (day_ok((weekday + 6) % 7) && minute + 1440 - start < len)
    }

    pub fn validate(&self) -> Result<(), String> {
        if parse_hhmm(&self.start).is_none() {
            return Err(format!("bad start time {:?} (use HH:MM)", self.start));
        }
        if !self.stop.trim().is_empty() && parse_hhmm(&self.stop).is_none() {
            return Err(format!("bad stop time {:?} (use HH:MM)", self.stop));
        }
        if self.days.iter().any(|&d| d > 6) {
            return Err("days are 0 (Monday) to 6 (Sunday)".into());
        }
        Ok(())
    }
}

/// Proxy for HTTP(S) downloads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    /// For `manual`: `http://host:port`, `https://…` or `socks5://host:port`,
    /// optionally with `user:password@`.
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    /// Whatever the system is set to (Windows/macOS settings, or env vars).
    #[default]
    System,
    None,
    Manual,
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
            schedule: Schedule::default(),
            proxy: ProxySettings::default(),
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
    fn schedule_windows() {
        let at = |h: u32, m: u32| h * 60 + m;
        let mut s = Schedule {
            enabled: true,
            start: "02:00".into(),
            stop: "08:00".into(),
            ..Schedule::default()
        };
        assert!(!s.allows(0, at(1, 59)));
        assert!(s.allows(0, at(2, 0)));
        assert!(s.allows(0, at(7, 59)));
        assert!(!s.allows(0, at(8, 0)));
        // Past midnight: 23:00–07:00, only on Fridays (4).
        s.start = "23:00".into();
        s.stop = "07:00".into();
        s.days = vec![4];
        assert!(s.allows(4, at(23, 30)));
        assert!(
            s.allows(5, at(6, 59)),
            "Friday's window continues into Saturday morning"
        );
        assert!(!s.allows(5, at(23, 30)), "but doesn't open on Saturday");
        assert!(!s.allows(4, at(6, 0)), "Friday morning belongs to Thursday's window");
        // No stop: 24 hours from the start.
        s.stop = String::new();
        s.days.clear();
        assert!(s.allows(2, at(22, 59)) && s.allows(2, at(0, 0)));
        s.enabled = false;
        assert!(s.allows(0, 0));
    }

    #[test]
    fn schedule_validation_and_parsing() {
        assert_eq!(parse_hhmm("07:30"), Some(450));
        assert_eq!(parse_hhmm("24:00"), None);
        let bad = Schedule {
            start: "7pm".into(),
            ..Schedule::default()
        };
        assert!(bad.validate().is_err());
        assert!(Schedule::default().validate().is_ok());
    }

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
