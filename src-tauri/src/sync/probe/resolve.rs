use serde_json::{json, Value};

use super::args::Args;
use super::identity;
use super::library::open;
use crate::sync::capture::ResourceKind;
use crate::sync::resolution::{resolve_plain, Choice, Outcome, Pick};
use crate::sync::versions::open_conflicts;

fn parse_choice(text: &str) -> Result<Choice, String> {
    match text {
        "mine" => Ok(Choice::Mine),
        "theirs" => Ok(Choice::Theirs),
        "both" => Ok(Choice::Both),
        other => Err(format!(
            "--choice must be mine, theirs or both, not {other:?}"
        )),
    }
}

pub async fn run(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let identity = identity::load(args, &dir)?;
    let memory = args.text("memory")?;
    let choice = parse_choice(args.text("choice")?)?;
    let pool = open(&dir).await?;
    let found = {
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        open_conflicts(&mut conn)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|conflict| {
                conflict.resource.kind == ResourceKind::Memory && conflict.resource.id == memory
            })
    };
    let Some(found) = found else {
        pool.close().await;
        return Ok(json!({"resolved": false, "reason": "no open conflict for that memory"}));
    };
    let outcome = resolve_plain(
        &pool,
        &identity.device,
        Pick {
            conflict_id: &found.conflict_id,
            expected_local: &found.local_version_id,
            expected_remote: &found.remote_version_id,
            choice,
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(match outcome {
        Outcome::Resolved { resolution } => json!({
            "resolved": true,
            "copyMemoryId": resolution.copy_memory_id,
            "deletedMemory": resolution.deleted_memory,
        }),
        Outcome::Stale { .. } => json!({"resolved": false, "reason": "stale"}),
    })
}
