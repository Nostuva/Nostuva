use std::collections::HashMap;

use serde_json::{json, Value};

use super::args::Args;
use super::library::open;
use crate::vault::{get_descriptor, open_memory, open_profile, SpaceId, UnlockedSpace};

pub async fn run(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let password = args.text("password")?;
    let pool = open(&dir).await?;
    let rows: Vec<(String, String, Vec<u8>)> =
        sqlx::query_as("SELECT blob_id, space_id, bytes FROM vault_blobs ORDER BY blob_id")
            .fetch_all(&pool)
            .await
            .map_err(|e| e.to_string())?;
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    let mut spaces: HashMap<String, Option<UnlockedSpace>> = HashMap::new();
    let (mut opened, mut failed) = (0usize, Vec::new());
    for (blob_id, space_id, bytes) in &rows {
        if !spaces.contains_key(space_id) {
            let descriptor = get_descriptor(
                &mut conn,
                SpaceId::parse(space_id).map_err(|e| e.to_string())?,
            )
            .await
            .map_err(|e| e.to_string())?;
            spaces.insert(
                space_id.clone(),
                descriptor.and_then(|descriptor| descriptor.unlock(password).ok()),
            );
        }
        let readable = match &spaces[space_id] {
            Some(space) => open_memory(space, bytes).is_ok() || open_profile(space, bytes).is_ok(),
            None => false,
        };
        if readable {
            opened += 1;
        } else {
            failed.push(blob_id.clone());
        }
    }
    drop(conn);
    pool.close().await;
    Ok(json!({"blobs": rows.len(), "opened": opened, "failed": failed.len(), "failedIds": failed}))
}
