use std::collections::{BTreeSet, HashMap, HashSet};

use sqlx::{Row, SqlitePool};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

use super::context::{FaultPoint, OpenedBlob};
use super::durability::{require_full_synchronous, restore_synchronous};
use super::fetch::{Fetched, Wanted};
use super::files::{publish, resolve_inside};
use super::partial::remove_quietly;
use super::partial::ResumePoint;
use super::puller::{ManifestCursor, Pull};
use super::transfer::{receive_blob, Sink};
use crate::sync::protocol::{
    AckEntry, BlobKey, Frame, ManifestEntry, ManifestScope, ProtocolError, MAX_NEED_ITEMS,
};
use crate::vault::{
    inspect_blob, inspect_object_header, open_memory, open_profile, put_blob, put_descriptor,
    put_object_manifest, ObjectDigest, SpaceId, SpaceKeyDescriptor, Stored, UnlockedSpace,
    MAX_BLOB_LEN, OBJECT_HEADER_LEN,
};
use crate::vault_files;

const MAX_BATCH_BLOB_BYTES: u64 = 32 * 1024 * 1024;
const MAX_VAULT_OBJECT_BYTES: u64 = 1024 * 1024 * 1024 + 64 * 1024 * 1024;

struct WantedBlob {
    space_id: String,
    blob_id: String,
    len: u32,
}

struct WantedObject {
    space_id: String,
    object_id: String,
    len: u64,
    sha256: String,
}

