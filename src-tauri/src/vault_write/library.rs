use std::collections::BTreeSet;
use std::path::Path;

use sqlx::SqliteConnection;
use zeroize::Zeroizing;

use super::files::{Original, PortableFile};
use crate::aggregate::{read_memory_aggregate, FileRecord, MemoryAggregateV1};
use crate::commands::spaces::protect::source::load_memory;
use crate::vault_session::{SessionError, SessionResult};
use crate::vault_stream::OriginalSource;

pub struct LibraryMemory {
    pub aggregate: MemoryAggregateV1,
    pub files: Vec<PortableFile>,
    pub attachment_ids: BTreeSet<String>,
    pub unsourced_hashes: Vec<String>,
}

pub async fn read_library_memory(
    conn: &mut SqliteConnection,
    attachments: &Path,
    memory_id: &str,
) -> SessionResult<LibraryMemory> {
    if read_memory_aggregate(conn, memory_id).await?.is_none() {
        return Err(SessionError::NotFound("memory"));
    }
    let aggregate = load_memory(conn, memory_id)
        .await
        .map_err(|e| SessionError::Protect(e.to_string()))?;
    if aggregate.memory.deleted_at.is_some() {
        return Err(SessionError::Invalid(
            "Restore this memory from Trash before protecting it".to_string(),
        ));
    }
    let mut files = Vec::new();
    let mut attachment_ids = BTreeSet::new();
    let mut unsourced_hashes = Vec::new();
    for record in &aggregate.files {
        let (attachment_id, file) = read_file(conn, attachments, record).await?;
        attachment_ids.insert(attachment_id);
        match file {
            Some(file) => files.push(file),
            None => unsourced_hashes.push(record.content_hash.clone()),
        }
    }
    Ok(LibraryMemory {
        aggregate,
        files,
        attachment_ids,
        unsourced_hashes,
    })
}

async fn read_file(
    conn: &mut SqliteConnection,
    attachments: &Path,
    record: &FileRecord,
) -> SessionResult<(String, Option<PortableFile>)> {
    let (attachment_id, relpath): (String, String) =
        sqlx::query_as("SELECT id, storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(&record.content_hash)
            .fetch_one(&mut *conn)
            .await?;
    let thumbnail_relpath: Option<String> = sqlx::query_scalar(
        "SELECT storage_relpath FROM attachment_thumbs WHERE attachment_id = $1",
    )
    .bind(&attachment_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(original) = library_source(&attachments.join(&relpath))? else {
        return Ok((attachment_id, None));
    };
    let thumbnail = match (&record.thumbnail, thumbnail_relpath) {
        (Some(_), Some(relpath)) => read_if_present(&attachments.join(relpath))?,
        _ => None,
    };
    Ok((
        attachment_id,
        Some(PortableFile {
            record: record.clone(),
            original: Original::Source(original),
            thumbnail,
        }),
    ))
}

fn read_if_present(path: &Path) -> SessionResult<Option<Zeroizing<Vec<u8>>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn library_source(path: &Path) -> SessionResult<Option<OriginalSource>> {
    match OriginalSource::library_file(path.to_path_buf()) {
        Ok(source) => Ok(Some(source)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
