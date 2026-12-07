use sqlx::Row;
use tokio::io::{AsyncRead, AsyncWrite};

use super::context::{PeerIdentity, SyncContext};
use super::files::{open_regular_for_reading, resolve_inside};
use super::manifest::build_page;
use super::receive_files::MAX_TRANSFER_FILE_BYTES;
use super::transfer::{send_blob, send_blob_from, Source};
use crate::sync::protocol::{
    AckEntry, BlobKey, Formats, Frame, FrameIo, HelloFrame, ManifestScope, ProtocolError,
    WireVersion, CHUNK_BYTES, MAX_ACK_ENTRIES, MAX_NEED_ITEMS, PROTOCOL_VERSION,
};
use crate::sync::versions::{commit_dirty, load_bundle, record_peer_acknowledged};
use crate::vault_files;

const MAX_THUMBNAIL_BYTES: u64 = 16 * 1024 * 1024;

pub async fn local_hello(ctx: &SyncContext) -> HelloFrame {
    let required =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM vault_format_requirements)")
            .fetch_one(&ctx.pool)
            .await
            .unwrap_or(true);
    HelloFrame {
        protocol: PROTOCOL_VERSION,
        device_id: ctx.device.as_str().to_string(),
        formats: ctx.formats.clone(),
        chunk_bytes: CHUNK_BYTES as u32,
        profile: ctx.profile.clone(),
        space_dashboard_visibility: true,
        automatic_spaces: true,
        protected_automatic_spaces: true,
        requires_private_membership: required,
    }
}

pub async fn check_hello(
    ctx: &SyncContext,
    peer: &PeerIdentity,
    hello: &HelloFrame,
) -> Result<(), ProtocolError> {
    if hello.protocol != PROTOCOL_VERSION {
        return Err(ProtocolError::Unsupported(format!(
            "the other device speaks sync protocol {}, this app speaks {PROTOCOL_VERSION}",
            hello.protocol
        )));
    }
    if hello.formats != ctx.formats {
        return Err(ProtocolError::Unsupported(
            "the other device uses different data formats; update both apps to the same version"
                .to_string(),
        ));
    }
    if hello.device_id != peer.device.as_str() {
        return Err(ProtocolError::Malformed(
            "the hello names a different device than the one that authenticated".to_string(),
        ));
    }
    if peer.device == ctx.device {
        return Err(ProtocolError::SameDevice);
    }
    check_private_membership_compatibility(ctx, hello.protected_automatic_spaces).await?;
    check_automatic_spaces_compatibility(ctx, hello.automatic_spaces).await?;
    check_dashboard_compatibility(ctx, hello.space_dashboard_visibility).await
}

pub async fn check_private_membership_compatibility(
    ctx: &SyncContext,
    supported: bool,
) -> Result<(), ProtocolError> {
    if !supported {
        let required: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM vault_format_requirements)")
                .fetch_one(&ctx.pool)
                .await?;
        if required {
            return Err(ProtocolError::Unsupported("This library uses a newer sealed profile format. Update the other device before syncing.".into()));
        }
    }
    Ok(())
}

pub async fn check_automatic_spaces_compatibility(
    ctx: &SyncContext,
    supported: bool,
) -> Result<(), ProtocolError> {
    if !supported {
        let automatic: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spaces WHERE is_automatic)
                 OR EXISTS(SELECT 1 FROM sync_version_payloads p
                   JOIN sync_versions v ON v.version_id = p.version_id
                   WHERE v.resource_kind = 'memory' AND CASE WHEN json_valid(CAST(p.payload AS TEXT))
                     THEN COALESCE(json_array_length(CAST(p.payload AS TEXT), '$.body.space_removals'), 0) > 0
                     ELSE 0 END)")
                .fetch_one(&ctx.pool)
                .await?;
        if automatic {
            return Err(ProtocolError::Unsupported(
                "Automatic space data is stored on this device. Update the other device before syncing.".into(),
            ));
        }
    }
    Ok(())
}

pub async fn check_dashboard_compatibility(
    ctx: &SyncContext,
    supported: bool,
) -> Result<(), ProtocolError> {
    if !supported {
        let hidden: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM spaces WHERE hide_from_dashboard = 1)",
        )
        .fetch_one(&ctx.pool)
        .await?;
        if hidden {
            return Err(ProtocolError::Unsupported(
                "A space is hidden from the dashboard. Update the other device before syncing."
                    .into(),
            ));
        }
    }
    Ok(())
}