impl<R, W> Pull<'_, R, W>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub(super) async fn pull_vault(&mut self) -> Result<BTreeSet<String>, ProtocolError> {
        let rejected_before = self.report.rejected.len();
        let mismatches_before = self.report.descriptor_mismatches.len();
        let mut owners: HashMap<String, String> = HashMap::new();
        let mut cursor = ManifestCursor::default();
        let mut blocked: HashSet<String> = sqlx::query_scalar("SELECT space_id FROM vault_retired")
            .fetch_all(&self.ctx.pool)
            .await?
            .into_iter()
            .collect();
        while !cursor.finished {
            let entries = self.next_page(ManifestScope::Vault, &mut cursor).await?;
            let mut blobs = Vec::new();
            let mut objects = Vec::new();
            for entry in entries {
                match entry {
                    ManifestEntry::Space {
                        space_id,
                        descriptor,
                        epoch,
                    } => {
                        owners.insert(format!("space {space_id}"), space_id.clone());
                        if !self.store_descriptor(&space_id, &descriptor, epoch).await? {
                            blocked.insert(space_id);
                        }
                    }
                    ManifestEntry::Blob {
                        space_id,
                        blob_id,
                        len,
                    } => {
                        owners.insert(format!("blob {blob_id}"), space_id.clone());
                        if blocked.contains(&space_id) {
                            continue;
                        }
                        blobs.push(WantedBlob {
                            space_id,
                            blob_id,
                            len,
                        });
                    }
                    ManifestEntry::Object {
                        space_id,
                        object_id,
                        len,
                        sha256,
                    } => {
                        owners.insert(format!("object {object_id}"), space_id.clone());
                        if blocked.contains(&space_id) {
                            continue;
                        }
                        objects.push(WantedObject {
                            space_id,
                            object_id,
                            len,
                            sha256,
                        });
                    }
                    ManifestEntry::Head { .. } => {
                        return Err(ProtocolError::Malformed(
                            "a plain entry in the vault manifest".to_string(),
                        ))
                    }
                }
            }
            self.receive_blobs(blobs).await?;
            self.receive_objects(objects).await?;
        }
        let rejected = self.report.rejected[rejected_before..]
            .iter()
            .map(|rejection| owners.get(&rejection.what).cloned().unwrap_or_default())
            .chain(
                self.report.descriptor_mismatches[mismatches_before..]
                    .iter()
                    .cloned(),
            )
            .collect();
        Ok(rejected)
    }

    async fn store_descriptor(
        &mut self,
        space_id: &str,
        descriptor_hex: &str,
        epoch: u32,
    ) -> Result<bool, ProtocolError> {
        let parsed = hex::decode(descriptor_hex)
            .map_err(|e| e.to_string())
            .and_then(|bytes| SpaceKeyDescriptor::decode(&bytes).map_err(|e| e.to_string()));
        let descriptor = match parsed {
            Ok(descriptor)
                if descriptor.space_id().to_hex() == space_id && descriptor.epoch() == epoch =>
            {
                descriptor
            }
            Ok(_) => {
                self.report.reject(
                    format!("space {space_id}"),
                    "the descriptor does not match its manifest entry",
                );
                return Ok(false);
            }
            Err(reason) => {
                self.report.reject(format!("space {space_id}"), reason);
                return Ok(false);
            }
        };
        let mut conn = self.ctx.pool.acquire().await?;
        let previous = require_full_synchronous(&mut conn).await?;
        let stored = put_descriptor(&mut conn, &descriptor).await;
        restore_synchronous(&mut conn, previous).await?;
        match stored {
            Ok(Stored::New) => {
                self.report.descriptors_stored += 1;
                Ok(true)
            }
            Ok(Stored::AlreadyHeld) => Ok(true),
            Err(error) => {
                self.report.descriptor_mismatches.push(space_id.to_string());
                self.report.reject(format!("space {space_id}"), error);
                Ok(false)
            }
        }
    }

    async fn receive_blobs(&mut self, offered: Vec<WantedBlob>) -> Result<(), ProtocolError> {
        let held =
            held_blob_ids(&self.ctx.pool, offered.iter().map(|b| b.blob_id.as_str())).await?;
        let wanted: Vec<WantedBlob> = offered
            .into_iter()
            .filter(|blob| !held.contains(&blob.blob_id))
            .filter(|blob| self.blob_fits(blob))
            .collect();
        let mut batch: Vec<WantedBlob> = Vec::new();
        let mut bytes = 0u64;
        for blob in wanted {
            if !batch.is_empty()
                && (batch.len() >= MAX_NEED_ITEMS.min(64)
                    || bytes + blob.len as u64 > MAX_BATCH_BLOB_BYTES)
            {
                self.fetch_blob_batch(std::mem::take(&mut batch)).await?;
                bytes = 0;
            }
            bytes += blob.len as u64;
            batch.push(blob);
        }
        if !batch.is_empty() {
            self.fetch_blob_batch(batch).await?;
        }
        Ok(())
    }

    fn blob_fits(&mut self, blob: &WantedBlob) -> bool {
        let fits = blob.len as usize <= MAX_BLOB_LEN && crate::vault::is_bucket(blob.len as usize);
        if !fits {
            self.report.reject(
                format!("blob {}", blob.blob_id),
                "announced length is not a padded bucket",
            );
        }
        fits
    }

    async fn fetch_blob_batch(&mut self, batch: Vec<WantedBlob>) -> Result<(), ProtocolError> {
        let items = batch
            .iter()
            .map(|b| BlobKey::Sealed(b.blob_id.clone()))
            .collect();
        self.report.requested_blobs += batch.len() as u32;
        self.publish_progress();
        self.io.send(&Frame::NeedBlobs { items }).await?;
        let mut fetched = Vec::new();
        for wanted in batch {
            let mut bytes = Vec::with_capacity(wanted.len as usize);
            let key = BlobKey::Sealed(wanted.blob_id.clone());
            let received = receive_blob(
                self.io,
                &key,
                wanted.len as u64,
                Sink::Memory(&mut bytes),
                ResumePoint::fresh(),
                self.ctx.faults.as_ref(),
                &mut self.chunks_seen,
            )
            .await?;
            if received.is_none() {
                self.report.reject(
                    format!("blob {}", wanted.blob_id),
                    "the other device no longer has this blob",
                );
                continue;
            }
            match self.check_blob(&wanted, bytes) {
                Ok(checked) => fetched.push(checked),
                Err(reason) => self
                    .report
                    .reject(format!("blob {}", wanted.blob_id), reason),
            }
        }
        self.store_blobs(fetched).await
    }

    fn check_blob(&self, wanted: &WantedBlob, bytes: Vec<u8>) -> Result<CheckedBlob, String> {
        let outer = inspect_blob(&bytes).map_err(|e| e.to_string())?;
        if outer.blob_id.to_hex() != wanted.blob_id
            || outer.space_id.to_hex() != wanted.space_id
            || bytes.len() != wanted.len as usize
        {
            return Err("the blob does not match its manifest entry".to_string());
        }
        let opened = match self.ctx.vault.unlocked(outer.space_id) {
            Some(space) => Some(open_with(&space, &bytes)?),
            None => None,
        };
        Ok(CheckedBlob {
            blob_id: wanted.blob_id.clone(),
            space: outer.space_id,
            bytes,
            opened,
        })
    }

    async fn store_blobs(&mut self, checked: Vec<CheckedBlob>) -> Result<(), ProtocolError> {
        if checked.is_empty() {
            return Ok(());
        }
        let mut conn = self.ctx.pool.acquire().await?;
        let previous = require_full_synchronous(&mut conn).await?;
        let mut tx = sqlx::Connection::begin_with(&mut *conn, "BEGIN IMMEDIATE").await?;
        let mut stored = Vec::new();
        let mut fenced = HashSet::new();
        for blob in &checked {
            let retired: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM vault_retired WHERE space_id = $1)",
            )
            .bind(blob.space.to_hex())
            .fetch_one(&mut *tx)
            .await?;
            if retired {
                fenced.insert(blob.blob_id.clone());
                continue;
            }
            match put_blob(&mut tx, &blob.bytes).await {
                Ok(outcome) => stored.push((blob.blob_id.clone(), outcome)),
                Err(error) => self.report.reject(format!("blob {}", blob.blob_id), error),
            }
        }
        self.ctx.faults.reached(FaultPoint::BeforeCommit)?;
        tx.commit().await?;
        restore_synchronous(&mut conn, previous).await?;
        drop(conn);
        self.ctx.faults.reached(FaultPoint::AfterCommit)?;
        let mut acks = Vec::new();
        for (blob_id, outcome) in &stored {
            if *outcome == Stored::New {
                self.report.blobs_stored += 1;
            }
            let blob = checked.iter().find(|blob| &blob.blob_id == blob_id);
            acks.push(AckEntry {
                key: BlobKey::Sealed(blob_id.clone()),
                sha256: blob.map(|blob| super::transfer::sha256_hex(&blob.bytes)),
            });
        }
        for blob in checked
            .into_iter()
            .filter(|blob| !fenced.contains(&blob.blob_id))
        {
            if let Some(opened) = blob.opened {
                self.ctx.vault.opened(blob.space, opened);
            }
        }
        self.send_acks(acks).await?;
        self.ctx.faults.reached(FaultPoint::AfterAck)
    }

    async fn receive_objects(&mut self, offered: Vec<WantedObject>) -> Result<(), ProtocolError> {
        let held = held_object_ids(
            &self.ctx.pool,
            &self.ctx.attachments,
            offered.iter().map(|o| o.object_id.as_str()),
        )
        .await?;
        for wanted in offered.into_iter().filter(|o| !held.contains(&o.object_id)) {
            if wanted.len < OBJECT_HEADER_LEN as u64 || wanted.len > MAX_VAULT_OBJECT_BYTES {
                self.report.reject(
                    format!("object {}", wanted.object_id),
                    "announced length is outside the allowed range",
                );
                continue;
            }
            self.receive_object(wanted).await?;
        }
        Ok(())
    }

    async fn receive_object(&mut self, wanted: WantedObject) -> Result<(), ProtocolError> {
        let label = format!("object {}", wanted.object_id);
        let transfer = Wanted {
            key: BlobKey::Object(wanted.object_id.clone()),
            label: label.clone(),
            max_len: wanted.len,
            exact_len: Some(wanted.len),
            expected_sha: Some(wanted.sha256.clone()),
            must_match_announced_sha: false,
        };
        let mut planned_bytes = 0u64;
        let Some(attempt) = self.prepare_attempt(transfer, &mut planned_bytes).await? else {
            return Ok(());
        };
        self.report.requested_objects += 1;
        self.publish_progress();
        if attempt.is_fresh() {
            self.request_fresh(&[&attempt]).await?;
        } else {
            self.request_resumed(&attempt).await?;
        }
        let Fetched::Complete(staged) = self.receive_attempt(attempt).await? else {
            return Ok(());
        };
        let header_bytes = read_header(staged.path()).await?;
        let header = match inspect_object_header(&header_bytes) {
            Ok(header)
                if header.object_id.to_hex() == wanted.object_id
                    && header.space_id.to_hex() == wanted.space_id =>
            {
                header
            }
            Ok(_) => {
                remove_quietly(staged.path());
                self.report
                    .reject(label, "the object header names a different object or space");
                return Ok(());
            }
            Err(error) => {
                remove_quietly(staged.path());
                self.report.reject(label, error);
                return Ok(());
            }
        };
        let relpath =
            vault_files::object_relpath(&wanted.object_id).map_err(ProtocolError::Local)?;
        let destination = resolve_inside(&self.ctx.attachments, &relpath)?;
        publish(&self.ctx.attachments, staged.path(), &destination).await?;
        self.ctx.faults.reached(FaultPoint::FilesPublished)?;
        self.store_object_row(&wanted, &header_bytes, header.padded_plaintext_len)
            .await
    }

    async fn store_object_row(
        &mut self,
        wanted: &WantedObject,
        header_bytes: &[u8],
        padded_plaintext_len: u64,
    ) -> Result<(), ProtocolError> {
        let digest = ObjectDigest {
            plaintext_len: padded_plaintext_len,
            ciphertext_len: wanted.len,
            ciphertext_sha256: hex::decode(&wanted.sha256)
                .ok()
                .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
                .ok_or_else(|| ProtocolError::Malformed("bad object digest".to_string()))?,
        };
        let mut conn = self.ctx.pool.acquire().await?;
        let previous = require_full_synchronous(&mut conn).await?;
        let mut tx = sqlx::Connection::begin_with(&mut *conn, "BEGIN IMMEDIATE").await?;
        if restored_or_retired(
            &mut tx,
            &self.ctx.attachments,
            &wanted.space_id,
            &wanted.object_id,
        )
        .await?
        {
            let needed = still_needed(&mut tx, &wanted.object_id).await?;
            tx.rollback().await?;
            restore_synchronous(&mut conn, previous).await?;
            if !needed {
                if let Ok(relpath) = vault_files::object_relpath(&wanted.object_id) {
                    remove_quietly(&self.ctx.attachments.join(relpath));
                }
            }
            return Ok(());
        }
        let stored = match put_object_manifest(&mut tx, header_bytes, &digest).await {
            Ok(stored) => stored,
            Err(error) => {
                self.report
                    .reject(format!("object {}", wanted.object_id), error);
                return Ok(());
            }
        };
        self.ctx.faults.reached(FaultPoint::BeforeCommit)?;
        tx.commit().await?;
        restore_synchronous(&mut conn, previous).await?;
        drop(conn);
        self.ctx.faults.reached(FaultPoint::AfterCommit)?;
        if stored == Stored::New {
            self.report.objects_stored += 1;
        }
        self.send_acks(vec![AckEntry {
            key: BlobKey::Object(wanted.object_id.clone()),
            sha256: Some(wanted.sha256.clone()),
        }])
        .await?;
        self.ctx.faults.reached(FaultPoint::AfterAck)
    }
}

