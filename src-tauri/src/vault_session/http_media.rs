use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use zeroize::Zeroizing;

use super::error::{SessionError, SessionResult};
use super::media::{Delivery, MediaContext, MediaSlice};
use super::session::{SessionEpoch, Sessions};

const MAX_HEAD_BYTES: usize = 16 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(100);
const BODY_CHUNK: usize = 64 * 1024;
pub(crate) const LOOPBACK: &str = "127.0.0.1";

#[derive(Default)]
struct Grants {
    by_token: HashMap<String, (String, SessionEpoch)>,
    by_session: HashMap<(String, u64), String>,
}

pub struct MediaServer {
    port: u16,
    sessions: &'static Sessions,
    attachments_dir: PathBuf,
    grants: Mutex<Grants>,
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) host: Option<String>,
    pub(crate) range: Option<String>,
}

type StillOpen = Box<dyn Fn() -> bool + Send + Sync>;

pub(crate) struct Reply {
    status: u16,
    reason: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Zeroizing<Vec<u8>>,
}

impl MediaServer {
    pub async fn bind(
        sessions: &'static Sessions,
        attachments_dir: PathBuf,
    ) -> std::io::Result<Arc<Self>> {
        let listener = TcpListener::bind((LOOPBACK, 0)).await?;
        let server = Arc::new(Self {
            port: listener.local_addr()?.port(),
            sessions,
            attachments_dir,
            grants: Mutex::new(Grants::default()),
        });
        let accepting = Arc::clone(&server);
        tauri::async_runtime::spawn(async move { accepting.accept_forever(listener).await });
        Ok(server)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn url_for(
        &self,
        space_id: &str,
        epoch: Option<u64>,
        media_id: &str,
    ) -> SessionResult<String> {
        let session = self.sessions.get(space_id, epoch.map(SessionEpoch))?;
        session.ensure_open()?;
        if !session.owns_media(media_id) {
            return Err(SessionError::NotFound("media"));
        }
        let token = self.token_for(space_id, session.epoch);
        Ok(format!(
            "http://{LOOPBACK}:{}/m/{token}/{media_id}",
            self.port
        ))
    }

    fn token_for(&self, space_id: &str, epoch: SessionEpoch) -> String {
        let mut grants = self.grants.lock().unwrap_or_else(|e| e.into_inner());
        let key = (space_id.to_string(), epoch.0);
        if let Some(token) = grants.by_session.get(&key) {
            return token.clone();
        }
        let live: Vec<(String, u64)> = grants
            .by_session
            .keys()
            .filter(|(space, held)| {
                space == space_id && !self.sessions.is_current(space, SessionEpoch(*held))
            })
            .cloned()
            .collect();
        for stale in live {
            if let Some(token) = grants.by_session.remove(&stale) {
                grants.by_token.remove(&token);
            }
        }
        let mut bytes = [0u8; 16];
        rand::fill(&mut bytes);
        let token = hex::encode(bytes);
        grants
            .by_token
            .insert(token.clone(), (space_id.to_string(), epoch));
        grants.by_session.insert(key, token.clone());
        token
    }

    fn grant_of(&self, token: &str) -> Option<(String, SessionEpoch)> {
        self.grants
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_token
            .get(token)
            .cloned()
    }

    async fn accept_forever(self: Arc<Self>, listener: TcpListener) {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(ACCEPT_RETRY_DELAY).await;
                continue;
            };
            let connection = Arc::clone(&self);
            tauri::async_runtime::spawn(async move { connection.serve(stream).await });
        }
    }

    async fn serve(self: Arc<Self>, mut stream: TcpStream) {
        let (reply, still_open) =
            match tokio::time::timeout(HEAD_TIMEOUT, read_request(&mut stream)).await {
                Ok(Some(request)) => self.answer(&request).await,
                _ => (plain(400, "Bad Request"), None),
            };
        let still_open = still_open.unwrap_or_else(|| Box::new(|| true));
        let sending = write_reply_while(&mut stream, reply, still_open);
        if let Ok(Ok(())) = tokio::time::timeout(WRITE_TIMEOUT, sending).await {
            let _ = stream.shutdown().await;
        }
    }

    async fn answer(&self, request: &Request) -> (Reply, Option<StillOpen>) {
        let mut budget = request.range.is_some().then(|| {
            crate::diagnostics::budgets::BudgetGuard::start(
                crate::diagnostics::budgets::Operation::AttachmentRange,
            )
        });
        let (reply, still_open) = self.answer_inner(request).await;
        if let Some(budget) = &mut budget {
            let bytes = reply
                .headers
                .iter()
                .find(|(name, _)| *name == "Content-Length")
                .and_then(|(_, value)| value.parse().ok())
                .unwrap_or(reply.body.len());
            budget.set_bytes(bytes);
        }
        (reply, still_open)
    }

    async fn answer_inner(&self, request: &Request) -> (Reply, Option<StillOpen>) {
        if request.host.as_deref() != Some(&format!("{LOOPBACK}:{}", self.port)) {
            return (plain(403, "Forbidden"), None);
        }
        if request.method == "OPTIONS" {
            return (preflight(), None);
        }
        let head_only = request.method == "HEAD";
        if request.method != "GET" && !head_only {
            return (plain(405, "Method Not Allowed"), None);
        }
        let Some((token, media_id)) = request
            .path
            .strip_prefix("/m/")
            .and_then(|rest| rest.split_once('/'))
        else {
            return (plain(404, "Not Found"), None);
        };
        let Some((space_id, epoch)) = self.grant_of(token) else {
            return (plain(404, "Not Found"), None);
        };
        let Ok(session) = self.sessions.get(&space_id, Some(epoch)) else {
            return (plain(410, "Gone"), None);
        };
        let reply = self.media_of(&session, media_id, request, head_only).await;
        (reply, Some(Box::new(session.still_open())))
    }

    async fn media_of(
        &self,
        session: &Arc<super::Session>,
        media_id: &str,
        request: &Request,
        head_only: bool,
    ) -> Reply {
        let context = MediaContext {
            attachments_dir: &self.attachments_dir,
        };
        let slice = match session
            .read_media(&context, media_id, request.range.as_deref())
            .await
        {
            Ok(slice) => slice,
            Err(SessionError::NotFound(_)) => return plain(404, "Not Found"),
            Err(SessionError::Stale | SessionError::Locked) => return plain(410, "Gone"),
            Err(error) => {
                log::warn!("[vault_media] request failed: {error}");
                return plain(500, "Internal Server Error");
            }
        };
        if !self.sessions.is_current(session.space_id(), session.epoch) {
            return plain(410, "Gone");
        }
        media_reply(slice, head_only)
    }
}

