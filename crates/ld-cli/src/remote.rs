//! Talking to a running `ld-daemon` over its local API.

use anyhow::{Context, Result, bail};
use indicatif::HumanBytes;
use ld_protocol::config::DataDir;
use ld_protocol::{AddDownload, ApiError, Download, Settings};
use reqwest::{Method, RequestBuilder, Response};

pub struct Remote {
    http: reqwest::Client,
    base: String,
    token: String,
}

impl Remote {
    /// Find the daemon through its data directory (port and token).
    pub fn connect() -> Result<Self> {
        let data = DataDir::default_location()?;
        let settings = data.load_settings()?;
        let token = data
            .read_token()
            .context("the daemon has never run on this machine; start ld-daemon first")?;
        Ok(Self {
            // The daemon is local: never through a proxy.
            http: reqwest::Client::builder().no_proxy().build().expect("http client"),
            base: format!("http://127.0.0.1:{}/v1", settings.port),
            token,
        })
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(&self.token)
    }

    async fn send(rb: RequestBuilder) -> Result<Response> {
        let resp = rb
            .send()
            .await
            .context("cannot reach the daemon; is ld-daemon running?")?;
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status();
        match resp.json::<ApiError>().await {
            Ok(e) => bail!("{}", e.error),
            Err(_) => bail!("daemon answered {status}"),
        }
    }

    pub async fn add(&self, req: &AddDownload) -> Result<Download> {
        Ok(Self::send(self.req(Method::POST, "/downloads").json(req))
            .await?
            .json()
            .await?)
    }
    pub async fn list(&self) -> Result<Vec<Download>> {
        Ok(Self::send(self.req(Method::GET, "/downloads")).await?.json().await?)
    }
    pub async fn action(&self, id: i64, what: &str) -> Result<Download> {
        Ok(Self::send(self.req(Method::POST, &format!("/downloads/{id}/{what}")))
            .await?
            .json()
            .await?)
    }
    pub async fn remove(&self, id: i64, delete_file: bool) -> Result<()> {
        Self::send(self.req(Method::DELETE, &format!("/downloads/{id}?delete_file={delete_file}"))).await?;
        Ok(())
    }
    pub async fn settings(&self) -> Result<Settings> {
        Ok(Self::send(self.req(Method::GET, "/settings")).await?.json().await?)
    }
}

pub fn print_list(list: &[Download]) {
    if list.is_empty() {
        println!("No downloads.");
        return;
    }
    println!("{:>4}  {:<9}  {:>6}  {:>10}  NAME", "ID", "STATUS", "DONE", "SIZE");
    for d in list {
        let pct = d
            .total_size
            .filter(|&t| t > 0)
            .map_or("-".into(), |t| format!("{}%", d.downloaded * 100 / t));
        let size = d.total_size.map_or("?".into(), |t| HumanBytes(t).to_string());
        let name = d.file_name.as_deref().unwrap_or(&d.url);
        println!(
            "{:>4}  {:<9}  {:>6}  {:>10}  {}",
            d.id,
            d.status.as_str(),
            pct,
            size,
            name
        );
        if let Some(e) = &d.error {
            println!("      error: {e}");
        }
    }
}