struct CheckedBlob {
    blob_id: String,
    space: SpaceId,
    bytes: Vec<u8>,
    opened: Option<OpenedBlob>,
}

fn open_with(space: &UnlockedSpace, bytes: &[u8]) -> Result<OpenedBlob, String> {
    match open_memory(space, bytes) {
        Ok(memory) => Ok(OpenedBlob::Memory(Box::new(memory))),
        Err(_) => open_profile(space, bytes)
            .map(|profile| OpenedBlob::Profile(Box::new(profile)))
            .map_err(|_| "the blob does not open with this space's key".to_string()),
    }
}

async fn read_header(path: &std::path::Path) -> Result<Vec<u8>, ProtocolError> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut header = vec![0u8; OBJECT_HEADER_LEN];
    file.read_exact(&mut header).await?;
    Ok(header)
}

async fn held_blob_ids<'a>(
    pool: &SqlitePool,
    ids: impl Iterator<Item = &'a str>,
) -> Result<HashSet<String>, ProtocolError> {
    held_ids(pool, "vault_blobs", "blob_id", ids).await
}

async fn held_object_ids<'a>(
    pool: &SqlitePool,
    attachments: &std::path::Path,
    ids: impl Iterator<Item = &'a str> + Clone,
) -> Result<HashSet<String>, ProtocolError> {
    let mut held = held_ids(pool, "vault_objects", "object_id", ids.clone()).await?;
    let mut conn = pool.acquire().await?;
    for object_id in ids {
        if journal_has_it(&mut conn, attachments, object_id).await? {
            held.insert(object_id.to_string());
        }
    }
    Ok(held)
}

