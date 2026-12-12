//! End-to-end tests against a small in-process HTTP server that can drop
//! connections, ignore ranges, throttle, and change the file under us.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use ld_core::{ChecksumMismatch, DownloadOptions, Downloader, Paths, Progress, Target, sha256_file};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Default)]
struct Server {
    body: Mutex<Arc<Vec<u8>>>,
    etag: Mutex<Option<String>>,
    no_ranges: bool,
    /// Cut this many responses short after `cut_after` bytes.
    cuts_left: AtomicUsize,
    cut_after: usize,
    /// Sleep this long between 16 KiB chunks while set.
    throttle: AtomicBool,
    requests: AtomicUsize,
    ranged_requests_from_middle: AtomicUsize,
    bytes_sent: AtomicU64,
}

impl Server {
    fn new(body: Vec<u8>) -> Self {
        Self {
            body: Mutex::new(Arc::new(body)),
            etag: Mutex::new(Some("\"v1\"".into())),
            ..Default::default()
        }
    }

    async fn start(self) -> (Arc<Self>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/files/test%20file.bin", listener.local_addr().unwrap());
        let me = Arc::new(self);
        let srv = me.clone();
        tokio::spawn(async move {
            loop {
                let (sock, _) = listener.accept().await.unwrap();
                tokio::spawn(srv.clone().handle(sock));
            }
        });
        (me, url)
    }

    async fn handle(self: Arc<Self>, mut sock: TcpStream) {
        let mut req = Vec::new();
        let mut buf = [0u8; 4096];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            match sock.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(n) => req.extend_from_slice(&buf[..n]),
            }
        }
        self.requests.fetch_add(1, Ordering::SeqCst);
        let req = String::from_utf8_lossy(&req).to_lowercase();
        let header = |name: &str| {
            req.lines()
                .find_map(|l| l.strip_prefix(&format!("{name}:")).map(|v| v.trim().to_owned()))
        };
        let body = self.body.lock().unwrap().clone();
        let etag = self.etag.lock().unwrap().clone();
        let len = body.len();

        let if_range_ok = match (header("if-range"), &etag) {
            (Some(v), Some(e)) => v == e.to_lowercase(),
            _ => true,
        };
        let range = header("range")
            .filter(|_| !self.no_ranges && if_range_ok)
            .and_then(|r| {
                let r = r.strip_prefix("bytes=")?;
                let (a, b) = r.split_once('-')?;
                let a: usize = a.parse().ok()?;
                let b: usize = if b.is_empty() { len - 1 } else { b.parse().ok()? };
                Some((a, b.min(len - 1)))
            });

        let mut head = String::new();
        let (start, end) = match range {
            Some((a, b)) => {
                if a > 0 {
                    self.ranged_requests_from_middle.fetch_add(1, Ordering::SeqCst);
                }
                head.push_str(&format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{b}/{len}\r\n"
                ));
                (a, b + 1)
            }
            None => {
                head.push_str("HTTP/1.1 200 OK\r\n");
                (0, len)
            }
        };
        if !self.no_ranges {
            head.push_str("Accept-Ranges: bytes\r\n");
        }
        if let Some(e) = &etag {
            head.push_str(&format!("ETag: {e}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", end - start));
        if sock.write_all(head.as_bytes()).await.is_err() {
            return;
        }

        let cut = end - start > self.cut_after && take_one(&self.cuts_left);
        let stop = if cut { start + self.cut_after } else { end };
        for chunk in body[start..stop].chunks(16 * 1024) {
            if sock.write_all(chunk).await.is_err() {
                return;
            }
            self.bytes_sent.fetch_add(chunk.len() as u64, Ordering::SeqCst);
            if self.throttle.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        // dropping the socket here closes it, early if `cut`
    }
}

/// Decrement the counter if it is above zero; returns whether it did.
fn take_one(counter: &AtomicUsize) -> bool {
    let mut n = counter.load(Ordering::SeqCst);
    while n > 0 {
        match counter.compare_exchange(n, n - 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(actual) => n = actual,
        }
    }
    false
}

