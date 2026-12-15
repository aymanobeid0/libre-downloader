//! Video and audio from web pages, fetched with yt-dlp; ffmpeg joins the
//! separate video and audio streams that sites like YouTube serve.
//!
//! Both tools live in `<data dir>/tools` and are downloaded the first time
//! they are needed, ffmpeg too (unless the system has it). yt-dlp updates itself once per service start, because sites
//! change often.
//!
//! Clients never pass yt-dlp options: a quality is one of the short codes
//! made by [`options_from`] (`v:1080`, `b:360`, `a:m4a`, `a:mp3`).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ld_core::probe::sanitize_filename;
use ld_core::{DownloadOptions, Downloader, Progress, Target};
use ld_protocol::{MediaInfo, MediaKind, MediaOption, ProbeMedia};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tracing::{info, warn};

const YT_DLP_RELEASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const FFMPEG_WINDOWS: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip";

/// Static ffmpeg builds for macOS and Linux (a zip per program), by
/// `<os>/<arch>/release/<program>.zip`.
const FFMPEG_UNIX: &str = "https://ffmpeg.martin-riedl.de/redirect/latest/";

/// The FFMPEG_UNIX folder for this OS.
fn ffmpeg_unix_platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos/arm64"),
        ("macos", "x86_64") => Some("macos/amd64"),
        ("linux", "x86_64") => Some("linux/amd64"),
        ("linux", "aarch64") => Some("linux/arm64"),
        _ => None,
    }
}

/// YouTube only gives yt-dlp its formats after running its JavaScript, which
/// needs a JavaScript runtime; Deno is the one yt-dlp prefers.
const DENO_RELEASE: &str = "https://github.com/denoland/deno/releases/latest/download/";

/// Overrides, mainly for tests: full paths to the programs.
const YT_DLP_ENV: &str = "LD_YT_DLP";
const FFMPEG_ENV: &str = "LD_FFMPEG_DIR";
const DENO_ENV: &str = "LD_DENO";

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The yt-dlp build for this OS, as named in its releases.
fn yt_dlp_asset() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => Some("yt-dlp.exe"),
        ("macos", _) => Some("yt-dlp_macos"),
        ("linux", "x86_64") => Some("yt-dlp_linux"),
        ("linux", "aarch64") => Some("yt-dlp_linux_aarch64"),
        _ => None,
    }
}

/// The Deno build for this OS, as named in its releases.
fn deno_asset() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        // Windows on Arm runs the x64 build.
        ("windows", _) => Some("deno-x86_64-pc-windows-msvc.zip"),
        ("macos", "aarch64") => Some("deno-aarch64-apple-darwin.zip"),
        ("macos", _) => Some("deno-x86_64-apple-darwin.zip"),
        ("linux", "x86_64") => Some("deno-x86_64-unknown-linux-gnu.zip"),
        ("linux", "aarch64") => Some("deno-aarch64-unknown-linux-gnu.zip"),
        _ => None,
    }
}

