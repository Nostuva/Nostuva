//! Files a safety copy's database names stay in the live attachment folder until the copy
//! expires or is deleted. Every cleanup that removes library files asks `is_held` first.
//!
//! A file is held by its key: the content hash its name starts with (an original, its
//! thumbnail and display copies) or its sealed object id.

use std::path::Path;

use sqlx::{Executor, Sqlite, SqliteConnection, SqlitePool};

const CONTENT_HASH_LEN: usize = 64;
const OBJECT_ID_LEN: usize = 32;

fn is_hex(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The hold key of a library file, from its name.
pub fn file_key(path: &str) -> Option<String> {
    let name = Path::new(path).file_name()?.to_str()?;
    if let Some(hash) = name.get(..CONTENT_HASH_LEN).filter(|hash| is_hex(hash)) {
        return Some(hash.to_string());
    }
    (name.len() == OBJECT_ID_LEN && is_hex(name)).then(|| name.to_string())
}

pub async fn is_held<'e, E>(executor: E, key: &str) -> Result<bool, sqlx::Error>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM sync_snapshot_files WHERE file_key = $1)")
        .bind(key)
        .fetch_one(executor)
        .await
}

/// Whether the library file at `path` is held; a name without a key is never held.
pub async fn path_is_held<'e, E>(executor: E, path: &str) -> Result<bool, sqlx::Error>
where
    E: Executor<'e, Database = Sqlite>,
{
    match file_key(path) {
        Some(key) => is_held(executor, &key).await,
        None => Ok(false),
    }
}

/// When the copies holding `key` were taken (the oldest) and when the last of them expires.
pub async fn held_between(pool: &SqlitePool, key: &str) -> Result<Option<(i64, i64)>, String> {
    let row: (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT min(s.created_at), max(s.created_at)
           FROM sync_snapshot_files f JOIN sync_snapshots s ON s.id = f.snapshot_id
          WHERE f.file_key = $1",
    )
    .bind(key)
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(row
        .0
        .zip(row.1)
        .map(|(oldest, newest)| (oldest, newest + super::KEEP_FOR_MS)))
}

/// Drops every copy's hold on `key`, so the next cleanup can remove that file. Restoring one
/// of those copies later brings its memory back without the file.
pub async fn let_go_of<'e, E>(executor: E, key: &str) -> Result<(), String>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query("DELETE FROM sync_snapshot_files WHERE file_key = $1")
        .bind(key)
        .execute(executor)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub(super) async fn record(
    conn: &mut SqliteConnection,
    snapshot_id: &str,
    relpaths: &[String],
) -> Result<(), sqlx::Error> {
    for relpath in relpaths {
        let Some(key) = file_key(relpath) else {
            continue;
        };
        sqlx::query(
            "INSERT OR IGNORE INTO sync_snapshot_files (snapshot_id, file_key, relpath)
             VALUES ($1, $2, $3)",
        )
        .bind(snapshot_id)
        .bind(key)
        .bind(relpath)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub(super) async fn relpaths_of(
    pool: &SqlitePool,
    snapshot_id: &str,
) -> Result<Vec<String>, String> {
    sqlx::query_scalar("SELECT relpath FROM sync_snapshot_files WHERE snapshot_id = $1")
        .bind(snapshot_id)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())
}

pub async fn all_relpaths(pool: &SqlitePool) -> Result<Vec<String>, String> {
    sqlx::query_scalar("SELECT DISTINCT relpath FROM sync_snapshot_files")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())
}

/// Forgets the copy `snapshot_id`, then removes the files only it kept: those no other copy
/// holds and no attachment, thumbnail or sealed object of the library still names.
pub(super) async fn release(
    pool: &SqlitePool,
    attachments: &Path,
    snapshot_id: &str,
) -> Result<usize, String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let released: Vec<(String, String)> = sqlx::query_as(
        "DELETE FROM sync_snapshot_files WHERE snapshot_id = $1 RETURNING file_key, relpath",
    )
    .bind(snapshot_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM sync_snapshots WHERE id = $1")
        .bind(snapshot_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let mut removed = 0;
    let mut caches = Vec::new();
    for (key, relpath) in released {
        if is_held(&mut *tx, &key).await.map_err(|e| e.to_string())?
            || still_named(&mut tx, &key, &relpath).await?
        {
            continue;
        }
        if crate::vault_files::remove_file_and_empty_parents(attachments, &relpath).is_ok() {
            removed += 1;
        }
        if key.len() == CONTENT_HASH_LEN {
            caches.push(key);
        }
    }
    // An import claiming the same hash takes the same write lock, so it can't land in between.
    for hash in caches {
        crate::media::derived::discard(attachments, &hash);
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(removed)
}

async fn still_named(tx: &mut SqliteConnection, key: &str, relpath: &str) -> Result<bool, String> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachments WHERE content_hash = $1 OR storage_relpath = $2)
             OR EXISTS(SELECT 1 FROM attachment_thumbs WHERE storage_relpath = $2)
             OR EXISTS(SELECT 1 FROM vault_objects WHERE object_id = $1)",
    )
    .bind(key)
    .bind(relpath)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::file_key;

    #[test]
    fn a_file_is_held_by_its_hash_or_its_object_id() {
        let hash = "ab".repeat(32);
        assert_eq!(file_key(&format!("ab/ab/{hash}.jpg")), Some(hash.clone()));
        assert_eq!(
            file_key(&format!("thumbs/ab/ab/{hash}_card.jpg")),
            Some(hash)
        );
        let object = "cd".repeat(16);
        assert_eq!(
            file_key(&format!("vault/objects/cd/{object}")),
            Some(object)
        );
        assert_eq!(file_key("notes/readme.txt"), None);
    }
}
