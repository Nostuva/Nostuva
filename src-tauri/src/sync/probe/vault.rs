use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use super::args::Args;
use super::identity;
use super::library::open;
use crate::aggregate::{MemoryAggregateV1, MemoryRecord};
use crate::commands::spaces::protect::{protect_space, Dirs, ProtectRequest};
use crate::sync::resolution::{Choice, ConflictEntry, Outcome, Pick};
use crate::sync::versions::DeviceId;
use crate::vault::KdfParams;
use crate::vault_conflicts::{detect_on_unlock, list_protected};
use crate::vault_session::{unlock_space, Session, SESSIONS};
use crate::vault_write::{
    create_memory, delete_trashed, resolve_protected, save_memory, trash_memories, MemoryDraft,
    WriteContext,
};

fn dirs(dir: &Path) -> Result<Dirs, String> {
    let dirs = Dirs {
        attachments: dir.join("attachments"),
        opened_copies: None,
    };
    std::fs::create_dir_all(&dirs.attachments).map_err(|e| e.to_string())?;
    Ok(dirs)
}

fn sha256_text(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

async fn only_vault_space(pool: &SqlitePool) -> Result<String, String> {
    let spaces: Vec<String> =
        sqlx::query_scalar("SELECT space_id FROM vault_spaces ORDER BY space_id")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    match spaces.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err("this library holds no protected space".to_string()),
        _ => Err("--space is required: several protected spaces exist".to_string()),
    }
}

struct Opened {
    pool: SqlitePool,
    dirs: Dirs,
    device: DeviceId,
    space_id: String,
    session: Arc<Session>,
}

impl Opened {
    async fn from(args: &Args) -> Result<Self, String> {
        let dir = args.path("dir")?;
        let device = identity::load(args, &dir)?.device;
        let pool = open(&dir).await?;
        let space_id = match args.optional("space") {
            Some(space) => space.to_string(),
            None => only_vault_space(&pool).await?,
        };
        let session = unlock_space(&SESSIONS, &pool, &space_id, args.text("password")?)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self {
            pool,
            dirs: dirs(&dir)?,
            device,
            space_id,
            session,
        })
    }

    fn context(&self) -> WriteContext<'_> {
        WriteContext {
            pool: &self.pool,
            dirs: &self.dirs,
            device: &self.device,
        }
    }

    async fn close(self) {
        SESSIONS.release_all();
        self.pool.close().await;
    }
}

