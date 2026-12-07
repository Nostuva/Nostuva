use super::*;
use serde_json::json;

fn sample() -> Event {
    Event::new(
        "WebviewError",
        "dev",
        "nostuva@0.6.5",
        vec![Frame {
            filename: Some("_app/immutable/chunks/test.js".into()),
            lineno: Some(3),
            colno: Some(4),
            ..Frame::default()
        }],
        vec![event::Image {
            arch: "x86_64".into(),
            kind: "elf".into(),
            code_file: "app".into(),
            debug_file: "app.debug".into(),
            image_addr: "0x1000".into(),
            image_size: 4096,
            debug_id: None,
            code_id: Some("abcdef0123456789".into()),
        }],
    )
}

#[test]
fn default_off_removes_existing_queue_without_starting_transport() {
    let directory = tempfile::tempdir().unwrap();
    private_directory(&directory.path().join("queue")).unwrap();
    write_private(&directory.path().join("queue/stale.json"), b"private").unwrap();
    let reporter = Reporter::open(
        directory.path().into(),
        "https://0123456789abcdef0123456789abcdef@crash.nostuva.com/1",
        "dev",
        "test@1",
    )
    .unwrap();
    assert!(!reporter.enabled());
    assert!(reporter.worker.is_none());
    assert!(!directory.path().join("queue").exists());
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    assert!(reporter.inner.lock().unwrap().native.is_none());
    reporter.webview("WebviewError", Vec::new()).unwrap();
    reporter.panic_capture().capture();
    assert!(!directory.path().join("queue").exists());
}

#[test]
fn disable_deletes_queued_reports_and_raw_dumps_and_prevents_further_writes() {
    let directory = tempfile::tempdir().unwrap();
    let mut reporter = Reporter::open(
        directory.path().into(),
        "https://0123456789abcdef0123456789abcdef@crash.nostuva.com/1",
        "dev",
        "test@1",
    )
    .unwrap();
    persist_consent(directory.path(), true).unwrap();
    reporter.inner.lock().unwrap().enabled = true;
    for _ in 0..30 {
        enqueue(directory.path(), &sample()).unwrap();
    }
    assert_eq!(queue_paths(directory.path()).unwrap().len(), MAX_QUEUED);
    let dumps = directory.path().join("dumps");
    private_directory(&dumps).unwrap();
    write_private(&dumps.join("local.dmp"), b"private dump fixture").unwrap();
    reporter.set_enabled(false).unwrap();
    assert!(!dumps.exists());
    assert!(!consent(directory.path()));
    assert!(!directory.path().join("queue").exists());
    enqueue(directory.path(), &sample()).unwrap();
    assert!(!directory.path().join("queue").exists());
}

#[test]
fn privacy_boundary_rejects_forbidden_fields_at_every_level() {
    let original = serde_json::to_value(sample()).unwrap();
    for path in [
        "/",
        "/exception/",
        "/exception/values/0/",
        "/exception/values/0/stacktrace/",
        "/exception/values/0/stacktrace/frames/0/",
        "/debug_meta/",
        "/debug_meta/images/0/",
    ] {
        for name in [
            "contexts",
            "environment_variables",
            "registers",
            "vars",
            "attachments",
            "breadcrumbs",
            "memory",
            "user",
            "request",
            "tags",
        ] {
            let mut mutated = original.clone();
            let target = if path == "/" {
                &mut mutated
            } else {
                mutated.pointer_mut(path.trim_end_matches('/')).unwrap()
            };
            target[name] = json!("CANARY-note-search-file-environment-memory");
            assert!(
                Event::parse(&serde_json::to_vec(&mutated).unwrap()).is_err(),
                "{path}{name}"
            );
        }
    }
}

#[test]
fn untrusted_messages_and_source_paths_cannot_be_serialized() {
    assert!(source_file("file:///home/test/CANARY.js").is_none());
    assert!(source_file("https://example.com/CANARY.js").is_none());
    assert!(source_file("_app/immutable/chunks/../../CANARY.js").is_none());
    assert_eq!(
        source_file("https://tauri.localhost/_app/immutable/chunks/build.js?CANARY"),
        Some("_app/immutable/chunks/build.js".into())
    );
    let mut event = sample();
    event.exception.values[0].value = "CANARY".into();
    assert!(event.bytes().is_err());
    event = sample();
    event.exception.values[0].stacktrace.frames[0].filename = Some("/home/CANARY".into());
    assert!(event.bytes().is_err());
}

#[test]
fn destination_is_fixed_and_proxy_redirects_are_not_transport_paths() {
    for dsn in [
        "http://0123456789abcdef0123456789abcdef@crash.nostuva.com/1",
        "https://0123456789abcdef0123456789abcdef@evil.com/1",
        "https://key@crash.nostuva.com/1",
        "https://0123456789abcdef0123456789abcdef@crash.nostuva.com/a",
        "https://0123456789abcdef0123456789abcdef@crash.nostuva.com/1?next=evil",
    ] {
        assert!(store_endpoint(dsn).is_err());
    }
}

#[test]
fn worker_sends_exact_allowlisted_json_without_holding_the_capture_lock() {
    let directory = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let (arrived_send, arrived) = std::sync::mpsc::channel();
    let (continue_send, continue_receive) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Crash sender never connected"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            let count = stream.read(&mut chunk).unwrap();
            assert!(count > 0);
            request.extend_from_slice(&chunk[..count]);
            if let Some(header_end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&request[..header_end]).to_lowercase();
                let length: usize = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                if request.len() >= header_end + 4 + length {
                    arrived_send.send(()).unwrap();
                    continue_receive
                        .recv_timeout(Duration::from_secs(3))
                        .unwrap();
                    stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                        )
                        .unwrap();
                    return request[header_end + 4..].to_vec();
                }
            }
        }
    });
    let mut reporter = Reporter::open(
        directory.path().into(),
        "https://0123456789abcdef0123456789abcdef@crash.nostuva.com/1",
        "dev",
        "test@1",
    )
    .unwrap();
    persist_consent(directory.path(), true).unwrap();
    reporter.inner.lock().unwrap().enabled = true;
    reporter.endpoint = format!("http://{address}/store/");
    let event = sample();
    enqueue(directory.path(), &event).unwrap();
    reporter.start_worker();
    arrived.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(reporter.inner.try_lock().is_ok());
    continue_send.send(()).unwrap();
    let body = server.join().unwrap();
    reporter.stop_worker();
    assert_eq!(body, event.bytes().unwrap());
    assert!(queue_paths(directory.path()).unwrap().is_empty());
    assert!(Event::parse(&body).is_ok());
}

#[test]
fn panic_projects_only_addresses_and_modules() {
    let event = event::panic_event("dev", "test@1");
    assert!(!event.exception.values[0].stacktrace.frames.is_empty());
    #[cfg(not(target_os = "ios"))]
    assert!(!event.debug_meta.images.is_empty());
    let bytes = event.bytes().unwrap();
    assert!(!String::from_utf8(bytes).unwrap().contains("/home/"));
}
