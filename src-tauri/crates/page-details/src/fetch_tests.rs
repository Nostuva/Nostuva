use super::{download, fetch, fetch_resource, media_client, DownloadOutcome, DownloadPace};
use crate::{FetchOutcome, MAX_HTML_BYTES};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn serve(response: String) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/page", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 4096];
        stream.read(&mut request).await.unwrap();
        let _ = stream.write_all(response.as_bytes()).await;
    });
    (url, task)
}

#[tokio::test]
async fn fetches_html_and_leaves_pdf_image_and_missing_types_plain() {
    use crate::PlainLinkReason::{Media, NonHtml};
    for (content_type, expected) in [
        ("text/html; charset=utf-8", None),
        ("application/pdf", Some(Media)),
        ("image/png", Some(Media)),
        ("video/mp4", Some(Media)),
        ("audio/mpeg", Some(Media)),
        ("application/octet-stream", Some(Media)),
        ("image/svg+xml", Some(NonHtml)),
        ("text/plain", Some(NonHtml)),
        ("", Some(NonHtml)),
    ] {
        let (url, task) = serve(format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nConnection: close\r\n\r\n<title>Saved title</title><main>Saved words</main>")).await;
        let result = fetch(
            &super::saved_client(reqwest::Client::builder(), &url)
                .await
                .unwrap(),
            &url,
        )
        .await
        .unwrap();
        match expected {
            None => {
                let FetchOutcome::Html(details) = result else {
                    panic!("Expected HTML");
                };
                assert_eq!(details.title.as_deref(), Some("Saved title"));
                assert_eq!(details.readable_text, "Saved words");
            }
            Some(reason) => assert_eq!(result, FetchOutcome::PlainLink(reason), "{content_type}"),
        }
        task.await.unwrap();
    }
}

#[tokio::test]
async fn rejects_announced_and_streamed_oversize_bodies() {
    for response in [
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", MAX_HTML_BYTES + 1),
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n{}", "a".repeat(MAX_HTML_BYTES + 1)),
    ] {
        let (url, task) = serve(response).await;
        assert!(fetch(&super::saved_client(reqwest::Client::builder(), &url).await.unwrap(), &url).await.unwrap_err().to_string().contains("size limit"));
        task.await.unwrap();
    }
}

#[tokio::test]
async fn refuses_non_http_redirects_and_redirect_loops() {
    for location in ["file:///etc/passwd", "/page"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/page", listener.local_addr().unwrap());
        let response = format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let task = tokio::spawn(async move {
            let mut count = 0;
            loop {
                let accepted =
                    tokio::time::timeout(std::time::Duration::from_millis(300), listener.accept())
                        .await;
                let Ok(Ok((mut stream, _))) = accepted else {
                    break;
                };
                count += 1;
                let mut request = [0; 4096];
                stream.read(&mut request).await.unwrap();
                stream.write_all(response.as_bytes()).await.unwrap();
            }
            count
        });
        assert!(fetch(
            &super::saved_client(reqwest::Client::builder(), &url)
                .await
                .unwrap(),
            &url
        )
        .await
        .is_err());
        let count = task.await.unwrap();
        assert!(count <= 5);
        if location.starts_with("file") {
            assert_eq!(count, 1);
        }
    }
}

#[tokio::test]
async fn rejects_svg_resources_and_bounds_image_downloads() {
    for (mime, body, limit, allowed) in [
        ("image/svg+xml", "<svg/>", 100, false),
        ("image/png", "12345", 4, false),
        ("image/webp", "123", 4, true),
    ] {
        let (url, task) = serve(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nConnection: close\r\n\r\n{body}"
        ))
        .await;
        assert_eq!(
            fetch_resource(
                &super::saved_client(reqwest::Client::builder(), &url)
                    .await
                    .unwrap(),
                &url,
                &url,
                limit
            )
            .await
            .is_ok(),
            allowed
        );
        task.await.unwrap();
    }
}

