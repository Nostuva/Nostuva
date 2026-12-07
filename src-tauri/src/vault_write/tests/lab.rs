use std::sync::Arc;

use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::aggregate::{
    CounterEntryRecord, CounterKind, CounterRecord, FileRecord, MemoryAggregateV1,
    SpaceDescriptorV1, VoiceRecord, VoiceSource,
};
use crate::commands::spaces::protect::tests::fixture::{
    cheap_kdf, only_vault_space, s, Seeded, World, HEX_SPACE_ID, VAULT_PASSWORD,
};
use crate::commands::spaces::protect::{protect_space, ProtectRequest};
use crate::sync::versions::DeviceId;
use crate::vault::{
    put_blob, put_descriptor, seal_profile, SealedProfile, SpaceId, SpaceKeyDescriptor,
};
use crate::vault_session::{unlock_space, Session, Sessions};
use crate::vault_write::{delete_trashed, trash_memories, Original, PortableFile, WriteContext};

pub const KINDS: [&str; 8] = [
    "note", "voice", "todo", "counter", "image", "video", "file", "link",
];

pub struct Lab {
    pub _dir: TempDir,
    pub world: World,
    pub seeded: Seeded,
    pub sessions: Sessions,
    pub device: DeviceId,
    pub vault_id: String,
}

impl Lab {
    pub async fn protected() -> Lab {
        Self::protected_after(&[]).await
    }

    pub async fn protected_after(prepare: &[String]) -> Lab {
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        let seeded = world.seed_space_with_every_kind(HEX_SPACE_ID, 100).await;
        for statement in prepare {
            sqlx::query(statement).execute(&world.pool).await.unwrap();
        }
        let device = DeviceId::parse("test-device-a").unwrap();
        let report = protect_space(
            &world.pool,
            &world.dirs,
            ProtectRequest {
                space_id: HEX_SPACE_ID.to_string(),
                password: VAULT_PASSWORD.to_string(),
                device: device.clone(),
                kdf: cheap_kdf(),
            },
        )
        .await
        .unwrap();
        let vault_id = only_vault_space(&world).await;
        Lab {
            _dir: dir,
            world,
            seeded,
            sessions: Sessions::default(),
            device,
            vault_id,
        }
    }

    pub fn ctx(&self) -> WriteContext<'_> {
        WriteContext {
            pool: &self.world.pool,
            dirs: &self.world.dirs,
            device: &self.device,
        }
    }

    pub async fn unlock(&self) -> Arc<Session> {
        unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.vault_id,
            VAULT_PASSWORD,
        )
        .await
        .unwrap()
    }

    pub fn memory_id(&self, kind: &str) -> String {
        self.seeded
            .kinds
            .iter()
            .find(|(candidate, _)| candidate == kind)
            .unwrap_or_else(|| panic!("no seeded memory of kind {kind}"))
            .1
            .clone()
    }

    pub async fn blob_count(&self) -> i64 {
        self.world.count("SELECT COUNT(*) FROM vault_blobs").await
    }

    pub fn current(&self) -> Arc<Session> {
        self.sessions.get(&self.vault_id, None).unwrap()
    }

    pub async fn reopened(&self) -> Arc<Session> {
        self.sessions.release_all();
        self.unlock().await
    }
}

pub fn memory_in(session: &Session, memory_id: &str) -> MemoryAggregateV1 {
    session
        .projection
        .get(memory_id)
        .unwrap_or_else(|| panic!("{memory_id} is not in the projection"))
        .aggregate
        .clone()
}

pub fn file_of(label: &str, mime: &str) -> PortableFile {
    let bytes = format!("{}-file-bytes ", s(label)).repeat(50).into_bytes();
    PortableFile {
        record: FileRecord {
            content_hash: hex::encode(Sha256::digest(&bytes)),
            mime_type: mime.to_string(),
            byte_size: bytes.len() as i64,
            width: None,
            height: None,
            original_name: Some(s(&format!("{label}-name"))),
            created_at: 5,
            thumbnail: None,
        },
        original: Original::bytes(bytes),
        thumbnail: None,
    }
}

