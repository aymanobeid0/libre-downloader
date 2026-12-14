//! The download manager: owns the queue, starts downloads when a slot is
//! free (highest priority first), pauses/resumes/removes them, applies speed
//! limits and broadcasts events to every connected client.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use ld_core::{DownloadOptions, Downloader, Paths, Progress, RateLimiter, Target, probe::sanitize_filename};
use ld_protocol::config::DataDir;
use ld_protocol::{
    AddDownload, Download, DownloadId, DownloadStatus, Event, MediaInfo, ProbeMedia, ProxyMode, ProxySettings,
    SegmentView, Settings, UpdateDownload,
};
use ld_store::{NewDownload, Store};
use tokio::sync::{Notify, broadcast};
use tokio::task::JoinHandle;
use tracing::{info, warn};

const PROGRESS_EVERY: Duration = Duration::from_millis(500);
const DB_PROGRESS_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum Error {
    NotFound,
    Conflict(String),
    Invalid(String),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for Error {
    fn from(e: anyhow::Error) -> Self {
        Self::Internal(e)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

struct Job {
    handle: JoinHandle<()>,
    progress: Arc<Progress>,
    limiter: Arc<RateLimiter>,
}

pub struct Manager {
    store: Store,
    data: DataDir,
    settings: RwLock<Settings>,
    events: broadcast::Sender<Event>,
    jobs: Mutex<HashMap<DownloadId, Job>>,
    global_limiter: Arc<RateLimiter>,
    wake: Notify,
    /// Was the schedule's window open at the last check?
    window_open: AtomicBool,
    /// A download started while the schedule was on, so "when done" applies.
    scheduled_run: AtomicBool,
    /// Fixed (weekday, minute) instead of the real local time, for tests.
    test_clock: Mutex<Option<(u8, u32)>>,
    /// yt-dlp and ffmpeg, for video pages.
    tools: crate::media::Tools,
}

/// How often the schedule is checked for its window opening or closing.
const SCHEDULE_TICK: std::time::Duration = std::time::Duration::from_secs(20);

impl Manager {
    pub async fn new(data: DataDir, settings: Settings) -> anyhow::Result<Arc<Self>> {
        let store = Store::open(&data.database()).await?;
        let requeued = store.requeue_interrupted().await?;
        if requeued > 0 {
            info!("{requeued} interrupted download(s) put back in the queue");
        }
        let (events, _) = broadcast::channel(1024);
        Ok(Arc::new(Self {
            store,
            global_limiter: RateLimiter::new(settings.speed_limit),
            settings: RwLock::new(settings),
            events,
            jobs: Mutex::new(HashMap::new()),
            wake: Notify::new(),
            window_open: AtomicBool::new(true),
            scheduled_run: AtomicBool::new(false),
            test_clock: Mutex::new(None),
            tools: crate::media::Tools::new(data.path().join("tools")),
            data,
        }))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }

    /// Start queued downloads whenever a slot frees up. Runs forever.
    pub async fn run_scheduler(self: Arc<Self>) {
        loop {
            if let Err(e) = self.check_schedule().await {
                warn!("schedule: {e:?}");
            }
            if let Err(e) = self.fill_slots().await {
                warn!("scheduler: {e:?}");
            }
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(SCHEDULE_TICK) => {}
            }
        }
    }

    /// Re-run the scheduler now (e.g. after changing the test clock).
    pub fn poke(&self) {
        self.wake.notify_one();
    }

    /// Use a fixed local time (weekday 0 = Monday, minutes after midnight).
    pub fn set_test_clock(&self, now: Option<(u8, u32)>) {
        *self.test_clock.lock().unwrap() = now;
    }

    fn now_local(&self) -> (u8, u32) {
        if let Some(now) = *self.test_clock.lock().unwrap() {
            return now;
        }
        use chrono::{Datelike, Timelike};
        let now = chrono::Local::now();
        (
            now.weekday().num_days_from_monday() as u8,
            now.hour() * 60 + now.minute(),
        )
    }

    fn schedule_allows(&self) -> bool {
        let (day, minute) = self.now_local();
        self.settings.read().unwrap().schedule.allows(day, minute)
    }

    /// React to the schedule window opening or closing, and to a scheduled
    /// run finishing. Called on every scheduler pass.
    pub async fn check_schedule(self: &Arc<Self>) -> Result<()> {
        let open = self.schedule_allows();
        let was_open = self.window_open.swap(open, Ordering::SeqCst);
        if was_open && !open {
            // Window closed: running downloads go back to the queue.
            let ids: Vec<_> = self.jobs.lock().unwrap().keys().copied().collect();
            for id in ids {
                self.stop_job(id).await?;
                self.store.set_status(id, DownloadStatus::Queued, None).await?;
                self.changed(id).await?;
            }
            info!("schedule window closed; downloads wait for the next one");
        }
        let schedule = self.settings.read().unwrap().schedule.clone();
        if schedule.enabled
            && self.jobs.lock().unwrap().is_empty()
            && self.store.next_queued(1).await?.is_empty()
            && self.scheduled_run.swap(false, Ordering::SeqCst)
            && let Err(e) = crate::power::act(schedule.when_done)
        {
            warn!("after the queue finished: {e:#}");
        }
        Ok(())
    }

    async fn fill_slots(self: &Arc<Self>) -> Result<()> {
        if !self.schedule_allows() {
            return Ok(());
        }
        let max = self.settings.read().unwrap().max_parallel.max(1) as usize;
        let running = self.jobs.lock().unwrap().len();
        if running >= max {
            return Ok(());
        }
        let scheduled = self.settings.read().unwrap().schedule.enabled;
        for d in self.store.next_queued((max - running) as u32).await? {
            self.start(d).await?;
            if scheduled {
                self.scheduled_run.store(true, Ordering::SeqCst);
            }
        }
        Ok(())
    }

    // ---- queries --------------------------------------------------------

    pub async fn list(&self) -> Result<Vec<Download>> {
        let mut list = self.store.list().await?;
        for d in &mut list {
            self.overlay_live(d);
        }
        Ok(list)
    }

    pub async fn get(&self, id: DownloadId) -> Result<Download> {
        let mut d = self.store.get(id).await?.ok_or(Error::NotFound)?;
        self.overlay_live(&mut d);
        Ok(d)
    }

    /// Running downloads report progress from memory, not the database.
    fn overlay_live(&self, d: &mut Download) {
        if let Some(job) = self.jobs.lock().unwrap().get(&d.id) {
            d.downloaded = job.progress.downloaded();
            d.total_size = job.progress.total().or(d.total_size);
        }
    }

    /// Per-segment progress: live while running, else from the state file.
    pub async fn segments(&self, id: DownloadId) -> Result<Vec<SegmentView>> {
        let d = self.get(id).await?;
        let live = self.jobs.lock().unwrap().get(&id).map(|j| j.progress.segments());
        let segments = match live {
            Some(s) => s,
            None => match &d.file_name {
                Some(name) if d.status != DownloadStatus::Completed => {
                    let paths = Paths::for_output(Path::new(&d.save_dir).join(name));
                    ld_core::state::DownloadState::load(&paths.state)
                        .ok()
                        .flatten()
                        .map(|s| s.segments)
                        .unwrap_or_default()
                }
                _ => Vec::new(),
            },
        };
        // Completed files, and servers without range support (one plain stream),
        // have no segment list: show the whole file as one part.
        if segments.is_empty()
            && let Some(total) = d.total_size
        {
            let downloaded = if d.status == DownloadStatus::Completed {
                total
            } else {
                d.downloaded.min(total)
            };
            return Ok(vec![SegmentView {
                start: 0,
                end: total,
                downloaded,
                active: d.status == DownloadStatus::Running,
            }]);
        }
        let mut views: Vec<_> = segments
            .iter()
            .map(|s| SegmentView {
                start: s.start,
                end: s.end,
                downloaded: s.downloaded(),
                active: s.owned && !s.done(),
            })
            .collect();
        views.sort_by_key(|v| v.start);
        Ok(views)
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    // ---- commands -------------------------------------------------------

    /// What a video page offers (qualities), via yt-dlp.
    pub async fn probe_media(&self, req: ProbeMedia) -> Result<MediaInfo> {
        let url = reqwest_url(&req.url)?;
        let proxy = engine_proxy(&self.settings.read().unwrap().proxy);
        crate::media::probe(&self.tools, &ProbeMedia { url, ..req }, &proxy)
            .await
            .map_err(|e| Error::Invalid(format!("{e:#}")))
    }

    pub async fn add(&self, req: AddDownload) -> Result<Download> {
        let url = reqwest_url(&req.url)?;
        let settings = self.settings();
        let save_dir = req.save_dir.unwrap_or(settings.download_dir);
        let mut file_name = req.file_name.as_deref().map(sanitize_filename);
        if let Some(code) = &req.media_format {
            if !crate::media::valid_code(code) {
                return Err(Error::Invalid(format!("unknown video quality {code:?}")));
            }
            // yt-dlp can't number names itself: pick a free one now.
            let name = file_name.unwrap_or_else(|| "video.mp4".into());
            file_name = Some(free_name(Path::new(&save_dir), &name));
        }
        let new = NewDownload {
            url,
            file_name,
            save_dir,
            status: Some(if req.paused {
                DownloadStatus::Paused
            } else {
                DownloadStatus::Queued
            }),
            priority: req.priority.unwrap_or(0),
            connections: req.connections.unwrap_or(settings.connections).clamp(1, 32),
            speed_limit: req.speed_limit.filter(|&l| l > 0),
            sha256: req.sha256,
            headers: req.headers,
            media_format: req.media_format,
            total_size: None,
        };
        let d = self.store.insert(new).await?;
        info!(id = d.id, url = %d.url, "added");
        self.emit(Event::Added { download: d.clone() });
        self.wake.notify_one();
        Ok(d)
    }

    pub async fn pause(&self, id: DownloadId) -> Result<Download> {
        let d = self.store.get(id).await?.ok_or(Error::NotFound)?;
        match d.status {
            DownloadStatus::Running => self.stop_job(id).await?,
            DownloadStatus::Queued => {}
            DownloadStatus::Paused => return self.get(id).await,
            s => return Err(Error::Conflict(format!("cannot pause a {} download", s.as_str()))),
        }
        self.store.set_status(id, DownloadStatus::Paused, None).await?;
        self.wake.notify_one();
        self.changed(id).await
    }

    pub async fn resume(&self, id: DownloadId) -> Result<Download> {
        let d = self.store.get(id).await?.ok_or(Error::NotFound)?;
        match d.status {
            DownloadStatus::Paused | DownloadStatus::Failed => {
                self.store.set_status(id, DownloadStatus::Queued, None).await?;
                self.wake.notify_one();
                self.changed(id).await
            }
            DownloadStatus::Queued | DownloadStatus::Running => self.get(id).await,
            DownloadStatus::Completed => Err(Error::Conflict("download already completed".into())),
        }
    }

    pub async fn update(&self, id: DownloadId, mut u: UpdateDownload) -> Result<Download> {
        let before = self.store.get(id).await?.ok_or(Error::NotFound)?;
        // A fresh link for the same file (the old one expired): check it is
        // the same file before touching anything, so progress is never lost.
        let mut fresh = None;
        if let Some(raw) = &u.url {
            let url = reqwest_url(raw)?;
            if before.status == DownloadStatus::Completed {
                return Err(Error::Conflict("download already completed".into()));
            }
            fresh = self.check_new_link(&before, &url).await?;
            u.url = Some(url);
        }
        let new_link = u.url.is_some();
        // The running job must let go of its files before the state changes.
        if new_link && before.status == DownloadStatus::Running {
            self.stop_job(id).await?;
        }
        if let Some(remote) = &fresh {
            adopt_link(&before, remote)?;
        }
        let after = self.store.update(id, &u).await?.ok_or(Error::NotFound)?;
        if let Some(job) = self.jobs.lock().unwrap().get(&id) {
            job.limiter.set_rate(after.speed_limit.unwrap_or(0));
        }
        // Carry on with the new link where it stopped: running and failed
        // downloads (usually failed because the link expired) go back in line.
        if new_link && matches!(before.status, DownloadStatus::Running | DownloadStatus::Failed) {
            self.store.set_status(id, DownloadStatus::Queued, None).await?;
        }
        if u.priority.is_some() || new_link {
            self.wake.notify_one();
        }
        self.changed(id).await
    }

    /// For a plain http(s) download with progress: the new link must serve a
    /// file of the same size. Returns what the server said, to adopt its
    /// validators (a fresh link often has a new ETag for the same bytes).
    async fn check_new_link(&self, d: &Download, url: &str) -> Result<Option<ld_core::RemoteInfo>> {
        let plain_http = d.media_format.is_none() && !url.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("ftp://"));
        if !plain_http || d.downloaded == 0 {
            return Ok(None);
        }
        let downloader = Downloader::new(DownloadOptions {
            headers: self.store.headers(d.id).await?,
            proxy: engine_proxy(&self.settings.read().unwrap().proxy),
            ..Default::default()
        })?;
        let remote = downloader
            .probe(url)
            .await
            .map_err(|e| Error::Invalid(format!("the new link does not work: {e:#}")))?;
        if let (Some(want), Some(got)) = (d.total_size, remote.total_size)
            && want != got
        {
            return Err(Error::Conflict(format!(
                "the new link is a different file ({got} bytes, this download is {want} bytes)"
            )));
        }
        Ok(Some(remote))
    }

    pub async fn remove(&self, id: DownloadId, delete_file: bool) -> Result<()> {
        let d = self.store.get(id).await?.ok_or(Error::NotFound)?;
        self.stop_job(id).await?;
        if delete_file && let Some(name) = &d.file_name {
            let paths = Paths::for_output(Path::new(&d.save_dir).join(name));
            let mut files = vec![paths.part, paths.state, paths.output];
            if d.media_format.is_some() {
                files.extend(crate::media::partial_files(Path::new(&d.save_dir), name));
            }
            for p in &files {
                match tokio::fs::remove_file(p).await {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => warn!("could not delete {}: {e}", p.display()),
                }
            }
        }
        self.store.delete(id).await?;
        self.emit(Event::Removed { id });
        self.wake.notify_one();
        Ok(())
    }

    pub async fn set_settings(&self, new: Settings) -> Result<Settings> {
        if new.max_parallel == 0 || !(1..=32).contains(&new.connections) {
            return Err(Error::Invalid(
                "max_parallel must be at least 1 and connections 1-32".into(),
            ));
        }
        new.schedule.validate().map_err(Error::Invalid)?;
        if new.proxy.mode == ProxyMode::Manual {
            reqwest_proxy(&new.proxy.url)?;
        }
        self.data.save_settings(&new)?;
        self.global_limiter.set_rate(new.speed_limit);
        *self.settings.write().unwrap() = new.clone();
        self.wake.notify_one();
        Ok(new)
    }

    /// Stop every running download, keeping them `running` in the database so
    /// they resume on the next start.
    pub async fn shutdown(&self) {
        let jobs: Vec<_> = self.jobs.lock().unwrap().drain().collect();
        for (id, job) in jobs {
            job.handle.abort();
            let _ = job.handle.await;
            let _ = self
                .store
                .set_progress(id, job.progress.downloaded(), job.progress.total())
                .await;
        }
        self.store.close().await;
    }

    // ---- internals ------------------------------------------------------

    async fn changed(&self, id: DownloadId) -> Result<Download> {
        let d = self.get(id).await?;
        self.emit(Event::Updated { download: d.clone() });
        Ok(d)
    }

    /// Abort a running job and wait until its state file is saved.
    async fn stop_job(&self, id: DownloadId) -> Result<()> {
        let job = self.jobs.lock().unwrap().remove(&id);
        if let Some(job) = job {
            job.handle.abort();
            let _ = job.handle.await;
            self.store
                .set_progress(id, job.progress.downloaded(), job.progress.total())
                .await?;
            self.wake.notify_one();
        }
        Ok(())
    }

    async fn start(self: &Arc<Self>, d: Download) -> Result<()> {
        let id = d.id;
        let headers = self.store.headers(id).await?;
        let limiter = RateLimiter::new(d.speed_limit.unwrap_or(0));
        let opts = DownloadOptions {
            connections: d.connections as usize,
            expected_sha256: d.sha256.clone(),
            headers,
            limiters: vec![limiter.clone(), self.global_limiter.clone()],
            proxy: engine_proxy(&self.settings.read().unwrap().proxy),
            ..Default::default()
        };
        let target = match &d.file_name {
            Some(name) => Target::Named {
                dir: PathBuf::from(&d.save_dir),
                name: name.clone(),
            },
            None => Target::Dir(PathBuf::from(&d.save_dir)),
        };
        self.store.set_status(id, DownloadStatus::Running, None).await?;
        let progress = Progress::new();
        let me = self.clone();
        let p = progress.clone();
        let url = d.url.clone();
        if let Some(code) = d.media_format.clone() {
            let global = self.settings.read().unwrap().speed_limit;
            let rate_limit = match (d.speed_limit.unwrap_or(0), global) {
                (0, g) => g,
                (own, 0) => own,
                (own, g) => own.min(g),
            };
            let headers = opts.headers.clone();
            let proxy = opts.proxy.clone();
            let file_name = d.file_name.clone().unwrap_or_else(|| "video.mp4".into());
            let dir = PathBuf::from(&d.save_dir);
            let connections = d.connections;
            {
                let mut jobs = self.jobs.lock().unwrap();
                let handle = tokio::spawn(async move {
                    let job = crate::media::Job {
                        url: &url,
                        code: &code,
                        dir: &dir,
                        file_name: &file_name,
                        headers: &headers,
                        proxy,
                        rate_limit,
                        connections,
                    };
                    let result = tokio::select! {
                        r = crate::media::run(&me.tools, job, p.clone()) => r,
                        _ = me.report_progress(id, p.clone()) => unreachable!(),
                    };
                    me.finish(id, &p, result).await;
                });
                jobs.insert(
                    id,
                    Job {
                        handle,
                        progress,
                        limiter,
                    },
                );
            }
            info!(id, "started (video)");
            let _ = self.changed(id).await;
            return Ok(());
        }
        // Hold the lock while spawning so the job can't finish before it is registered.
        {
            let mut jobs = self.jobs.lock().unwrap();
            let handle = tokio::spawn(async move {
                let result = match Downloader::new(opts) {
                    Ok(dl) => {
                        tokio::select! {
                            r = dl.download(&url, target, p.clone()) => r,
                            _ = me.report_progress(id, p.clone()) => unreachable!(),
                        }
                    }
                    Err(e) => Err(e),
                };
                me.finish(id, &p, result).await;
            });
            jobs.insert(
                id,
                Job {
                    handle,
                    progress,
                    limiter,
                },
            );
        }
        info!(id, "started");
        let _ = self.changed(id).await;
        Ok(())
    }

    /// Runs alongside a download: events twice a second, database every 2 s.
    async fn report_progress(&self, id: DownloadId, p: Arc<Progress>) {
        let mut last = (Instant::now(), p.downloaded());
        let mut last_db = Instant::now();
        let mut speed = 0f64;
        let mut named = false;
        loop {
            tokio::time::sleep(PROGRESS_EVERY).await;
            let now = (Instant::now(), p.downloaded());
            let dt = now.0.duration_since(last.0).as_secs_f64();
            if dt > 0.0 {
                let inst = now.1.saturating_sub(last.1) as f64 / dt;
                speed = if speed == 0.0 { inst } else { 0.3 * inst + 0.7 * speed };
            }
            last = now;
            let total = p.total();
            let eta = total
                .filter(|_| speed >= 1.0)
                .map(|t| (t.saturating_sub(now.1) as f64 / speed) as u64);
            self.emit(Event::Progress {
                id,
                downloaded: now.1,
                total,
                speed: speed as u64,
                eta,
                connections: p.connections() as u32,
            });
            if !named && let Some(name) = p.output_path().and_then(|o| o.file_name()) {
                named = true;
                let _ = self.store.set_file_name(id, &name.to_string_lossy()).await;
                let _ = self.changed(id).await;
            }
            if last_db.elapsed() >= DB_PROGRESS_EVERY {
                last_db = Instant::now();
                let _ = self.store.set_progress(id, now.1, total).await;
            }
        }
    }

    async fn finish(&self, id: DownloadId, p: &Progress, result: anyhow::Result<PathBuf>) {
        // Whoever removes the job owns its final state; a concurrent pause
        // that already removed it handles the status itself.
        if self.jobs.lock().unwrap().remove(&id).is_none() {
            return;
        }
        // A run that failed before it even reached the server (no size known)
        // has no progress of its own; keep what earlier runs saved.
        if p.total().is_some() || result.is_ok() {
            let _ = self.store.set_progress(id, p.downloaded(), p.total()).await;
        }
        match result {
            Ok(path) => {
                if let Some(name) = path.file_name() {
                    let _ = self.store.set_file_name(id, &name.to_string_lossy()).await;
                }
                info!(id, path = %path.display(), "completed");
                let _ = self.store.set_status(id, DownloadStatus::Completed, None).await;
            }
            Err(e) => {
                warn!(id, "failed: {e:#}");
                let _ = self
                    .store
                    .set_status(id, DownloadStatus::Failed, Some(&format!("{e:#}")))
                    .await;
            }
        }
        let _ = self.changed(id).await;
        self.wake.notify_one();
    }
}

/// `name`, or `name (1).ext`, `name (2).ext`... whichever doesn't exist yet in `dir`.
fn free_name(dir: &Path, name: &str) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_owned(), format!(".{e}")),
        _ => (name.to_owned(), String::new()),
    };
    let taken = |n: &str| dir.join(n).exists() || !crate::media::partial_files(dir, n).is_empty();
    if !taken(name) {
        return name.to_owned();
    }
    (1..)
        .map(|i| format!("{stem} ({i}){ext}"))
        .find(|n| !taken(n))
        .expect("some name is free")
}

