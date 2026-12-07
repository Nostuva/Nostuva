use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde_json::{json, Value};

use super::args::Args;
use super::library::open;
use crate::vault_files;

fn flip_middle_byte(path: &Path) -> Result<u64, String> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    if length == 0 {
        return Err(format!("{} is empty", path.display()));
    }
    let position = length / 2;
    let mut byte = [0u8; 1];
    file.seek(SeekFrom::Start(position))
        .map_err(|e| e.to_string())?;
    file.read_exact(&mut byte).map_err(|e| e.to_string())?;
    byte[0] ^= 0xff;
    file.seek(SeekFrom::Start(position))
        .map_err(|e| e.to_string())?;
    file.write_all(&byte).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    Ok(position)
}

pub async fn run(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let kind = args.text("kind")?;
    let pool = open(&dir).await?;
    let attachments = dir.join("attachments");
    let result = match kind {
        "original" => {
            let relpath: String =
                sqlx::query_scalar("SELECT storage_relpath FROM attachments ORDER BY id LIMIT 1")
                    .fetch_one(&pool)
                    .await
                    .map_err(|e| e.to_string())?;
            let at = flip_middle_byte(&attachments.join(&relpath))?;
            json!({"corrupted": "original", "path": relpath, "offset": at})
        }
        "thumbnail" => {
            let relpath: String = sqlx::query_scalar(
                "SELECT storage_relpath FROM attachment_thumbs ORDER BY attachment_id LIMIT 1",
            )
            .fetch_one(&pool)
            .await
            .map_err(|e| e.to_string())?;
            let at = flip_middle_byte(&attachments.join(&relpath))?;
            json!({"corrupted": "thumbnail", "path": relpath, "offset": at})
        }
        "sealed-blob" => {
            let blob_id: String =
                sqlx::query_scalar("SELECT blob_id FROM vault_blobs ORDER BY blob_id LIMIT 1")
                    .fetch_one(&pool)
                    .await
                    .map_err(|e| e.to_string())?;
            let mut bytes: Vec<u8> =
                sqlx::query_scalar("SELECT bytes FROM vault_blobs WHERE blob_id = $1")
                    .bind(&blob_id)
                    .fetch_one(&pool)
                    .await
                    .map_err(|e| e.to_string())?;
            let at = bytes.len() / 2;
            bytes[at] ^= 0xff;
            sqlx::query("UPDATE vault_blobs SET bytes = $2 WHERE blob_id = $1")
                .bind(&blob_id)
                .bind(bytes)
                .execute(&pool)
                .await
                .map_err(|e| e.to_string())?;
            json!({"corrupted": "sealed-blob", "blobId": blob_id, "offset": at})
        }
        "sealed-object" => {
            let object_id: String = sqlx::query_scalar(
                "SELECT object_id FROM vault_objects ORDER BY object_id LIMIT 1",
            )
            .fetch_one(&pool)
            .await
            .map_err(|e| e.to_string())?;
            let path = vault_files::object_path(&attachments, &object_id)?;
            let at = flip_middle_byte(&path)?;
            json!({"corrupted": "sealed-object", "objectId": object_id, "offset": at})
        }
        other => return Err(format!("unknown --kind {other:?}")),
    };
    pool.close().await;
    Ok(result)
}