/// Sites whose videos need the JavaScript runtime.
pub fn needs_js(url: &str) -> bool {
    let host = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    ["youtube.com", "youtu.be", "youtube-nocookie.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn on_path(file: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(file)).find(|p| p.is_file())
}

/// Finds, fetches and updates yt-dlp and ffmpeg.
pub struct Tools {
    dir: PathBuf,
    /// One fetch at a time.
    lock: tokio::sync::Mutex<()>,
    updated: AtomicBool,
}

impl Tools {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            lock: tokio::sync::Mutex::new(()),
            updated: AtomicBool::new(false),
        }
    }

    fn own_yt_dlp(&self) -> PathBuf {
        self.dir.join(exe("yt-dlp"))
    }

    fn find_yt_dlp(&self) -> Option<PathBuf> {
        if let Some(p) = std::env::var_os(YT_DLP_ENV) {
            return Some(p.into());
        }
        let own = self.own_yt_dlp();
        if own.is_file() {
            return Some(own);
        }
        on_path(&exe("yt-dlp"))
    }

    /// The folder with ffmpeg in it, if there is one.
    fn find_ffmpeg(&self) -> Option<PathBuf> {
        if let Some(p) = std::env::var_os(FFMPEG_ENV) {
            return Some(p.into());
        }
        let own = self.dir.join("ffmpeg");
        if own.join(exe("ffmpeg")).is_file() {
            return Some(own);
        }
        on_path(&exe("ffmpeg")).and_then(|p| p.parent().map(Path::to_path_buf))
    }

    fn find_deno(&self) -> Option<PathBuf> {
        if let Some(p) = std::env::var_os(DENO_ENV) {
            return Some(p.into());
        }
        let own = self.dir.join(exe("deno"));
        if own.is_file() {
            return Some(own);
        }
        on_path(&exe("deno"))
    }

    /// The JavaScript runtime for yt-dlp. With `fetch`, downloaded when
    /// missing; without it, only one that is already there.
    pub async fn deno(&self, proxy: &ld_core::Proxy, fetch: bool) -> Result<Option<PathBuf>> {
        let _guard = self.lock.lock().await;
        if let Some(p) = self.find_deno() {
            return Ok(Some(p));
        }
        let Some(asset) = deno_asset().filter(|_| fetch) else {
            return Ok(None);
        };
        info!("fetching deno");
        let zip = self.fetch(&format!("{DENO_RELEASE}{asset}"), "deno.zip", proxy).await?;
        let dest = self.dir.join(exe("deno"));
        let (zip2, dest2) = (zip.clone(), dest.clone());
        tokio::task::spawn_blocking(move || unpack_one(&zip2, &exe("deno"), &dest2)).await??;
        let _ = std::fs::remove_file(&zip);
        Ok(Some(dest))
    }

    /// Can separate video and audio be joined (now, or after fetching ffmpeg)?
    pub fn can_merge(&self) -> bool {
        cfg!(windows) || ffmpeg_unix_platform().is_some() || self.find_ffmpeg().is_some()
    }

    /// yt-dlp, fetched if missing; our own copy is updated once per start.
    pub async fn yt_dlp(&self, proxy: &ld_core::Proxy) -> Result<PathBuf> {
        let _guard = self.lock.lock().await;
        let path = match self.find_yt_dlp() {
            Some(p) => p,
            None => {
                let asset = yt_dlp_asset().context("yt-dlp has no build for this system")?;
                info!("fetching yt-dlp");
                let path = self
                    .fetch(&format!("{YT_DLP_RELEASE}{asset}"), &exe("yt-dlp"), proxy)
                    .await?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
                }
                self.updated.store(true, Ordering::Relaxed);
                path
            }
        };
        if path == self.own_yt_dlp() && !self.updated.swap(true, Ordering::Relaxed) {
            let mut cmd = command(&path);
            cmd.arg("-U");
            if let ld_core::Proxy::Url(u) = proxy {
                cmd.args(["--proxy", u]);
            }
            match tokio::time::timeout(Duration::from_secs(90), cmd.output()).await {
                Ok(Ok(out)) if out.status.success() => info!("yt-dlp is up to date"),
                Ok(Ok(out)) => warn!("yt-dlp update: {}", String::from_utf8_lossy(&out.stderr).trim()),
                Ok(Err(e)) => warn!("yt-dlp update: {e}"),
                Err(_) => warn!("yt-dlp update timed out"),
            }
        }
        Ok(path)
    }

    /// The folder with ffmpeg in it; fetched if missing.
    pub async fn ffmpeg(&self, proxy: &ld_core::Proxy) -> Result<Option<PathBuf>> {
        let _guard = self.lock.lock().await;
        if let Some(dir) = self.find_ffmpeg() {
            return Ok(Some(dir));
        }
        let dest = self.dir.join("ffmpeg");
        if !cfg!(windows) {
            let Some(platform) = ffmpeg_unix_platform() else {
                return Ok(None);
            };
            info!("fetching ffmpeg");
            // ffprobe first: ffmpeg being there is what marks the folder complete.
            for program in ["ffprobe", "ffmpeg"] {
                let url = format!("{FFMPEG_UNIX}{platform}/release/{program}.zip");
                let zip = self.fetch(&url, &format!("{program}.zip"), proxy).await?;
                let (zip2, dest2) = (zip.clone(), dest.join(program));
                std::fs::create_dir_all(&dest)?;
                tokio::task::spawn_blocking(move || unpack_one(&zip2, program, &dest2)).await??;
                let _ = std::fs::remove_file(&zip);
            }
            return Ok(Some(dest));
        }
        info!("fetching ffmpeg");
        let zip = self.fetch(FFMPEG_WINDOWS, "ffmpeg.zip", proxy).await?;
        let zip2 = zip.clone();
        let dest2 = dest.clone();
        tokio::task::spawn_blocking(move || unpack_ffmpeg(&zip2, &dest2)).await??;
        let _ = std::fs::remove_file(&zip);
        Ok(Some(dest))
    }

    /// Download into the tools folder (resumable, through the configured proxy).
    async fn fetch(&self, url: &str, name: &str, proxy: &ld_core::Proxy) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.dir)?;
        let final_path = self.dir.join(name);
        let tmp = format!("{name}.download");
        let opts = DownloadOptions {
            connections: 4,
            proxy: proxy.clone(),
            ..Default::default()
        };
        let got = Downloader::new(opts)?
            .download(
                url,
                Target::Named {
                    dir: self.dir.clone(),
                    name: tmp,
                },
                Progress::new(),
            )
            .await
            .with_context(|| format!("downloading {url}"))?;
        std::fs::rename(&got, &final_path)?;
        Ok(final_path)
    }
}

