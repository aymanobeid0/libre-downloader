//! The download engine: segmented, parallel, resumable HTTP downloads.
//!
//! Cancelling is done by dropping the future returned by
//! [`Downloader::download`]. Progress made so far is saved to the state file
//! when that happens, and the next call with the same target resumes it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use futures_util::StreamExt;
use reqwest::header::{self, HeaderName, HeaderValue};
use reqwest::{Client, StatusCode, Url};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::task::JoinSet;
use tracing::{debug, info, warn};

use crate::probe::{self, RemoteInfo, content_range_start};
use crate::ratelimit::RateLimiter;
use crate::state::{DownloadState, STATE_VERSION};

/// Bytes collected from the network before each write to disk.
const WRITE_BUFFER: usize = 256 * 1024;
const FLUSH_EVERY: Duration = Duration::from_millis(250);
const PROGRESS_TICK: Duration = Duration::from_millis(200);
const SAVE_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub struct DownloadOptions {
    /// Parallel connections for servers that support ranges (1..=32).
    pub connections: usize,
    /// Consecutive failures allowed per segment before giving up on it.
    /// The counter resets whenever an attempt makes progress.
    pub max_retries: u32,
    /// A segment is only split if both halves are at least this big.
    pub min_split_size: u64,
    pub retry_base_delay: Duration,
    pub retry_max_delay: Duration,
    /// Expected SHA-256 of the finished file, as hex.
    pub expected_sha256: Option<String>,
    /// Overwrite an existing file when the target is an explicit file path.
    pub overwrite: bool,
    /// Extra request headers (cookies, referer...) sent with every request.
    pub headers: Vec<(String, String)>,
    pub user_agent: String,
    pub connect_timeout: Duration,
    /// Speed limits applied to every received chunk (e.g. this download's own
    /// limit and the global one). Their rates can change while running.
    pub limiters: Vec<Arc<RateLimiter>>,
    /// Abort a connection that receives nothing for this long.
    pub read_timeout: Duration,
    pub proxy: Proxy,
}

/// How HTTP(S) requests reach the server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Proxy {
    /// The system's proxy settings (and `HTTP(S)_PROXY` variables).
    #[default]
    System,
    /// Connect directly.
    None,
    /// `http://`, `https://` or `socks5://` URL, optionally with credentials.
    Url(String),
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            connections: 8,
            max_retries: 8,
            min_split_size: 1024 * 1024,
            retry_base_delay: Duration::from_secs(1),
            retry_max_delay: Duration::from_secs(30),
            expected_sha256: None,
            overwrite: false,
            headers: Vec::new(),
            user_agent: concat!("LibreDownloader/", env!("CARGO_PKG_VERSION")).into(),
            connect_timeout: Duration::from_secs(20),
            limiters: Vec::new(),
            read_timeout: Duration::from_secs(30),
            proxy: Proxy::System,
        }
    }
}

/// Where to save the download.
#[derive(Clone, Debug)]
pub enum Target {
    /// This exact file path.
    File(PathBuf),
    /// A directory; the file name comes from the server or the URL.
    Dir(PathBuf),
    /// A directory and a preferred name (e.g. the browser's). Like `Dir`, an
    /// existing file of that name is kept and "name (1).ext" is used instead.
    Named { dir: PathBuf, name: String },
}

/// Live progress, safe to read from another task (UI, progress bar).
#[derive(Debug, Default)]
pub struct Progress {
    total: AtomicU64,
    pub(crate) downloaded: AtomicU64,
    pub(crate) connections: AtomicUsize,
    pub(crate) resumed_from: AtomicU64,
    output: OnceLock<PathBuf>,
    segments: Mutex<Vec<crate::state::Segment>>,
}

