use std::{sync::Arc, time::Duration};

use encoding_rs::{Encoding, UTF_8};
use reqwest::{header, redirect, Client, ClientBuilder, Response, Url};

use crate::{FetchOutcome, PageError, PlainLinkReason, MAX_HTML_BYTES};

pub struct PageClient {
    http: Option<Client>,
    access: crate::NetworkAccess,
    work: crate::work::WorkGroup,
}

pub fn validate_url(value: &str) -> Result<Url, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 8192 || value.chars().any(char::is_control) {
        return Err("Page URL is empty, too long or contains control characters".into());
    }
    let url = Url::parse(value).map_err(|_| "Invalid page URL".to_string())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Page URL must use HTTP or HTTPS without credentials".to_string());
    }
    Ok(url)
}

pub fn client(builder: ClientBuilder) -> Result<PageClient, String> {
    client_with_access(builder, crate::NetworkAccess::public_only())
}

pub async fn saved_client(
    builder: ClientBuilder,
    saved_url: &str,
) -> Result<PageClient, PageError> {
    let access = crate::NetworkAccess::from_saved_url(saved_url).await?;
    client_with_access(builder, access).map_err(Into::into)
}

fn client_with_access(
    builder: ClientBuilder,
    access: crate::NetworkAccess,
) -> Result<PageClient, String> {
    scoped_client(
        bounded_client(builder).timeout(Duration::from_secs(25)),
        access,
    )
}

/// Same network boundary as page details. A large file may take minutes, so the total time and
/// throughput are bounded by `download` instead of a client deadline. The caller owns cancellation.
pub fn media_client(
    builder: ClientBuilder,
    access: crate::NetworkAccess,
) -> Result<PageClient, String> {
    scoped_client(
        bounded_client(builder).read_timeout(Duration::from_secs(30)),
        access,
    )
}

fn scoped_client(
    builder: ClientBuilder,
    access: crate::NetworkAccess,
) -> Result<PageClient, String> {
    let work = crate::work::WorkGroup::default();
    let http = builder
        .dns_resolver(Arc::new(crate::access::ScopedResolver {
            access: access.clone(),
            work: work.clone(),
        }))
        .redirect(redirect_policy(access.clone(), work.clone()))
        .build()
        .map_err(|_| "Could not create page HTTP client".to_string())?;
    Ok(PageClient {
        http: Some(http),
        access,
        work,
    })
}

fn bounded_client(builder: ClientBuilder) -> ClientBuilder {
    builder
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(10))
        .referer(false)
        .no_proxy()
        .pool_max_idle_per_host(0)
        .user_agent("Nostuva/1.0 (saved-page details)")
}

fn redirect_policy(access: crate::NetworkAccess, work: crate::work::WorkGroup) -> redirect::Policy {
    redirect::Policy::custom(move |attempt| {
        if work.check().is_err() {
            attempt.error("Page session closed")
        } else if let Some(refusal) = redirect_refusal(&access, attempt.previous(), attempt.url()) {
            attempt.error(refusal)
        } else {
            attempt.follow()
        }
    })
}

fn redirect_refusal(
    access: &crate::NetworkAccess,
    previous: &[Url],
    next: &Url,
) -> Option<&'static str> {
    if previous.len() >= 5 {
        Some("Page redirect limit reached")
    } else if validate_url(next.as_str()).is_err() {
        Some("Page redirect must use HTTP or HTTPS without credentials")
    } else if !access.permits_url(next.as_str()) {
        Some("Page redirect is outside the saved network scope")
    } else if previous.last().is_some_and(|url| url.scheme() == "https") && next.scheme() == "http"
    {
        Some("Page redirect would downgrade HTTPS")
    } else {
        None
    }
}

impl PageClient {
    pub fn access(&self) -> &crate::NetworkAccess {
        &self.access
    }

    pub fn close(&self) {
        self.work.close();
    }

    pub async fn finish(mut self) -> Result<(), PageError> {
        self.close();
        drop(self.http.take());
        self.work
            .finish()
            .await
            .map_err(|_| PageError::CleanupUnconfirmed)
    }

    fn http(&self) -> Result<&Client, String> {
        self.http
            .as_ref()
            .ok_or_else(|| "Page session closed".into())
    }

    async fn admit(&self, url: &Url) -> Result<(), crate::address::AddressError> {
        self.work
            .check()
            .map_err(crate::address::AddressError::Lookup)?;
        self.access.resolve(url.as_str()).await?;
        self.work
            .check()
            .map_err(crate::address::AddressError::Lookup)
    }
}

impl Drop for PageClient {
    fn drop(&mut self) {
        self.close();
    }
}