/// Keep `bin/*.exe` (except the player) and `bin/*.dll` from an FFmpeg-Builds zip.
fn unpack_ffmpeg(zip: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(path) = entry.enclosed_name() else { continue };
        let in_bin = path.parent().and_then(Path::file_name).is_some_and(|d| d == "bin");
        let Some(file) = path.file_name().and_then(|f| f.to_str()).map(str::to_owned) else {
            continue;
        };
        let wanted = (file.ends_with(".exe") && !file.starts_with("ffplay")) || file.ends_with(".dll");
        if in_bin && wanted {
            let mut out = std::fs::File::create(dest.join(&file))?;
            std::io::copy(&mut entry, &mut out)?;
        }
    }
    if !dest.join(exe("ffmpeg")).is_file() {
        bail!("ffmpeg.exe was not in the download");
    }
    Ok(())
}

/// Take one program out of a zip, wherever it is inside (Deno's and the
/// ffmpeg zips hold just the program).
fn unpack_one(zip: &Path, file: &str, dest: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?)?;
    let index = (0..archive.len())
        .find(|&i| {
            archive.by_index(i).is_ok_and(|e| {
                e.is_file()
                    && e.enclosed_name()
                        .is_some_and(|p| p.file_name().is_some_and(|n| n == file))
            })
        })
        .with_context(|| format!("{file} was not in the download"))?;
    let mut entry = archive.by_index(index)?;
    let tmp = dest.with_extension("unpack");
    {
        let mut out = std::fs::File::create(&tmp)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

/// The JavaScript runtime for this page, and a note for error messages when
/// the page needs one and it could not be had.
async fn js_runtime(tools: &Tools, proxy: &ld_core::Proxy, url: &str) -> (Option<PathBuf>, String) {
    match tools.deno(proxy, needs_js(url)).await {
        Ok(d) => (d, String::new()),
        Err(e) => {
            warn!("deno: {e:#}");
            (
                None,
                format!(" (the JavaScript runtime YouTube needs could not be downloaded: {e:#})"),
            )
        }
    }
}

/// Let yt-dlp use our JavaScript runtime.
fn js_args(cmd: &mut Command, deno: Option<&Path>) {
    if let Some(d) = deno {
        cmd.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
}

fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Options every yt-dlp run gets: proxy and the browser's headers.
/// The browser's headers worth passing to yt-dlp for this page. For sites
/// yt-dlp knows well (YouTube), the browser's cookies and User-Agent make it
/// use the signed-in web player, which needs extra tokens and offers fewer
/// formats ("Requested format is not available"), so they are left out.
fn forwarded_headers<'a>(url: &str, headers: &'a [(String, String)]) -> Vec<&'a (String, String)> {
    let native = needs_js(url);
    headers
        .iter()
        .filter(|(k, _)| !(native && (k.eq_ignore_ascii_case("cookie") || k.eq_ignore_ascii_case("user-agent"))))
        .collect()
}

