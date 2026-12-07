use futures_util::StreamExt;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

use crate::network::transfer::Transfer;

#[derive(Debug)]
enum Outcome {
    Complete,
    Paused,
}

#[derive(Clone, Copy, Debug)]
pub struct Integrity {
    pub bytes: u64,
    pub sha256: &'static str,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct DownloadProgress {
    pub file: String,
    pub bytes_written: u64,
    pub total_bytes: Option<u64>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PartialMetadata {
    total: u64,
    etag: Option<String>,
}

pub fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub fn partial_progress(path: &Path, name: &str) -> Option<DownloadProgress> {
    let bytes_written = std::fs::metadata(sibling(path, ".part")).ok()?.len();
    let metadata: Option<PartialMetadata> = std::fs::read(sibling(path, ".part.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    Some(DownloadProgress {
        file: name.to_string(),
        bytes_written,
        total_bytes: metadata.map(|metadata| metadata.total),
    })
}

fn content_range(value: &str) -> Result<(u64, u64, u64), String> {
    let (range, total) = value
        .strip_prefix("bytes ")
        .and_then(|value| value.split_once('/'))
        .ok_or("Invalid Content-Range")?;
    let (start, end) = range.split_once('-').ok_or("Invalid Content-Range")?;
    let start = start.parse::<u64>().map_err(|_| "Invalid range start")?;
    let end = end.parse::<u64>().map_err(|_| "Invalid range end")?;
    let total = total.parse::<u64>().map_err(|_| "Invalid range total")?;
    if start > end || end >= total {
        return Err("Invalid Content-Range bounds".to_string());
    }
    Ok((start, end, total))
}

pub async fn download_with_retry(
    client: &reqwest::Client,
    transfer: &Transfer,
    url: &str,
    path: &Path,
    name: &str,
    integrity: Option<Integrity>,
    progress: impl Fn(DownloadProgress),
) -> Result<(), String> {
    let mut failures = 0;
    loop {
        if path.exists() {
            return Ok(());
        }
        transfer.until_allowed().await;
        match download_once(client, transfer, url, path, name, integrity, &progress).await {
            Ok(Outcome::Complete) => return Ok(()),
            Ok(Outcome::Paused) => log::info!("Model download paused for {name}: not on Wi-Fi"),
            Err(error) if failures < 3 => {
                log::warn!(
                    "Model download interrupted for {name}, retry {}: {error}",
                    failures + 1
                );
                tokio::time::sleep(std::time::Duration::from_secs(1 << failures)).await;
                failures += 1;
            }
            Err(error) => return Err(format!("{name}: {error}")),
        }
    }
}

fn sha256_of_file(path: &Path) -> std::io::Result<(u64, String)> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

async fn verify(path: &Path, integrity: Integrity) -> Result<(), String> {
    let part = sibling(path, ".part");
    let measured = {
        let part = part.clone();
        tokio::task::spawn_blocking(move || sha256_of_file(&part))
            .await
            .map_err(|error| format!("Checksum task failed: {error}"))?
            .map_err(|error| format!("Failed to read the download for checking: {error}"))?
    };
    if measured.0 == integrity.bytes && measured.1 == integrity.sha256 {
        return Ok(());
    }
    let _ = tokio::fs::remove_file(&part).await;
    let _ = tokio::fs::remove_file(sibling(path, ".part.json")).await;
    Err(format!(
        "Download does not match the pinned model: {} bytes with sha256 {}, expected {} bytes with sha256 {}",
        measured.0, measured.1, integrity.bytes, integrity.sha256
    ))
}

async fn finalize(path: &Path, integrity: Option<Integrity>) -> Result<(), String> {
    if let Some(integrity) = integrity {
        verify(path, integrity).await?;
    }
    tokio::fs::rename(sibling(path, ".part"), path)
        .await
        .map_err(|error| format!("Failed to finalize model: {error}"))?;
    let _ = tokio::fs::remove_file(sibling(path, ".part.json")).await;
    Ok(())
}

async fn persist(file: &mut tokio::fs::File) -> Result<(), String> {
    file.flush()
        .await
        .map_err(|error| format!("Flush failed: {error}"))?;
    file.sync_all()
        .await
        .map_err(|error| format!("Sync failed: {error}"))
}

async fn download_once(
    client: &reqwest::Client,
    transfer: &Transfer,
    url: &str,
    path: &Path,
    name: &str,
    integrity: Option<Integrity>,
    progress: &impl Fn(DownloadProgress),
) -> Result<Outcome, String> {
    let part = sibling(path, ".part");
    let offset = tokio::fs::metadata(&part)
        .await
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let previous: Option<PartialMetadata> = tokio::fs::read(sibling(path, ".part.json"))
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let mut request = client.get(url).header(ACCEPT_ENCODING, "identity");
    if offset > 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
        if let Some(etag) = previous
            .as_ref()
            .and_then(|metadata| metadata.etag.as_ref())
        {
            request = request.header(IF_RANGE, etag);
        }
    }
    let blocked = transfer.until_blocked();
    tokio::pin!(blocked);
    let response = tokio::select! {
        response = request.send() => response.map_err(|error| format!("Fetch failed: {error}"))?,
        _ = &mut blocked => return Ok(Outcome::Paused),
    };
    let range_header = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok());
    if response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        let total = range_header
            .and_then(|value| value.strip_prefix("bytes */"))
            .and_then(|value| value.parse::<u64>().ok());
        if offset > 0
            && total == Some(offset)
            && previous.as_ref().map(|metadata| metadata.total) == total
        {
            progress(DownloadProgress {
                file: name.to_string(),
                bytes_written: offset,
                total_bytes: total,
            });
            return finalize(path, integrity).await.map(|()| Outcome::Complete);
        }
        tokio::fs::remove_file(&part)
            .await
            .map_err(|error| format!("Failed to reset partial model: {error}"))?;
        let _ = tokio::fs::remove_file(sibling(path, ".part.json")).await;
        return Err("Partial model exceeds remote size; restarting".to_string());
    }
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let (start, expected, total) = if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        let (start, end, total) = content_range(range_header.ok_or("Missing Content-Range")?)?;
        if start != offset {
            return Err(format!("Resume starts at {start}, expected {offset}"));
        }
        if response
            .content_length()
            .is_some_and(|length| length != end - start + 1)
        {
            return Err("Content-Length disagrees with Content-Range".to_string());
        }
        (start, end + 1, total)
    } else {
        let total = response
            .content_length()
            .ok_or("Missing model Content-Length")?;
        (0, total, total)
    };
    if total == 0 {
        return Err("Empty model response".to_string());
    }
    let metadata = PartialMetadata {
        total,
        etag: response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
    };
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(start > 0)
        .truncate(start == 0)
        .open(&part)
        .await
        .map_err(|error| format!("Failed to open partial model: {error}"))?;
    tokio::fs::write(
        sibling(path, ".part.json"),
        serde_json::to_vec(&metadata).map_err(|error| error.to_string())?,
    )
    .await
    .map_err(|error| format!("Failed to save partial metadata: {error}"))?;
    let mut bytes_written = start;
    progress(DownloadProgress {
        file: name.to_string(),
        bytes_written,
        total_bytes: Some(total),
    });
    let mut stream = response.bytes_stream();
    loop {
        let chunk = tokio::select! {
            chunk = stream.next() => chunk,
            _ = &mut blocked => {
                persist(&mut file).await?;
                return Ok(Outcome::Paused);
            }
        };
        let Some(chunk) = chunk else { break };
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(error) => {
                persist(&mut file).await?;
                return Err(format!("Stream interrupted: {error}"));
            }
        };
        if bytes_written + chunk.len() as u64 > expected {
            return Err("Model response exceeds declared size".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("Write failed: {error}"))?;
        bytes_written += chunk.len() as u64;
        progress(DownloadProgress {
            file: name.to_string(),
            bytes_written,
            total_bytes: Some(total),
        });
    }
    persist(&mut file).await?;
    drop(file);
    let actual = tokio::fs::metadata(&part)
        .await
        .map_err(|error| error.to_string())?
        .len();
    if actual != total || bytes_written != expected {
        return Err(format!("Incomplete model: {actual} of {total} bytes"));
    }
    finalize(path, integrity).await.map(|()| Outcome::Complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    use crate::network::policy::NetworkPolicy;
    use crate::network::transfer::TransferKind;

    fn open_transfer() -> Transfer {
        Arc::new(NetworkPolicy::new(false, true)).begin(TransferKind::ModelDownload)
    }

    fn server(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8(request).unwrap()
        });
        (url, handle)
    }

    #[tokio::test]
    async fn retries_interrupted_body_using_the_saved_offset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let requests = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for response in [
                "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello ",
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nContent-Range: bytes 6-10/11\r\nConnection: close\r\n\r\nworld",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                requests.push(String::from_utf8(request).unwrap());
                stream.write_all(response.as_bytes()).unwrap();
            }
            requests
        });
        download_with_retry(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            None,
            |_| {},
        )
        .await
        .unwrap();
        assert!(requests.join().unwrap()[1]
            .to_lowercase()
            .contains("range: bytes=6-"));
        assert_eq!(std::fs::read(&path).unwrap(), b"hello world");
    }

    #[tokio::test]
    async fn resumes_from_part_and_finalizes_exact_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        std::fs::write(sibling(&path, ".part"), b"hello ").unwrap();
        std::fs::write(
            sibling(&path, ".part.json"),
            br#"{"total":11,"etag":"\"v1\""}"#,
        )
        .unwrap();
        let (url, request) = server("HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nContent-Range: bytes 6-10/11\r\nConnection: close\r\n\r\nworld");
        let progress = std::sync::Mutex::new(Vec::new());
        download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            None,
            &|event| progress.lock().unwrap().push(event),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello world");
        let request = request.join().unwrap().to_lowercase();
        assert!(request.contains("range: bytes=6-"));
        assert!(request.contains("if-range: \"v1\""));
        assert_eq!(progress.lock().unwrap()[0].bytes_written, 6);
        assert!(!sibling(&path, ".part").exists());
    }

    const HELLO_WORLD_SHA256: &str =
        "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";

    #[tokio::test]
    async fn a_download_matching_its_pinned_checksum_is_published() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        let (url, request) =
            server("HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello world");
        download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            Some(Integrity {
                bytes: 11,
                sha256: HELLO_WORLD_SHA256,
            }),
            &|_| {},
        )
        .await
        .unwrap();
        request.join().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello world");
    }

    #[tokio::test]
    async fn a_download_with_the_wrong_checksum_is_discarded_and_never_published() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        let (url, request) =
            server("HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello there");
        let error = download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            Some(Integrity {
                bytes: 11,
                sha256: HELLO_WORLD_SHA256,
            }),
            &|_| {},
        )
        .await
        .unwrap_err();
        request.join().unwrap();
        assert!(error.contains("does not match the pinned model"));
        assert!(!path.exists());
        assert!(!sibling(&path, ".part").exists());
        assert!(!sibling(&path, ".part.json").exists());
    }

    #[tokio::test]
    async fn restarts_when_server_ignores_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        std::fs::write(sibling(&path, ".part"), b"old ").unwrap();
        let (url, request) =
            server("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nworld");
        download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            None,
            &|_| {},
        )
        .await
        .unwrap();
        request.join().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"world");
    }

    #[tokio::test]
    async fn truncated_response_keeps_part_and_never_publishes_final() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        let (url, request) =
            server("HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello ");
        assert!(download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            None,
            &|_| {},
        )
        .await
        .is_err());
        request.join().unwrap();
        assert!(!path.exists());
        assert_eq!(std::fs::read(sibling(&path, ".part")).unwrap(), b"hello ");
        assert_eq!(
            partial_progress(&path, "model.onnx").unwrap().total_bytes,
            Some(11)
        );
    }

    #[tokio::test]
    async fn rejects_wrong_range_without_appending() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        std::fs::write(sibling(&path, ".part"), b"hello ").unwrap();
        let (url, request) = server("HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nContent-Range: bytes 5-9/11\r\nConnection: close\r\n\r\nworld");
        assert!(download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            None,
            &|_| {},
        )
        .await
        .is_err());
        request.join().unwrap();
        assert_eq!(std::fs::read(sibling(&path, ".part")).unwrap(), b"hello ");
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn completed_part_is_finalized_after_range_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        std::fs::write(sibling(&path, ".part"), b"hello").unwrap();
        std::fs::write(sibling(&path, ".part.json"), br#"{"total":5,"etag":null}"#).unwrap();
        let (url, request) = server("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nContent-Range: bytes */5\r\nConnection: close\r\n\r\n");
        download_once(
            &reqwest::Client::new(),
            &open_transfer(),
            &url,
            &path,
            "model.onnx",
            None,
            &|_| {},
        )
        .await
        .unwrap();
        request.join().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    }

    const WORLD: &str = "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nworld";

    async fn settles(policy: &NetworkPolicy, waiting: Vec<TransferKind>) {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while policy.state().waiting != waiting {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the waiting state did not settle");
    }

    fn spawn_download(
        transfer: Transfer,
        url: String,
        path: PathBuf,
    ) -> tokio::task::JoinHandle<Result<(), String>> {
        tokio::spawn(async move {
            download_with_retry(
                &reqwest::Client::new(),
                &transfer,
                &url,
                &path,
                "model.onnx",
                None,
                |_| {},
            )
            .await
        })
    }

    #[tokio::test]
    async fn a_model_download_waits_on_mobile_data_goes_ahead_once_and_resumes_on_wifi() {
        let dir = tempfile::tempdir().unwrap();
        let policy = Arc::new(NetworkPolicy::new(true, true));
        policy.set_network(crate::network::kind::NetworkKind::Cellular);

        let first_path = dir.path().join("first.onnx");
        let (first_url, first_request) = server(WORLD);
        let first = spawn_download(
            policy.begin(TransferKind::ModelDownload),
            first_url,
            first_path.clone(),
        );
        settles(&policy, vec![TransferKind::ModelDownload]).await;
        assert!(!first_path.exists());
        assert!(!sibling(&first_path, ".part").exists());

        assert!(policy.allow_mobile_data_once(TransferKind::ModelDownload));
        first.await.unwrap().unwrap();
        first_request.join().unwrap();
        assert_eq!(std::fs::read(&first_path).unwrap(), b"world");
        assert!(policy.state().only_on_wifi);
        settles(&policy, Vec::new()).await;

        let second_path = dir.path().join("second.onnx");
        let (second_url, second_request) = server(WORLD);
        let second = spawn_download(
            policy.begin(TransferKind::ModelDownload),
            second_url,
            second_path.clone(),
        );
        settles(&policy, vec![TransferKind::ModelDownload]).await;
        assert!(!second_path.exists());

        policy.set_network(crate::network::kind::NetworkKind::Wifi);
        second.await.unwrap().unwrap();
        second_request.join().unwrap();
        assert_eq!(std::fs::read(&second_path).unwrap(), b"world");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_download_pauses_mid_stream_when_wifi_goes_away_and_keeps_its_part() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        let policy = Arc::new(NetworkPolicy::new(true, true));
        policy.set_network(crate::network::kind::NetworkKind::Wifi);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let (sent_tx, sent_rx) = std::sync::mpsc::channel::<()>();
        let requests = std::thread::spawn(move || {
            let mut ranges = Vec::new();
            for index in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                ranges.push(String::from_utf8(request).unwrap().to_lowercase());
                if index == 0 {
                    stream
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello ")
                        .unwrap();
                    stream.flush().unwrap();
                    sent_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                } else {
                    stream
                        .write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nContent-Range: bytes 6-10/11\r\nConnection: close\r\n\r\nworld")
                        .unwrap();
                }
            }
            ranges
        });
        let download = spawn_download(policy.begin(TransferKind::ModelDownload), url, path.clone());
        sent_rx.recv().unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        policy.set_network(crate::network::kind::NetworkKind::Cellular);
        settles(&policy, vec![TransferKind::ModelDownload]).await;
        assert!(!path.exists());
        assert_eq!(std::fs::read(sibling(&path, ".part")).unwrap(), b"hello ");
        release_tx.send(()).unwrap();

        policy.set_network(crate::network::kind::NetworkKind::Ethernet);
        download.await.unwrap().unwrap();
        let ranges = requests.join().unwrap();
        assert!(ranges[1].contains("range: bytes=6-"));
        assert_eq!(std::fs::read(&path).unwrap(), b"hello world");
    }
}
