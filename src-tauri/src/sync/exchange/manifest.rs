use sqlx::{Row, SqlitePool};

use crate::sync::protocol::{
    ManifestEntry, ManifestScope, ProtocolError, WireVersion, MANIFEST_PAGE_BYTES,
    MANIFEST_PAGE_ENTRIES,
};
use crate::sync::versions::{load_header, VersionError};

pub struct Page {
    pub entries: Vec<ManifestEntry>,
    pub next: Option<String>,
}

pub async fn build_page(
    pool: &SqlitePool,
    scope: ManifestScope,
    after: Option<&str>,
    limit: u32,
) -> Result<Page, ProtocolError> {
    let limit = limit.clamp(1, MANIFEST_PAGE_ENTRIES);
    match scope {
        ManifestScope::Plain => plain_page(pool, after, limit).await,
        ManifestScope::Vault => vault_page(pool, after, limit).await,
    }
}

fn version_error(error: VersionError) -> ProtocolError {
    ProtocolError::Local(error.to_string())
}

fn entry_bytes(entry: &ManifestEntry) -> usize {
    serde_json::to_vec(entry)
        .map(|bytes| bytes.len())
        .unwrap_or(0)
}

struct PageBuilder {
    entries: Vec<ManifestEntry>,
    bytes: usize,
    limit: usize,
    last_cursor: Option<String>,
}

impl PageBuilder {
    fn new(limit: u32) -> Self {
        Self {
            entries: Vec::new(),
            bytes: 0,
            limit: limit as usize,
            last_cursor: None,
        }
    }

    fn has_room(&self) -> bool {
        self.entries.len() < self.limit && self.bytes < MANIFEST_PAGE_BYTES
    }

    fn remaining(&self) -> u32 {
        (self.limit - self.entries.len()) as u32
    }

    fn push(&mut self, entry: ManifestEntry, cursor: String) {
        self.bytes += entry_bytes(&entry);
        self.entries.push(entry);
        self.last_cursor = Some(cursor);
    }

    fn finish(self, exhausted: bool) -> Page {
        let next = if exhausted { None } else { self.last_cursor };
        Page {
            entries: self.entries,
            next,
        }
    }
}

fn rank(kind: &str) -> i64 {
    match kind {
        "tag" => 0,
        "space" => 1,
        _ => 2,
    }
}

fn split_plain_cursor(cursor: &str) -> Result<(i64, &str), ProtocolError> {
    let (rank_text, id) = cursor
        .split_once(':')
        .ok_or_else(|| ProtocolError::Malformed("bad manifest cursor".to_string()))?;
    let rank = rank_text
        .parse::<i64>()
        .map_err(|_| ProtocolError::Malformed("bad manifest cursor".to_string()))?;
    Ok((rank, id))
}

async fn plain_page(
    pool: &SqlitePool,
    after: Option<&str>,
    limit: u32,
) -> Result<Page, ProtocolError> {
    let (after_rank, after_id) = match after {
        Some(cursor) => {
            let (rank, id) = split_plain_cursor(cursor)?;
            (rank, id.to_string())
        }
        None => (-1, String::new()),
    };
    let rows = sqlx::query(
        "SELECT resource_kind, resource_id, version_id FROM (
           SELECT resource_kind, resource_id, version_id,
                  CASE resource_kind WHEN 'tag' THEN 0 WHEN 'space' THEN 1 ELSE 2 END AS rank
           FROM sync_local_heads) h
         WHERE (rank > $1 OR (rank = $1 AND resource_id > $2))
           AND (resource_kind != 'memory' OR NOT EXISTS (
             SELECT 1 FROM automatic_space_pending_receives pending WHERE pending.memory_id = h.resource_id))
         ORDER BY rank, resource_id LIMIT $3",
    )
    .bind(after_rank)
    .bind(&after_id)
    .bind(limit as i64)
    .fetch_all(pool)
    .await?;
    let mut builder = PageBuilder::new(limit);
    let mut conn = pool.acquire().await?;
    for row in &rows {
        if !builder.has_room() {
            break;
        }
        let kind: String = row.get("resource_kind");
        let resource_id: String = row.get("resource_id");
        let version_id: String = row.get("version_id");
        let header = load_header(&mut conn, &version_id)
            .await
            .map_err(version_error)?
            .ok_or_else(|| ProtocolError::Local(format!("head {version_id} has no header")))?;
        let payload_len: Option<i64> = sqlx::query_scalar(
            "SELECT length(payload) FROM sync_version_payloads WHERE version_id = $1",
        )
        .bind(&version_id)
        .fetch_optional(&mut *conn)
        .await?;
        let entry = ManifestEntry::Head {
            version: WireVersion::from_header(&header),
            payload_len: payload_len.unwrap_or(0) as u64,
        };
        builder.push(entry, format!("{}:{resource_id}", rank(&kind)));
    }
    let exhausted = (rows.len() as u32) < limit && builder.entries.len() == rows.len();
    Ok(builder.finish(exhausted))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Spaces,
    Blobs,
    Objects,
}