fn body(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn fast_opts() -> DownloadOptions {
    DownloadOptions {
        retry_base_delay: Duration::from_millis(10),
        retry_max_delay: Duration::from_millis(50),
        min_split_size: 64 * 1024,
        ..Default::default()
    }
}

#[tokio::test]
async fn segmented_download_is_byte_exact_and_named_from_url() {
    let data = body(5 * 1024 * 1024 + 123, 1);
    let (srv, url) = Server::new(data.clone()).start().await;
    let dir = tempfile::tempdir().unwrap();
    let progress = Progress::new();
    let path = Downloader::new(fast_opts())
        .unwrap()
        .download(&url, Target::Dir(dir.path().into()), progress.clone())
        .await
        .unwrap();
    assert_eq!(path.file_name().unwrap(), "test file.bin");
    assert_eq!(std::fs::read(&path).unwrap(), data);
    assert_eq!(progress.downloaded(), data.len() as u64);
    assert!(
        srv.requests.load(Ordering::SeqCst) >= 8,
        "should use several connections"
    );
    let p = Paths::for_output(path);
    assert!(!p.part.exists() && !p.state.exists(), "temporary files are cleaned up");
}

#[tokio::test]
async fn second_download_to_same_dir_gets_a_new_name() {
    let (_srv, url) = Server::new(body(10_000, 2)).start().await;
    let dir = tempfile::tempdir().unwrap();
    let dl = Downloader::new(fast_opts()).unwrap();
    dl.download(&url, Target::Dir(dir.path().into()), Progress::new())
        .await
        .unwrap();
    let second = dl
        .download(&url, Target::Dir(dir.path().into()), Progress::new())
        .await
        .unwrap();
    assert_eq!(second.file_name().unwrap(), "test file (1).bin");
}

#[tokio::test]
async fn server_without_ranges_uses_one_stream() {
    let data = body(300_000, 3);
    let mut s = Server::new(data.clone());
    s.no_ranges = true;
    let (srv, url) = s.start().await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.bin");
    Downloader::new(fast_opts())
        .unwrap()
        .download(&url, Target::File(out.clone()), Progress::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), data);
    assert_eq!(srv.requests.load(Ordering::SeqCst), 2, "probe + one download");
}

#[tokio::test]
async fn dropped_connections_are_retried_from_where_they_stopped() {
    let data = body(2 * 1024 * 1024, 4);
    let mut s = Server::new(data.clone());
    s.cuts_left = AtomicUsize::new(6);
    s.cut_after = 100 * 1024;
    let (srv, url) = s.start().await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.bin");
    // No dynamic splitting here, so the byte count below is deterministic.
    let opts = DownloadOptions {
        min_split_size: u64::MAX / 4,
        ..fast_opts()
    };
    Downloader::new(opts)
        .unwrap()
        .download(&url, Target::File(out.clone()), Progress::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), data);
    // Bytes received before each cut are kept: nothing is fetched twice.
    let sent = srv.bytes_sent.load(Ordering::SeqCst);
    assert_eq!(sent, data.len() as u64 + 1, "file + the 1-byte probe");
}

#[tokio::test]
async fn interrupted_download_resumes() {
    let data = body(6 * 1024 * 1024, 5);
    let s = Server::new(data.clone());
    s.throttle.store(true, Ordering::SeqCst);
    let (srv, url) = s.start().await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.bin");
    let dl = Downloader::new(fast_opts()).unwrap();

    // Simulate Ctrl+C: drop the download future part way through.
    let first = tokio::time::timeout(
        Duration::from_millis(800),
        dl.download(&url, Target::File(out.clone()), Progress::new()),
    )
    .await;
    assert!(first.is_err(), "the first run should have been interrupted");
    let paths = Paths::for_output(out.clone());
    assert!(paths.state.exists() && paths.part.exists());
    let sent_before = srv.bytes_sent.load(Ordering::SeqCst);
    assert!(sent_before > 0);

    srv.throttle.store(false, Ordering::SeqCst);
    let progress = Progress::new();
    dl.download(&url, Target::File(out.clone()), progress.clone())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), data);
    assert!(
        progress.resumed_from() > 0,
        "second run should start from saved progress"
    );
    assert!(srv.ranged_requests_from_middle.load(Ordering::SeqCst) > 0);
    assert!(!paths.state.exists());
}

#[tokio::test]
async fn changed_remote_file_restarts_from_scratch() {
    let old = body(2 * 1024 * 1024, 6);
    let s = Server::new(old);
    s.throttle.store(true, Ordering::SeqCst);
    let (srv, url) = s.start().await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.bin");
    let dl = Downloader::new(fast_opts()).unwrap();
    let _ = tokio::time::timeout(
        Duration::from_millis(400),
        dl.download(&url, Target::File(out.clone()), Progress::new()),
    )
    .await;
    assert!(Paths::for_output(out.clone()).state.exists());

    let new = body(2 * 1024 * 1024, 7);
    *srv.body.lock().unwrap() = Arc::new(new.clone());
    *srv.etag.lock().unwrap() = Some("\"v2\"".into());
    srv.throttle.store(false, Ordering::SeqCst);

    let progress = Progress::new();
    dl.download(&url, Target::File(out.clone()), progress.clone())
        .await
        .unwrap();
    assert_eq!(progress.resumed_from(), 0);
    assert_eq!(std::fs::read(&out).unwrap(), new);
}

