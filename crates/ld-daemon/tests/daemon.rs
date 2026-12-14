//! Drive a real daemon over its HTTP API against a local file server.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use ld_daemon::Daemon;
use ld_protocol::config::DataDir;
use ld_protocol::{AddDownload, Download, DownloadStatus, Event, Settings, UpdateDownload};
use reqwest::StatusCode;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// ---- a small file server -------------------------------------------------

struct Files {
    body: Vec<u8>,
    slow: AtomicBool,
    etag: &'static str,
    /// Answer 403, like an expired link.
    gone: AtomicBool,
    /// Body bytes sent so far.
    served: AtomicUsize,
}

async fn file_server(body: Vec<u8>, slow: bool) -> (Arc<Files>, String) {
    file_server_with(body, slow, "t1").await
}

async fn file_server_with(body: Vec<u8>, slow: bool, etag: &'static str) -> (Arc<Files>, String) {
    let files = Arc::new(Files {
        body,
        slow: AtomicBool::new(slow),
        etag,
        gone: AtomicBool::new(false),
        served: AtomicUsize::new(0),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let f = files.clone();
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let f = f.clone();
            tokio::spawn(async move {
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => req.extend_from_slice(&buf[..n]),
                    }
                }
                let req = String::from_utf8_lossy(&req).to_lowercase();
                if f.gone.load(Ordering::SeqCst) {
                    let _ = sock
                        .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                let len = f.body.len();
                let range = req.lines().find_map(|l| l.strip_prefix("range: bytes=")).and_then(|r| {
                    let (a, b) = r.trim().split_once('-')?;
                    let a: usize = a.parse().ok()?;
                    let b: usize = if b.is_empty() { len - 1 } else { b.parse().ok()? };
                    Some((a, b.min(len - 1)))
                });
                let (start, end, head) = match range {
                    Some((a, b)) => (
                        a,
                        b + 1,
                        format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{b}/{len}\r\n"),
                    ),
                    None => (0, len, "HTTP/1.1 200 OK\r\n".to_string()),
                };
                let head = format!(
                    "{head}Accept-Ranges: bytes\r\nETag: \"{}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    f.etag,
                    end - start
                );
                if sock.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                for chunk in f.body[start..end].chunks(16 * 1024) {
                    if sock.write_all(chunk).await.is_err() {
                        return;
                    }
                    f.served.fetch_add(chunk.len(), Ordering::SeqCst);
                    if f.slow.load(Ordering::SeqCst) {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            });
        }
    });
    (files, base)
}

