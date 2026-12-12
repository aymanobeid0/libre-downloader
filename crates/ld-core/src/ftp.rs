//! FTP downloads: one connection, binary mode, resumed with `REST` from the
//! length of the partial file. Retries with the same backoff as HTTP.
//! Plain FTP only for now (no FTPS), and not through the HTTP proxy.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use percent_encoding::percent_decode_str;
use reqwest::Url;
use suppaftp::tokio::AsyncFtpStream;
use suppaftp::types::FileType;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::warn;

use crate::engine::{DownloadOptions, Paths, Progress, backoff, throttle};
use crate::probe::{RemoteInfo, sanitize_filename};

pub fn is_ftp(url: &str) -> bool {
    url.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("ftp://"))
}

/// Host, credentials and file path from an `ftp://user:pass@host:port/path` link.
#[derive(Debug, PartialEq)]
pub(crate) struct FtpTarget {
    pub addr: String,
    pub user: String,
    pub password: String,
    pub path: String,
}

pub(crate) fn parse(url: &Url) -> Result<FtpTarget> {
    let host = url.host_str().context("ftp link has no host")?;
    let decode = |s: &str| percent_decode_str(s).decode_utf8_lossy().into_owned();
    let path = decode(url.path());
    if path.is_empty() || path.ends_with('/') {
        bail!("ftp link points to a folder, not a file");
    }
    let (user, password) = match url.username() {
        "" => ("anonymous".to_owned(), "anonymous@".to_owned()),
        u => (decode(u), decode(url.password().unwrap_or(""))),
    };
    Ok(FtpTarget {
        addr: format!("{host}:{}", url.port().unwrap_or(21)),
        user,
        password,
        path,
    })
}

async fn connect(t: &FtpTarget, opts: &DownloadOptions) -> Result<AsyncFtpStream> {
    let mut ftp = tokio::time::timeout(opts.connect_timeout, AsyncFtpStream::connect(t.addr.as_str()))
        .await
        .map_err(|_| anyhow!("timed out connecting to {}", t.addr))??;
    ftp.login(t.user.as_str(), t.password.as_str())
        .await
        .context("ftp login")?;
    ftp.transfer_type(FileType::Binary).await?;
    Ok(ftp)
}

/// Size (if the server reports it) and the file name.
pub(crate) async fn probe(url: &str, opts: &DownloadOptions) -> Result<RemoteInfo> {
    let parsed = Url::parse(url)?;
    let t = parse(&parsed)?;
    let mut ftp = connect(&t, opts).await?;
    let total_size = ftp.size(&t.path).await.ok().map(|n| n as u64);
    let _ = ftp.quit().await;
    let name = t.path.rsplit('/').next().unwrap_or("download");
    Ok(RemoteInfo {
        final_url: parsed,
        total_size,
        accepts_ranges: false,
        etag: None,
        last_modified: None,
        filename: sanitize_filename(name),
    })
}

/// Download into `paths.part`, continuing from what is already there.
pub(crate) async fn fetch(
    url: &Url,
    total: Option<u64>,
    paths: &Paths,
    progress: &Arc<Progress>,
    opts: &DownloadOptions,
) -> Result<()> {
    let t = parse(url)?;
    let mut failures = 0;
    loop {
        let before = part_len(paths).await;
        match attempt(&t, total, paths, progress, opts).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                // Progress resets the failure count, like HTTP segments.
                if part_len(paths).await > before {
                    failures = 0;
                }
                failures += 1;
                if failures > opts.max_retries {
                    return Err(e);
                }
                warn!("ftp transfer interrupted ({e:#}); continuing");
                tokio::time::sleep(backoff(opts, failures)).await;
            }
        }
    }
}

async fn part_len(paths: &Paths) -> u64 {
    tokio::fs::metadata(&paths.part).await.map(|m| m.len()).unwrap_or(0)
}

async fn attempt(
    t: &FtpTarget,
    total: Option<u64>,
    paths: &Paths,
    progress: &Arc<Progress>,
    opts: &DownloadOptions,
) -> Result<()> {
    let mut offset = part_len(paths).await;
    if total.is_some_and(|t| offset > t) {
        offset = 0; // partial file is bigger than the remote one: start over
    }
    if total.is_some_and(|t| offset == t) {
        progress.downloaded.store(offset, Ordering::Relaxed);
        return Ok(());
    }
    let mut ftp = connect(t, opts).await?;
    if offset > 0 {
        ftp.resume_transfer(offset as usize)
            .await
            .context("server can't resume (REST)")?;
    }
    let mut stream = ftp.retr_as_stream(&t.path).await.context("RETR")?;
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(offset == 0)
        .open(&paths.part)
        .await?;
    if offset > 0 {
        use tokio::io::AsyncSeekExt;
        file.seek(std::io::SeekFrom::Start(offset)).await?;
    }
    progress.downloaded.store(offset, Ordering::Relaxed);
    progress.resumed_from.store(offset, Ordering::Relaxed);
    progress.connections.store(1, Ordering::Relaxed);

    let mut buf = vec![0u8; 64 * 1024];
    let mut done = offset;
    let mut last_flush = Instant::now();
    let result: Result<()> = async {
        loop {
            let n = tokio::time::timeout(opts.read_timeout, stream.read(&mut buf))
                .await
                .map_err(|_| anyhow!("no data for {:?}", opts.read_timeout))??;
            if n == 0 {
                break;
            }
            throttle(&opts.limiters, n).await;
            file.write_all(&buf[..n]).await?;
            done += n as u64;
            progress.downloaded.store(done, Ordering::Relaxed);
            if last_flush.elapsed() > Duration::from_secs(1) {
                file.flush().await?;
                last_flush = Instant::now();
            }
        }
        Ok(())
    }
    .await;
    file.flush().await?;
    progress.connections.store(0, Ordering::Relaxed);
    result?;
    stream.finish().await.context("finishing the ftp transfer")?;
    let _ = ftp.quit().await;
    if let Some(total) = total
        && done != total
    {
        bail!("transfer ended at {done} of {total} bytes");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_links() {
        let t = parse(&Url::parse("ftp://ftp.example.org/pub/My%20File.iso").unwrap()).unwrap();
        assert_eq!(
            t,
            FtpTarget {
                addr: "ftp.example.org:21".into(),
                user: "anonymous".into(),
                password: "anonymous@".into(),
                path: "/pub/My File.iso".into(),
            }
        );
        let t = parse(&Url::parse("ftp://me:p%40ss@host:2121/a.zip").unwrap()).unwrap();
        assert_eq!(
            (t.addr.as_str(), t.user.as_str(), t.password.as_str()),
            ("host:2121", "me", "p@ss")
        );
        assert!(parse(&Url::parse("ftp://host/pub/").unwrap()).is_err());
        assert!(is_ftp("FTP://x/y") && !is_ftp("http://x"));
    }
}