pub(crate) async fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if buffer.len() > MAX_HEAD_BYTES {
            return None;
        }
    }
    let text = String::from_utf8(buffer).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let mut request = Request {
        method,
        path,
        host: None,
        range: None,
    };
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => request.host = Some(value.trim().to_string()),
            "range" => request.range = Some(value.trim().to_string()),
            _ => {}
        }
    }
    Some(request)
}

fn cors() -> Vec<(&'static str, String)> {
    vec![
        ("Access-Control-Allow-Origin", "*".to_string()),
        (
            "Access-Control-Expose-Headers",
            "content-range, accept-ranges, content-length, content-type".to_string(),
        ),
        ("Cache-Control", "no-store".to_string()),
    ]
}

pub(crate) fn plain(status: u16, reason: &'static str) -> Reply {
    let mut headers = cors();
    headers.push(("Content-Type", "text/plain".to_string()));
    Reply {
        status,
        reason,
        headers,
        body: Zeroizing::new(reason.as_bytes().to_vec()),
    }
}

pub(crate) fn preflight() -> Reply {
    let mut headers = cors();
    headers.push((
        "Access-Control-Allow-Methods",
        "GET, HEAD, OPTIONS".to_string(),
    ));
    headers.push(("Access-Control-Allow-Headers", "range".to_string()));
    Reply {
        status: 204,
        reason: "No Content",
        headers,
        body: Zeroizing::new(Vec::new()),
    }
}

pub(crate) fn media_reply(slice: MediaSlice, head_only: bool) -> Reply {
    let mut headers = cors();
    headers.push(("Content-Type", slice.mime_type.clone()));
    headers.push(("Accept-Ranges", "bytes".to_string()));
    let (status, reason) = match slice.delivery {
        Delivery::Whole => (200, "OK"),
        Delivery::Partial { start, end } => {
            headers.push((
                "Content-Range",
                format!("bytes {start}-{end}/{}", slice.total),
            ));
            (206, "Partial Content")
        }
        Delivery::Unsatisfiable => {
            headers.push(("Content-Range", format!("bytes */{}", slice.total)));
            (416, "Range Not Satisfiable")
        }
    };
    headers.push(("Content-Length", slice.bytes.len().to_string()));
    Reply {
        status,
        reason,
        headers,
        body: if head_only {
            Zeroizing::new(Vec::new())
        } else {
            slice.bytes
        },
    }
}

pub(crate) async fn write_reply(stream: &mut TcpStream, reply: Reply) -> std::io::Result<()> {
    write_reply_while(stream, reply, || true).await
}

pub(crate) async fn write_reply_while(
    stream: &mut TcpStream,
    mut reply: Reply,
    still_open: impl Fn() -> bool,
) -> std::io::Result<()> {
    if !reply
        .headers
        .iter()
        .any(|(name, _)| *name == "Content-Length")
    {
        reply
            .headers
            .push(("Content-Length", reply.body.len().to_string()));
    }
    let mut head = format!("HTTP/1.1 {} {}\r\n", reply.status, reply.reason);
    for (name, value) in &reply.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await?;
    for chunk in reply.body.chunks(BODY_CHUNK) {
        if !still_open() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "the space locked while its media was being sent",
            ));
        }
        stream.write_all(chunk).await?;
    }
    stream.flush().await
}
