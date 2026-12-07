use std::path::Path;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use super::args::Args;
use super::library::open;
use crate::aggregate::{MemoryAggregateV1, MemoryRecord, Package};
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::sync::versions::VersionVector;
use crate::vault::{
    put_blob, put_descriptor, put_object_manifest, seal_memory, seal_object_bytes, KdfParams,
    ObjectId, ObjectRole, SealedHeaderV1, SealedMemory, SpaceKeyDescriptor, UnlockedSpace,
    OBJECT_HEADER_LEN,
};
use crate::vault_files;

pub const SENTINEL: &str = "SENTINEL-needle-4f2c9a";
const VAULT_PASSWORD: &str = "synthetic password for probe only";

pub async fn run(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let prefix = args.text("prefix")?.to_string();
    let count = args.number("count", 10)? as usize;
    let pool = open(&dir).await?;
    seed_library(&pool, &prefix, count).await?;
    let files = args.number("files", 0)? as usize;
    let big_bytes = args.number("big-bytes", 0)? as usize;
    for index in 0..files {
        let size = if index == 0 && big_bytes > 0 {
            big_bytes
        } else {
            2_000 + index
        };
        seed_file(&pool, &dir, &prefix, index, size).await?;
    }
    let huge_mib = args.number("huge-file-mib", 0)?;
    if huge_mib > 0 {
        seed_huge_file(&pool, &dir, &prefix, files, huge_mib as usize).await?;
    }
    let vault_memories = args.number("vault", 0)? as usize;
    if vault_memories > 0 {
        seed_vault(
            &pool,
            &dir,
            &prefix,
            vault_memories,
            args.number("vault-object-bytes", 100_000)? as usize,
        )
        .await?;
    }
    pool.close().await;
    Ok(json!({"seeded": prefix, "memories": count, "files": files, "vault": vault_memories}))
}

async fn execute(pool: &SqlitePool, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(sql)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|e| format!("{e}: {sql}"))
}

async fn seed_library(pool: &SqlitePool, prefix: &str, count: usize) -> Result<(), String> {
    execute(
        pool,
        &format!(
            "INSERT INTO tag_meta (tag_name, color, icon, system_behavior, tag_key) VALUES ('{prefix}-tag', '#336699', NULL, NULL, '{prefix}-tag');
             INSERT INTO spaces (id, name, slug, query_string, created_at, updated_at)
               VALUES ('{prefix}-space', 'Space {prefix}', 'space-{prefix}', '', 1700000000000, 1700000000000);"
        ),
    )
    .await?;
    for index in 0..count {
        let id = format!("{prefix}-m{index}");
        execute(
            pool,
            &format!(
                "INSERT INTO memories (id, type, title, body, created_at, updated_at, date_at)
                   VALUES ('{id}', 'note', 'Title {id}', 'Body of {id}', 1700000000000, 1700000000000, 1700000000000);
                 INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key) VALUES ('{id}', '{prefix}-tag', 'user', '{prefix}-tag');
                 INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key, confidence, source)
                   VALUES ('{id}', 'Auto {prefix}', 'auto', 'auto {prefix}', 0.75, 'vlm_object');
                 INSERT INTO memory_removed_tags (memory_id, tag_key, removed_at) VALUES ('{id}', 'gone {prefix}', 1700000000500);
                 INSERT INTO space_memories (space_id, memory_id, position, added_at)
                   VALUES ('{prefix}-space', '{id}', {index}, 1700000000000);"
            ),
        )
        .await?;
    }
    if count >= 2 {
        execute(
            pool,
            &format!(
                "INSERT INTO todo_meta (memory_id, last_reset_at, created_at, updated_at)
                   VALUES ('{prefix}-m0', 1700000010000, 1700000009000, 1700000009100);
                 INSERT INTO memory_task_items (id, memory_id, position, text, state, comment, created_at, updated_at, completed_count)
                   VALUES ('{prefix}-task', '{prefix}-m0', 0, 'Buy milk', 'pending', NULL, 1700000009200, 1700000009210, 0);
                 INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type)
                   VALUES ('{prefix}-link', '{prefix}-m0', '{prefix}-m1', 'related');"
            ),
        )
        .await?;
    }
    Ok(())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::create_dir_all(path.parent().ok_or("no parent folder")?).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

async fn seed_file(
    pool: &SqlitePool,
    dir: &Path,
    prefix: &str,
    index: usize,
    size: usize,
) -> Result<(), String> {
    let salt = prefix.bytes().fold(index, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(byte as usize)
    });
    let bytes: Vec<u8> = (0..size).map(|i| ((i * 7 + salt) % 251) as u8).collect();
    let hash = hex::encode(Sha256::digest(&bytes));
    let relpath = attachment_relpath(&hash, "image/png");
    write_file(&dir.join("attachments").join(&relpath), &bytes)?;
    register_file(pool, dir, prefix, index, &hash, size, &relpath).await
}

const HUGE_FILE_BLOCK: usize = 1024 * 1024;

