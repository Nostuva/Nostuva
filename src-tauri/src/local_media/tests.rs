use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::LocalMediaServer;
use crate::commands::spaces::protect::protect_space;
use crate::commands::spaces::protect::tests::fixture::{
    only_vault_space, World, PLAIN_SPACE_ID, VAULT_PASSWORD,
};
use crate::testing::migrated_pool;
use crate::vault_session::{unlock_space, Sessions};

const ATTACHMENT_ID: &str = "abc123";
const LOCKED_ID: &str = "def456";

struct Served {
    server: Arc<LocalMediaServer>,
    bytes: Vec<u8>,
    _dir: tempfile::TempDir,
}

struct Held {
    served: Served,
    sessions: &'static Sessions,
    world: World,
    vault_space_id: String,
    attachment_id: String,
}

fn pattern(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i % 251) as u8).collect()
}

async fn served() -> Served {
    let dir = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&dir.path().join("test.db")).await;
    let bytes = pattern(700_000);
    std::fs::create_dir_all(dir.path().join("aa")).unwrap();
    std::fs::write(dir.path().join("aa/clip.mp4"), &bytes).unwrap();
    for id in [ATTACHMENT_ID, LOCKED_ID] {
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
            VALUES ($1, $2, 'video/mp4', $3, 'aa/clip.mp4')",
        )
        .bind(id)
        .bind(format!("{id:0<64}"))
        .bind(bytes.len() as i64)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO vault_spaces (space_id, descriptor, epoch) VALUES ($1, $2, 1)")
        .bind("s".repeat(32))
        .bind(vec![0u8; 131])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO held_attachments (attachment_id, vault_space_id) VALUES ($1, $2)")
        .bind(LOCKED_ID)
        .bind("s".repeat(32))
        .execute(&pool)
        .await
        .unwrap();
    let sessions: &'static Sessions = Box::leak(Box::new(Sessions::default()));
    let server = LocalMediaServer::bind(sessions, pool, dir.path().to_path_buf())
        .await
        .unwrap();
    Served {
        server,
        bytes,
        _dir: dir,
    }
}

async fn held(legacy: bool) -> Held {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    let seeded = world.seed_space(PLAIN_SPACE_ID, 1_000).await;
    let file = seeded
        .files
        .iter()
        .find(|file| file.attachment_id == seeded.shared_attachment_id)
        .unwrap();
    let (attachment_id, bytes) = (file.attachment_id.clone(), file.bytes.clone());
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();
    let vault_space_id = only_vault_space(&world).await;
    if legacy {
        let mut conn = world.pool.acquire().await.unwrap();
        crate::vault_locks::simulate_legacy_hold(&mut conn, &attachment_id, &vault_space_id)
            .await
            .unwrap();
        drop(conn);
        std::fs::remove_file(world.attachment_file(&file.relpath)).unwrap();
        crate::commands::spaces::protect::finish_after_commit(&world.pool, &world.dirs, &|_| {})
            .await
            .unwrap();
    }
    let sessions: &'static Sessions = Box::leak(Box::new(Sessions::default()));
    let server =
        LocalMediaServer::bind(sessions, world.pool.clone(), world.dirs.attachments.clone())
            .await
            .unwrap();
    Held {
        served: Served {
            server,
            bytes,
            _dir: dir,
        },
        sessions,
        world,
        vault_space_id,
        attachment_id,
    }
}

impl Held {
    async fn unlock(&self) {
        unlock_space(
            self.sessions,
            &self.world.pool,
            &self.vault_space_id,
            VAULT_PASSWORD,
        )
        .await
        .unwrap();
    }
}

struct Answer {
    status: u16,
    headers: String,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }
}

impl Served {
    fn port(&self) -> u16 {
        self.server.base_url().rsplit_once("/a/").unwrap().0["http://127.0.0.1:".len()..]
            .parse()
            .unwrap()
    }

    fn path_for(&self, id: &str) -> String {
        let base = self.server.base_url();
        format!("/a/{}/{id}", base.rsplit_once("/a/").unwrap().1)
    }

    async fn ask(&self, method: &str, path: &str, host: &str, range: Option<&str>) -> Answer {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port()))
            .await
            .unwrap();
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
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        Answer {
            status,
            headers: head,
            body: raw[split + 4..].to_vec(),
        }
    }

    async fn get(&self, id: &str, range: Option<&str>) -> Answer {
        let host = format!("127.0.0.1:{}", self.port());
        self.ask("GET", &self.path_for(id), &host, range).await
    }
}