fn common_args(cmd: &mut Command, proxy: &ld_core::Proxy, headers: Vec<&(String, String)>) {
    cmd.args(["--no-playlist", "--no-warnings", "--no-colors", "--encoding", "utf-8"]);
    match proxy {
        ld_core::Proxy::System => {}
        ld_core::Proxy::None => {
            cmd.args(["--proxy", ""]);
        }
        ld_core::Proxy::Url(u) => {
            cmd.args(["--proxy", u]);
        }
    }
    for (k, v) in headers {
        cmd.arg("--add-header").arg(format!("{k}:{v}"));
    }
}

/// Ask yt-dlp what the page offers.
pub async fn probe(tools: &Tools, req: &ProbeMedia, proxy: &ld_core::Proxy) -> Result<MediaInfo> {
    let yt_dlp = tools.yt_dlp(proxy).await?;
    let (deno, missing) = js_runtime(tools, proxy, &req.url).await;
    let mut cmd = command(&yt_dlp);
    cmd.arg("-J");
    common_args(&mut cmd, proxy, forwarded_headers(&req.url, &req.headers));
    js_args(&mut cmd, deno.as_deref());
    cmd.arg("--").arg(&req.url);
    let out = tokio::time::timeout(Duration::from_secs(120), cmd.output())
        .await
        .context("the site took too long to answer")??;
    if !out.status.success() {
        bail!("{}{missing}", last_error(&String::from_utf8_lossy(&out.stderr)));
    }
    let info: Value = serde_json::from_slice(&out.stdout).context("reading yt-dlp's answer")?;
    let info = options_from(&info, tools.can_merge());
    if info.options.is_empty() {
        bail!("no video or audio found on this page");
    }
    Ok(info)
}

/// yt-dlp's most useful error line.
fn last_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines
        .iter()
        .rev()
        .find(|l| l.starts_with("ERROR:"))
        .or(lines.last())
        .map(|l| l.trim_start_matches("ERROR:").trim().to_owned())
        .unwrap_or_else(|| "yt-dlp failed".into())
}

fn size_of(f: &Value) -> Option<u64> {
    f["filesize"].as_u64().or_else(|| f["filesize_approx"].as_u64())
}

fn has(f: &Value, key: &str) -> bool {
    // yt-dlp leaves codecs out when it doesn't know them; "none" means absent.
    f[key].as_str().is_none_or(|c| c != "none")
}