struct JournalHold {
    placed: i64,
    role: String,
    placed_sha256: Option<String>,
    original: Option<String>,
    thumbnail: Option<String>,
    thumbnail_sha256: Option<String>,
}

async fn journal_has_it(
    conn: &mut sqlx::SqliteConnection,
    attachments: &std::path::Path,
    object_id: &str,
) -> Result<bool, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT j.placed, j.role, j.placed_sha256, a.storage_relpath AS original,
                t.storage_relpath AS thumbnail, t.content_sha256 AS thumbnail_sha256
         FROM vault_restore_journal j
         LEFT JOIN attachments a ON a.content_hash = j.content_hash
         LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id
         WHERE j.object_id = $1",
    )
    .bind(object_id)
    .fetch_all(&mut *conn)
    .await?;
    let holds = rows.iter().map(|row| JournalHold {
        placed: row.get("placed"),
        role: row.get("role"),
        placed_sha256: row.get("placed_sha256"),
        original: row.get("original"),
        thumbnail: row.get("thumbnail"),
        thumbnail_sha256: row.get("thumbnail_sha256"),
    });
    let mut found = false;
    for hold in holds {
        found |= restored_copy_stands_for_it(&hold, attachments);
    }
    Ok(found)
}

// Only a placed row whose restored copy is still in the library stands for the object; a waiting or skipped row needs the object itself, which only its manifest proves.
fn restored_copy_stands_for_it(hold: &JournalHold, attachments: &std::path::Path) -> bool {
    if hold.placed != 1 {
        return false;
    }
    if hold.role == "original" {
        return hold
            .original
            .as_ref()
            .is_some_and(|relpath| attachments.join(relpath).is_file());
    }
    let (Some(relpath), Some(placed), Some(listed)) =
        (&hold.thumbnail, &hold.placed_sha256, &hold.thumbnail_sha256)
    else {
        return false;
    };
    placed == listed
        && std::fs::read(attachments.join(relpath))
            .is_ok_and(|bytes| &crate::thumbnail_hash::of_bytes(&bytes) == placed)
}