#[tokio::test]
async fn an_https_page_never_fetches_an_http_image_or_icon() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let image_url = format!("http://{}/image.png", listener.local_addr().unwrap());
    let client = super::saved_client(reqwest::Client::builder(), &image_url)
        .await
        .unwrap();
    for limit in [crate::MAX_IMAGE_BYTES, crate::MAX_ICON_BYTES] {
        assert!(
            fetch_resource(&client, "https://example.org/page", &image_url, limit)
                .await
                .unwrap_err()
                .to_string()
                .contains("downgrade")
        );
    }
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), listener.accept())
            .await
            .is_err()
    );
    let (http_page, image) =
        serve("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n123".into())
            .await;
    assert_eq!(
        fetch_resource(&client, &http_page, &http_page, crate::MAX_ICON_BYTES)
            .await
            .unwrap()
            .bytes,
        b"123"
    );
    image.await.unwrap();
    let tls = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let https_image = format!("https://{}/image.png", tls.local_addr().unwrap());
    let attempt = tokio::spawn(async move { tls.accept().await.is_ok() });
    let refused = fetch_resource(&client, "https://example.org/page", &https_image, 10)
        .await
        .unwrap_err();
    assert!(!refused.to_string().contains("downgrade"));
    assert!(attempt.await.unwrap(), "an HTTPS image is still requested");
}

#[tokio::test]
async fn production_client_keeps_private_urls_plain_without_connecting() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let client = super::client(reqwest::Client::builder()).unwrap();
    assert_eq!(
        fetch(&client, &url).await.unwrap(),
        FetchOutcome::PlainLink(crate::PlainLinkReason::PrivateAddress)
    );
    assert!(fetch_resource(&client, &url, &url, 100).await.is_err());
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn public_redirect_guard_refuses_private_destinations_without_claiming_initial_admission() {
    let (url, task) = serve("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()).await;
    let client = super::bounded_client(reqwest::Client::builder())
        .redirect(super::redirect_policy(
            crate::NetworkAccess::public_only(),
            crate::work::WorkGroup::default(),
        ))
        .build()
        .unwrap();
    assert!(client.get(url).send().await.is_err());
    task.await.unwrap();
}

#[tokio::test]
async fn saved_local_page_image_and_icon_share_scope_and_close_admission() {
    let (url, page) = serve("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>Local</title>".into()).await;
    let client = super::saved_client(reqwest::Client::builder(), &url)
        .await
        .unwrap();
    assert_eq!(client.access().scope(), crate::NetworkScope::SavedLocal);
    assert!(matches!(
        fetch(&client, &url).await.unwrap(),
        FetchOutcome::Html(_)
    ));
    page.await.unwrap();
    for limit in [crate::MAX_IMAGE_BYTES, crate::MAX_ICON_BYTES] {
        let (image_url, image) = serve(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n123".into(),
        )
        .await;
        assert_eq!(
            fetch_resource(&client, &url, &image_url, limit)
                .await
                .unwrap()
                .bytes,
            b"123"
        );
        image.await.unwrap();
    }
    client.close();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("http://{}/", listener.local_addr().unwrap());
    assert!(fetch(&client, &target).await.is_err());
    assert!(fetch_resource(&client, &target, &target, 10).await.is_err());
    client.finish().await.unwrap();
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn ignored_proxy_environment_cannot_move_saved_local_connections_to_a_proxy() {
    const FLAG: &str = "NOSTUVA_TEST_NO_PROXY_CHILD";
    if std::env::var_os(FLAG).is_none() {
        let executable = std::env::current_exe().unwrap();
        let status = tokio::task::spawn_blocking(move || {
            std::process::Command::new(executable)
                .arg("--exact")
                .arg("fetch::http_tests::ignored_proxy_environment_cannot_move_saved_local_connections_to_a_proxy")
                .arg("--nocapture")
                .env(FLAG, "1")
                .status().unwrap()
        }).await.unwrap();
        assert!(status.success());
        return;
    }
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        std::env::set_var(name, &proxy_url);
    }
    for name in ["NO_PROXY", "no_proxy"] {
        std::env::set_var(name, "");
    }
    let (url, target) = serve("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>Direct</title>".into()).await;
    let client = super::saved_client(reqwest::Client::builder(), &url)
        .await
        .unwrap();
    assert!(matches!(
        fetch(&client, &url).await.unwrap(),
        FetchOutcome::Html(_)
    ));
    client.finish().await.unwrap();
    target.await.unwrap();
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), proxy.accept())
            .await
            .is_err()
    );
}