/// Turn yt-dlp's `-J` answer into a short list of qualities.
pub fn options_from(info: &Value, can_merge: bool) -> MediaInfo {
    // A page with several videos: offer the first.
    let info = match info["entries"].as_array().and_then(|e| e.first()) {
        Some(first) if info["_type"] == "playlist" => first,
        _ => info,
    };
    let mut title = info["title"].as_str().unwrap_or("video").trim();
    // Videos found in a plain page get the page title plus " (1)", " (2)"...
    if info["extractor_key"] == "HTML5MediaEmbed"
        && let Some((base, n)) = title.rsplit_once(" (")
        && n.strip_suffix(')').is_some_and(|n| n.parse::<u32>().is_ok())
    {
        title = base;
    }
    let title = sanitize_filename(if title.is_empty() { "video" } else { title });
    let empty = Vec::new();
    let formats = info["formats"].as_array().unwrap_or(&empty);
    // A page with one file and no format list (e.g. a plain .mp4).
    let single = [info.clone()];
    let formats: &[Value] = if formats.is_empty() { &single } else { formats };

    let mut video_only: BTreeMap<u32, (Option<u64>, u32)> = BTreeMap::new(); // height -> (size, fps)
    let mut combined: BTreeMap<u32, (Option<u64>, u32)> = BTreeMap::new();
    let mut audio: Option<u64> = None;
    // Separate audio streams exist / some file has sound (audio can be cut out with ffmpeg).
    let mut audio_only = false;
    let mut any_audio = false;
    for f in formats {
        let (v, a) = (has(f, "vcodec"), has(f, "acodec"));
        let height = f["height"].as_u64().unwrap_or(0) as u32;
        let fps = f["fps"].as_f64().unwrap_or(0.0).round() as u32;
        let size = size_of(f);
        let bump = |map: &mut BTreeMap<u32, (Option<u64>, u32)>| {
            let e = map.entry(height).or_insert((None, 0));
            e.0 = e.0.max(size);
            e.1 = e.1.max(fps);
        };
        if v && f["vcodec"].is_string() && !a {
            bump(&mut video_only);
        } else if v && a && (height > 0 || f["vcodec"].is_string()) {
            bump(&mut combined);
            any_audio = true;
        } else if a && !v {
            any_audio = true;
            audio_only = true;
            audio = audio.max(size);
        } else if f["vcodec"].is_null() && f["acodec"].is_null() {
            // Codecs unknown (a plain file found on a page): trust its extension.
            if f["video_ext"] == "none" && f["audio_ext"].as_str().is_some_and(|e| e != "none") {
                any_audio = true;
                audio_only = true;
                audio = audio.max(size);
            } else if f["ext"] != "mhtml" {
                bump(&mut combined);
                any_audio = true;
            }
        }
    }

    let mut options = Vec::new();
    let label = |h: u32, fps: u32| {
        if h == 0 {
            "Video".to_owned()
        } else if fps > 30 {
            format!("{h}p{fps}")
        } else {
            format!("{h}p")
        }
    };
    let video_name = format!("{title}.mp4");
    if can_merge && !video_only.is_empty() {
        let mut heights: BTreeMap<u32, (Option<u64>, u32)> = video_only.clone();
        for (h, c) in &combined {
            heights.entry(*h).or_insert(*c);
        }
        for (&h, &(size, fps)) in heights.iter().rev() {
            let size = match video_only.get(&h) {
                Some((Some(v), _)) => Some(v + audio.unwrap_or(0)),
                _ => size,
            };
            options.push(MediaOption {
                label: label(h, fps),
                kind: MediaKind::Video,
                format: format!("v:{h}"),
                ext: "mp4".into(),
                file_name: video_name.clone(),
                size,
                height: (h > 0).then_some(h),
            });
        }
    } else {
        for (&h, &(size, fps)) in combined.iter().rev() {
            let ext = formats
                .iter()
                .find(|f| f["height"].as_u64().unwrap_or(0) as u32 == h && has(f, "acodec"))
                .and_then(|f| f["ext"].as_str())
                .unwrap_or("mp4");
            options.push(MediaOption {
                label: label(h, fps),
                kind: MediaKind::Video,
                format: format!("b:{h}"),
                ext: ext.into(),
                file_name: format!("{title}.{ext}"),
                size,
                height: (h > 0).then_some(h),
            });
        }
    }
    if (can_merge && any_audio) || audio_only {
        options.push(MediaOption {
            label: "M4A".into(),
            kind: MediaKind::Audio,
            format: "a:m4a".into(),
            ext: "m4a".into(),
            file_name: format!("{title}.m4a"),
            size: audio,
            height: None,
        });
        if can_merge && any_audio {
            options.push(MediaOption {
                label: "MP3".into(),
                kind: MediaKind::Audio,
                format: "a:mp3".into(),
                ext: "mp3".into(),
                file_name: format!("{title}.mp3"),
                size: audio,
                height: None,
            });
        }
    }
    MediaInfo {
        title,
        thumbnail: info["thumbnail"].as_str().map(str::to_owned),
        duration: info["duration"].as_f64(),
        site: info["extractor_key"]
            .as_str()
            .or(info["extractor"].as_str())
            .unwrap_or("web")
            .to_owned(),
        options,
    }
}