async fn seed_huge_file(
    pool: &SqlitePool,
    dir: &Path,
    prefix: &str,
    index: usize,
    mib: usize,
) -> Result<(), String> {
    use std::io::Write;

    let scratch = dir.join("huge-seed.tmp");
    let mut file = std::fs::File::create(&scratch).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut state = prefix.bytes().fold(0x9e37_79b9_7f4a_7c15u64, |acc, byte| {
        acc.rotate_left(5) ^ byte as u64
    }) | 1;
    let mut block = vec![0u8; HUGE_FILE_BLOCK];
    for _ in 0..mib {
        for byte in block.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 32) as u8;
        }
        hasher.update(&block);
        file.write_all(&block).map_err(|e| e.to_string())?;
    }
    file.sync_all().map_err(|e| e.to_string())?;
    let hash = hex::encode(hasher.finalize());
    let relpath = attachment_relpath(&hash, "image/png");
    let destination = dir.join("attachments").join(&relpath);
    std::fs::create_dir_all(destination.parent().ok_or("no parent folder")?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(&scratch, &destination).map_err(|e| e.to_string())?;
    register_file(
        pool,
        dir,
        prefix,
        index,
        &hash,
        mib * HUGE_FILE_BLOCK,
        &relpath,
    )
    .await
}

async fn register_file(
    pool: &SqlitePool,
    dir: &Path,
    prefix: &str,
    index: usize,
    hash: &str,
    size: usize,
    relpath: &str,
) -> Result<(), String> {
    let thumb = format!("thumbnail of {hash}").into_bytes();
    let thumb_path = thumbnail_relpath(hash);
    write_file(&dir.join("attachments").join(&thumb_path), &thumb)?;
    let attachment_id = format!("{prefix}-att{index}");
    let memory_id = format!("{prefix}-m{}", index % 2);
    sqlx::query(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height, original_name, storage_relpath, created_at)
         VALUES ($1, $2, 'image/png', $3, 10, 10, 'pic.png', $4, 1700000000000)",
    )
    .bind(&attachment_id)
    .bind(hash)
    .bind(size as i64)
    .bind(relpath)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    sqlx::query(
        "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
         VALUES ($1, 'image/webp', $2, 4, 4, $3, $4)",
    )
    .bind(&attachment_id)
    .bind(thumb.len() as i64)
    .bind(&thumb_path)
    .bind(crate::thumbnail_hash::of_bytes(&thumb))
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    sqlx::query(
        "INSERT INTO memory_attachments (memory_id, attachment_id, position, created_at) VALUES ($1, $2, $3, 1700000000000)",
    )
    .bind(&memory_id)
    .bind(&attachment_id)
    .bind(index as i64)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn sealed_memory(origin: &str, index: usize) -> Result<SealedMemory, String> {
    let id = format!("protected-memory-{index}");
    let aggregate = MemoryAggregateV1 {
        memory: MemoryRecord {
            id: id.clone(),
            kind: "note".to_string(),
            title: Some(format!("{SENTINEL} title {index}")),
            body: Some(format!("{SENTINEL} body {index}")),
            description: None,
            source_url: None,
            source_kind: None,
            payload_json: None,
            is_pinned: false,
            created_at: 1_760_000_000_001,
            updated_at: 1_760_000_000_002,
            deleted_at: None,
            date_at: 1_760_000_000_001,
            date_source: crate::aggregate::DateSource::Saved,
        },
        tags: vec![],
        removed_tags: vec![],
        files: vec![],
        attachments: vec![],
        pdf_annotations: Vec::new(),
        voice: None,
        signals: vec![],
        todo: None,
        task_items: vec![],
        counter: None,
        counter_entries: vec![],
        schedules: vec![],
        reset_events: vec![],
        outgoing_links: vec![],
        space_memberships: vec![],
        space_removals: vec![],
        space_layouts: vec![],
    };
    let content_hash = hex::encode(Sha256::digest(
        aggregate.encode().map_err(|e| e.to_string())?,
    ));
    Ok(SealedMemory {
        header: SealedHeaderV1 {
            format: 1,
            memory_id: id,
            version_id: uuid::Uuid::new_v4().simple().to_string(),
            origin_device: origin.to_string(),
            parents: vec![],
            vector: VersionVector::from_entries([(origin.to_string(), 1)])
                .map_err(|e| e.to_string())?,
            version_created_at: 1_760_000_000_003,
            memory_updated_at: 1_760_000_000_002,
            tombstone: false,
            content_hash: Some(content_hash),
            object_refs: vec![],
        },
        aggregate: Some(aggregate),
    })
}

async fn seed_vault(
    pool: &SqlitePool,
    dir: &Path,
    prefix: &str,
    memories: usize,
    object_bytes: usize,
) -> Result<(), String> {
    let kdf = KdfParams::new(19_456, 1, 4).map_err(|e| e.to_string())?;
    let (descriptor, unlocked): (SpaceKeyDescriptor, UnlockedSpace) =
        SpaceKeyDescriptor::create(VAULT_PASSWORD, kdf).map_err(|e| e.to_string())?;
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    put_descriptor(&mut conn, &descriptor)
        .await
        .map_err(|e| e.to_string())?;
    for index in 0..memories {
        let memory = sealed_memory(prefix, index)?;
        let blob = seal_memory(&unlocked, &memory).map_err(|e| e.to_string())?;
        put_blob(&mut conn, &blob.bytes)
            .await
            .map_err(|e| e.to_string())?;
    }
    let object_id = ObjectId::random();
    let plaintext: Vec<u8> = SENTINEL.bytes().cycle().take(object_bytes).collect();
    let (sealed, digest) =
        seal_object_bytes(&unlocked, object_id, ObjectRole::Original, &plaintext)
            .map_err(|e| e.to_string())?;
    let path = vault_files::object_path(&dir.join("attachments"), &object_id.to_hex())?;
    vault_files::write_durably(&path, &sealed)?;
    put_object_manifest(&mut conn, &sealed[..OBJECT_HEADER_LEN], &digest)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}
