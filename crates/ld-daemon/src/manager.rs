//! The download manager: owns the queue, starts downloads when a slot is
//! free (highest priority first), pauses/resumes/removes them, applies speed
//! limits and broadcasts events to every connected client.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use ld_core::{DownloadOptions, Downloader, Paths, Progress, RateLimiter, Target, probe::sanitize_filename};
use ld_protocol::config::DataDir;
use ld_protocol::{AddDownload, Download, DownloadId, DownloadStatus, Event, SegmentView, Settings, UpdateDownload};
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
}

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
            data,
            global_limiter: RateLimiter::new(settings.speed_limit),
            settings: RwLock::new(settings),
            events,
            jobs: Mutex::new(HashMap::new()),
            wake: Notify::new(),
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
            if let Err(e) = self.fill_slots().await {
                warn!("scheduler: {e:?}");
            }
            self.wake.notified().await;
        }
    }

    async fn fill_slots(self: &Arc<Self>) -> Result<()> {
        let max = self.settings.read().unwrap().max_parallel.max(1) as usize;
        let running = self.jobs.lock().unwrap().len();
        if running >= max {
            return Ok(());
        }
        for d in self.store.next_queued((max - running) as u32).await? {
            self.start(d).await?;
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

    pub async fn add(&self, req: AddDownload) -> Result<Download> {
        let url = reqwest_url(&req.url)?;
        let settings = self.settings();
        let new = NewDownload {
            url,
            file_name: req.file_name.as_deref().map(sanitize_filename),
            save_dir: req.save_dir.unwrap_or(settings.download_dir),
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

    pub async fn update(&self, id: DownloadId, u: UpdateDownload) -> Result<Download> {
        if let Some(url) = &u.url {
            reqwest_url(url)?;
        }
        let before = self.store.get(id).await?.ok_or(Error::NotFound)?;
        let after = self.store.update(id, &u).await?.ok_or(Error::NotFound)?;
        if let Some(job) = self.jobs.lock().unwrap().get(&id) {
            job.limiter.set_rate(after.speed_limit.unwrap_or(0));
        }
        // A new link takes effect on the next start: restart if running.
        if u.url.is_some() && before.status == DownloadStatus::Running {
            self.stop_job(id).await?;
            self.store.set_status(id, DownloadStatus::Queued, None).await?;
        }
        if u.priority.is_some() || u.url.is_some() {
            self.wake.notify_one();
        }
        self.changed(id).await
    }

    pub async fn remove(&self, id: DownloadId, delete_file: bool) -> Result<()> {
        let d = self.store.get(id).await?.ok_or(Error::NotFound)?;
        self.stop_job(id).await?;
        if delete_file && let Some(name) = &d.file_name {
            let paths = Paths::for_output(Path::new(&d.save_dir).join(name));
            for p in [&paths.part, &paths.state, &paths.output] {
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

fn reqwest_url(raw: &str) -> Result<String> {
    let url = raw.trim();
    let scheme_ok = url.starts_with("http://") || url.starts_with("https://");
    if !scheme_ok || url.len() < 10 || url.contains(char::is_whitespace) {
        return Err(Error::Invalid(format!("not an http(s) link: {raw:?}")));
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