/// Is this a quality code made by [`options_from`]?
pub fn valid_code(code: &str) -> bool {
    match code.split_once(':') {
        Some(("v" | "b", h)) => h.parse::<u32>().is_ok(),
        Some(("a", "m4a" | "mp3")) => true,
        _ => false,
    }
}

/// What to fetch for one download.
pub struct Job<'a> {
    pub url: &'a str,
    pub code: &'a str,
    pub dir: &'a Path,
    pub file_name: &'a str,
    pub headers: &'a [(String, String)],
    pub proxy: ld_core::Proxy,
    /// Bytes per second; 0 = none.
    pub rate_limit: u64,
    pub connections: u32,
}

/// Run yt-dlp for one download, reporting progress. Returns the file's path.
/// Stopping (dropping the future) kills yt-dlp; its `.part` files let the
/// next run continue.
pub async fn run(tools: &Tools, job: Job<'_>, progress: Arc<Progress>) -> Result<PathBuf> {
    let yt_dlp = tools.yt_dlp(&job.proxy).await?;
    let needs_ffmpeg = job.code.starts_with("v:") || job.code == "a:mp3";
    let mut ffmpeg_error = None;
    let ffmpeg = if needs_ffmpeg || job.code == "a:m4a" {
        match tools.ffmpeg(&job.proxy).await {
            Ok(dir) => dir,
            Err(e) => {
                warn!("ffmpeg: {e:#}");
                ffmpeg_error = Some(format!("{e:#}"));
                None
            }
        }
    } else {
        None
    };
    let (stem, ext) = match job.file_name.rsplit_once('.') {
        Some((s, e)) => (s, e),
        None => (job.file_name, "mp4"),
    };
    let (deno, missing) = js_runtime(tools, &job.proxy, job.url).await;
    let mut cmd = command(&yt_dlp);
    common_args(&mut cmd, &job.proxy, forwarded_headers(job.url, job.headers));
    js_args(&mut cmd, deno.as_deref());
    let (kind, arg) = job.code.split_once(':').context("bad quality code")?;
    let height_cap = |h: &str| {
        if h == "0" {
            String::new()
        } else {
            format!("[height<={h}]")
        }
    };
    match (kind, arg, &ffmpeg) {
        ("v", h, Some(_)) => {
            let c = height_cap(h);
            // Last resort: the best there is, rather than "format not available"
            // when the site lists formats differently than a moment ago.
            cmd.args([
                "-f",
                &format!("bv*{c}+ba/b{c}/bv*+ba/b"),
                "--merge-output-format",
                "mp4",
            ]);
        }
        ("v" | "b", h, _) => {
            let c = height_cap(h);
            cmd.args(["-f", &format!("b{c}/b")]);
        }
        ("a", "mp3", Some(_)) => {
            cmd.args(["-f", "ba/b", "-x", "--audio-format", "mp3", "--audio-quality", "0"]);
        }
        ("a", _, Some(_)) => {
            cmd.args(["-f", "ba[ext=m4a]/ba/b", "-x", "--audio-format", "m4a"]);
        }
        ("a", _, None) => {
            cmd.args(["-f", "ba[ext=m4a]/ba"]);
        }
        _ => bail!("unknown quality {:?}", job.code),
    }
    if let Some(dir) = &ffmpeg {
        cmd.arg("--ffmpeg-location").arg(dir);
    }
    if job.rate_limit > 0 {
        cmd.args(["--limit-rate", &job.rate_limit.to_string()]);
    }
    let fragments = job.connections.clamp(1, 8);
    // The extension yt-dlp ends with comes from the format; keep ours for audio.
    let template = format!("{}.%(ext)s", stem.replace('%', "%%"));
    cmd.args(["-N", &fragments.to_string()])
        .args(["--newline", "--progress", "--no-simulate", "--no-mtime", "--continue"])
        .args([
            "--progress-template",
            "download:LDP %(progress.downloaded_bytes)s %(progress.total_bytes)s \
             %(progress.total_bytes_estimate)s %(info.format_id)s",
        ])
        .args(["--print", "after_move:LDFILE %(filepath)s"])
        .arg("-P")
        .arg(job.dir)
        .args(["-o", &template])
        .arg("--")
        .arg(job.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().with_context(|| format!("starting {}", yt_dlp.display()))?;

    let stderr = child.stderr.take().context("no stderr")?;
    let errors = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut tail = Vec::new();
        while let Ok(Some(l)) = lines.next_line().await {
            tail.push(l);
            if tail.len() > 30 {
                tail.remove(0);
            }
        }
        tail.join("\n")
    });

    let mut lines = BufReader::new(child.stdout.take().context("no stdout")?).lines();
    let mut streams: HashMap<String, (u64, Option<u64>)> = HashMap::new();
    let mut final_path = None;
    while let Some(line) = lines.next_line().await? {
        if let Some(rest) = line.strip_prefix("LDP ") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if let [done, total, estimate, id, ..] = parts[..] {
                let num = |s: &str| s.parse::<f64>().ok().map(|v| v as u64);
                let entry = streams.entry(id.to_owned()).or_insert((0, None));
                entry.0 = num(done).unwrap_or(entry.0);
                entry.1 = num(total).or(num(estimate)).or(entry.1);
                let downloaded = streams.values().map(|s| s.0).sum();
                let total = streams.values().map(|s| s.1).sum::<Option<u64>>();
                progress.report(downloaded, total, fragments as usize);
            }
        } else if let Some(path) = line.strip_prefix("LDFILE ") {
            final_path = Some(PathBuf::from(path.trim()));
        }
    }
    let status = child.wait().await?;
    let stderr = errors.await.unwrap_or_default();
    if !status.success() {
        // Say what was missing: that is usually why the site's formats were not there.
        let ffmpeg_note = match (&ffmpeg_error, needs_ffmpeg) {
            (Some(e), true) => format!(" (ffmpeg, needed to join video and audio, could not be downloaded: {e})"),
            _ => String::new(),
        };
        bail!("{}{missing}{ffmpeg_note}", last_error(&stderr));
    }
    let path = final_path.unwrap_or_else(|| job.dir.join(format!("{stem}.{ext}")));
    let size = std::fs::metadata(&path).map(|m| m.len()).ok();
    if let Some(size) = size {
        progress.report(size, Some(size), 0);
    }
    progress.set_output_path(path.clone());
    Ok(path)
}