pub async fn serve<R, W>(
    ctx: &SyncContext,
    peer: &PeerIdentity,
    io: &mut FrameIo<R, W>,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let outcome = serve_requests(ctx, peer, io).await;
    if let Err(error) = &outcome {
        if !matches!(error, ProtocolError::Io(_) | ProtocolError::Timeout) {
            let _ = io
                .send(&Frame::Fault {
                    code: "refused".to_string(),
                    message: error.to_string(),
                })
                .await;
        }
    }
    outcome
}

async fn serve_requests<R, W>(
    ctx: &SyncContext,
    peer: &PeerIdentity,
    io: &mut FrameIo<R, W>,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let (supported, automatic_supported, private_supported) = match io.receive_frame().await? {
        Frame::Hello(hello) => {
            check_hello(ctx, peer, &hello).await?;
            (
                hello.space_dashboard_visibility,
                hello.automatic_spaces,
                hello.protected_automatic_spaces,
            )
        }
        _ => return Err(ProtocolError::Unexpected("a hello")),
    };
    io.send(&Frame::Hello(local_hello(ctx).await)).await?;
    let mut ancestry: Option<super::ancestry_provider::AncestryCursor> = None;
    loop {
        let request = if let Some(cursor) = &ancestry {
            tokio::time::timeout(cursor.remaining(), io.receive_frame())
                .await
                .map_err(|_| ProtocolError::Timeout)??
        } else {
            io.receive_frame().await?
        };
        check_private_membership_compatibility(ctx, private_supported).await?;
        check_dashboard_compatibility(ctx, supported).await?;
        check_automatic_spaces_compatibility(ctx, automatic_supported).await?;
        match request {
            Frame::ManifestRequest {
                scope,
                after,
                limit,
            } => send_manifest_page(ctx, io, scope, after, limit).await?,
            Frame::NeedAncestry(request) => {
                let page = super::ancestry_provider::page(ctx, &mut ancestry, request).await?;
                io.send(&page).await?;
            }
            Frame::CancelAncestry { continuation } => {
                ancestry
                    .as_ref()
                    .ok_or_else(|| ProtocolError::Malformed("no ancestry cursor".into()))?
                    .cancel(&continuation)?;
                ancestry = None;
                io.send(&Frame::AncestryCancelled).await?;
            }
            Frame::NeedVersions { version_ids } => send_versions(ctx, io, version_ids).await?,
            Frame::NeedBlobs { items } => send_blobs(ctx, io, items).await?,
            Frame::NeedBlobFrom {
                key,
                from_chunk,
                prefix_sha256,
            } => send_blob_resumed(ctx, io, key, from_chunk, &prefix_sha256).await?,
            Frame::ApplyAck { entries } => record_acks(ctx, peer, io, entries).await?,
            Frame::Bye => return Ok(()),
            Frame::Fault { code, message } => {
                return Err(ProtocolError::PeerFault { code, message })
            }
            _ => return Err(ProtocolError::Unexpected("a request")),
        }
    }
}

async fn send_manifest_page<R, W>(
    ctx: &SyncContext,
    io: &mut FrameIo<R, W>,
    scope: ManifestScope,
    after: Option<String>,
    limit: u32,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    if scope == ManifestScope::Plain && after.is_none() {
        commit_dirty(&ctx.pool, &ctx.device)
            .await
            .map_err(|e| ProtocolError::Local(e.to_string()))?;
    }
    let page = build_page(&ctx.pool, scope, after.as_deref(), limit).await?;
    io.send(&Frame::ManifestPage {
        scope,
        entries: page.entries,
        next: page.next,
        requires_private_membership: local_hello(ctx).await.requires_private_membership,
    })
    .await
}