#[tokio::test]
async fn checksum_is_verified() {
    let data = body(200_000, 8);
    let (_srv, url) = Server::new(data.clone()).start().await;
    let dir = tempfile::tempdir().unwrap();

    let good = dir.path().join("good.bin");
    std::fs::write(dir.path().join("ref.bin"), &data).unwrap();
    let sum = sha256_file(&dir.path().join("ref.bin")).await.unwrap();
    let opts = DownloadOptions {
        expected_sha256: Some(sum.to_uppercase()),
        ..fast_opts()
    };
    Downloader::new(opts)
        .unwrap()
        .download(&url, Target::File(good.clone()), Progress::new())
        .await
        .unwrap();
    assert!(good.exists());

    let bad = dir.path().join("bad.bin");
    let opts = DownloadOptions {
        expected_sha256: Some("00".repeat(32)),
        ..fast_opts()
    };
    let err = Downloader::new(opts)
        .unwrap()
        .download(&url, Target::File(bad.clone()), Progress::new())
        .await
        .unwrap_err();
    assert!(err.downcast_ref::<ChecksumMismatch>().is_some(), "{err:#}");
    assert!(!bad.exists());
}

#[tokio::test]
async fn existing_file_is_not_overwritten_by_default() {
    let (_srv, url) = Server::new(body(1000, 9)).start().await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.bin");
    std::fs::write(&out, b"keep me").unwrap();
    let err = Downloader::new(fast_opts())
        .unwrap()
        .download(&url, Target::File(out.clone()), Progress::new())
        .await;
    assert!(err.is_err());
    assert_eq!(std::fs::read(&out).unwrap(), b"keep me");

    let opts = DownloadOptions {
        overwrite: true,
        ..fast_opts()
    };
    Downloader::new(opts)
        .unwrap()
        .download(&url, Target::File(out.clone()), Progress::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&out).unwrap().len(), 1000);
}

#[tokio::test]
async fn missing_file_fails_without_retrying_forever() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let err = tokio::time::timeout(
        Duration::from_secs(5),
        Downloader::new(fast_opts()).unwrap().download(
            &format!("http://{addr}/nope.bin"),
            Target::Dir(dir.path().into()),
            Progress::new(),
        ),
    )
    .await
    .expect("should fail fast")
    .unwrap_err();
    assert!(format!("{err:#}").contains("404"), "{err:#}");
}

#[tokio::test]
async fn speed_limit_is_respected() {
    let data = body(400_000, 10);
    let (_srv, url) = Server::new(data.clone()).start().await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.bin");
    // 200 KB/s with a one-second burst: 400 KB should take about one second.
    let opts = DownloadOptions {
        limiters: vec![ld_core::RateLimiter::new(200_000)],
        ..fast_opts()
    };
    let t = std::time::Instant::now();
    Downloader::new(opts)
        .unwrap()
        .download(&url, Target::File(out.clone()), Progress::new())
        .await
        .unwrap();
    let e = t.elapsed();
    assert!(e >= Duration::from_millis(800), "too fast for the limit: {e:?}");
    assert_eq!(std::fs::read(&out).unwrap(), data);
}

#[tokio::test]
async fn named_target_keeps_an_existing_file_and_numbers_the_new_one() {
    let data = body(200_000, 9);
    let (_srv, url) = Server::new(data.clone()).start().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("setup.tar.gz"), b"old").unwrap();
    let target = || Target::Named {
        dir: dir.path().into(),
        name: "setup.tar.gz".into(),
    };
    let dl = Downloader::new(fast_opts()).unwrap();
    let first = dl.download(&url, target(), Progress::new()).await.unwrap();
    assert_eq!(first, dir.path().join("setup (1).tar.gz"));
    let second = dl.download(&url, target(), Progress::new()).await.unwrap();
    assert_eq!(second, dir.path().join("setup (2).tar.gz"));
    assert_eq!(std::fs::read(dir.path().join("setup.tar.gz")).unwrap(), b"old");
    assert_eq!(std::fs::read(&second).unwrap(), data);
}

#[tokio::test]
async fn manual_proxy_is_used() {
    let data = body(10_000, 5);
    let (_srv, url) = Server::new(data).start().await;
    let dir = tempfile::tempdir().unwrap();
    // Nothing listens on port 9: going through this "proxy" must fail.
    let opts = DownloadOptions {
        proxy: ld_core::Proxy::Url("http://127.0.0.1:9".into()),
        max_retries: 0,
        ..fast_opts()
    };
    let err = Downloader::new(opts)
        .unwrap()
        .download(&url, Target::Dir(dir.path().into()), Progress::new())
        .await;
    assert!(err.is_err(), "the request should have gone to the dead proxy");
    let direct = DownloadOptions {
        proxy: ld_core::Proxy::None,
        ..fast_opts()
    };
    Downloader::new(direct)
        .unwrap()
        .download(&url, Target::Dir(dir.path().into()), Progress::new())
        .await
        .unwrap();
}