fn parse_vault_cursor(after: Option<&str>) -> Result<(Section, String), ProtocolError> {
    let Some(cursor) = after else {
        return Ok((Section::Spaces, String::new()));
    };
    let (tag, id) = cursor
        .split_once(':')
        .ok_or_else(|| ProtocolError::Malformed("bad manifest cursor".to_string()))?;
    let section = match tag {
        "s" => Section::Spaces,
        "b" => Section::Blobs,
        "o" => Section::Objects,
        _ => return Err(ProtocolError::Malformed("bad manifest cursor".to_string())),
    };
    Ok((section, id.to_string()))
}

async fn vault_page(
    pool: &SqlitePool,
    after: Option<&str>,
    limit: u32,
) -> Result<Page, ProtocolError> {
    let (mut section, mut after_id) = parse_vault_cursor(after)?;
    let mut builder = PageBuilder::new(limit);
    loop {
        if !builder.has_room() {
            return Ok(builder.finish(false));
        }
        match section {
            Section::Spaces => push_spaces(pool, &mut builder, &after_id).await?,
            Section::Blobs => push_blobs(pool, &mut builder, &after_id).await?,
            Section::Objects => push_objects(pool, &mut builder, &after_id).await?,
        };
        if !builder.has_room() {
            return Ok(builder.finish(false));
        }
        match section {
            Section::Spaces => {
                section = Section::Blobs;
                after_id = String::new();
            }
            Section::Blobs => {
                section = Section::Objects;
                after_id = String::new();
            }
            Section::Objects => return Ok(builder.finish(true)),
        }
    }
}

async fn push_spaces(
    pool: &SqlitePool,
    builder: &mut PageBuilder,
    after_id: &str,
) -> Result<(), ProtocolError> {
    let rows = sqlx::query(
        "SELECT space_id, descriptor, epoch FROM vault_spaces WHERE space_id > $1
         ORDER BY space_id LIMIT $2",
    )
    .bind(after_id)
    .bind(builder.remaining() as i64)
    .fetch_all(pool)
    .await?;
    for row in &rows {
        let space_id: String = row.get("space_id");
        let descriptor: Vec<u8> = row.get("descriptor");
        let epoch: i64 = row.get("epoch");
        builder.push(
            ManifestEntry::Space {
                space_id: space_id.clone(),
                descriptor: hex::encode(descriptor),
                epoch: epoch as u32,
            },
            format!("s:{space_id}"),
        );
    }
    Ok(())
}

async fn push_blobs(
    pool: &SqlitePool,
    builder: &mut PageBuilder,
    after_id: &str,
) -> Result<(), ProtocolError> {
    let rows = sqlx::query(
        "SELECT blob_id, space_id, padded_len FROM vault_blobs WHERE blob_id > $1
         ORDER BY blob_id LIMIT $2",
    )
    .bind(after_id)
    .bind(builder.remaining() as i64)
    .fetch_all(pool)
    .await?;
    for row in &rows {
        let blob_id: String = row.get("blob_id");
        let padded_len: i64 = row.get("padded_len");
        builder.push(
            ManifestEntry::Blob {
                space_id: row.get("space_id"),
                blob_id: blob_id.clone(),
                len: padded_len as u32,
            },
            format!("b:{blob_id}"),
        );
    }
    Ok(())
}

async fn push_objects(
    pool: &SqlitePool,
    builder: &mut PageBuilder,
    after_id: &str,
) -> Result<(), ProtocolError> {
    let rows = sqlx::query(
        "SELECT object_id, space_id, ciphertext_len, ciphertext_sha256 FROM vault_objects
         WHERE object_id > $1 ORDER BY object_id LIMIT $2",
    )
    .bind(after_id)
    .bind(builder.remaining() as i64)
    .fetch_all(pool)
    .await?;
    for row in &rows {
        let object_id: String = row.get("object_id");
        let len: i64 = row.get("ciphertext_len");
        builder.push(
            ManifestEntry::Object {
                space_id: row.get("space_id"),
                object_id: object_id.clone(),
                len: len as u64,
                sha256: row.get("ciphertext_sha256"),
            },
            format!("o:{object_id}"),
        );
    }
    Ok(())
}