async fn local_media_client(url: &str) -> super::PageClient {
    let access = crate::NetworkAccess::from_saved_url(url).await.unwrap();
    media_client(reqwest::Client::builder(), access).unwrap()
}

#[tokio::test]
async fn downloads_a_file_in_full_and_reports_its_declared_type() {
    let body = "%PDF-1.7 ".repeat(50_000);
    let (url, task) = serve(format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/pdf\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ))
    .await;
    let mut file = Vec::new();
    let DownloadOutcome::Saved(saved) = download(
        &local_media_client(&url).await,
        &url,
        1 << 20,
        DownloadPace::default(),
        &mut file,
    )
    .await
    .unwrap() else {
        panic!("Expected a saved file");
    };
    assert_eq!(saved.byte_size, body.len() as u64);
    assert_eq!(saved.content_type, "application/pdf");
    assert_eq!(file, body.as_bytes());
    task.await.unwrap();
}

#[tokio::test]
async fn refuses_announced_and_streamed_files_over_the_limit() {
    let announced = "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 2049\r\nConnection: close\r\n\r\n".to_string();
    let streamed = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n{}",
        "a".repeat(4096)
    );
    for (response, max_written) in [(announced, 0), (streamed, 2048)] {
        let (url, task) = serve(response).await;
        let mut file = Vec::new();
        let outcome = download(
            &local_media_client(&url).await,
            &url,
            2048,
            DownloadPace::default(),
            &mut file,
        )
        .await
        .unwrap();
        assert!(matches!(outcome, DownloadOutcome::TooLarge));
        assert!(file.len() <= max_written, "wrote {} bytes", file.len());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn a_public_only_download_never_contacts_a_private_address() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let client = media_client(
        reqwest::Client::builder(),
        crate::NetworkAccess::public_only(),
    )
    .unwrap();
    for url in [
        format!("http://{address}/photo.jpg"),
        format!("http://localhost:{}/photo.jpg", address.port()),
    ] {
        let mut file = Vec::new();
        let outcome = download(&client, &url, 1 << 20, DownloadPace::default(), &mut file)
            .await
            .unwrap();
        assert!(matches!(outcome, DownloadOutcome::PrivateAddress), "{url}");
        assert!(file.is_empty());
    }
    let contacted =
        tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept()).await;
    assert!(contacted.is_err(), "the private listener was contacted");
}

#[tokio::test]
async fn a_download_refuses_a_redirect_into_a_private_address() {
    let private = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!(
        "http://10.255.255.1:{}/photo.jpg",
        private.local_addr().unwrap().port()
    );
    let (url, task) = serve(format!(
        "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    ))
    .await;
    let mut file = Vec::new();
    let error = download(
        &local_media_client(&url).await,
        &url,
        1 << 20,
        DownloadPace::default(),
        &mut file,
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("Could not download"), "{error}");
    assert!(file.is_empty());
    task.await.unwrap();
}

const PLAYING: &str = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n";

/// Serves `head` and then one byte every `gap`, as a stalled host or an endless stream would.
async fn trickle(head: &'static str, gap: std::time::Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/live.mp3", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 4096];
        let _ = stream.read(&mut request).await;
        let _ = stream.write_all(head.as_bytes()).await;
        loop {
            if stream.write_all(b"a").await.is_err() || stream.flush().await.is_err() {
                return;
            }
            tokio::time::sleep(gap).await;
        }
    });
    url
}

