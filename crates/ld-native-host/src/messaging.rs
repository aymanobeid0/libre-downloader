//! The browser side: native messaging frames (a 32-bit length in native byte
//! order, then that many bytes of JSON) and the requests the extension sends.

use std::io::{self, Read, Write};

use anyhow::{Context, Result, bail};
use ld_protocol::config::DataDir;
use ld_protocol::{AddDownload, Download, local};
use serde::{Deserialize, Serialize};

/// Chrome caps messages to the host at 4 GB and from it at 1 MB; ours are tiny.
const MAX_MESSAGE: usize = 1 << 20;

/// Read one message; `None` when the browser closed the pipe.
pub fn read_message(r: &mut impl Read) -> Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_MESSAGE {
        bail!("message too large ({len} bytes)");
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).context("reading message body")?;
    Ok(Some(buf))
}

pub fn write_message(w: &mut impl Write, body: &[u8]) -> Result<()> {
    w.write_all(&(body.len() as u32).to_ne_bytes())?;
    w.write_all(body)?;
    w.flush()?;
    Ok(())
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// Is the host installed, and is the service running?
    Ping,
    /// Hand a download over from the browser.
    Add(AddFromBrowser),
    /// Bring up the desktop app.
    OpenApp,
}

#[derive(Deserialize, Debug, Default, PartialEq)]
pub struct AddFromBrowser {
    pub url: String,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub referrer: Option<String>,
    /// `Cookie` header value for the URL, read by the extension.
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Serialize, Debug, Default)]
pub struct Reply {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_running: Option<bool>,
}

impl Reply {
    fn err(e: anyhow::Error) -> Self {
        Self {
            ok: false,
            error: Some(format!("{e:#}")),
            ..Self::default()
        }
    }
}

impl AddFromBrowser {
    /// The daemon request: browser cookies, referer and user agent become
    /// request headers so sign-in-only links work too.
    pub fn to_add(&self) -> Result<AddDownload> {
        let scheme = self.url.split(':').next().unwrap_or_default().to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            bail!("only http and https links can be handed over");
        }
        let mut headers = Vec::new();
        let mut push = |name: &str, value: &Option<String>| {
            if let Some(v) = value.as_deref().map(str::trim)
                && !v.is_empty()
                && !v.contains(['\r', '\n'])
            {
                headers.push((name.to_owned(), v.to_owned()));
            }
        };
        push("Cookie", &self.cookies);
        push("Referer", &self.referrer);
        push("User-Agent", &self.user_agent);
        Ok(AddDownload {
            url: self.url.clone(),
            file_name: self
                .file_name
                .as_deref()
                .map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n).to_owned())
                .filter(|n| !n.is_empty()),
            headers,
            paused: self.paused,
            ..AddDownload::default()
        })
    }
}

/// Answer one raw message.
pub fn handle(body: &[u8], data: &DataDir) -> Reply {
    let req: Request = match serde_json::from_slice(body) {
        Ok(r) => r,
        Err(e) => return Reply::err(anyhow::anyhow!("bad request: {e}")),
    };
    let result = match req {
        Request::Ping => ping(data),
        Request::Add(a) => add(&a, data),
        Request::OpenApp => local::spawn_sibling("LibreDownloader", "LD_APP", &[]).map(|_| Reply {
            ok: true,
            ..Reply::default()
        }),
    };
    result.unwrap_or_else(Reply::err)
}

fn ping(data: &DataDir) -> Result<Reply> {
    let port = data.load_settings()?.port;
    Ok(Reply {
        ok: true,
        version: Some(env!("CARGO_PKG_VERSION")),
        service_running: Some(local::reachable(([127, 0, 0, 1], port).into())),
        ..Reply::default()
    })
}

fn add(a: &AddFromBrowser, data: &DataDir) -> Result<Reply> {
    let req = a.to_add()?;
    let ep = local::ensure_daemon(data)?;
    let res = reqwest::blocking::Client::builder()
        .no_proxy() // the daemon is local
        .build()?
        .post(format!("{}/v1/downloads", ep.base_url()))
        .bearer_auth(&ep.token)
        .json(&req)
        .send()
        .context("talking to the download service")?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<ld_protocol::ApiError>()
            .map(|e| e.error)
            .unwrap_or_else(|_| status.to_string());
        bail!("{msg}");
    }
    let d: Download = res.json()?;
    // Show the download's own window (starts the app if it isn't running).
    let _ = local::spawn_sibling("LibreDownloader", "LD_APP", &["--show-download", &d.id.to_string()]);
    Ok(Reply {
        ok: true,
        id: Some(d.id),
        file_name: d.file_name,
        ..Reply::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_roundtrip_and_eof() {
        let mut buf = Vec::new();
        write_message(&mut buf, br#"{"type":"ping"}"#).unwrap();
        write_message(&mut buf, b"{}").unwrap();
        let mut r = &buf[..];
        assert_eq!(read_message(&mut r).unwrap().unwrap(), br#"{"type":"ping"}"#);
        assert_eq!(read_message(&mut r).unwrap().unwrap(), b"{}");
        assert!(read_message(&mut r).unwrap().is_none());
    }

    #[test]
    fn rejects_oversized_message() {
        let mut buf = ((MAX_MESSAGE + 1) as u32).to_ne_bytes().to_vec();
        buf.extend_from_slice(b"x");
        assert!(read_message(&mut &buf[..]).is_err());
    }

    #[test]
    fn parses_requests() {
        let r: Request = serde_json::from_str(r#"{"type":"add","url":"https://x/a.zip","cookies":"a=1"}"#).unwrap();
        assert_eq!(
            r,
            Request::Add(AddFromBrowser {
                url: "https://x/a.zip".into(),
                cookies: Some("a=1".into()),
                ..Default::default()
            })
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"type":"open_app"}"#).unwrap(),
            Request::OpenApp
        );
    }

    #[test]
    fn browser_context_becomes_headers() {
        let a = AddFromBrowser {
            url: "https://example.com/f.iso".into(),
            file_name: Some(r"C:\Users\me\Downloads\f.iso".into()),
            referrer: Some("https://example.com/page".into()),
            cookies: Some("sid=1; lang=ar".into()),
            user_agent: Some("UA\r\nX-Evil: 1".into()),
            paused: false,
        };
        let req = a.to_add().unwrap();
        assert_eq!(req.file_name.as_deref(), Some("f.iso"));
        assert_eq!(
            req.headers,
            vec![
                ("Cookie".to_owned(), "sid=1; lang=ar".to_owned()),
                ("Referer".to_owned(), "https://example.com/page".to_owned()),
            ],
            "header values with line breaks are dropped"
        );
        let bad = AddFromBrowser {
            url: "blob:https://x/1".into(),
            ..Default::default()
        };
        assert!(bad.to_add().is_err());
    }

    #[test]
    fn ping_reports_version() {
        let dir = tempfile::tempdir().unwrap();
        let data = DataDir::at(dir.path());
        let reply = handle(br#"{"type":"ping"}"#, &data);
        assert!(reply.ok);
        assert!(reply.version.is_some());
        let bad = handle(b"not json", &data);
        assert!(!bad.ok);
    }
}
