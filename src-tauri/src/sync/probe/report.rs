use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use super::args::Args;
use super::library::open;
use super::seed::SENTINEL;
use crate::aggregate::{read_memory_aggregate, Package};

const PROTECTED_ID_MARKER: &str = "protected-memory-";

const SCAN_BLOCK: usize = 8 * 1024 * 1024;

fn scan(dir: &Path, needles: &[&str], hits: &mut Vec<String>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            scan(&path, needles, hits)?;
            continue;
        }
        for needle in contained_needles(&path, needles)? {
            hits.push(format!("{}: {needle}", path.display()));
        }
    }
    Ok(())
}

fn contained_needles<'a>(path: &Path, needles: &[&'a str]) -> Result<Vec<&'a str>, String> {
    use std::io::Read;

    let overlap = needles.iter().map(|needle| needle.len()).max().unwrap_or(1) - 1;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut window = Vec::with_capacity(SCAN_BLOCK + overlap);
    let mut block = vec![0u8; SCAN_BLOCK];
    let mut found = Vec::new();
    loop {
        let read = file.read(&mut block).map_err(|e| e.to_string())?;
        if read == 0 {
            return Ok(found);
        }
        window.extend_from_slice(&block[..read]);
        for needle in needles {
            let bytes = needle.as_bytes();
            if !found.contains(needle) && window.windows(bytes.len()).any(|w| w == bytes) {
                found.push(*needle);
            }
        }
        let keep_from = window.len().saturating_sub(overlap);
        window.drain(..keep_from);
    }
}

fn partial_state(dir: &Path) -> (usize, u64) {
    let folder = dir.join("attachments").join("sync").join("partial");
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(_) => return (0, 0),
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .fold((0, 0), |(files, bytes), meta| {
            (files + 1, bytes + meta.len())
        })
}

async fn count(pool: &SqlitePool, sql: &str) -> Result<i64, String> {
    sqlx::query_scalar(sql)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("{e}: {sql}"))
}

async fn library_digest(pool: &SqlitePool) -> Result<(usize, String), String> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM memories ORDER BY id")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    let mut digest = Sha256::new();
    for id in &ids {
        let aggregate = read_memory_aggregate(&mut conn, id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{id} vanished"))?;
        digest.update(id.as_bytes());
        digest.update(aggregate.encode().map_err(|e| e.to_string())?);
    }
    Ok((ids.len(), hex::encode(digest.finalize())))
}

async fn tag_tables(pool: &SqlitePool) -> Result<(Vec<String>, String), String> {
    let mut rows: Vec<String> = Vec::new();
    for query in [
        "SELECT 'tag_meta|' || tag_key || '|' || tag_name || '|' || COALESCE(color, '') || '|' || COALESCE(icon, '') FROM tag_meta",
        "SELECT 'memory_tags|' || memory_id || '|' || added_by || '|' || explicit || '|' || tag_key || '|' || tag_name || '|' || COALESCE(confidence, '') || '|' || COALESCE(source, '') FROM memory_tags",
        "SELECT 'memory_removed_tags|' || memory_id || '|' || tag_key || '|' || removed_at FROM memory_removed_tags",
        "SELECT 'space_locked_tags|' || space_id || '|' || tag_key || '|' || tag_name FROM space_locked_tags",
    ] {
        let found: Vec<String> = sqlx::query_scalar(query)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("{e}: {query}"))?;
        rows.extend(found);
    }
    rows.sort();
    let mut digest = Sha256::new();
    for row in &rows {
        digest.update(row.as_bytes());
        digest.update(b"\n");
    }
    Ok((rows, hex::encode(digest.finalize())))
}

async fn missing_attachment_files(pool: &SqlitePool, dir: &Path) -> Result<i64, String> {
    let rows: Vec<(String, i64)> =
        sqlx::query_as("SELECT storage_relpath, byte_size FROM attachments")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .filter(|(relpath, size)| {
            std::fs::metadata(dir.join("attachments").join(relpath))
                .map(|m| m.len() as i64 != *size)
                .unwrap_or(true)
        })
        .count() as i64)
}

async fn missing_thumbnail_files(pool: &SqlitePool, dir: &Path) -> Result<i64, String> {
    let rows: Vec<(String,)> = sqlx::query_as("SELECT storage_relpath FROM attachment_thumbs")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .filter(|(relpath,)| !dir.join("attachments").join(relpath).is_file())
        .count() as i64)
}