impl Progress {
    /// Snapshot of the segment table (empty for single-stream downloads),
    /// refreshed a few times a second.
    pub fn segments(&self) -> Vec<crate::state::Segment> {
        self.segments.lock().unwrap().clone()
    }
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    /// Total size, if the server told us.
    pub fn total(&self) -> Option<u64> {
        Some(self.total.load(Ordering::Relaxed)).filter(|&t| t > 0)
    }
    pub fn downloaded(&self) -> u64 {
        self.downloaded.load(Ordering::Relaxed)
    }
    /// Connections currently transferring.
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::Relaxed)
    }
    /// Bytes that were already on disk when this run started.
    pub fn resumed_from(&self) -> u64 {
        self.resumed_from.load(Ordering::Relaxed)
    }
    /// Final file path, known once the server has been asked for the name.
    pub fn output_path(&self) -> Option<&Path> {
        self.output.get().map(PathBuf::as_path)
    }
    /// For downloads done by another program (e.g. yt-dlp): report its progress.
    pub fn report(&self, downloaded: u64, total: Option<u64>, connections: usize) {
        self.downloaded.store(downloaded, Ordering::Relaxed);
        self.total.store(total.unwrap_or(0), Ordering::Relaxed);
        self.connections.store(connections, Ordering::Relaxed);
    }
    /// For downloads done by another program: where the file ended up.
    pub fn set_output_path(&self, path: PathBuf) {
        let _ = self.output.set(path);
    }
}

/// Paths used for one download.
#[derive(Clone, Debug)]
pub struct Paths {
    pub output: PathBuf,
    pub part: PathBuf,
    pub state: PathBuf,
}

impl Paths {
    pub fn for_output(output: PathBuf) -> Self {
        let with_suffix = |suffix: &str| {
            let mut s = output.clone().into_os_string();
            s.push(suffix);
            PathBuf::from(s)
        };
        Self {
            part: with_suffix(".part"),
            state: with_suffix(".state.json"),
            output,
        }
    }
}

pub struct Downloader {
    client: Client,
    opts: DownloadOptions,
}

impl Downloader {
    pub fn new(opts: DownloadOptions) -> Result<Self> {
        let mut headers = header::HeaderMap::new();
        for (k, v) in &opts.headers {
            headers.insert(
                HeaderName::from_bytes(k.trim().as_bytes()).with_context(|| format!("bad header name {k:?}"))?,
                HeaderValue::from_str(v.trim()).with_context(|| format!("bad value for header {k}"))?,
            );
        }
        let mut builder = Client::builder();
        match &opts.proxy {
            Proxy::System => {}
            Proxy::None => builder = builder.no_proxy(),
            Proxy::Url(url) => builder = builder.proxy(reqwest::Proxy::all(url).context("bad proxy address")?),
        }
        let client = builder
            .user_agent(opts.user_agent.clone())
            .default_headers(headers)
            .connect_timeout(opts.connect_timeout)
            .read_timeout(opts.read_timeout)
            .build()?;
        Ok(Self { client, opts })
    }

    pub async fn probe(&self, url: &str) -> Result<RemoteInfo> {
        probe::probe(&self.client, url).await
    }

    /// Download `url` to `target` and return the final file path.
    pub async fn download(&self, url: &str, target: Target, progress: Arc<Progress>) -> Result<PathBuf> {
        let ftp = crate::ftp::is_ftp(url);
        let remote = if ftp {
            crate::ftp::probe(url, &self.opts).await?
        } else {
            self.probe(url).await?
        };
        info!(
            url = %remote.final_url,
            size = ?remote.total_size,
            ranges = remote.accepts_ranges,
            "probed"
        );
        let paths = self.resolve_paths(&target, &remote, ftp)?;
        let _ = progress.output.set(paths.output.clone());
        if let Some(parent) = paths.output.parent().filter(|p| !p.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(parent).await?;
        }
        if let Some(total) = remote.total_size {
            progress.total.store(total, Ordering::Relaxed);
        }

        match (remote.accepts_ranges, remote.total_size) {
            _ if ftp => crate::ftp::fetch(&remote.final_url, remote.total_size, &paths, &progress, &self.opts).await?,
            (true, Some(total)) if total > 0 => self.segmented(url, &remote, total, &paths, &progress).await?,
            _ => self.single_stream(&remote, &paths, &progress).await?,
        }

        if let Some(expected) = &self.opts.expected_sha256 {
            let actual = sha256_file(&paths.part).await?;
            if !actual.eq_ignore_ascii_case(expected.trim()) {
                bail!(ChecksumMismatch {
                    expected: expected.trim().to_lowercase(),
                    actual
                });
            }
        }
        if self.opts.overwrite && paths.output.exists() {
            tokio::fs::remove_file(&paths.output).await?;
        }
        rename_with_retry(&paths.part, &paths.output).await?;
        let _ = tokio::fs::remove_file(&paths.state).await;
        Ok(paths.output)
    }