async fn send_versions<R, W>(
    ctx: &SyncContext,
    io: &mut FrameIo<R, W>,
    version_ids: Vec<String>,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    if version_ids.len() > MAX_NEED_ITEMS {
        return Err(ProtocolError::Limit(format!(
            "{} versions requested at once",
            version_ids.len()
        )));
    }
    ctx.faults
        .reached(super::context::FaultPoint::VersionsRequested)?;
    let mut conn = ctx.pool.acquire().await?;
    for version_id in version_ids {
        if !crate::sync::versions::is_version_id(&version_id) {
            return Err(ProtocolError::Malformed("bad version id".to_string()));
        }
        let bundle = load_bundle(&mut conn, &version_id)
            .await
            .map_err(|e| ProtocolError::Local(e.to_string()))?;
        let bundle = match bundle {
            Some(bundle)
                if !crate::vault_locks::is_sealed_resource(&mut *conn, &bundle.header.resource)
                    .await? =>
            {
                Some(bundle)
            }
            _ => None,
        };
        let servable = bundle.filter(|bundle| bundle.header.tombstone || bundle.payload.is_some());
        let Some(bundle) = servable else {
            io.send(&Frame::VersionUnavailable { version_id }).await?;
            continue;
        };
        if bundle.header.resource.kind.as_str() == "memory" {
            let pending: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM automatic_space_pending_receives WHERE memory_id = ?)",
            )
            .bind(&bundle.header.resource.id)
            .fetch_one(&mut *conn)
            .await?;
            if pending {
                io.send(&Frame::VersionUnavailable { version_id }).await?;
                continue;
            }
        }
        let payload = bundle.payload.unwrap_or_default();
        io.send(&Frame::VersionEnvelope {
            version: WireVersion::from_header(&bundle.header),
            payload_len: payload.len() as u64,
        })
        .await?;
        if !payload.is_empty() {
            send_blob(io, &BlobKey::Version(version_id), Source::Bytes(payload)).await?;
        }
    }
    Ok(())
}

async fn send_blobs<R, W>(
    ctx: &SyncContext,
    io: &mut FrameIo<R, W>,
    items: Vec<BlobKey>,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    if items.len() > MAX_NEED_ITEMS {
        return Err(ProtocolError::Limit(format!(
            "{} blobs requested at once",
            items.len()
        )));
    }
    for key in items {
        if !key.is_well_formed() || matches!(key, BlobKey::Version(_)) {
            return Err(ProtocolError::Malformed("bad blob key".to_string()));
        }
        match locate(ctx, &key).await? {
            Some(source) => send_blob(io, &key, source).await?,
            None => io.send(&Frame::BlobUnavailable { key }).await?,
        }
    }
    Ok(())
}