fn file_sha256(path: &Path) -> Option<String> {
    use std::io::Read;

    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut block = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut block).ok()?;
        if read == 0 {
            return Some(hex::encode(hasher.finalize()));
        }
        hasher.update(&block[..read]);
    }
}

async fn attachment_hash_mismatches(pool: &SqlitePool, dir: &Path) -> Result<i64, String> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT storage_relpath, content_hash FROM attachments")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .filter(|(relpath, hash)| {
            let path = dir.join("attachments").join(relpath);
            path.is_file() && file_sha256(&path).as_deref() != Some(hash.as_str())
        })
        .count() as i64)
}

struct HeldFiles {
    verified_originals: usize,
    damaged_originals: usize,
    thumbnails: usize,
}

fn held_files(attachments: &Path) -> HeldFiles {
    let mut held = HeldFiles {
        verified_originals: 0,
        damaged_originals: 0,
        thumbnails: 0,
    };
    let Ok(shards) = std::fs::read_dir(attachments) else {
        return held;
    };
    for shard in shards.flatten() {
        let name = shard.file_name();
        match name.to_str() {
            Some("sync" | "vault") => {}
            Some("thumbs") => held.thumbnails = count_files(&shard.path()),
            _ => count_originals(&shard.path(), &mut held),
        }
    }
    held
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                count_files(&path)
            } else {
                1
            }
        })
        .sum()
}

fn count_originals(dir: &Path, held: &mut HeldFiles) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            count_originals(&path, held);
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if !crate::aggregate::is_content_hash(stem) {
            continue;
        }
        if file_sha256(&path).as_deref() == Some(stem) {
            held.verified_originals += 1;
        } else {
            held.damaged_originals += 1;
        }
    }
}

pub async fn run(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let pool = open(&dir).await?;
    let (memories, digest) = library_digest(&pool).await?;
    let mut hits = Vec::new();
    if args.optional("skip-scan").is_none() {
        scan(&dir, &[SENTINEL, PROTECTED_ID_MARKER], &mut hits)?;
    }
    let body = match args.optional("memory") {
        Some(id) => {
            sqlx::query_scalar::<_, Option<String>>("SELECT body FROM memories WHERE id = $1")
                .bind(id)
                .fetch_optional(&pool)
                .await
                .map_err(|e| e.to_string())?
                .flatten()
        }
        None => None,
    };
    let held = held_files(&dir.join("attachments"));
    let (tag_rows, tag_digest) = tag_tables(&pool).await?;
    let report = serde_json::json!({
        "memories": memories,
        "originalFilesVerified": held.verified_originals,
        "originalFilesDamaged": held.damaged_originals,
        "thumbnailFilesOnDisk": held.thumbnails,
        "libraryDigest": digest,
        "tagRows": tag_rows,
        "tagDigest": tag_digest,
        "attachments": count(&pool, "SELECT COUNT(*) FROM attachments").await?,
        "missingAttachmentFiles": missing_attachment_files(&pool, &dir).await?,
        "missingThumbnailFiles": missing_thumbnail_files(&pool, &dir).await?,
        "attachmentHashMismatches": attachment_hash_mismatches(&pool, &dir).await?,
        "openConflicts": count(&pool, "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open'").await?,
        "openMemoryConflicts": count(&pool, "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open' AND resource_kind = 'memory'").await?,
        "openTagConflicts": count(&pool, "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open' AND resource_kind = 'tag'").await?,
        "dirty": count(&pool, "SELECT COUNT(*) FROM sync_resource_versions WHERE is_dirty = 1").await?,
        "pendingReferences": count(&pool, "SELECT COUNT(*) FROM sync_pending_references").await?,
        "vaultSpaces": count(&pool, "SELECT COUNT(*) FROM vault_spaces").await?,
        "vaultBlobs": count(&pool, "SELECT COUNT(*) FROM vault_blobs").await?,
        "vaultObjects": count(&pool, "SELECT COUNT(*) FROM vault_objects").await?,
        "peerHeads": count(&pool, "SELECT COUNT(*) FROM sync_peer_heads").await?,
        "partialFiles": partial_state(&dir).0,
        "partialBytes": partial_state(&dir).1,
        "sentinelHits": hits.len(),
        "sentinelFiles": hits,
        "body": body,
    });
    pool.close().await;
    Ok(report)
}
