use std::path::Path;
use std::sync::Arc;

use sqlx::SqliteConnection;
use zeroize::Zeroizing;

use super::files::{open_sealed_thumbnail, sealed_source};
use crate::aggregate::FileRecord;
use crate::vault::{ObjectRef, ObjectRole, UnlockedSpace};
use crate::vault_locks::open_session_for;
use crate::vault_session::{thumbnail_of, Session, SessionResult, Sessions};
use crate::vault_stream::OriginalSource;

pub const HELD_FILE_LOCKED_MESSAGE: &str = "One of these memories uses a file locked in a protected space. Unlock that space first, then try again.";

pub struct BorrowedFile {
    pub vault_space_id: String,
    pub record: FileRecord,
    original: ObjectRef,
    thumbnail: Option<ObjectRef>,
    key: Arc<UnlockedSpace>,
}

pub enum HeldLookup {
    NotHeld,
    Locked,
    Held(Box<BorrowedFile>),
}

impl BorrowedFile {
    pub fn references(&self) -> Vec<ObjectRef> {
        std::iter::once(self.original.clone())
            .chain(self.thumbnail.clone())
            .collect()
    }

    pub fn has_thumbnail(&self) -> bool {
        self.thumbnail.is_some()
    }

    pub fn original_source(&self, attachments: &Path) -> SessionResult<OriginalSource> {
        sealed_source(attachments, &self.key, &self.original)
    }

    pub async fn thumbnail_bytes(
        &self,
        attachments: &Path,
    ) -> SessionResult<Option<Zeroizing<Vec<u8>>>> {
        match &self.thumbnail {
            Some(reference) => Ok(Some(
                open_sealed_thumbnail(attachments, &self.key, reference).await?,
            )),
            None => Ok(None),
        }
    }
}

pub async fn find_held_original(
    conn: &mut SqliteConnection,
    sessions: &Sessions,
    content_hash: &str,
    prefer: Option<&str>,
) -> Result<HeldLookup, sqlx::Error> {
    let mut holders: Vec<String> = sqlx::query_scalar(
        "SELECT h.vault_space_id FROM held_attachments h
           JOIN attachments a ON a.id = h.attachment_id
          WHERE a.content_hash = $1
          ORDER BY h.vault_space_id",
    )
    .bind(content_hash)
    .fetch_all(&mut *conn)
    .await?;
    if holders.is_empty() {
        return Ok(HeldLookup::NotHeld);
    }
    if let Some(position) = holders
        .iter()
        .position(|holder| Some(holder.as_str()) == prefer)
    {
        let preferred = holders.remove(position);
        holders.insert(0, preferred);
    }
    let found = holders.iter().find_map(|holder| {
        let session = open_session_for(sessions, holder)?;
        borrowed_from(&session, content_hash)
    });
    Ok(found.map_or(HeldLookup::Locked, |file| HeldLookup::Held(Box::new(file))))
}

fn borrowed_from(session: &Session, content_hash: &str) -> Option<BorrowedFile> {
    session.projection.including_trashed().find_map(|memory| {
        let original = memory
            .lineage
            .object_refs
            .iter()
            .find(|r| r.role == ObjectRole::Original && r.content_hash == content_hash)?;
        let record = memory
            .aggregate
            .files
            .iter()
            .find(|file| file.content_hash == content_hash)?;
        let thumbnail = thumbnail_of(&memory.lineage.object_refs, &memory.aggregate, record);
        Some(BorrowedFile {
            vault_space_id: session.space_id().to_string(),
            record: record.clone(),
            original: original.clone(),
            thumbnail: thumbnail.cloned(),
            key: session.key(),
        })
    })
}
