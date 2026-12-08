use std::collections::BTreeSet;

use sqlx::{SqliteConnection, SqlitePool};

use super::error::{ProtectError, ProtectResult};
use super::sealing::{is_still_unchanged, SealedSpace};
use super::{Fault, Stage};
use crate::vault::{put_blob, put_descriptor, put_object_manifest};
use crate::vault_locks::{has_plain_reference, remember_sealed};

const ID_CHUNK: usize = 400;

pub async fn commit_protection(
    pool: &SqlitePool,
    sealed: &SealedSpace,
    fault: Fault<'_>,
) -> ProtectResult<()> {
    let mut conn = pool.acquire().await?;
    let secure_delete: i64 = sqlx::query_scalar("PRAGMA secure_delete")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("PRAGMA secure_delete = ON")
        .execute(&mut *conn)
        .await?;
    let outcome = in_immediate_transaction(&mut conn, sealed, fault).await;
    sqlx::query(&format!("PRAGMA secure_delete = {secure_delete}"))
        .execute(&mut *conn)
        .await?;
    outcome
}

async fn in_immediate_transaction(
    conn: &mut SqliteConnection,
    sealed: &SealedSpace,
    fault: Fault<'_>,
) -> ProtectResult<()> {
    sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;
    let body = transaction_body(conn, sealed, fault).await;
    match body {
        Ok(()) => {
            sqlx::query("COMMIT").execute(&mut *conn).await?;
            Ok(())
        }
        Err(error) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            Err(error)
        }
    }
}

async fn transaction_body(
    conn: &mut SqliteConnection,
    sealed: &SealedSpace,
    fault: Fault<'_>,
) -> ProtectResult<()> {
    if !is_still_unchanged(conn, sealed).await? {
        return Err(ProtectError::ChangedDuringProtection);
    }
    sqlx::query("INSERT INTO vault_conversion_guard (token) VALUES (1)")
        .execute(&mut *conn)
        .await?;
    store_sealed(conn, sealed).await?;
    remove_plaintext(conn, sealed).await?;
    sqlx::query("DELETE FROM vault_conversion_guard")
        .execute(&mut *conn)
        .await?;
    fault(Stage::BeforeCommit);
    Ok(())
}