/// Leftovers of an unfinished yt-dlp run for `file_name` (for "delete file").
pub fn partial_files(dir: &Path, file_name: &str) -> Vec<PathBuf> {
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.starts_with(&format!("{stem}."))
                    && (n.ends_with(".part")
                        || n.ends_with(".ytdl")
                        || n.contains(".part-Frag")
                        || n.contains(".temp."))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_the_runtime_from_its_zip() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("deno.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        w.start_file(exe("deno"), zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(b"runtime").unwrap();
        w.finish().unwrap();
        let dest = dir.path().join(exe("deno"));
        unpack_one(&zip_path, &exe("deno"), &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"runtime");
    }

    #[test]
    fn finds_the_program_inside_a_folder_in_the_zip() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("ffmpeg.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("ffmpeg.txt", opts).unwrap();
        w.write_all(b"notes").unwrap();
        w.start_file("build/ffmpeg", opts).unwrap();
        w.write_all(b"program").unwrap();
        w.finish().unwrap();
        let dest = dir.path().join("ffmpeg");
        unpack_one(&zip_path, "ffmpeg", &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"program");
        assert!(unpack_one(&zip_path, "ffprobe", &dir.path().join("ffprobe")).is_err());
    }

    #[test]
    fn browser_cookies_are_not_given_to_youtube() {
        let h = vec![
            ("Cookie".to_string(), "SID=1".to_string()),
            ("User-Agent".to_string(), "Mozilla".to_string()),
            ("Referer".to_string(), "https://www.youtube.com/".to_string()),
        ];
        let names = |url| {
            forwarded_headers(url, &h)
                .iter()
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("https://www.youtube.com/watch?v=x"), ["Referer"]);
        assert_eq!(names("https://example.com/video"), ["Cookie", "User-Agent", "Referer"]);
    }

    #[test]
    fn youtube_needs_the_javascript_runtime() {
        for u in [
            "https://www.youtube.com/watch?v=bhWmlRuKWr4",
            "https://youtu.be/bhWmlRuKWr4",
            "https://m.youtube.com/shorts/x",
            "https://music.youtube.com/watch?v=x",
            "https://www.youtube-nocookie.com/embed/x",
        ] {
            assert!(needs_js(u), "{u}");
        }
        for u in [
            "https://vimeo.com/1",
            "https://notyoutube.com/watch",
            "https://example.com/?u=https://youtube.com/x",
            "https://youtube.com.evil.example/x",
        ] {
            assert!(!needs_js(u), "{u}");
        }
    }
    use serde_json::json;

    fn youtube_like() -> Value {
        json!({
            "title": "My: Video?",
            "extractor_key": "Youtube",
            "duration": 61.0,
            "thumbnail": "https://i.ytimg.com/x.jpg",
            "formats": [
                {"format_id": "18", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a", "height": 360, "fps": 30, "filesize": 5000},
                {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 1000},
                {"format_id": "137", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 1080, "fps": 30, "filesize": 40000},
                {"format_id": "299", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 1080, "fps": 60, "filesize_approx": 60000},
                {"format_id": "136", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 720, "fps": 30},
                {"format_id": "sb0", "ext": "mhtml", "vcodec": "none", "acodec": "none"}
            ]
        })
    }

    #[test]
    fn qualities_with_ffmpeg() {
        let m = options_from(&youtube_like(), true);
        assert_eq!(m.site, "Youtube");
        let labels: Vec<_> = m.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["1080p60", "720p", "360p", "M4A", "MP3"]);
        assert_eq!(m.options[0].format, "v:1080");
        assert_eq!(m.options[0].size, Some(61000));
        assert_eq!(m.options[0].file_name, "My_ Video_.mp4");
        assert!(m.options.iter().all(|o| valid_code(&o.format)));
    }

    #[test]
    fn without_ffmpeg_only_files_that_have_both() {
        let m = options_from(&youtube_like(), false);
        let codes: Vec<_> = m.options.iter().map(|o| o.format.as_str()).collect();
        assert_eq!(codes, ["b:360", "a:m4a"]);
    }

    #[test]
    fn a_plain_video_file() {
        let m = options_from(&json!({"title": "clip", "ext": "webm", "height": 480}), true);
        assert_eq!(m.options[0].format, "b:480");
        assert_eq!(m.options[0].file_name, "clip.webm");
    }

    #[test]
    fn a_video_found_on_a_page() {
        let m = options_from(
            &json!({"title": "page (1)", "extractor_key": "HTML5MediaEmbed", "formats": [{"url": "http://x/clip.mp4", "ext": "mp4", "vcodec": null, "video_ext": "mp4", "audio_ext": "none", "format_id": "0"}]}),
            true,
        );
        let codes: Vec<_> = m
            .options
            .iter()
            .map(|o| (o.label.as_str(), o.format.as_str()))
            .collect();
        assert_eq!(codes, [("Video", "b:0"), ("M4A", "a:m4a"), ("MP3", "a:mp3")]);
        assert_eq!(m.title, "page");
    }

    #[test]
    fn codes_are_checked() {
        for ok in ["v:1080", "b:0", "a:m4a", "a:mp3"] {
            assert!(valid_code(ok), "{ok}");
        }
        for bad in ["v:x", "a:wav", "--exec rm", "", "v"] {
            assert!(!valid_code(bad), "{bad}");
        }
    }

    #[test]
    fn error_lines() {
        assert_eq!(
            last_error("[youtube] x: Downloading\nERROR: [youtube] x: Video unavailable\n"),
            "[youtube] x: Video unavailable"
        );
    }
}
