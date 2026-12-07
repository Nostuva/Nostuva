use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sqlx::SqlitePool;
use tauri::AppHandle;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::byte_range::{parse_range, RangeOutcome};
use crate::commands::ingest::attachment_info;
use crate::db;
use crate::vault_locks::{route_attachment, Route, LOCKED_MESSAGE};
use crate::vault_session::{
    media_reply, plain, preflight, read_request, write_reply, write_reply_while, MediaContext,
    Reply, Request, Session, SessionError, Sessions, LOOPBACK, SESSIONS,
};

const CHUNK_BYTES: usize = 256 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const CHUNK_WRITE_TIMEOUT: Duration = Duration::from_secs(60);
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(100);

pub struct LocalMediaServer {
    port: u16,
    token: String,
    sessions: &'static Sessions,
    pool: SqlitePool,
    attachments_dir: PathBuf,
}

struct Found {
    path: PathBuf,
    mime_type: String,
}

enum Located {
    File(Found),
    Vault {
        session: Arc<Session>,
        media_id: String,
    },
}

impl LocalMediaServer {
    pub async fn bind(
        sessions: &'static Sessions,
        pool: SqlitePool,
        attachments_dir: PathBuf,
    ) -> std::io::Result<Arc<Self>> {
        let listener = std::net::TcpListener::bind((LOOPBACK, 0))?;
        listener.set_nonblocking(true)?;
        let mut secret = [0u8; 16];
        rand::fill(&mut secret);
        let server = Arc::new(Self {
            port: listener.local_addr()?.port(),
            token: hex::encode(secret),
            sessions,
            pool,
            attachments_dir,
        });
        let accepting = Arc::clone(&server);
        tauri::async_runtime::spawn(async move {
            if let Ok(listener) = TcpListener::from_std(listener) {
                accepting.accept_forever(listener).await;
            }
        });
        Ok(server)
    }

    pub fn base_url(&self) -> String {
        format!("http://{LOOPBACK}:{}/a/{}", self.port, self.token)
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
        let request = tokio::time::timeout(HEAD_TIMEOUT, read_request(&mut stream)).await;
        let sent = match request {
            Ok(Some(request)) => self.answer(&mut stream, &request).await,
            _ => write_reply(&mut stream, plain(400, "Bad Request")).await,
        };
        if sent.is_ok() {
            let _ = stream.shutdown().await;
        }
    }

    async fn answer(&self, stream: &mut TcpStream, request: &Request) -> std::io::Result<()> {
        if request.host.as_deref() != Some(&format!("{LOOPBACK}:{}", self.port)) {
            return write_reply(stream, plain(403, "Forbidden")).await;
        }
        if request.method == "OPTIONS" {
            return write_reply(stream, preflight()).await;
        }
        let head_only = request.method == "HEAD";
        if request.method != "GET" && !head_only {
            return write_reply(stream, plain(405, "Method Not Allowed")).await;
        }
        let Some(attachment_id) = self.attachment_of(&request.path) else {
            return write_reply(stream, plain(404, "Not Found")).await;
        };
        match self.locate(attachment_id).await {
            Ok(Located::File(found)) => {
                send_file(
                    stream,
                    &found.path,
                    &found.mime_type,
                    request.range.as_deref(),
                    head_only,
                )
                .await
            }
            Ok(Located::Vault { session, media_id }) => {
                let reply = self
                    .vault_reply(&session, &media_id, request.range.as_deref(), head_only)
                    .await;
                let still_open = session.still_open();
                drop(session);
                write_reply_while(stream, reply, still_open).await
            }
            Err(refusal) => write_reply(stream, refusal).await,
        }
    }

    async fn vault_reply(
        &self,
        session: &Arc<Session>,
        media_id: &str,
        range: Option<&str>,
        head_only: bool,
    ) -> Reply {
        let context = MediaContext {
            attachments_dir: &self.attachments_dir,
        };
        match session.read_media(&context, media_id, range).await {
            Ok(slice) => media_reply(slice, head_only),
            Err(SessionError::NotFound(_)) => plain(404, "Not Found"),
            Err(SessionError::Stale | SessionError::Locked) => plain(423, "Locked"),
            Err(error) => {
                log::warn!("[local_media] vault read failed: {error}");
                plain(500, "Internal Server Error")
            }
        }
    }