/// Check a manual proxy address.
fn reqwest_proxy(raw: &str) -> Result<()> {
    let ok = ["http://", "https://", "socks5://", "socks5h://"]
        .iter()
        .any(|p| raw.trim().starts_with(p));
    if !ok || raw.trim().contains(char::is_whitespace) {
        return Err(Error::Invalid(format!(
            "proxy must look like http://host:port or socks5://host:port, got {raw:?}"
        )));
    }
    Ok(())
}

/// The proxy part of the engine's options.
pub fn engine_proxy(p: &ProxySettings) -> ld_core::Proxy {
    match p.mode {
        ProxyMode::System => ld_core::Proxy::System,
        ProxyMode::None => ld_core::Proxy::None,
        ProxyMode::Manual => ld_core::Proxy::Url(p.url.trim().to_owned()),
    }
}

/// Point the saved segment state at the new link's validators, so the engine
/// resumes instead of starting over.
fn adopt_link(d: &Download, remote: &ld_core::RemoteInfo) -> Result<()> {
    let Some(name) = &d.file_name else { return Ok(()) };
    let paths = Paths::for_output(Path::new(&d.save_dir).join(name));
    if let Some(mut st) = ld_core::state::DownloadState::load(&paths.state)? {
        st.url = remote.final_url.to_string();
        st.etag = remote.etag.clone();
        st.last_modified = remote.last_modified.clone();
        st.save(&paths.state)?;
    }
    Ok(())
}

fn reqwest_url(raw: &str) -> Result<String> {
    let url = raw.trim();
    let scheme_ok = ["http://", "https://", "ftp://"]
        .iter()
        .any(|p| url.get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p)));
    if !scheme_ok || url.len() < 10 || url.contains(char::is_whitespace) {
        return Err(Error::Invalid(format!("not an http(s) or ftp link: {raw:?}")));
    }
    Ok(url.to_owned())
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound => write!(f, "download not found"),
            Error::Conflict(m) | Error::Invalid(m) => write!(f, "{m}"),
            Error::Internal(e) => write!(f, "{e:#}"),
        }
    }
}
