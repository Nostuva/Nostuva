use std::collections::HashMap;
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::world::Fixture;
use crate::commands::spaces::protect::tests::fixture::VAULT_PASSWORD;
use crate::vault_session::{
    card_view, media_reply, slice_in_memory, unlock_space, write_reply_while, MediaServer, Session,
    SessionError, Sessions,
};

struct Served {
    fixture: Fixture,
    sessions: &'static Sessions,
    server: Arc<MediaServer>,
    session: Arc<Session>,
}

async fn served() -> Served {
    let fixture = Fixture::sealed().await;
    let sessions: &'static Sessions = Box::leak(Box::new(Sessions::default()));
    let session = unlock_space(
        sessions,
        &fixture.world.pool,
        &fixture.vault_space_id,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    let server = MediaServer::bind(sessions, fixture.world.dirs.attachments.clone())
        .await
        .unwrap();
    Served {
        fixture,
        sessions,
        server,
        session,
    }
}

impl Served {
    fn media_of(&self, kind: &str) -> (String, Vec<u8>) {
        let memory = self
            .session
            .projection
            .get(&self.fixture.memory_id_of_kind(kind))
            .unwrap();
        let attachment = card_view(memory).attachments.remove(0);
        let original = self.fixture.original_bytes_of(&attachment.content_hash);
        (attachment.id, original)
    }

    fn url(&self, media_id: &str) -> String {
        self.server
            .url_for(&self.fixture.vault_space_id, None, media_id)
            .unwrap()
    }
}

struct Answer {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn fetch(port: u16, method: &str, path: &str, host: &str, range: Option<&str>) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n");
    if let Some(range) = range {
        request.push_str(&format!("Range: {range}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(raw[..split].to_vec()).unwrap();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.to_string()))
        .collect();
    Answer {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

fn path_of(url: &str) -> String {
    let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
    rest[rest.find('/').unwrap()..].to_string()
}

async fn get(served: &Served, media_id: &str, range: Option<&str>) -> Answer {
    let path = path_of(&served.url(media_id));
    fetch(
        served.server.port(),
        "GET",
        &path,
        &format!("127.0.0.1:{}", served.server.port()),
        range,
    )
    .await
}

#[tokio::test]
async fn a_whole_file_comes_back_byte_for_byte_with_range_support_announced() {
    let served = served().await;
    let (media_id, original) = served.media_of("image");

    let answer = get(&served, &media_id, None).await;

    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, original);
    assert_eq!(answer.headers["accept-ranges"], "bytes");
    assert_eq!(answer.headers["cache-control"], "no-store");
    assert_eq!(answer.headers["content-length"], original.len().to_string());
}

#[tokio::test]
async fn a_range_in_the_middle_of_a_video_is_a_206_with_exactly_those_bytes() {
    let served = served().await;
    let (media_id, original) = served.media_of("video");
    assert!(original.len() > 3 * 64 * 1024);

    for (start, end) in [(0usize, 9usize), (65_530, 65_545), (131_000, 131_100)] {
        let answer = get(&served, &media_id, Some(&format!("bytes={start}-{end}"))).await;
        assert_eq!(answer.status, 206, "{start}-{end}");
        assert_eq!(
            answer.headers["content-range"],
            format!("bytes {start}-{end}/{}", original.len())
        );
        assert_eq!(answer.body, &original[start..=end]);
    }
    let tail = get(&served, &media_id, Some("bytes=70000-")).await;
    assert_eq!(tail.status, 206);
    assert_eq!(tail.body, &original[70_000..]);
    let beyond = get(
        &served,
        &media_id,
        Some(&format!("bytes={}-", original.len() + 10)),
    )
    .await;
    assert_eq!(beyond.status, 416);
    assert_eq!(
        beyond.headers["content-range"],
        format!("bytes */{}", original.len())
    );
}

#[tokio::test]
async fn head_and_preflight_answer_without_a_body() {
    let served = served().await;
    let (media_id, original) = served.media_of("image");
    let path = path_of(&served.url(&media_id));
    let host = format!("127.0.0.1:{}", served.server.port());

    let head = fetch(served.server.port(), "HEAD", &path, &host, None).await;
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    assert_eq!(head.headers["content-length"], original.len().to_string());

    let preflight = fetch(served.server.port(), "OPTIONS", &path, &host, None).await;
    assert_eq!(preflight.status, 204);
    assert_eq!(preflight.headers["access-control-allow-headers"], "range");
}

#[tokio::test]
async fn a_wrong_token_a_wrong_host_and_a_foreign_path_get_nothing() {
    let served = served().await;
    let (media_id, _) = served.media_of("image");
    let path = path_of(&served.url(&media_id));
    let port = served.server.port();
    let host = format!("127.0.0.1:{port}");

    let forged = path.replace("/m/", "/m/00");
    assert_eq!(fetch(port, "GET", &forged, &host, None).await.status, 404);
    assert_eq!(
        fetch(port, "GET", &path, "attacker.example", None)
            .await
            .status,
        403
    );
    assert_eq!(fetch(port, "GET", "/", &host, None).await.status, 404);
    assert_eq!(fetch(port, "POST", &path, &host, None).await.status, 405);
    let unknown =
        path.rsplit_once('/').unwrap().0.to_string() + "/ffffffffffffffffffffffffffffffff";
    assert_eq!(fetch(port, "GET", &unknown, &host, None).await.status, 404);
}

#[tokio::test]
async fn relocking_the_space_ends_every_url_it_handed_out() {
    let served = served().await;
    let (media_id, _) = served.media_of("video");
    let path = path_of(&served.url(&media_id));
    let port = served.server.port();
    let host = format!("127.0.0.1:{port}");
    assert_eq!(
        fetch(port, "GET", &path, &host, Some("bytes=0-9"))
            .await
            .status,
        206
    );

    served.sessions.release(&served.fixture.vault_space_id);

    assert_eq!(
        fetch(port, "GET", &path, &host, Some("bytes=0-9"))
            .await
            .status,
        410
    );
    assert!(matches!(
        served
            .server
            .url_for(&served.fixture.vault_space_id, None, &media_id),
        Err(SessionError::Locked)
    ));
}

#[tokio::test]
async fn a_new_unlock_gets_a_new_token_and_the_old_one_stays_dead() {
    let served = served().await;
    let (media_id, _) = served.media_of("image");
    let first = path_of(&served.url(&media_id));
    served.sessions.release(&served.fixture.vault_space_id);
    unlock_space(
        served.sessions,
        &served.fixture.world.pool,
        &served.fixture.vault_space_id,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();

    let second = path_of(&served.url(&media_id));

    assert_ne!(first, second);
    let port = served.server.port();
    let host = format!("127.0.0.1:{port}");
    assert_eq!(fetch(port, "GET", &first, &host, None).await.status, 404);
    assert_eq!(fetch(port, "GET", &second, &host, None).await.status, 200);
}

#[tokio::test]
async fn a_media_id_the_session_does_not_own_gets_no_url() {
    let served = served().await;

    let refused = served.server.url_for(
        &served.fixture.vault_space_id,
        None,
        "ffffffffffffffffffffffffffffffff",
    );

    assert!(matches!(refused, Err(SessionError::NotFound(_))));
}

#[tokio::test]
async fn a_response_already_being_sent_stops_when_its_space_locks() {
    let served = served().await;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let client = tokio::spawn(async move {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw).await;
        raw
    });
    let (mut stream, _) = listener.accept().await.unwrap();
    let whole = vec![7u8; 1 << 20];
    let reply = media_reply(slice_in_memory("video/mp4".into(), &whole, None), false);
    let still_open = served.session.still_open();
    let checks = std::sync::atomic::AtomicUsize::new(0);

    let sent = write_reply_while(&mut stream, reply, || {
        if checks.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            served.sessions.release(&served.fixture.vault_space_id);
        }
        still_open()
    })
    .await;
    drop(stream);
    let raw = client.await.unwrap();

    assert!(sent.is_err());
    let head = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let body = raw.len() - head;
    assert!(body > 0 && body <= 64 * 1024, "sent {body} body bytes");
}

#[tokio::test]
async fn the_open_watch_follows_writes_and_ends_at_relock_or_a_new_unlock() {
    let served = served().await;
    let still_open = served.session.still_open();
    assert!(still_open());

    unlock_space(
        served.sessions,
        &served.fixture.world.pool,
        &served.fixture.vault_space_id,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    assert!(!still_open());

    let reopened = served
        .sessions
        .get(&served.fixture.vault_space_id, None)
        .unwrap()
        .still_open();
    served.sessions.release(&served.fixture.vault_space_id);
    assert!(!reopened());
}