async fn store_sealed(conn: &mut SqliteConnection, space: &SealedSpace) -> ProtectResult<()> {
    put_descriptor(conn, &space.descriptor).await?;
    if space.private_state_required {
        sqlx::query(
            "INSERT OR IGNORE INTO vault_format_requirements VALUES ('private_membership')",
        )
        .execute(&mut *conn)
        .await?;
    }
    for object in &space.objects {
        put_object_manifest(conn, &object.header, &object.digest).await?;
    }
    for blob in &space.blobs {
        put_blob(conn, blob).await?;
    }
    crate::sync::versions::floor::persist_issued(conn).await?;
    sqlx::query("INSERT INTO vault_conversions (vault_space_id, stage) VALUES ($1, 'committed')")
        .bind(space.vault_space_id.to_hex())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn remove_plaintext(conn: &mut SqliteConnection, space: &SealedSpace) -> ProtectResult<()> {
    retire_link_receipts(conn, &space.owned_memory_ids).await?;
    execute_for_ids(
        conn,
        "DELETE FROM memories WHERE id IN ({ids})",
        &space.owned_memory_ids,
    )
    .await?;
    sqlx::query("DELETE FROM spaces WHERE id = $1")
        .bind(&space.space_id)
        .execute(&mut *conn)
        .await?;
    retire_attachments(conn, &space.attachment_ids).await?;
    let removed_tags = remove_unused_tag_descriptors(conn, &space.tag_keys).await?;
    erase_sync_traces(conn, space, &removed_tags).await
}

pub(crate) async fn remove_loose_memories(
    conn: &mut SqliteConnection,
    memory_ids: &[String],
    attachment_ids: &BTreeSet<String>,
    tag_keys: &BTreeSet<String>,
) -> ProtectResult<()> {
    sqlx::query("INSERT INTO vault_conversion_guard (token) VALUES (1)")
        .execute(&mut *conn)
        .await?;
    retire_link_receipts(conn, memory_ids).await?;
    execute_for_ids(conn, "DELETE FROM memories WHERE id IN ({ids})", memory_ids).await?;
    retire_attachments(conn, attachment_ids).await?;
    let removed_tags = remove_unused_tag_descriptors(conn, tag_keys).await?;
    erase_resource_traces(conn, "memory", memory_ids).await?;
    erase_resource_traces(conn, "tag", &removed_tags).await?;
    sqlx::query("DELETE FROM vault_conversion_guard")
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn retire_link_receipts(
    conn: &mut SqliteConnection,
    memory_ids: &[String],
) -> ProtectResult<()> {
    execute_for_ids(
        conn,
        "UPDATE link_creation_receipts SET source_url = '', space_id = NULL WHERE memory_id IN ({ids})",
        memory_ids,
    )
    .await
}

async fn retire_attachments(
    conn: &mut SqliteConnection,
    attachment_ids: &BTreeSet<String>,
) -> ProtectResult<()> {
    for attachment_id in attachment_ids {
        if has_plain_reference(&mut *conn, attachment_id).await? {
            continue;
        }
        if crate::vault_write::restore_pending_for(&mut *conn, attachment_id).await? {
            return Err(ProtectError::RestoreUnfinished);
        }
        let paths: Option<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT a.storage_relpath, t.storage_relpath, a.content_hash
             FROM attachments a LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id
             WHERE a.id = $1",
        )
        .bind(attachment_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((file, thumbnail, content_hash)) = paths else {
            continue;
        };
        for relpath in std::iter::once(file).chain(thumbnail) {
            schedule_scrub(conn, "file", &relpath).await?;
        }
        // The display copy and display-sized copies are plaintext pictures of the same file.
        schedule_scrub(conn, "image_caches", &content_hash).await?;
        schedule_scrub(conn, "opened_copy", attachment_id).await?;
        sqlx::query("DELETE FROM attachments WHERE id = $1")
            .bind(attachment_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn schedule_scrub(
    conn: &mut SqliteConnection,
    kind: &str,
    target: &str,
) -> ProtectResult<()> {
    sqlx::query("INSERT OR IGNORE INTO vault_conversion_scrub (kind, target) VALUES ($1, $2)")
        .bind(kind)
        .bind(target)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn remove_unused_tag_descriptors(
    conn: &mut SqliteConnection,
    tag_keys: &BTreeSet<String>,
) -> ProtectResult<Vec<String>> {
    let mut removed = Vec::new();
    for key in tag_keys {
        let deleted = sqlx::query(
            "DELETE FROM tag_meta
             WHERE tag_key = $1 AND system_behavior IS NULL
               AND NOT EXISTS (
                 SELECT 1 FROM memory_tags WHERE tag_key = tag_meta.tag_key AND added_by = 'user'
               )
               AND NOT EXISTS (SELECT 1 FROM space_locked_tags WHERE tag_key = tag_meta.tag_key)",
        )
        .bind(key)
        .execute(&mut *conn)
        .await?;
        if deleted.rows_affected() > 0 {
            removed.push(key.clone());
        }
    }
    Ok(removed)
}

async fn erase_sync_traces(
    conn: &mut SqliteConnection,
    space: &SealedSpace,
    removed_tags: &[String],
) -> ProtectResult<()> {
    erase_resource_traces(conn, "memory", &space.owned_memory_ids).await?;
    for id in &space.external_history_ids {
        sqlx::query("INSERT INTO sync_resource_versions (resource_kind, resource_id) VALUES ('memory', ?) ON CONFLICT(resource_kind, resource_id) DO UPDATE SET local_revision = local_revision + 1")
            .bind(id).execute(&mut *conn).await?;
        let resource =
            crate::sync::capture::ResourceRef::new(crate::sync::capture::ResourceKind::Memory, id);
        crate::sync::versions::commit_resource(conn, &space.device, &resource)
            .await
            .map_err(|error| ProtectError::Database(error.to_string()))?;
        sqlx::query("DELETE FROM sync_version_payloads WHERE version_id IN (SELECT version_id FROM sync_versions WHERE resource_kind = 'memory' AND resource_id = ?) AND version_id NOT IN (SELECT version_id FROM sync_local_heads WHERE resource_kind = 'memory' AND resource_id = ?)")
            .bind(id).bind(id).execute(&mut *conn).await?;
    }
    erase_resource_traces(conn, "space", std::slice::from_ref(&space.space_id)).await?;
    erase_resource_traces(conn, "tag", removed_tags).await?;
    let pending_reference_ids: Vec<String> = space
        .owned_memory_ids
        .iter()
        .cloned()
        .chain(space.external_history_ids.iter().cloned())
        .chain(std::iter::once(space.space_id.clone()))
        .collect();
    execute_for_ids(
        conn,
        "DELETE FROM sync_pending_references WHERE memory_id IN ({ids})",
        &pending_reference_ids,
    )
    .await?;
    Ok(())
}

async fn erase_resource_traces(
    conn: &mut SqliteConnection,
    kind: &str,
    ids: &[String],
) -> ProtectResult<()> {
    remember_sealed(conn, kind, ids).await?;
    erase_resource_history(conn, kind, ids).await
}

async fn erase_resource_history(
    conn: &mut SqliteConnection,
    kind: &str,
    ids: &[String],
) -> ProtectResult<()> {
    let versions = format!(
        "SELECT version_id FROM sync_versions WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"
    );
    let statements = [
        format!("DELETE FROM sync_conflicts WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"),
        format!("DELETE FROM sync_peer_heads WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"),
        format!("DELETE FROM sync_local_heads WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"),
        format!("DELETE FROM sync_version_payloads WHERE version_id IN ({versions})"),
        format!("DELETE FROM sync_version_parents WHERE version_id IN ({versions})"),
        format!("DELETE FROM sync_versions WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"),
        format!("DELETE FROM sync_resource_versions WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"),
        format!("DELETE FROM sync_tombstones WHERE resource_kind = '{kind}' AND resource_id IN ({{ids}})"),
    ];
    for statement in &statements {
        execute_for_ids(conn, statement, ids).await?;
    }
    Ok(())
}

async fn execute_for_ids(
    conn: &mut SqliteConnection,
    template: &str,
    ids: &[String],
) -> ProtectResult<()> {
    for chunk in ids.chunks(ID_CHUNK) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = template.replace("{ids}", &placeholders);
        let mut query = sqlx::query(&sql);
        for id in chunk {
            query = query.bind(id);
        }
        query.execute(&mut *conn).await?;
    }
    Ok(())
}