pub fn edited(kind: &str, mut aggregate: MemoryAggregateV1) -> MemoryAggregateV1 {
    aggregate.memory.title = Some(s(&format!("edited-title-{kind}")));
    match kind {
        "note" => {
            aggregate.memory.body = Some(
                serde_json::json!({"type": "doc", "content": [{"type": "text", "text": s("edited-body")}]})
                    .to_string(),
            );
        }
        "todo" => {
            let mut task = aggregate.task_items[0].clone();
            task.id = s("edited-task-id");
            task.position += 1;
            task.text = Some(s("edited-task"));
            aggregate.task_items.push(task);
        }
        "voice" => {
            aggregate.voice.as_mut().unwrap().transcript = Some(s("edited-transcript"));
        }
        "counter" => {
            aggregate.counter_entries.push(CounterEntryRecord {
                id: s("edited-entry"),
                entry_date: "2026-02-01".to_string(),
                increment_count: 2,
                note: Some(s("edited-counter-note")),
                created_at: 9,
                updated_at: 9,
            });
        }
        "link" => aggregate.memory.source_url = Some(s("edited-url")),
        _ => aggregate.memory.description = Some(s("edited-description")),
    }
    aggregate
}

pub fn blank(kind: &str) -> MemoryAggregateV1 {
    let mut aggregate = crate::commands::spaces::vault_commands::blank_for_tests(kind);
    aggregate.memory.title = Some(s(&format!("created-title-{kind}")));
    match kind {
        "note" => aggregate.memory.body = Some(s("created-body")),
        "todo" => aggregate.task_items[0].text = Some(s("created-task")),
        "link" => {
            aggregate.memory.source_url = Some(s("created-url"));
            aggregate.memory.source_kind = Some("web".to_string());
        }
        "counter" => {
            aggregate.counter = Some(CounterRecord {
                kind: CounterKind::IncreaseManual,
                start_date: "2026-01-01".to_string(),
                target_date: None,
                total_count: 0,
                days_count: 0,
                current_streak: 0,
                best_streak: 0,
                last_increment_date: None,
                timezone: None,
                text_color: None,
                glow_color: None,
                scene: None,
                continue_as_since: 1,
                origin_kind: None,
                origin_start_date: None,
                origin_target_date: None,
                converted_at: None,
                created_at: 1,
                updated_at: 1,
            });
            aggregate.counter_entries.push(CounterEntryRecord {
                id: s("created-entry"),
                entry_date: "2026-01-02".to_string(),
                increment_count: 1,
                note: Some(s("created-counter-note")),
                created_at: 1,
                updated_at: 1,
            });
        }
        "voice" => {
            aggregate.voice = Some(VoiceRecord {
                attachment_content_hash: None,
                duration_ms: 1000,
                sample_rate: 48_000,
                channels: 1,
                codec: "opus".to_string(),
                source: VoiceSource::Microphone,
                transcript: Some(s("created-transcript")),
                transcript_status: "done".to_string(),
                waveform: None,
                created_at: 1,
                updated_at: 1,
            });
        }
        _ => aggregate.memory.description = Some(s("created-description")),
    }
    aggregate
}

pub fn with_file(mut aggregate: MemoryAggregateV1, file: &PortableFile) -> MemoryAggregateV1 {
    aggregate.files.push(file.record.clone());
    aggregate
        .attachments
        .push(crate::aggregate::AttachmentRecord {
            content_hash: file.record.content_hash.clone(),
            position: Some(0),
            created_at: 1,
        });
    aggregate
}

pub fn created_draft(kind: &str) -> (MemoryAggregateV1, Vec<PortableFile>) {
    let aggregate = blank(kind);
    let mime = match kind {
        "image" => "image/png",
        "video" => "video/mp4",
        "file" => "application/pdf",
        "voice" => "audio/ogg",
        _ => return (aggregate, Vec::new()),
    };
    let file = file_of(&format!("created-{kind}"), mime);
    let mut aggregate = with_file(aggregate, &file);
    if let Some(voice) = aggregate.voice.as_mut() {
        voice.attachment_content_hash = Some(file.record.content_hash.clone());
    }
    (aggregate, vec![file])
}

