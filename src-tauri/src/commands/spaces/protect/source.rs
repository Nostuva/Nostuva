use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use sqlx::SqliteConnection;
use zeroize::Zeroizing;

use super::error::{ProtectError, ProtectResult};
use crate::aggregate::{
    read_file_by_attachment_id, read_memory_aggregate, AttachmentRecord, MemoryAggregateV1,
};
use crate::vault_stream::OriginalSource;

pub async fn owned_memory_ids(
    conn: &mut SqliteConnection,
    space_id: &str,
) -> ProtectResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT memory_id FROM effective_space_memories WHERE space_id = $1
         UNION
         SELECT mt.memory_id FROM memory_tags mt
           JOIN space_locked_tags slt ON slt.tag_key = mt.tag_key
           WHERE slt.space_id = $1 AND mt.added_by = 'user' AND NOT EXISTS(SELECT 1 FROM spaces s WHERE s.id = $1 AND s.is_automatic)
         ORDER BY 1",
    )
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await?)
}

pub async fn load_memory(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ProtectResult<MemoryAggregateV1> {
    let mut aggregate = read_memory_aggregate(conn, memory_id)
        .await?
        .ok_or_else(|| ProtectError::Database(format!("memory {memory_id} vanished")))?;
    link_inline_attachments(conn, &mut aggregate).await?;
    Ok(aggregate)
}

async fn link_inline_attachments(
    conn: &mut SqliteConnection,
    aggregate: &mut MemoryAggregateV1,
) -> ProtectResult<()> {
    let mut hashes = std::collections::BTreeMap::new();
    for attachment_id in inline_attachment_ids(aggregate.memory.body.as_deref()) {
        let Some(file) = read_file_by_attachment_id(conn, &attachment_id).await? else {
            continue;
        };
        hashes.insert(attachment_id, file.content_hash.clone());
        if aggregate
            .attachments
            .iter()
            .any(|link| link.content_hash == file.content_hash)
        {
            continue;
        }
        aggregate.attachments.push(AttachmentRecord {
            content_hash: file.content_hash.clone(),
            position: None,
            created_at: file.created_at,
        });
        if !aggregate
            .files
            .iter()
            .any(|known| known.content_hash == file.content_hash)
        {
            aggregate.files.push(file);
        }
    }
    if let Some(body) = aggregate.memory.body.as_deref().and_then(|body| {
        crate::attachment_url::rewrite_attachment_refs(body, |id| hashes.get(id).cloned())
    }) {
        aggregate.memory.body = Some(body);
    }
    Ok(())
}

pub fn attachment_source(
    attachments_dir: &Path,
    relpath: &str,
) -> ProtectResult<Option<OriginalSource>> {
    let path = attachments_dir.join(relpath);
    match OriginalSource::library_file(path.clone()) {
        Ok(source) => Ok(Some(source)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ProtectError::Files(format!("{}: {e}", path.display()))),
    }
}

pub fn read_if_present(path: &Path) -> ProtectResult<Option<Zeroizing<Vec<u8>>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ProtectError::Files(format!("{}: {e}", path.display()))),
    }
}

fn inline_attachment_ids(body: Option<&str>) -> BTreeSet<String> {
    let mut ids = std::collections::HashSet::new();
    if let Some(json) = body.and_then(|body| serde_json::from_str::<serde_json::Value>(body).ok()) {
        crate::commands::spaces::collect_attachment_ids_from_json_value(&json, &mut ids);
    }
    ids.into_iter().collect()
}