    fn attachment_of<'a>(&self, path: &'a str) -> Option<&'a str> {
        let rest = path.strip_prefix("/a/")?;
        let (token, id) = rest.split_once('/')?;
        let id = id.split('?').next().unwrap_or("");
        let known = token == self.token;
        (known && !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit())).then_some(id)
    }

    async fn locate(&self, attachment_id: &str) -> Result<Located, Reply> {
        match route_attachment(&self.pool, self.sessions, attachment_id, false).await {
            Ok(Route::Plain) => {}
            Ok(Route::Locked) => return Err(plain(423, "Locked")),
            Ok(Route::Vault { session, media_id }) => {
                return Ok(Located::Vault { session, media_id });
            }
            Err(error) => {
                log::warn!("[local_media] route failed: {error}");
                return Err(plain(500, "Internal Server Error"));
            }
        }
        match attachment_info(&self.pool, &self.attachments_dir, attachment_id).await {
            Ok((path, mime_type)) => Ok(Located::File(Found { path, mime_type })),
            Err(error) if error == LOCKED_MESSAGE => Err(plain(423, "Locked")),
            Err(error) => {
                log::warn!("[local_media] no attachment {attachment_id}: {error}");
                Err(plain(404, "Not Found"))
            }
        }
    }
}

async fn send_file(
    stream: &mut TcpStream,
    path: &Path,
    mime_type: &str,
    range: Option<&str>,
    head_only: bool,
) -> std::io::Result<()> {
    let Ok(mut file) = File::open(path).await else {
        return write_reply(stream, plain(404, "Not Found")).await;
    };
    let total = file.metadata().await?.len() as usize;
    let (status, start, length, content_range) = match parse_range(range, total) {
        RangeOutcome::Whole => ("200 OK", 0, total, None),
        RangeOutcome::Partial { start, end } => (
            "206 Partial Content",
            start,
            end - start + 1,
            Some(format!("bytes {start}-{end}/{total}")),
        ),
        RangeOutcome::Unsatisfiable => (
            "416 Range Not Satisfiable",
            0,
            0,
            Some(format!("bytes */{total}")),
        ),
    };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime_type}\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: content-range, accept-ranges, content-length, content-type\r\nCache-Control: no-store\r\nConnection: close\r\n"
    );
    if let Some(content_range) = content_range {
        head.push_str(&format!("Content-Range: {content_range}\r\n"));
    }
    head.push_str("\r\n");
    write_within(stream, head.as_bytes()).await?;
    if head_only || length == 0 {
        return Ok(());
    }
    file.seek(SeekFrom::Start(start as u64)).await?;
    let mut remaining = length;
    let mut chunk = vec![0u8; CHUNK_BYTES.min(length)];
    while remaining > 0 {
        let wanted = remaining.min(chunk.len());
        let read = file.read(&mut chunk[..wanted]).await?;
        if read == 0 {
            break;
        }
        write_within(stream, &chunk[..read]).await?;
        remaining -= read;
    }
    Ok(())
}

async fn write_within(stream: &mut TcpStream, bytes: &[u8]) -> std::io::Result<()> {
    tokio::time::timeout(CHUNK_WRITE_TIMEOUT, stream.write_all(bytes))
        .await
        .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()))
}

static SERVER: tokio::sync::OnceCell<Arc<LocalMediaServer>> = tokio::sync::OnceCell::const_new();

#[tauri::command]
pub async fn local_media_base_url(app: AppHandle) -> Result<String, String> {
    let server = SERVER
        .get_or_try_init(|| async {
            let pool = db::get_pool(&app)?;
            let attachments_dir = db::get_attachments_dir(&app)?;
            LocalMediaServer::bind(&SESSIONS, pool, attachments_dir)
                .await
                .map_err(|e| format!("Could not start the local media server: {e}"))
        })
        .await?;
    Ok(server.base_url())
}

#[cfg(test)]
mod tests;
