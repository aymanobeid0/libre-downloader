//! Ask the server about the file before downloading: size, range support,
//! validators (ETag / Last-Modified) and a suggested file name.

use anyhow::{Result, bail};
use percent_encoding::percent_decode_str;
use reqwest::header::{self, HeaderMap};
use reqwest::{Client, StatusCode, Url};

#[derive(Debug, Clone)]
pub struct RemoteInfo {
    /// URL after redirects.
    pub final_url: Url,
    pub total_size: Option<u64>,
    pub accepts_ranges: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub filename: String,
}

pub async fn probe(client: &Client, url: &str) -> Result<RemoteInfo> {
    let resp = client
        .get(url)
        .header(header::RANGE, "bytes=0-0")
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await?;
    let status = resp.status();
    let final_url = resp.url().clone();
    let headers = resp.headers().clone();
    drop(resp);

    let (total_size, accepts_ranges) = match status {
        StatusCode::PARTIAL_CONTENT => (content_range_total(&headers), true),
        s if s.is_success() => (content_length(&headers), false),
        s => bail!("server answered {s} for {url}"),
    };

    Ok(RemoteInfo {
        filename: filename_from(&headers, &final_url),
        final_url,
        total_size,
        accepts_ranges: accepts_ranges && total_size.is_some(),
        etag: header_str(&headers, header::ETAG),
        last_modified: header_str(&headers, header::LAST_MODIFIED),
    })
}

fn header_str(h: &HeaderMap, name: header::HeaderName) -> Option<String> {
    h.get(name)?.to_str().ok().map(str::to_owned)
}

fn content_length(h: &HeaderMap) -> Option<u64> {
    header_str(h, header::CONTENT_LENGTH)?.parse().ok()
}

/// `Content-Range: bytes 0-0/12345` -> 12345
pub fn content_range_total(h: &HeaderMap) -> Option<u64> {
    let v = header_str(h, header::CONTENT_RANGE)?;
    v.rsplit('/').next()?.trim().parse().ok()
}

/// `Content-Range: bytes 100-199/12345` -> 100
pub fn content_range_start(h: &HeaderMap) -> Option<u64> {
    let v = header_str(h, header::CONTENT_RANGE)?;
    let range = v.trim().strip_prefix("bytes")?.trim();
    range.split('-').next()?.trim().parse().ok()
}

fn filename_from(h: &HeaderMap, url: &Url) -> String {
    let from_cd = header_str(h, header::CONTENT_DISPOSITION).and_then(|cd| parse_content_disposition(&cd));
    let from_url = || {
        url.path_segments()
            .and_then(|mut s| s.next_back().map(str::to_owned))
            .filter(|s| !s.is_empty())
            .map(|s| percent_decode_str(&s).decode_utf8_lossy().into_owned())
    };
    let name = from_cd.or_else(from_url).unwrap_or_else(|| "download.bin".into());
    sanitize_filename(&name)
}

pub fn parse_content_disposition(cd: &str) -> Option<String> {
    let mut plain = None;
    for part in cd.split(';').map(str::trim) {
        let lower = part.to_ascii_lowercase();
        if lower.starts_with("filename*=") {
            // RFC 5987: filename*=UTF-8''na%20me.zip
            let v = &part["filename*=".len()..];
            let encoded = v.splitn(3, '\'').nth(2).unwrap_or(v);
            return Some(
                percent_decode_str(encoded.trim_matches('"'))
                    .decode_utf8_lossy()
                    .into_owned(),
            );
        } else if lower.starts_with("filename=") {
            plain = Some(part["filename=".len()..].trim_matches('"').to_owned());
        }
    }
    plain
}

/// Remove characters that are illegal in Windows file names (the strictest
/// of the three target platforms) and any path components.
pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').to_owned();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2"];
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "download.bin".into()
    } else if reserved.contains(&stem.as_str()) {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_disposition() {
        assert_eq!(
            parse_content_disposition("attachment; filename=\"a b.zip\"").unwrap(),
            "a b.zip"
        );
        assert_eq!(
            parse_content_disposition("attachment; filename=x.zip; filename*=UTF-8''%D9%85%D9%84%D9%81.zip").unwrap(),
            "ملف.zip"
        );
    }

    #[test]
    fn sanitize() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("a:b?.txt"), "a_b_.txt");
        assert_eq!(sanitize_filename("con.txt"), "_con.txt");
        assert_eq!(sanitize_filename(""), "download.bin");
    }
}