#[tokio::test]
async fn a_trickling_or_endless_download_fails_by_its_floor_or_deadline() {
    use std::time::Duration;
    let slow = DownloadPace {
        deadline: Duration::from_secs(60),
        grace: Duration::from_millis(300),
        min_bytes_per_second: 1024,
    };
    let endless = DownloadPace {
        deadline: Duration::from_millis(400),
        grace: Duration::from_secs(60),
        min_bytes_per_second: 0,
    };
    for (pace, message) in [
        (slow, "downloaded too slowly"),
        (endless, "took too long to download"),
    ] {
        let url = trickle(PLAYING, Duration::from_millis(50)).await;
        let mut file = Vec::new();
        let started = std::time::Instant::now();
        let error = download(
            &local_media_client(&url).await,
            &url,
            1 << 20,
            pace,
            &mut file,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
        assert!(
            matches!(error, crate::PageError::Failed(_)),
            "retried like a network error"
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }
    assert!(!DownloadPace::default().too_slow(Duration::from_secs(20), 0));
    assert!(DownloadPace::default().too_slow(Duration::from_secs(25), 1));
    assert!(!DownloadPace::default().too_slow(Duration::from_secs(25), 25 * 16 * 1024));
}

#[tokio::test]
async fn trickled_response_headers_fail_by_the_deadline() {
    use std::time::Duration;
    let pace = DownloadPace {
        deadline: Duration::from_millis(400),
        ..DownloadPace::default()
    };
    let url = trickle("HTTP/1.1 200 OK\r\nX-Slow: ", Duration::from_millis(50)).await;
    let mut file = Vec::new();
    let client = local_media_client(&url).await;
    let error = tokio::time::timeout(
        Duration::from_secs(5),
        download(&client, &url, 1 << 20, pace, &mut file),
    )
    .await
    .expect("the deadline bounds the response headers")
    .unwrap_err();
    assert!(
        error.to_string().contains("took too long to download"),
        "{error}"
    );
    assert!(
        matches!(error, crate::PageError::Failed(_)),
        "retried like a network error"
    );
    assert!(file.is_empty());
}

#[tokio::test]
async fn a_download_refuses_a_redirect_to_a_name_resolving_privately_or_carrying_credentials() {
    let private = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = private.local_addr().unwrap().port();
    let _answer = crate::dns::TestAnswer::set("rebind.example.com", "127.0.0.1".parse().unwrap());
    for target in [
        format!("http://rebind.example.com:{port}/photo.jpg"),
        format!("http://user:secret@127.0.0.1:{port}/photo.jpg"),
    ] {
        let (url, task) = serve(format!(
            "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ))
        .await;
        let mut file = Vec::new();
        let error = download(
            &local_media_client(&url).await,
            &url,
            1 << 20,
            DownloadPace::default(),
            &mut file,
        )
        .await
        .unwrap_err();
        assert!(
            error.to_string().contains("Could not download"),
            "{target}: {error}"
        );
        assert!(file.is_empty());
        task.await.unwrap();
    }
    let contacted =
        tokio::time::timeout(std::time::Duration::from_millis(200), private.accept()).await;
    assert!(contacted.is_err(), "the private listener was contacted");
}

#[test]
fn media_and_page_redirects_never_downgrade_https() {
    let access = crate::NetworkAccess::public_only();
    let url = |value: &str| reqwest::Url::parse(value).unwrap();
    assert_eq!(
        super::redirect_refusal(
            &access,
            &[url("https://example.com/a.mp4")],
            &url("http://example.com/a.mp4")
        ),
        Some("Page redirect would downgrade HTTPS")
    );
    assert_eq!(
        super::redirect_refusal(
            &access,
            &[url("http://example.com/a.mp4")],
            &url("https://example.com/a.mp4")
        ),
        None
    );
    assert!(super::redirect_refusal(
        &access,
        &[url("https://example.com/a.mp4")],
        &url("https://user:pw@example.com/a.mp4")
    )
    .is_some());
}