pub async fn fetch(client: &PageClient, value: &str) -> Result<FetchOutcome, PageError> {
    let url = validate_url(value)?;
    let _active = client.work.enter()?;
    match client.admit(&url).await {
        Ok(()) => {}
        Err(crate::address::AddressError::Private) => {
            return Ok(FetchOutcome::PlainLink(PlainLinkReason::PrivateAddress))
        }
        Err(error) => return Err(error.into()),
    }
    let response = client
        .http()?
        .get(url)
        .header(header::ACCEPT, "text/html, application/xhtml+xml")
        .send()
        .await
        .map_err(|error| crate::error::request_error(error, "Could not fetch page details"))?;
    if !response.status().is_success() {
        return Err(format!("Page returned HTTP {}", response.status().as_u16()).into());
    }
    let content_type = content_type(&response);
    let declared = mime(&content_type);
    if !matches!(declared, "text/html" | "application/xhtml+xml") {
        return Ok(FetchOutcome::PlainLink(if is_media_candidate(declared) {
            PlainLinkReason::Media
        } else {
            PlainLinkReason::NonHtml
        }));
    }
    let final_url = response.url().clone();
    let bytes = bounded_body(response, MAX_HTML_BYTES).await?;
    let parser = client.work.enter()?;
    let details = tokio::task::spawn_blocking(move || {
        let _parser = parser;
        let html = decode_html(&bytes, &content_type);
        crate::extract::extract_decoded(&final_url, &html)
    })
    .await
    .map_err(|_| "Page parser failed".to_string())??;
    client.work.check()?;
    Ok(FetchOutcome::Html(details))
}

#[derive(Debug)]
pub struct Resource {
    pub bytes: Vec<u8>,
    pub mime_type: String,
}

/// `page_url` is the resolved page; an HTTPS saved URL cannot resolve to HTTP (redirects never downgrade).
pub async fn fetch_resource(
    client: &PageClient,
    page_url: &str,
    value: &str,
    limit: usize,
) -> Result<Resource, PageError> {
    let _active = client.work.enter()?;
    let url = validate_url(value)?;
    if url.scheme() == "http" && validate_url(page_url)?.scheme() == "https" {
        return Err("Page image would downgrade HTTPS".into());
    }
    client.admit(&url).await?;
    let response = client
        .http()?
        .get(url)
        .header(header::ACCEPT, "image/*")
        .send()
        .await
        .map_err(|error| crate::error::request_error(error, "Could not fetch page image"))?;
    if !response.status().is_success() {
        return Err(format!("Page image returned HTTP {}", response.status().as_u16()).into());
    }
    let mime_type = mime(&content_type(&response)).to_string();
    if !matches!(
        mime_type.as_str(),
        "image/jpeg"
            | "image/png"
            | "image/webp"
            | "image/gif"
            | "image/avif"
            | "image/x-icon"
            | "image/vnd.microsoft.icon"
    ) {
        return Err("Unsupported page image type".into());
    }
    Ok(Resource {
        bytes: bounded_body(response, limit).await?,
        mime_type,
    })
}

// The declared type only decides whether to try; the caller sniffs the bytes before keeping them.
fn is_media_candidate(declared: &str) -> bool {
    let media = ["image/", "audio/", "video/"]
        .iter()
        .any(|prefix| declared.starts_with(prefix));
    (media && declared != "image/svg+xml")
        || matches!(
            declared,
            "application/pdf"
                | "application/x-pdf"
                | "application/octet-stream"
                | "binary/octet-stream"
        )
}

#[derive(Debug)]
pub struct Downloaded {
    pub final_url: String,
    pub content_type: String,
    pub byte_size: u64,
}

#[derive(Debug)]
pub enum DownloadOutcome {
    Saved(Downloaded),
    TooLarge,
    PrivateAddress,
}

/// How long a download may take. A stalled or endless stream fails like a network error, so the
/// caller's retry backoff lets other saved links run first.
#[derive(Debug, Clone, Copy)]
pub struct DownloadPace {
    pub deadline: Duration,
    pub grace: Duration,
    pub min_bytes_per_second: u64,
}

impl Default for DownloadPace {
    fn default() -> Self {
        Self {
            deadline: Duration::from_secs(10 * 60),
            grace: Duration::from_secs(20),
            min_bytes_per_second: 16 * 1024,
        }
    }
}

impl DownloadPace {
    fn too_slow(&self, elapsed: Duration, bytes: u64) -> bool {
        elapsed > self.grace
            && (bytes as f64) < self.min_bytes_per_second as f64 * elapsed.as_secs_f64()
    }
}