    /// `part_resumes`: a leftover `.part` file alone can be continued (FTP).
    fn resolve_paths(&self, target: &Target, remote: &RemoteInfo, part_resumes: bool) -> Result<Paths> {
        match target {
            Target::File(path) => {
                let paths = Paths::for_output(path.clone());
                if paths.output.exists() && !paths.state.exists() && !self.opts.overwrite {
                    bail!(
                        "{} already exists (use overwrite to replace it)",
                        paths.output.display()
                    );
                }
                Ok(paths)
            }
            Target::Dir(dir) => Ok(unique_in(dir, &remote.filename, part_resumes)),
            Target::Named { dir, name } => Ok(unique_in(dir, name, part_resumes)),
        }
    }

    async fn segmented(
        &self,
        url: &str,
        remote: &RemoteInfo,
        total: u64,
        paths: &Paths,
        progress: &Arc<Progress>,
    ) -> Result<()> {
        let connections = self.opts.connections.clamp(1, 32);
        let state = match self.load_resumable(paths, remote, total).await? {
            Some(st) => {
                info!(done = st.downloaded(), total, "resuming");
                st
            }
            None => {
                let file = tokio::fs::File::create(&paths.part).await?;
                file.set_len(total).await?;
                drop(file);
                let st = DownloadState {
                    version: STATE_VERSION,
                    url: url.to_owned(),
                    total_size: total,
                    etag: remote.etag.clone(),
                    last_modified: remote.last_modified.clone(),
                    segments: DownloadState::split(total, connections),
                };
                st.save(&paths.state)?;
                st
            }
        };
        progress.resumed_from.store(state.downloaded(), Ordering::Relaxed);
        progress.downloaded.store(state.downloaded(), Ordering::Relaxed);

        // If-Range makes the server answer 200 (whole file) instead of 206
        // when the file changed, which we treat as a fatal error. Weak ETags
        // are not allowed in If-Range.
        let if_range = remote
            .etag
            .clone()
            .filter(|e| !e.starts_with("W/"))
            .or_else(|| remote.last_modified.clone());

        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            client: self.client.clone(),
            url: remote.final_url.clone(),
            part: paths.part.clone(),
            if_range,
            opts: self.opts.clone(),
        });
        let mut guard = SaveOnDrop {
            shared: shared.clone(),
            path: paths.state.clone(),
            armed: true,
        };

        let mut workers = JoinSet::new();
        for _ in 0..connections {
            match shared.claim() {
                Some(idx) => {
                    workers.spawn(worker(shared.clone(), idx));
                }
                None => break,
            }
        }

        let mut tick = tokio::time::interval(PROGRESS_TICK);
        let mut last_save = Instant::now();
        let mut last_error = None;
        loop {
            tokio::select! {
                joined = workers.join_next() => match joined {
                    None => break,
                    Some(Ok(Ok(()))) => {}
                    Some(Ok(Err(SegmentError::Fatal(e)))) => return Err(e),
                    Some(Ok(Err(SegmentError::Retry(e)))) => {
                        warn!("a connection gave up: {e:#}");
                        last_error = Some(e);
                    }
                    Some(Err(e)) => return Err(anyhow!("download task crashed: {e}")),
                },
                _ = tick.tick() => {
                    shared.report(progress);
                    if last_save.elapsed() >= SAVE_EVERY {
                        shared.save(&paths.state)?;
                        last_save = Instant::now();
                    }
                }
            }
        }
        shared.report(progress);
        shared.save(&paths.state)?;
        if !shared.state.lock().unwrap().is_complete() {
            return Err(last_error
                .unwrap_or_else(|| anyhow!("download stopped before finishing"))
                .context("download incomplete; run it again to resume"));
        }
        guard.armed = false;
        let len = tokio::fs::metadata(&paths.part).await?.len();
        if len != total {
            bail!("downloaded file is {len} bytes, expected {total}");
        }
        Ok(())
    }

    /// Load saved state if it still matches the file on the server.
    async fn load_resumable(&self, paths: &Paths, remote: &RemoteInfo, total: u64) -> Result<Option<DownloadState>> {
        let Some(st) = DownloadState::load(&paths.state)? else {
            return Ok(None);
        };
        let part_ok = tokio::fs::metadata(&paths.part)
            .await
            .map(|m| m.len() == total)
            .unwrap_or(false);
        let differs = |a: &Option<String>, b: &Option<String>| matches!((a, b), (Some(a), Some(b)) if a != b);
        if !part_ok
            || st.total_size != total
            || differs(&st.etag, &remote.etag)
            || differs(&st.last_modified, &remote.last_modified)
        {
            warn!("the file changed on the server or the partial file is missing; starting over");
            return Ok(None);
        }
        Ok(Some(st))
    }

    /// For servers without range support or an unknown size: one connection,
    /// and a failure restarts from zero.
    async fn single_stream(&self, remote: &RemoteInfo, paths: &Paths, progress: &Arc<Progress>) -> Result<()> {
        let mut failures = 0;
        loop {
            match self.single_attempt(remote, paths, progress).await {
                Ok(()) => return Ok(()),
                Err(SegmentError::Fatal(e)) => return Err(e),
                Err(SegmentError::Retry(e)) => {
                    failures += 1;
                    if failures > self.opts.max_retries {
                        return Err(e);
                    }
                    warn!("download failed ({e:#}); restarting from the beginning");
                    tokio::time::sleep(backoff(&self.opts, failures)).await;
                }
            }
        }
    }

    async fn single_attempt(
        &self,
        remote: &RemoteInfo,
        paths: &Paths,
        progress: &Arc<Progress>,
    ) -> Result<(), SegmentError> {
        progress.downloaded.store(0, Ordering::Relaxed);
        let resp = self
            .client
            .get(remote.final_url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .send()
            .await
            .map_err(retry)?;
        check_status(resp.status(), StatusCode::OK)?;
        let mut file = tokio::fs::File::create(&paths.part).await.map_err(fatal)?;
        progress.connections.store(1, Ordering::Relaxed);
        let mut stream = resp.bytes_stream();
        let mut written = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(retry)?;
            throttle(&self.opts.limiters, chunk.len()).await;
            file.write_all(&chunk).await.map_err(fatal)?;
            written += chunk.len() as u64;
            progress.downloaded.store(written, Ordering::Relaxed);
        }
        file.flush().await.map_err(fatal)?;
        progress.connections.store(0, Ordering::Relaxed);
        if let Some(total) = remote.total_size
            && written != total
        {
            return Err(SegmentError::Retry(anyhow!(
                "connection closed after {written} of {total} bytes"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("checksum mismatch: expected {expected}, got {actual}")]
pub struct ChecksumMismatch {
    pub expected: String,
    pub actual: String,
}

struct Shared {
    state: Mutex<DownloadState>,
    client: Client,
    url: Url,
    part: PathBuf,
    if_range: Option<String>,
    opts: DownloadOptions,
}

impl Shared {
    fn claim(&self) -> Option<usize> {
        self.state.lock().unwrap().claim(self.opts.min_split_size)
    }
    fn release(&self, idx: usize) {
        self.state.lock().unwrap().release(idx)
    }
    fn bounds(&self, idx: usize) -> (u64, u64) {
        let st = self.state.lock().unwrap();
        (st.segments[idx].pos, st.segments[idx].end)
    }
    fn end(&self, idx: usize) -> u64 {
        self.state.lock().unwrap().segments[idx].end
    }
    fn set_pos(&self, idx: usize, pos: u64) {
        let mut st = self.state.lock().unwrap();
        let seg = &mut st.segments[idx];
        seg.pos = seg.pos.max(pos);
    }
    fn report(&self, progress: &Progress) {
        let st = self.state.lock().unwrap();
        progress.downloaded.store(st.downloaded(), Ordering::Relaxed);
        progress.connections.store(st.active(), Ordering::Relaxed);
        *progress.segments.lock().unwrap() = st.segments.clone();
    }
    fn save(&self, path: &Path) -> Result<()> {
        let snapshot = self.state.lock().unwrap().clone();
        snapshot.save(path)
    }
}

/// Saves progress if the download future is dropped (pause, Ctrl+C) or fails.
struct SaveOnDrop {
    shared: Arc<Shared>,
    path: PathBuf,
    armed: bool,
}

impl Drop for SaveOnDrop {
    fn drop(&mut self) {
        if self.armed
            && let Err(e) = self.shared.save(&self.path)
        {
            warn!("could not save download state: {e:#}");
        }
    }
}

enum SegmentError {
    /// Worth trying again (network trouble, 5xx, timeouts).
    Retry(anyhow::Error),
    /// Retrying will not help (404, file changed, disk error).
    Fatal(anyhow::Error),
}

fn retry(e: impl Into<anyhow::Error>) -> SegmentError {
    SegmentError::Retry(e.into())
}
fn fatal(e: impl Into<anyhow::Error>) -> SegmentError {
    SegmentError::Fatal(e.into())
}

fn check_status(status: StatusCode, expected: StatusCode) -> Result<(), SegmentError> {
    if status == expected {
        Ok(())
    } else if status.is_server_error()
        || status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
    {
        Err(SegmentError::Retry(anyhow!("server answered {status}")))
    } else if expected == StatusCode::PARTIAL_CONTENT && status == StatusCode::OK {
        Err(SegmentError::Fatal(anyhow!(
            "server sent the whole file instead of the requested part; the file probably changed on the server"
        )))
    } else {
        Err(SegmentError::Fatal(anyhow!("server answered {status}")))
    }
}

pub(crate) fn backoff(opts: &DownloadOptions, failures: u32) -> Duration {
    let factor = 2u32.saturating_pow(failures.saturating_sub(1).min(16));
    opts.retry_base_delay.saturating_mul(factor).min(opts.retry_max_delay)
}

/// One connection: download segments until there is nothing left to claim.
async fn worker(shared: Arc<Shared>, first: usize) -> Result<(), SegmentError> {
    let mut idx = first;
    loop {
        let result = segment_with_retries(&shared, idx).await;
        shared.release(idx);
        result?;
        match shared.claim() {
            Some(next) => idx = next,
            None => return Ok(()),
        }
    }
}

async fn segment_with_retries(shared: &Shared, idx: usize) -> Result<(), SegmentError> {
    let mut failures = 0;
    loop {
        let before = shared.bounds(idx).0;
        match fetch_segment(shared, idx).await {
            Ok(()) => return Ok(()),
            Err(SegmentError::Fatal(e)) => return Err(SegmentError::Fatal(e)),
            Err(SegmentError::Retry(e)) => {
                if shared.bounds(idx).0 > before {
                    failures = 0;
                }
                failures += 1;
                if failures > shared.opts.max_retries {
                    return Err(SegmentError::Retry(e));
                }
                let delay = backoff(&shared.opts, failures);
                debug!(segment = idx, attempt = failures, ?delay, "retrying: {e:#}");
                tokio::time::sleep(delay).await;
            }
        }
    }
}

async fn fetch_segment(shared: &Shared, idx: usize) -> Result<(), SegmentError> {
    let (pos, end) = shared.bounds(idx);
    if pos >= end {
        return Ok(());
    }
    let mut req = shared
        .client
        .get(shared.url.clone())
        .header(header::RANGE, format!("bytes={pos}-{}", end - 1))
        .header(header::ACCEPT_ENCODING, "identity");
    if let Some(v) = &shared.if_range {
        req = req.header(header::IF_RANGE, v);
    }
    let resp = req.send().await.map_err(retry)?;
    check_status(resp.status(), StatusCode::PARTIAL_CONTENT)?;
    if content_range_start(resp.headers()) != Some(pos) {
        return Err(fatal(anyhow!("server sent a different range than requested")));
    }

    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&shared.part)
        .await
        .map_err(fatal)?;
    file.seek(std::io::SeekFrom::Start(pos)).await.map_err(fatal)?;
    let mut write_pos = pos;
    let mut buf = Vec::with_capacity(WRITE_BUFFER);
    let mut stream = resp.bytes_stream();
    let mut last_flush = Instant::now();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                // Keep what arrived before the connection broke.
                flush(shared, idx, &mut file, &mut write_pos, &mut buf).await?;
                return Err(retry(e));
            }
        };
        throttle(&shared.opts.limiters, chunk.len()).await;
        buf.extend_from_slice(&chunk);
        // Flush when the buffer is full, and at least a few times a second on
        // slow links so a pause or crash loses little.
        if buf.len() >= WRITE_BUFFER || last_flush.elapsed() >= FLUSH_EVERY {
            last_flush = Instant::now();
            if !flush(shared, idx, &mut file, &mut write_pos, &mut buf).await? {
                return Ok(()); // another connection took the rest of this segment
            }
        }
    }
    flush(shared, idx, &mut file, &mut write_pos, &mut buf).await?;
    if write_pos < shared.end(idx) {
        return Err(retry(anyhow!("connection closed early")));
    }
    Ok(())
}