async fn send_blob_resumed<R, W>(
    ctx: &SyncContext,
    io: &mut FrameIo<R, W>,
    key: BlobKey,
    from_chunk: u32,
    prefix_sha256: &str,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let resumable = matches!(key, BlobKey::File(_) | BlobKey::Object(_));
    if !key.is_well_formed() || !resumable || !is_sha256_hex(prefix_sha256) {
        return Err(ProtocolError::Malformed(
            "bad request to resume a blob".to_string(),
        ));
    }
    match locate(ctx, &key).await? {
        Some(source) => send_blob_from(io, &key, source, from_chunk, prefix_sha256).await,
        None => io.send(&Frame::BlobUnavailable { key }).await,
    }
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

async fn locate(ctx: &SyncContext, key: &BlobKey) -> Result<Option<Source>, ProtocolError> {
    match key {
        BlobKey::Version(_) => Ok(None),
        BlobKey::Sealed(id) => {
            let bytes: Option<Vec<u8>> =
                sqlx::query_scalar("SELECT bytes FROM vault_blobs WHERE blob_id = $1")
                    .bind(id)
                    .fetch_optional(&ctx.pool)
                    .await?;
            Ok(bytes.map(Source::Bytes))
        }
        BlobKey::Object(id) => locate_object(ctx, id).await,
        BlobKey::File(hash) => locate_file(ctx, hash).await,
        BlobKey::Thumbnail(hash) => locate_thumbnail(ctx, hash).await,
    }
}

async fn locate_object(ctx: &SyncContext, id: &str) -> Result<Option<Source>, ProtocolError> {
    let row = sqlx::query(
        "SELECT ciphertext_len, ciphertext_sha256 FROM vault_objects WHERE object_id = $1",
    )
    .bind(id)
    .fetch_optional(&ctx.pool)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let len = row.get::<i64, _>("ciphertext_len") as u64;
    let relpath = vault_files::object_relpath(id).map_err(ProtocolError::Local)?;
    let Ok(path) = resolve_inside(&ctx.attachments, &relpath) else {
        return Ok(None);
    };
    if !super::files::file_exists_with_len(&path, len).await {
        return Ok(None);
    }
    Ok(Some(Source::File {
        path,
        len,
        sha256: row.get("ciphertext_sha256"),
    }))
}

async fn locate_file(ctx: &SyncContext, hash: &str) -> Result<Option<Source>, ProtocolError> {
    let row =
        sqlx::query("SELECT storage_relpath, byte_size FROM attachments WHERE content_hash = $1")
            .bind(hash)
            .fetch_optional(&ctx.pool)
            .await?;
    let Some(row) = row else { return Ok(None) };
    let Ok(path) = resolve_inside(&ctx.attachments, &row.get::<String, _>("storage_relpath"))
    else {
        return Ok(None);
    };
    let len = row.get::<i64, _>("byte_size").max(0) as u64;
    if len > MAX_TRANSFER_FILE_BYTES || !super::files::file_exists_with_len(&path, len).await {
        return Ok(None);
    }
    Ok(Some(Source::File {
        path,
        len,
        sha256: hash.to_string(),
    }))
}

async fn locate_thumbnail(ctx: &SyncContext, hash: &str) -> Result<Option<Source>, ProtocolError> {
    let row: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT t.attachment_id, t.storage_relpath, t.content_sha256 FROM attachment_thumbs t
         JOIN attachments a ON a.id = t.attachment_id WHERE a.content_hash = $1",
    )
    .bind(hash)
    .fetch_optional(&ctx.pool)
    .await?;
    let Some((attachment_id, relpath, recorded)) = row else {
        return Ok(None);
    };
    let Ok(path) = resolve_inside(&ctx.attachments, &relpath) else {
        return Ok(None);
    };
    let Ok(mut file) = open_regular_for_reading(&path).await else {
        return Ok(None);
    };
    if file.metadata().await?.len() > MAX_THUMBNAIL_BYTES {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut file, &mut bytes).await?;
    let sha256 = match recorded {
        Some(recorded) => recorded,
        None => record_first_hash(ctx, &attachment_id, &bytes).await?,
    };
    Ok(Some(Source::Recorded { bytes, sha256 }))
}

async fn record_first_hash(
    ctx: &SyncContext,
    attachment_id: &str,
    bytes: &[u8],
) -> Result<String, ProtocolError> {
    let sha256 = crate::thumbnail_hash::of_bytes(bytes);
    sqlx::query(
        "UPDATE attachment_thumbs SET content_sha256 = $2
         WHERE attachment_id = $1 AND content_sha256 IS NULL",
    )
    .bind(attachment_id)
    .bind(&sha256)
    .execute(&ctx.pool)
    .await?;
    let recorded: Option<String> =
        sqlx::query_scalar("SELECT content_sha256 FROM attachment_thumbs WHERE attachment_id = $1")
            .bind(attachment_id)
            .fetch_optional(&ctx.pool)
            .await?;
    Ok(recorded.unwrap_or(sha256))
}

async fn record_acks<R, W>(
    ctx: &SyncContext,
    peer: &PeerIdentity,
    io: &mut FrameIo<R, W>,
    entries: Vec<AckEntry>,
) -> Result<(), ProtocolError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    if entries.len() > MAX_ACK_ENTRIES {
        return Err(ProtocolError::Limit(format!(
            "{} acknowledgements at once",
            entries.len()
        )));
    }
    let mut tx = ctx.pool.begin_with("BEGIN IMMEDIATE").await?;
    let (mut recorded, mut refused) = (0u32, 0u32);
    for entry in entries {
        if !entry.key.is_well_formed() {
            refused += 1;
            continue;
        }
        match &entry.key {
            BlobKey::Version(version_id) => {
                match record_peer_acknowledged(&mut tx, &peer.device, version_id).await {
                    Ok(()) => recorded += 1,
                    Err(_) => refused += 1,
                }
            }
            _ => recorded += 1,
        }
    }
    tx.commit().await?;
    io.send(&Frame::AckRecorded { recorded, refused }).await
}