fn body(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

// ---- a client ------------------------------------------------------------

struct Client {
    http: reqwest::Client,
    base: String,
    token: String,
}

impl Client {
    fn new(d: &Daemon, data: &DataDir) -> Self {
        Self {
            http: reqwest::Client::new(),
            base: format!("http://{}/v1", d.addr),
            token: data.read_token().unwrap(),
        }
    }
    fn req(&self, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(m, format!("{}{path}", self.base))
            .bearer_auth(&self.token)
    }
    async fn add(&self, a: AddDownload) -> Download {
        let r = self
            .req(reqwest::Method::POST, "/downloads")
            .json(&a)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::CREATED);
        r.json().await.unwrap()
    }
    async fn get(&self, id: i64) -> Download {
        self.req(reqwest::Method::GET, &format!("/downloads/{id}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }
    async fn post(&self, path: &str) -> Download {
        let r = self.req(reqwest::Method::POST, path).send().await.unwrap();
        assert!(r.status().is_success(), "{path}: {}", r.status());
        r.json().await.unwrap()
    }
    async fn wait(&self, id: i64, what: &str, f: impl Fn(&Download) -> bool) -> Download {
        let t = Instant::now();
        loop {
            let d = self.get(id).await;
            if f(&d) {
                return d;
            }
            assert!(
                t.elapsed() < Duration::from_secs(30),
                "timed out waiting for {what}: {d:?}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

async fn start(data: &DataDir) -> Daemon {
    Daemon::start(data.clone(), Some(0)).await.unwrap()
}

fn add_req(base: &str, dir: &std::path::Path) -> AddDownload {
    AddDownload {
        url: format!("{base}/file.bin"),
        save_dir: Some(dir.to_string_lossy().into()),
        ..Default::default()
    }
}

// ---- tests ---------------------------------------------------------------

#[tokio::test]
async fn rejects_missing_token_and_web_origins() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let url = format!("{}/downloads", c.base);
    assert_eq!(
        c.http.get(&url).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        c.http.get(&url).bearer_auth("wrong").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let from_site = c
        .http
        .get(&url)
        .bearer_auth(&c.token)
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(from_site.status(), StatusCode::FORBIDDEN);
    let from_app = c
        .http
        .get(&url)
        .bearer_auth(&c.token)
        .header("Origin", "tauri://localhost")
        .send()
        .await
        .unwrap();
    assert_eq!(from_app.status(), StatusCode::OK);
    assert_eq!(
        c.req(reqwest::Method::GET, "/downloads/999")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    let bad = c.req(reqwest::Method::POST, "/downloads").json(&AddDownload {
        url: "ftp://x".into(),
        ..Default::default()
    });
    assert_eq!(bad.send().await.unwrap().status(), StatusCode::BAD_REQUEST);
    d.shutdown().await;
}

#[tokio::test]
async fn downloads_a_file_and_streams_events() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let (files, base) = file_server(body(2_000_000, 1), false).await;

    let ws_url = format!("ws://{}/v1/events?token={}", d.addr, c.token);
    let (mut ws, _) = tokio_tungstenite::connect_async(ws_url).await.unwrap();

    let added = c.add(add_req(&base, tmp.path())).await;
    let done = c
        .wait(added.id, "completion", |d| d.status == DownloadStatus::Completed)
        .await;
    assert_eq!(done.file_name.as_deref(), Some("file.bin"));
    assert_eq!(done.downloaded, 2_000_000);
    assert_eq!(std::fs::read(tmp.path().join("file.bin")).unwrap(), files.body);

    let mut kinds = Vec::new();
    while let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_millis(300), ws.next()).await {
        if let Ok(ev) = serde_json::from_str::<Event>(msg.to_text().unwrap()) {
            kinds.push(match ev {
                Event::Added { .. } => "added",
                Event::Updated { download } if download.status == DownloadStatus::Completed => "completed",
                _ => "other",
            });
        }
    }
    assert_eq!(kinds.first(), Some(&"added"));
    assert!(kinds.contains(&"completed"), "{kinds:?}");
    d.shutdown().await;
}

#[tokio::test]
async fn pause_and_resume() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let (files, base) = file_server(body(4_000_000, 2), true).await;

    let a = c.add(add_req(&base, tmp.path())).await;
    c.wait(a.id, "progress", |d| d.downloaded > 0 && d.file_name.is_some())
        .await;
    let paused = c.post(&format!("/downloads/{}/pause", a.id)).await;
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(paused.downloaded > 0);
    assert!(
        tmp.path().join("file.bin.state.json").exists(),
        "progress saved on pause"
    );

    files.slow.store(false, Ordering::SeqCst);
    c.post(&format!("/downloads/{}/resume", a.id)).await;
    c.wait(a.id, "completion", |d| d.status == DownloadStatus::Completed)
        .await;
    assert_eq!(std::fs::read(tmp.path().join("file.bin")).unwrap(), files.body);
    d.shutdown().await;
}

#[tokio::test]
async fn an_expired_link_is_replaced_and_the_download_carries_on() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let content = body(4_000_000, 9);
    let (old, old_base) = file_server(content.clone(), true).await;

    let a = c.add(add_req(&old_base, tmp.path())).await;
    c.wait(a.id, "progress", |d| d.downloaded > 0 && d.file_name.is_some())
        .await;
    c.post(&format!("/downloads/{}/pause", a.id)).await;
    old.gone.store(true, Ordering::SeqCst);
    c.post(&format!("/downloads/{}/resume", a.id)).await;
    let failed = c
        .wait(a.id, "the expired link to fail", |d| d.status == DownloadStatus::Failed)
        .await;
    assert!(failed.downloaded > 0);

    let patch = |url: String| {
        c.req(reqwest::Method::PATCH, &format!("/downloads/{}", a.id))
            .json(&UpdateDownload {
                url: Some(url),
                ..Default::default()
            })
            .send()
    };

    // A link to some other file is refused and changes nothing.
    let (_other, other_base) = file_server_with(body(1_000, 1), false, "x").await;
    let r = patch(format!("{other_base}/file.bin")).await.unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);
    let still = c.get(a.id).await;
    assert_eq!(
        (still.status, still.url.clone()),
        (DownloadStatus::Failed, failed.url.clone())
    );

    // The same file on a fresh link (new ETag, as signed links often have)
    // carries on from where it stopped.
    let (fresh, fresh_base) = file_server_with(content.clone(), false, "t2").await;
    let r = patch(format!("{fresh_base}/file.bin")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let done = c
        .wait(a.id, "completion", |d| d.status == DownloadStatus::Completed)
        .await;
    assert!(done.url.starts_with(&fresh_base));
    assert_eq!(std::fs::read(tmp.path().join("file.bin")).unwrap(), content);
    let sent = fresh.served.load(Ordering::SeqCst);
    assert!(
        sent < content.len() - failed.downloaded as usize / 2,
        "should resume, not start over: sent {sent} of {}",
        content.len()
    );
    d.shutdown().await;
}

#[tokio::test]
async fn queue_respects_max_parallel_and_priority() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    data.save_settings(&Settings {
        max_parallel: 1,
        ..Settings::default()
    })
    .unwrap();
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let (files, base) = file_server(body(4_000_000, 3), true).await;

    let mk = |name: &str, priority: i64| AddDownload {
        file_name: Some(name.into()),
        priority: Some(priority),
        ..add_req(&base, tmp.path())
    };
    let first = c.add(mk("a.bin", 0)).await;
    c.wait(first.id, "start", |d| d.status == DownloadStatus::Running).await;
    let low = c.add(mk("b.bin", 0)).await;
    let high = c.add(mk("c.bin", 10)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(c.get(low.id).await.status, DownloadStatus::Queued, "only one at a time");
    assert_eq!(c.get(high.id).await.status, DownloadStatus::Queued);

    // Freeing the slot starts the higher priority one, although it was added later.
    c.post(&format!("/downloads/{}/pause", first.id)).await;
    c.wait(high.id, "high priority start", |d| d.status == DownloadStatus::Running)
        .await;
    assert_eq!(c.get(low.id).await.status, DownloadStatus::Queued);

    files.slow.store(false, Ordering::SeqCst);
    c.wait(low.id, "low", |d| d.status == DownloadStatus::Completed).await;
    assert_eq!(c.get(high.id).await.status, DownloadStatus::Completed);
    assert_eq!(c.get(first.id).await.status, DownloadStatus::Paused);
    d.shutdown().await;
}

#[tokio::test]
async fn interrupted_downloads_resume_after_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    let (files, base) = file_server(body(4_000_000, 4), true).await;

    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let a = c.add(add_req(&base, tmp.path())).await;
    c.wait(a.id, "progress", |d| d.downloaded > 100_000 && d.file_name.is_some())
        .await;
    d.shutdown().await; // like closing the app or rebooting

    files.slow.store(false, Ordering::SeqCst);
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let done = c
        .wait(a.id, "completion after restart", |d| {
            d.status == DownloadStatus::Completed
        })
        .await;
    assert_eq!(done.file_name.as_deref(), Some("file.bin"));
    assert_eq!(std::fs::read(tmp.path().join("file.bin")).unwrap(), files.body);
    d.shutdown().await;
}

#[tokio::test]
async fn remove_with_file_and_update_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let (_files, base) = file_server(body(3_000_000, 5), true).await;

    let a = c.add(add_req(&base, tmp.path())).await;
    c.wait(a.id, "progress", |d| d.downloaded > 0 && d.file_name.is_some())
        .await;
    let upd = c
        .req(reqwest::Method::PATCH, &format!("/downloads/{}", a.id))
        .json(&UpdateDownload {
            priority: Some(7),
            speed_limit: Some(50_000),
            ..Default::default()
        })
        .send()
        .await
        .unwrap();
    let upd: Download = upd.json().await.unwrap();
    assert_eq!((upd.priority, upd.speed_limit), (7, Some(50_000)));

    let r = c
        .req(
            reqwest::Method::DELETE,
            &format!("/downloads/{}?delete_file=true", a.id),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        c.req(reqwest::Method::GET, &format!("/downloads/{}", a.id))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert!(!tmp.path().join("file.bin.part").exists());
    assert!(!tmp.path().join("file.bin.state.json").exists());
    d.shutdown().await;
}

#[tokio::test]
async fn settings_roundtrip_through_api() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let mut s: Settings = c
        .req(reqwest::Method::GET, "/settings")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    s.max_parallel = 5;
    s.speed_limit = 1_000_000;
    let r = c.req(reqwest::Method::PUT, "/settings").json(&s).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(data.load_settings().unwrap(), s, "saved to config.toml");
    s.max_parallel = 0;
    let r = c.req(reqwest::Method::PUT, "/settings").json(&s).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    d.shutdown().await;
}

#[tokio::test]
async fn cors_preflight_for_the_app_and_segments_endpoint() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    let d = start(&data).await;
    let c = Client::new(&d, &data);

    let pre = c
        .http
        .request(reqwest::Method::OPTIONS, format!("{}/downloads", c.base))
        .header("Origin", "http://tauri.localhost")
        .header("Access-Control-Request-Method", "POST")
        .header("Access-Control-Request-Headers", "authorization,content-type")
        .send()
        .await
        .unwrap();
    assert!(pre.status().is_success(), "{}", pre.status());
    assert_eq!(pre.headers()["access-control-allow-origin"], "http://tauri.localhost");

    let (files, base) = file_server(body(3_000_000, 6), true).await;
    let a = c.add(add_req(&base, tmp.path())).await;
    c.wait(a.id, "progress", |d| d.downloaded > 0 && d.file_name.is_some())
        .await;
    c.post(&format!("/downloads/{}/pause", a.id)).await;
    let segs: Vec<ld_protocol::SegmentView> = c
        .req(reqwest::Method::GET, &format!("/downloads/{}/segments", a.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(segs.len() >= 2, "{segs:?}");
    assert_eq!(segs.first().unwrap().start, 0);
    assert_eq!(segs.last().unwrap().end, 3_000_000);
    assert!(segs.iter().all(|s| !s.active));
    assert!(segs.iter().map(|s| s.downloaded).sum::<u64>() > 0);

    files.slow.store(false, Ordering::SeqCst);
    c.post(&format!("/downloads/{}/resume", a.id)).await;
    c.wait(a.id, "completion", |d| d.status == DownloadStatus::Completed)
        .await;
    let segs: Vec<ld_protocol::SegmentView> = c
        .req(reqwest::Method::GET, &format!("/downloads/{}/segments", a.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        segs,
        vec![ld_protocol::SegmentView {
            start: 0,
            end: 3_000_000,
            downloaded: 3_000_000,
            active: false
        }]
    );
    d.shutdown().await;
}

#[tokio::test]
async fn shutdown_request_needs_token_and_signals_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    let d = start(&data).await;
    let c = Client::new(&d, &data);
    let url = format!("{}/shutdown", c.base);
    assert_eq!(
        c.http.post(&url).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let r = c.req(reqwest::Method::POST, "/shutdown").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::ACCEPTED);
    tokio::time::timeout(Duration::from_secs(2), d.stop_requested())
        .await
        .expect("stop was not signalled");
    d.shutdown().await;
}

#[tokio::test]
async fn schedule_window_starts_and_stops_the_queue() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    data.save_settings(&Settings {
        schedule: ld_protocol::Schedule {
            enabled: true,
            start: "02:00".into(),
            stop: "08:00".into(),
            ..Default::default()
        },
        ..Settings::default()
    })
    .unwrap();
    let d = start(&data).await;
    d.manager.set_test_clock(Some((0, 60))); // Monday 01:00, before the window
    let c = Client::new(&d, &data);
    let (files, base) = file_server(body(4_000_000, 7), true).await;

    let a = c.add(add_req(&base, tmp.path())).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(c.get(a.id).await.status, DownloadStatus::Queued, "waits for the window");

    d.manager.set_test_clock(Some((0, 2 * 60 + 30))); // 02:30
    d.manager.poke();
    c.wait(a.id, "start in the window", |d| {
        d.status == DownloadStatus::Running && d.downloaded > 0
    })
    .await;

    d.manager.set_test_clock(Some((0, 8 * 60 + 1))); // 08:01, window closed
    d.manager.poke();
    let back = c
        .wait(a.id, "back in the queue", |d| d.status == DownloadStatus::Queued)
        .await;
    assert!(back.downloaded > 0, "keeps its progress");

    files.slow.store(false, Ordering::SeqCst);
    d.manager.set_test_clock(Some((1, 2 * 60 + 5))); // Tuesday 02:05
    d.manager.poke();
    c.wait(a.id, "finish next window", |d| d.status == DownloadStatus::Completed)
        .await;
    assert_eq!(std::fs::read(tmp.path().join("file.bin")).unwrap(), files.body);
    d.shutdown().await;
}
