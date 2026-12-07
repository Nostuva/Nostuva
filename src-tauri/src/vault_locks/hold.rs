use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

pub fn sealed_digest(kind: &str, id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update([0]);
    hasher.update(id.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
async fn schedule_scrub(
    conn: &mut SqliteConnection,
    kind: &str,
    target: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT OR IGNORE INTO vault_conversion_scrub (kind, target) VALUES ($1, $2)")
        .bind(kind)
        .bind(target)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[cfg(test)]
async fn memories_showing(
    conn: &mut SqliteConnection,
    attachment_id: &str,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT memory_id FROM memory_attachments WHERE attachment_id = $1
         UNION
         SELECT memory_id FROM voice_meta WHERE attachment_id = $1
         UNION SELECT memory_id FROM memory_pdf_annotations WHERE layer_attachment_id = $1
         UNION
         SELECT id FROM memories WHERE body IS NOT NULL AND instr(body, $1) > 0",
    )
    .bind(attachment_id)
    .fetch_all(&mut *conn)
    .await
}

#[cfg(test)]
async fn purge_content_derived_from(
    conn: &mut SqliteConnection,
    attachment_id: &str,
) -> Result<(), sqlx::Error> {
    for memory_id in memories_showing(conn, attachment_id).await? {
        for table in ["memory_colors", "memory_signals", "enrichment_jobs"] {
            sqlx::query(&format!("DELETE FROM {table} WHERE memory_id = $1"))
                .bind(&memory_id)
                .execute(&mut *conn)
                .await?;
        }
        sqlx::query("DELETE FROM memory_tags WHERE memory_id = $1 AND added_by = 'auto'")
            .bind(&memory_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

pub async fn remember_sealed(
    conn: &mut SqliteConnection,
    kind: &str,
    ids: &[String],
) -> Result<(), sqlx::Error> {
    for id in ids {
        sqlx::query("INSERT OR IGNORE INTO sealed_resources (resource_kind, resource_digest) VALUES ($1, $2)")
            .bind(kind)
            .bind(sealed_digest(kind, id))
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
pub async fn simulate_legacy_hold(
    conn: &mut SqliteConnection,
    attachment_id: &str,
    vault_space_id: &str,
) -> Result<(), sqlx::Error> {
    let paths: Option<(String, Option<String>, String)> = sqlx::query_as(
        "SELECT a.storage_relpath, t.storage_relpath, a.content_hash
           FROM attachments a LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id
          WHERE a.id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((file, thumbnail, content_hash)) = paths else {
        return Ok(());
    };
    sqlx::query(
        "INSERT OR IGNORE INTO held_attachments (attachment_id, vault_space_id) VALUES ($1, $2)",
    )
    .bind(attachment_id)
    .bind(vault_space_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM attachment_thumbs WHERE attachment_id = $1")
        .bind(attachment_id)
        .execute(&mut *conn)
        .await?;
    for relpath in std::iter::once(file).chain(thumbnail) {
        schedule_scrub(conn, "file", &relpath).await?;
    }
    schedule_scrub(conn, "image_caches", &content_hash).await?;
    schedule_scrub(conn, "opened_copy", attachment_id).await?;
    purge_content_derived_from(conn, attachment_id).await
}

pub async fn release_held_attachments(
    conn: &mut SqliteConnection,
    content_hashes: &[&str],
) -> Result<Vec<String>, sqlx::Error> {
    let mut unlocked = Vec::new();
    for hash in content_hashes {
        let removed = sqlx::query(
            "DELETE FROM held_attachments
              WHERE attachment_id IN (SELECT id FROM attachments WHERE content_hash = $1)",
        )
        .bind(hash)
        .execute(&mut *conn)
        .await?;
        if removed.rows_affected() > 0 && !is_held_by_any_vault(conn, hash).await? {
            unlocked.push((*hash).to_string());
        }
    }
    Ok(unlocked)
}

pub async fn is_held_by_any_vault(
    conn: &mut SqliteConnection,
    content_hash: &str,
) -> Result<bool, sqlx::Error> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM held_attachments h JOIN attachments a ON a.id = h.attachment_id
          WHERE a.content_hash = $1",
    )
    .bind(content_hash)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(found.is_some())
}

#[derive(Debug, Clone)]
pub struct HeldFile {
    pub attachment_id: String,
    pub content_hash: String,
    pub mime_type: String,
    pub storage_relpath: String,
}

pub async fn files_held_by(
    conn: &mut SqliteConnection,
    vault_space_id: &str,
) -> Result<Vec<HeldFile>, sqlx::Error> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT a.id, a.content_hash, a.mime_type, a.storage_relpath
           FROM held_attachments h JOIN attachments a ON a.id = h.attachment_id
          WHERE h.vault_space_id = $1
          ORDER BY a.id",
    )
    .bind(vault_space_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(attachment_id, content_hash, mime_type, storage_relpath)| HeldFile {
                attachment_id,
                content_hash,
                mime_type,
                storage_relpath,
            },
        )
        .collect())
}

pub async fn drop_hold(
    conn: &mut SqliteConnection,
    attachment_id: &str,
    vault_space_id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM held_attachments WHERE attachment_id = $1 AND vault_space_id = $2")
        .bind(attachment_id)
        .bind(vault_space_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn forget_scheduled_scrub(
    conn: &mut SqliteConnection,
    relpath: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vault_conversion_scrub WHERE kind = 'file' AND target = $1")
        .bind(relpath)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn repoint_holds(
    conn: &mut SqliteConnection,
    from_vault: &str,
    to_vault: &str,
    content_hashes: &[String],
) -> Result<(), sqlx::Error> {
    for hash in content_hashes {
        sqlx::query(
            "INSERT OR IGNORE INTO held_attachments (attachment_id, vault_space_id)
             SELECT h.attachment_id, $3
               FROM held_attachments h JOIN attachments a ON a.id = h.attachment_id
              WHERE h.vault_space_id = $2 AND a.content_hash = $1",
        )
        .bind(hash)
        .bind(from_vault)
        .bind(to_vault)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