pub async fn protect(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let device = identity::load(args, &dir)?.device;
    let pool = open(&dir).await?;
    let kdf = KdfParams::new(19_456, 1, 4).map_err(|e| e.to_string())?;
    let report = protect_space(
        &pool,
        &dirs(&dir)?,
        ProtectRequest {
            space_id: args.text("space")?.to_string(),
            password: args.text("password")?.to_string(),
            device,
            kdf,
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(json!({
        "vaultSpaceId": report.vault_space_id,
        "memories": report.memories,
        "sealedObjects": report.sealed_objects,
    }))
}

fn blank_note(title: &str, body: &str) -> MemoryAggregateV1 {
    MemoryAggregateV1 {
        memory: MemoryRecord {
            id: String::new(),
            kind: "note".to_string(),
            title: Some(title.to_string()),
            body: Some(body.to_string()),
            description: None,
            source_url: None,
            source_kind: None,
            payload_json: None,
            is_pinned: false,
            created_at: 0,
            updated_at: 0,
            deleted_at: None,
            date_at: 0,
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
    }
}

pub async fn create(args: &Args) -> Result<Value, String> {
    let opened = Opened::from(args).await?;
    let draft = MemoryDraft {
        aggregate: blank_note(args.text("title")?, args.text("body")?),
        new_files: Vec::new(),
        tag_spellings: Vec::new(),
    };
    let written = create_memory(
        &opened.context(),
        &SESSIONS,
        &opened.space_id,
        Some(opened.session.epoch),
        draft,
    )
    .await
    .map_err(|e| e.to_string())?;
    opened.close().await;
    Ok(json!({"created": written.memory_ids}))
}

pub async fn edit(args: &Args) -> Result<Value, String> {
    let opened = Opened::from(args).await?;
    let memory = args.text("memory")?;
    let mut aggregate = opened
        .session
        .projection
        .get(memory)
        .ok_or_else(|| format!("{memory} is not in the protected space"))?
        .aggregate
        .clone();
    aggregate.memory.body = Some(args.text("body")?.to_string());
    let written = save_memory(
        &opened.context(),
        &SESSIONS,
        &opened.space_id,
        Some(opened.session.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    opened.close().await;
    Ok(json!({"edited": written.memory_ids}))
}

pub async fn delete(args: &Args) -> Result<Value, String> {
    let opened = Opened::from(args).await?;
    let memory_ids = [args.text("memory")?.to_string()];
    trash_memories(
        &opened.context(),
        &SESSIONS,
        &opened.space_id,
        Some(opened.session.epoch),
        &memory_ids,
    )
    .await
    .map_err(|e| e.to_string())?;
    let written = delete_trashed(
        &opened.context(),
        &SESSIONS,
        &opened.space_id,
        Some(opened.session.epoch),
        &memory_ids,
    )
    .await
    .map_err(|e| e.to_string())?;
    opened.close().await;
    Ok(json!({"deleted": written.memory_ids}))
}

async fn open_conflicts(opened: &Opened) -> Result<Vec<ConflictEntry>, String> {
    detect_on_unlock(&opened.pool, &opened.device, &opened.session)
        .await
        .map_err(|e| e.to_string())?;
    let entries = list_protected(&opened.pool, &SESSIONS, &opened.device)
        .await
        .map_err(|e| e.to_string())?;
    Ok(entries
        .into_iter()
        .filter(|entry| {
            entry.space_id.as_deref() == Some(opened.space_id.as_str()) && !entry.locked
        })
        .collect())
}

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

pub async fn resolve(args: &Args) -> Result<Value, String> {
    let opened = Opened::from(args).await?;
    let memory = args.text("memory")?;
    let choice = parse_choice(args.text("choice")?)?;
    let found = open_conflicts(&opened)
        .await?
        .into_iter()
        .find(|entry| entry.memory_id.as_deref() == Some(memory));
    let Some(found) = found else {
        opened.close().await;
        return Ok(
            json!({"resolved": false, "reason": "no open protected conflict for that memory"}),
        );
    };
    let (mine, theirs) = match (&found.mine, &found.theirs) {
        (Some(mine), Some(theirs)) => (mine.version_id.clone(), theirs.version_id.clone()),
        _ => return Err("the conflict has no readable branches".to_string()),
    };
    let outcome = resolve_protected(
        &opened.context(),
        &SESSIONS,
        &opened.space_id,
        Some(opened.session.epoch),
        Pick {
            conflict_id: &found.conflict_id,
            expected_local: &mine,
            expected_remote: &theirs,
            choice,
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    opened.close().await;
    Ok(match outcome {
        Outcome::Resolved { resolution } => json!({
            "resolved": true,
            "copyMemoryId": resolution.copy_memory_id,
            "deletedMemory": resolution.deleted_memory,
        }),
        Outcome::Stale { .. } => json!({"resolved": false, "reason": "stale"}),
    })
}

pub async fn state(args: &Args) -> Result<Value, String> {
    let opened = Opened::from(args).await?;
    let conflicts = open_conflicts(&opened).await?;
    let memories: Vec<Value> = opened
        .session
        .projection
        .list()
        .map(|memory| {
            let record = &memory.aggregate.memory;
            json!({
                "id": record.id,
                "titleSha256": sha256_text(record.title.as_deref().unwrap_or_default()),
                "bodySha256": sha256_text(record.body.as_deref().unwrap_or_default()),
                "conflicted": memory.conflicted,
            })
        })
        .collect();
    let conflicted_ids: Vec<&str> = conflicts
        .iter()
        .filter_map(|entry| entry.memory_id.as_deref())
        .collect();
    let report = json!({
        "space": opened.space_id,
        "memories": memories,
        "openConflicts": conflicts.len(),
        "conflictedMemories": conflicted_ids,
        "unreadableBlobs": opened.session.projection.unreadable_blobs,
    });
    opened.close().await;
    Ok(report)
}