#[tokio::test]
async fn serves_the_whole_file_with_its_type_and_length() {
    let served = served().await;
    let answer = served.get(ATTACHMENT_ID, None).await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("video/mp4"));
    assert_eq!(answer.header("accept-ranges"), Some("bytes"));
    assert_eq!(answer.header("access-control-allow-origin"), Some("*"));
    assert_eq!(answer.body, served.bytes);
}

#[tokio::test]
async fn serves_a_closed_range_from_the_middle() {
    let served = served().await;
    let answer = served.get(ATTACHMENT_ID, Some("bytes=300000-300999")).await;
    assert_eq!(answer.status, 206);
    assert_eq!(
        answer.header("content-range"),
        Some("bytes 300000-300999/700000")
    );
    assert_eq!(answer.body, served.bytes[300_000..301_000]);
}

#[tokio::test]
async fn serves_an_open_ended_range_past_one_chunk_to_the_end() {
    let served = served().await;
    let answer = served.get(ATTACHMENT_ID, Some("bytes=100-")).await;
    assert_eq!(answer.status, 206);
    assert_eq!(answer.header("content-length"), Some("699900"));
    assert_eq!(answer.body, served.bytes[100..]);
}

#[tokio::test]
async fn serves_a_suffix_range_for_a_trailing_index() {
    let served = served().await;
    let answer = served.get(ATTACHMENT_ID, Some("bytes=-4096")).await;
    assert_eq!(answer.status, 206);
    assert_eq!(answer.body, served.bytes[700_000 - 4096..]);
}

#[tokio::test]
async fn refuses_a_range_past_the_end() {
    let served = served().await;
    let answer = served.get(ATTACHMENT_ID, Some("bytes=900000-")).await;
    assert_eq!(answer.status, 416);
    assert_eq!(answer.header("content-range"), Some("bytes */700000"));
    assert!(answer.body.is_empty());
}

#[tokio::test]
async fn head_reports_the_length_without_a_body() {
    let served = served().await;
    let host = format!("127.0.0.1:{}", served.port());
    let answer = served
        .ask("HEAD", &served.path_for(ATTACHMENT_ID), &host, None)
        .await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-length"), Some("700000"));
    assert!(answer.body.is_empty());
}

#[tokio::test]
async fn refuses_an_unknown_token_and_a_foreign_host() {
    let served = served().await;
    let host = format!("127.0.0.1:{}", served.port());
    let wrong_token = served
        .ask(
            "GET",
            &format!("/a/{}/{ATTACHMENT_ID}", "0".repeat(32)),
            &host,
            None,
        )
        .await;
    assert_eq!(wrong_token.status, 404);
    let rebound = served
        .ask(
            "GET",
            &served.path_for(ATTACHMENT_ID),
            "evil.example:80",
            None,
        )
        .await;
    assert_eq!(rebound.status, 403);
}

#[tokio::test]
async fn never_serves_an_attachment_held_by_a_vault_space() {
    let served = served().await;
    let answer = served.get(LOCKED_ID, None).await;
    assert_eq!(answer.status, 423);
    assert!(answer.body.len() < 100);
}

#[tokio::test]
async fn unknown_and_malformed_attachment_ids_are_not_found() {
    let served = served().await;
    assert_eq!(served.get("ffff", None).await.status, 404);
    assert_eq!(served.get("../etc/passwd", None).await.status, 404);
}

#[tokio::test]
async fn a_held_attachment_is_locked_until_its_vault_opens_then_streams_ranges() {
    let held = held(true).await;
    let id = &held.attachment_id;
    assert_eq!(held.served.get(id, None).await.status, 423);

    held.unlock().await;
    let bytes = &held.served.bytes;
    let whole = held.served.get(id, None).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.header("accept-ranges"), Some("bytes"));
    assert_eq!(&whole.body, bytes);

    let range = held.served.get(id, Some("bytes=10-29")).await;
    assert_eq!(range.status, 206);
    assert_eq!(
        range.header("content-range"),
        Some(format!("bytes 10-29/{}", bytes.len()).as_str())
    );
    assert_eq!(range.body, bytes[10..30]);

    let host = format!("127.0.0.1:{}", held.served.port());
    let head = held
        .served
        .ask("HEAD", &held.served.path_for(id), &host, None)
        .await;
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());

    held.sessions.release(&held.vault_space_id);
    assert_eq!(held.served.get(id, None).await.status, 423);
}

#[tokio::test]
async fn a_plain_twin_streams_while_its_protected_copy_is_locked() {
    let twin = held(false).await;
    let whole = twin.served.get(&twin.attachment_id, None).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.body, twin.served.bytes);
    let part = twin
        .served
        .get(&twin.attachment_id, Some("bytes=10-29"))
        .await;
    assert_eq!(part.status, 206);
    assert_eq!(part.body, twin.served.bytes[10..30]);
}