/// Streams the saved URL into `file`, refusing anything over `limit` bytes before or while reading.
pub async fn download(
    client: &PageClient,
    value: &str,
    limit: u64,
    pace: DownloadPace,
    file: &mut (impl tokio::io::AsyncWrite + Unpin),
) -> Result<DownloadOutcome, PageError> {
    use tokio::io::AsyncWriteExt;
    let started = tokio::time::Instant::now();
    let deadline = started + pace.deadline;
    let url = validate_url(value)?;
    let _active = client.work.enter()?;
    match timeout_at(deadline, client.admit(&url)).await? {
        Ok(()) => {}
        Err(crate::address::AddressError::Private) => return Ok(DownloadOutcome::PrivateAddress),
        Err(error) => return Err(error.into()),
    }
    let request = client.http()?.get(url).header(
        header::ACCEPT,
        "image/*, application/pdf, audio/*, video/*;q=0.9, */*;q=0.1",
    );
    let mut response = timeout_at(deadline, request.send())
        .await?
        .map_err(|error| {
            crate::error::request_error(error, "Could not download the linked file")
        })?;
    if !response.status().is_success() {
        return Err(format!("Linked file returned HTTP {}", response.status().as_u16()).into());
    }
    if response.content_length().is_some_and(|size| size > limit) {
        return Ok(DownloadOutcome::TooLarge);
    }
    let content_type = mime(&content_type(&response)).to_string();
    let final_url = response.url().to_string();
    let mut byte_size = 0u64;
    loop {
        // The read timeout still bounds each wait, so a silent stream is caught within 30 s.
        let chunk = timeout_at(deadline, response.chunk())
            .await?
            .map_err(|_| "Could not read the linked file".to_string())?;
        let Some(chunk) = chunk else {
            break;
        };
        byte_size += chunk.len() as u64;
        if pace.too_slow(started.elapsed(), byte_size) {
            return Err("The linked file downloaded too slowly".to_string().into());
        }
        if byte_size > limit {
            return Ok(DownloadOutcome::TooLarge);
        }
        file.write_all(&chunk)
            .await
            .map_err(|_| "Could not save the linked file".to_string())?;
        client.work.check()?;
    }
    file.flush()
        .await
        .map_err(|_| "Could not save the linked file".to_string())?;
    Ok(DownloadOutcome::Saved(Downloaded {
        final_url,
        content_type,
        byte_size,
    }))
}

/// Bounds every wait of a download, so slow DNS, connects or trickled headers fail like a slow body.
async fn timeout_at<T>(
    deadline: tokio::time::Instant,
    work: impl std::future::Future<Output = T>,
) -> Result<T, PageError> {
    tokio::time::timeout_at(deadline, work)
        .await
        .map_err(|_| "The linked file took too long to download".into())
}

fn content_type(response: &Response) -> String {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn mime(content_type: &str) -> &str {
    content_type.split(';').next().unwrap_or("").trim()
}

async fn bounded_body(mut response: Response, limit: usize) -> Result<Vec<u8>, PageError> {
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err("Page resource exceeds size limit".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Could not read page resource".to_string())?
    {
        if chunk.len() > limit.saturating_sub(bytes.len()) {
            return Err("Page resource exceeds size limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn decode_html(bytes: &[u8], content_type: &str) -> String {
    if let Some((encoding, skip)) = Encoding::for_bom(bytes) {
        return encoding
            .decode_without_bom_handling(&bytes[skip..])
            .0
            .into_owned();
    }
    let declared = declared_charset(content_type);
    let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let document = scraper::Html::parse_document(&prefix);
    let selector = scraper::Selector::parse("meta[charset], meta[http-equiv]").unwrap();
    let embedded = document.select(&selector).find_map(|element| {
        element
            .value()
            .attr("charset")
            .and_then(|label| Encoding::for_label(label.as_bytes()))
            .or_else(|| {
                if !element
                    .value()
                    .attr("http-equiv")?
                    .eq_ignore_ascii_case("content-type")
                {
                    return None;
                }
                let value = element.value().attr("content")?;
                declared_charset(value)
            })
            .map(|encoding| {
                if encoding == encoding_rs::UTF_16LE || encoding == encoding_rs::UTF_16BE {
                    UTF_8
                } else {
                    encoding
                }
            })
    });
    declared
        .or(embedded)
        .unwrap_or(UTF_8)
        .decode(bytes)
        .0
        .into_owned()
}

fn declared_charset(value: &str) -> Option<&'static Encoding> {
    value
        .split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case("charset"))
        .and_then(|(_, value)| {
            Encoding::for_label(value.trim().trim_matches(['\'', '"']).as_bytes())
        })
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod http_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_schemes_and_credentials() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://user:pass@example.org",
            "data:text/html,test",
        ] {
            assert!(validate_url(url).is_err());
        }
        assert!(validate_url("https://example.org/path?q=a").is_ok());
    }

    #[test]
    fn decodes_header_meta_and_bom_encodings() {
        assert_eq!(
            decode_html(b"caf\xe9", "text/html; charset=windows-1252"),
            "café"
        );
        assert!(
            decode_html(b"<meta charset=windows-1252><p>caf\xe9", "text/html").contains("café")
        );
        assert_eq!(
            decode_html(
                b"\xef\xbb\xbfcaf\xc3\xa9",
                "text/html; charset=windows-1252"
            ),
            "café"
        );
        assert!(decode_html(b"<meta charset=utf-16><p>hello", "text/html").contains("hello"));
        assert!(decode_html(
            b"<meta http-equiv=Content-Type content='text/html; Charset=windows-1252'><p>caf\xe9",
            "text/html"
        )
        .contains("café"));
    }
}