async fn restored_or_retired(
    conn: &mut sqlx::SqliteConnection,
    attachments: &std::path::Path,
    space_id: &str,
    object_id: &str,
) -> Result<bool, sqlx::Error> {
    let retired: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM vault_retired WHERE space_id = $1)")
            .bind(space_id)
            .fetch_one(&mut *conn)
            .await?;
    Ok(retired || journal_has_it(conn, attachments, object_id).await?)
}

async fn still_needed(
    conn: &mut sqlx::SqliteConnection,
    object_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM vault_objects WHERE object_id = $1)
            OR EXISTS(SELECT 1 FROM vault_restore_journal WHERE object_id = $1 AND placed = 0)",
    )
    .bind(object_id)
    .fetch_one(&mut *conn)
    .await
}

async fn held_ids<'a>(
    pool: &SqlitePool,
    table: &str,
    column: &str,
    ids: impl Iterator<Item = &'a str>,
) -> Result<HashSet<String>, ProtocolError> {
    let ids: Vec<&str> = ids.collect();
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let json = serde_json::to_string(&ids).map_err(|e| ProtocolError::Local(e.to_string()))?;
    let rows = sqlx::query(&format!(
        "SELECT {column} FROM {table} WHERE {column} IN (SELECT value FROM json_each($1))"
    ))
    .bind(json)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(|row| row.get::<String, _>(0)).collect())
}