/// Write the buffer, clipped to the segment end (which may have moved because
/// another connection split it). Returns whether the segment needs more data.
async fn flush(
    shared: &Shared,
    idx: usize,
    file: &mut tokio::fs::File,
    write_pos: &mut u64,
    buf: &mut Vec<u8>,
) -> Result<bool, SegmentError> {
    let end = shared.end(idx);
    let n = end.saturating_sub(*write_pos).min(buf.len() as u64) as usize;
    if n > 0 {
        file.write_all(&buf[..n]).await.map_err(fatal)?;
        file.flush().await.map_err(fatal)?;
        *write_pos += n as u64;
        shared.set_pos(idx, *write_pos);
    }
    buf.clear();
    Ok(*write_pos < end)
}

pub(crate) async fn throttle(limiters: &[Arc<RateLimiter>], n: usize) {
    for l in limiters {
        l.acquire(n).await;
    }
}

pub async fn sha256_file(path: &Path) -> Result<String> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || -> Result<String> {
        use std::io::Read;
        let mut file = std::fs::File::open(&path)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    })
    .await?
}

/// On Windows an antivirus scanner often holds a fresh file open for a moment.
async fn rename_with_retry(from: &Path, to: &Path) -> Result<()> {
    let mut attempt = 0;
    loop {
        match tokio::fs::rename(from, to).await {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 10 => {
                attempt += 1;
                debug!("rename failed ({e}), retrying");
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(e) => return Err(e).with_context(|| format!("renaming to {}", to.display())),
        }
    }
}

/// Split "name.ext" so a counter goes before the extension. Keeps compound
/// archive extensions together: "a.tar.gz" -> ("a", ".tar.gz").
/// `dir/name`, or "name (1).ext", "name (2).ext"... (like browsers) when that
/// file already exists. A path with saved progress is ours to resume.
fn unique_in(dir: &Path, name: &str, part_resumes: bool) -> Paths {
    let free = |p: &Paths| p.state.exists() || (!p.output.exists() && (part_resumes || !p.part.exists()));
    let first = Paths::for_output(dir.join(name));
    if free(&first) {
        return first;
    }
    let (stem, ext) = split_ext(name);
    (1..)
        .map(|n| Paths::for_output(dir.join(format!("{stem} ({n}){ext}"))))
        .find(free)
        .expect("some numbered name is free")
}

fn split_ext(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for compound in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"] {
        if lower.ends_with(compound) && name.len() > compound.len() {
            let i = name.len() - compound.len();
            return (&name[..i], &name[i..]);
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_append_suffixes() {
        let p = Paths::for_output(PathBuf::from("dir/file.zip"));
        assert_eq!(p.part, PathBuf::from("dir/file.zip.part"));
        assert_eq!(p.state, PathBuf::from("dir/file.zip.state.json"));
    }

    #[test]
    fn backoff_grows_and_caps() {
        let o = DownloadOptions::default();
        assert_eq!(backoff(&o, 1), Duration::from_secs(1));
        assert_eq!(backoff(&o, 3), Duration::from_secs(4));
        assert_eq!(backoff(&o, 20), Duration::from_secs(30));
    }

    #[test]
    fn split_extension() {
        assert_eq!(split_ext("a.tar.gz"), ("a", ".tar.gz"));
        assert_eq!(split_ext("setup.v2.exe"), ("setup.v2", ".exe"));
        assert_eq!(split_ext(".hidden"), (".hidden", ""));
        assert_eq!(split_ext("noext"), ("noext", ""));
    }
}