pub fn file_sizes(root: &std::path::Path) -> std::collections::BTreeMap<String, u64> {
    let mut out = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(relative, entry.metadata().unwrap().len());
            }
        }
    }
    out
}

pub async fn empty_prepared_with_blob(
    lab: &Lab,
    session: &Arc<Session>,
) -> crate::vault_write::commit::Prepared {
    let id = lab.memory_id("note");
    let lineage = session.projection.get(&id).unwrap().lineage.clone();
    let key = session.key();
    let blob = crate::vault_write::seal::seal_tombstone(&lab.ctx(), &key, &id, &lineage).unwrap();
    crate::vault_write::commit::Prepared {
        blobs: vec![blob],
        objects: Vec::new(),
        private_spaces: Default::default(),
    }
}

pub async fn commit_after_relock(
    lab: &Lab,
    session: &Arc<Session>,
    prepared: crate::vault_write::commit::Prepared,
) -> crate::vault_session::SessionResult<()> {
    crate::vault_write::save::write_and_advance(
        &lab.ctx(),
        &lab.sessions,
        session,
        prepared,
        |_| crate::vault_write::save::Change::memories(Vec::new(), Vec::new()),
    )
    .await
    .map(|_| ())
}

pub fn plain_bytes(original: &Original) -> Vec<u8> {
    match original {
        Original::Source(source) => source.read_all(u64::MAX).unwrap().to_vec(),
        Original::Presealed(_) => panic!("a presealed file has no plaintext here"),
    }
}

pub async fn second_vault(lab: &Lab, password: &str) -> String {
    let (descriptor, unlocked) =
        SpaceKeyDescriptor::create_for(SpaceId::random(), password, cheap_kdf()).unwrap();
    let id = descriptor.space_id().to_hex();
    let profile = SealedProfile::new(
        SpaceDescriptorV1 {
            id: id.clone(),
            name: Some(s("second-space")),
            slug: s("second-slug"),
            query_string: String::new(),
            hide_from_dashboard: false,
            backdrop: None,
            icon: None,
            image: None,
            created_at: 1,
            updated_at: 1,
            locked_tags: Vec::new(),
        },
        Vec::new(),
        Vec::new(),
    );
    let blob = seal_profile(&unlocked, &profile).unwrap();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    put_descriptor(&mut conn, &descriptor).await.unwrap();
    put_blob(&mut conn, &blob.bytes).await.unwrap();
    id
}

pub async fn upload_file(
    lab: &Lab,
    session: &Arc<Session>,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> PortableFile {
    let request = crate::vault_stream::UploadRequest {
        name: Some(name.to_string()),
        mime_type: mime.to_string(),
        declared_len: bytes.len() as u64,
    };
    let id = session
        .uploads
        .begin(session.key(), &lab.world.dirs.attachments, request)
        .unwrap();
    for chunk in bytes.chunks(256 * 1024) {
        session
            .uploads
            .push(&id, zeroize::Zeroizing::new(chunk.to_vec()))
            .unwrap();
    }
    session.uploads.finish(&id).unwrap();
    crate::vault_write::presealed_file(session.uploads.claim(&id).unwrap())
}

pub fn portable_record(record: FileRecord) -> PortableFile {
    PortableFile {
        record,
        original: Original::bytes(Vec::new()),
        thumbnail: None,
    }
}

pub async fn delete_for_good(lab: &Lab, space_id: &str, memory_id: &str) {
    let ids = [memory_id.to_string()];
    trash_memories(&lab.ctx(), &lab.sessions, space_id, None, &ids)
        .await
        .expect("the memory moves to Trash");
    delete_trashed(&lab.ctx(), &lab.sessions, space_id, None, &ids)
        .await
        .expect("the trashed memory is deleted");
}
