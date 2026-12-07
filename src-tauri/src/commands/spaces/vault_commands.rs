use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::sync::Arc;

use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

use super::attempts::begin_attempt;
use super::protect::command::{dirs_for, local_device_id};
use super::protect::{protect_space_borrowing, Dirs, ProtectError, ProtectRequest};
use super::types::LockedSpaceCandidate;
use crate::aggregate::{
    CounterRecord, MemoryAggregateV1, MemoryRecord, TagRecord, TaskItemRecord, TaskState,
    TodoRecord,
};
use crate::commands::ingest::memory_type_for_mime;
use crate::db;
use crate::sync::versions::DeviceId;
use crate::tags::tag_key;
use crate::vault::KdfParams;
use crate::vault_locks::{memories_touching_vault, repair_plain_files_of_session};
use crate::vault_session::{
    load_sealed, unlock_key_only, Projection, Session, SessionEpoch, SessionError, SessionResult,
    SESSIONS,
};
use crate::vault_stream::UploadRequest;
use crate::vault_write::{
    attach_poster, collect_garbage, create_memory, delete_trashed, discard_staged_ids,
    move_between_spaces, move_in_with_key, move_in_with_session, move_out_to_space,
    move_to_locked_space, now_ms, presealed_file, restore_memories, save_memory, staged_object_ids,
    tidy_after_unlock, trash_memories, MemoryDraft, PortableFile, WriteContext,
};

pub(super) struct WriteScope {
    pool: SqlitePool,
    dirs: Dirs,
    device: DeviceId,
}

impl WriteScope {
    pub(super) async fn open(app: &AppHandle) -> Result<Self, String> {
        let pool = db::get_pool(app)?;
        let device = local_device_id(&pool).await?;
        Ok(Self {
            pool,
            dirs: dirs_for(app)?,
            device,
        })
    }

    pub(super) fn context(&self) -> WriteContext<'_> {
        WriteContext {
            pool: &self.pool,
            dirs: &self.dirs,
            device: &self.device,
        }
    }
}

pub(crate) fn forget_vectors(app: &AppHandle, memory_ids: &[String]) {
    let index = app.state::<crate::vectors::VectorIndex>();
    for memory_id in memory_ids {
        if let Err(error) = index.remove_memory(memory_id) {
            log::warn!("[vault_locks] could not forget the vectors of a memory: {error}");
        }
    }
}

pub(crate) async fn repair_plain_files(app: &AppHandle, session: &Session) {
    let (Ok(pool), Ok(dirs)) = (db::get_pool(app), dirs_for(app)) else {
        return;
    };
    match repair_plain_files_of_session(&pool, &dirs, session).await {
        Ok(0) => {}
        Ok(restored) => log::info!(
            "[vault_repair] restored {restored} plain attachments affected by an older protection"
        ),
        Err(error) => log::warn!("[vault_repair] restoring plain attachments failed: {error}"),
    }
}

fn readable(error: SessionError) -> String {
    log::warn!("[vault_write] {error}");
    error.to_string()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteResult {
    pub memory_ids: Vec<String>,
    pub memory_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed_explicit: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedMemory {
    pub old_id: String,
    pub new_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMemoryInput {
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub task_texts: Vec<String>,
    #[serde(default)]
    pub files: Vec<UploadedFile>,
    #[serde(default)]
    pub capture_date: Option<i64>,
    #[serde(default)]
    pub counter: Option<NewCounter>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCounter {
    pub kind: crate::aggregate::CounterKind,
    pub start_date: String,
    pub target_date: Option<String>,
    pub timezone: Option<String>,
    pub scene: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedFile {
    pub upload_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadReceipt {
    pub upload_id: String,
    pub content_hash: String,
    pub byte_size: u64,
    pub has_thumbnail: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_date: Option<i64>,
}

fn staged_ids_of(files: &[PortableFile]) -> Vec<String> {
    files.iter().flat_map(staged_object_ids).collect()
}

fn finish_write(
    scope: &WriteScope,
    staged: &[String],
    outcome: SessionResult<crate::vault_write::WriteOutcome>,
) -> Result<WriteResult, String> {
    match outcome {
        Ok(outcome) => Ok(result_of(outcome)),
        Err(error) => {
            discard_staged_ids(&scope.dirs.attachments, staged);
            Err(readable(error))
        }
    }
}

fn result_of(outcome: crate::vault_write::WriteOutcome) -> WriteResult {
    let head_ids = outcome.session.as_ref().and_then(|session| {
        let memory = session.projection.get(outcome.memory_ids.first()?)?;
        Some(
            memory
                .lineage
                .versions
                .iter()
                .map(|(id, _)| id.clone())
                .collect(),
        )
    });
    WriteResult {
        memory_count: outcome.session.as_ref().map(|s| s.projection.len()),
        memory_ids: outcome.memory_ids,
        head_ids,
        removed_explicit: None,
    }
}

async fn repair_after_write(
    app: &AppHandle,
    outcome: &SessionResult<crate::vault_write::WriteOutcome>,
) {
    if let Ok(crate::vault_write::WriteOutcome {
        session: Some(session),
        ..
    }) = outcome
    {
        repair_plain_files(app, session).await;
    }
}

fn epoch_of(epoch: Option<u64>) -> Option<SessionEpoch> {
    epoch.map(SessionEpoch)
}

fn claim_uploads(session: &Session, uploads: &[UploadedFile]) -> SessionResult<Vec<PortableFile>> {
    uploads
        .iter()
        .map(|upload| {
            session
                .uploads
                .claim(&upload.upload_id)
                .map(presealed_file)
                .map_err(SessionError::from)
        })
        .collect()
}

pub fn require_open_session(space_id: &str, epoch: Option<u64>) -> Result<(), String> {
    session_for(space_id, epoch).map(|_| ()).map_err(readable)
}

#[tauri::command]
pub async fn session_patch_space_profile(
    app: AppHandle,
    space_id: String,
    epoch: u64,
    patch: crate::vault_write::SpaceProfilePatch,
) -> Result<(), String> {
    let scope = WriteScope::open(&app).await?;
    crate::vault_write::patch_space_profile(
        &scope.context(),
        &SESSIONS,
        &space_id,
        SessionEpoch(epoch),
        patch,
    )
    .await
    .map_err(|_| "Couldn't update the protected Space. Try again.".to_string())
}

#[cfg(voice_recording)]
pub async fn seal_voice_note(
    app: &AppHandle,
    finished: crate::audio::session::FinishedRecording,
) -> Result<String, String> {
    use crate::aggregate::{VoiceRecord, VoiceSource};
    use crate::audio::session::RecordedOutput;
    let target = finished
        .sealed
        .clone()
        .ok_or_else(|| "This recording isn't for a protected space".to_string())?;
    let RecordedOutput::Memory(bytes) = finished.file.output else {
        return Err("A protected recording must stay in memory".to_string());
    };
    let session = session_for(&target.space_id, target.epoch).map_err(readable)?;
    let attachments = db::get_attachments_dir(app)?;
    let receipt = {
        let session = Arc::clone(&session);
        tokio::task::spawn_blocking(move || {
            seal_bytes(
                &session,
                &attachments,
                Some("voice-note.opus".to_string()),
                "audio/ogg",
                &bytes,
            )
        })
        .await
        .map_err(|error| error.to_string())??
    };
    let scope = WriteScope::open(app).await?;
    let files = claim_uploads(
        &session,
        &[UploadedFile {
            upload_id: receipt.upload_id,
        }],
    )
    .map_err(readable)?;
    let staged = staged_ids_of(&files);
    let input = NewMemoryInput {
        kind: "voice".to_string(),
        title: None,
        body: None,
        description: None,
        source_url: None,
        tags: Vec::new(),
        task_texts: Vec::new(),
        files: Vec::new(),
        capture_date: None,
        counter: None,
    };
    let now = now_ms();
    let mut aggregate = blank_aggregate(&input, &files);
    aggregate.voice = Some(VoiceRecord {
        attachment_content_hash: Some(receipt.content_hash),
        duration_ms: finished.file.duration_ms,
        sample_rate: i64::from(finished.file.sample_rate),
        channels: i64::from(finished.file.channels),
        codec: "opus".to_string(),
        source: VoiceSource::Microphone,
        transcript: None,
        transcript_status: "none".to_string(),
        waveform: (!finished.waveform.is_empty())
            .then(|| serde_json::to_string(&finished.waveform).ok())
            .flatten(),
        created_at: now,
        updated_at: now,
    });
    let draft = MemoryDraft {
        aggregate,
        new_files: files,
        tag_spellings: Vec::new(),
    };
    let outcome = create_memory(
        &scope.context(),
        &SESSIONS,
        &target.space_id,
        epoch_of(target.epoch),
        draft,
    )
    .await;
    repair_after_write(app, &outcome).await;
    finish_write(&scope, &staged, outcome)
        .map(|written| written.memory_ids.into_iter().next().unwrap_or_default())
}

fn session_for(space_id: &str, epoch: Option<u64>) -> SessionResult<Arc<Session>> {
    let session = SESSIONS.get(space_id, epoch_of(epoch))?;
    session.ensure_open()?;
    Ok(session)
}

fn blank_aggregate(input: &NewMemoryInput, files: &[PortableFile]) -> MemoryAggregateV1 {
    let now = now_ms();
    let kind = kind_for(&input.kind, files);
    let is_link = kind == "link";
    let task_items = input
        .task_texts
        .iter()
        .filter(|text| !text.trim().is_empty())
        .enumerate()
        .map(|(position, text)| TaskItemRecord {
            id: crate::vault_write::fresh_id(),
            position: position as i64,
            text: Some(text.trim().to_string()),
            state: TaskState::Pending,
            comment: None,
            deleted_at: None,
            last_transition_at: None,
            last_reset_at: None,
            completed_count: 0,
            created_at: now,
            updated_at: now,
        })
        .collect();
    let mut aggregate = MemoryAggregateV1 {
        memory: MemoryRecord {
            id: String::new(),
            kind: kind.clone(),
            title: input.title.clone(),
            body: input.body.clone(),
            description: input.description.clone(),
            source_url: input.source_url.clone(),
            source_kind: is_link.then(|| "web".to_string()),
            payload_json: None,
            is_pinned: false,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            date_at: input.capture_date.unwrap_or(now),
            date_source: if input.capture_date.is_some() {
                crate::aggregate::DateSource::Capture
            } else {
                crate::aggregate::DateSource::Saved
            },
        },
        tags: input
            .tags
            .iter()
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .map(|name| TagRecord::user(tag_key(name)))
            .collect(),
        removed_tags: Vec::new(),
        files: Vec::new(),
        attachments: Vec::new(),
        pdf_annotations: Vec::new(),
        voice: None,
        signals: Vec::new(),
        todo: (kind == "todo").then_some(TodoRecord {
            last_reset_at: None,
            created_at: now,
            updated_at: now,
        }),
        task_items,
        counter: input.counter.as_ref().map(|counter| CounterRecord {
            kind: counter.kind,
            start_date: counter.start_date.clone(),
            target_date: counter.target_date.clone(),
            total_count: 0,
            days_count: 0,
            current_streak: 0,
            best_streak: 0,
            last_increment_date: None,
            timezone: counter.timezone.clone(),
            text_color: None,
            glow_color: None,
            scene: counter.scene.clone(),
            continue_as_since: 1,
            origin_kind: None,
            origin_start_date: None,
            origin_target_date: None,
            converted_at: None,
            created_at: now,
            updated_at: now,
        }),
        counter_entries: Vec::new(),
        schedules: Vec::new(),
        reset_events: Vec::new(),
        outgoing_links: Vec::new(),
        space_memberships: Vec::new(),
        space_removals: Vec::new(),
        space_layouts: Vec::new(),
    };
    attach_files(&mut aggregate, files, now);
    aggregate
}

fn kind_for(requested: &str, files: &[PortableFile]) -> String {
    match (requested, files.first()) {
        ("file", Some(file)) => memory_type_for_mime(&file.record.mime_type).to_string(),
        _ => requested.to_string(),
    }
}

fn attach_files(aggregate: &mut MemoryAggregateV1, files: &[PortableFile], now: i64) {
    for file in files {
        if aggregate
            .files
            .iter()
            .any(|known| known.content_hash == file.record.content_hash)
        {
            continue;
        }
        aggregate.files.push(file.record.clone());
        aggregate
            .attachments
            .push(crate::aggregate::AttachmentRecord {
                content_hash: file.record.content_hash.clone(),
                position: Some(aggregate.attachments.len() as i64),
                created_at: now,
            });
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GarbageReport {
    pub removed_versions: usize,
    pub removed_files: usize,
}

#[tauri::command]
pub async fn session_collect_garbage(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
) -> Result<GarbageReport, String> {
    let scope = WriteScope::open(&app).await?;
    let collected = collect_garbage(&scope.context(), &SESSIONS, &space_id, epoch_of(epoch))
        .await
        .map_err(readable)?;
    Ok(GarbageReport {
        removed_versions: collected.removed_blobs.len(),
        removed_files: collected.removed_objects.len() + collected.removed_orphan_files,
    })
}

#[cfg(debug_assertions)]
pub async fn age_trash_for_dev(
    app: &AppHandle,
    space_id: &str,
    epoch: Option<u64>,
    days: i64,
) -> Result<Vec<String>, String> {
    let scope = WriteScope::open(app).await?;
    crate::vault_write::age_trash_for_dev(
        &scope.context(),
        &SESSIONS,
        space_id,
        epoch_of(epoch),
        days,
    )
    .await
    .map_err(readable)
}

pub fn collect_garbage_after_unlock(app: &AppHandle, space_id: String, epoch: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let scope = match WriteScope::open(&app).await {
            Ok(scope) => scope,
            Err(error) => {
                log::warn!("[vault_gc] cleanup after unlock could not start: {error}");
                return;
            }
        };
        let tidied = tidy_after_unlock(
            &scope.context(),
            &SESSIONS,
            &space_id,
            epoch_of(Some(epoch)),
            now_ms(),
        )
        .await;
        match tidied {
            Ok(tidied) => {
                if !tidied.purged.is_empty() {
                    log::info!(
                        "[vault_trash] deleted {} memories that stayed in Trash for 30 days",
                        tidied.purged.len()
                    );
                }
                let freed = tidied.collected.removed_blobs.len()
                    + tidied.collected.removed_objects.len()
                    + tidied.collected.removed_orphan_files;
                if freed > 0 {
                    log::info!(
                        "[vault_gc] removed {} superseded versions and {} sealed files",
                        tidied.collected.removed_blobs.len(),
                        tidied.collected.removed_objects.len()
                            + tidied.collected.removed_orphan_files
                    );
                }
            }
            Err(error) => log::warn!("[vault_gc] cleanup after unlock failed: {error}"),
        }
    });
}

#[tauri::command]
pub async fn session_upload_begin(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    name: Option<String>,
    mime_type: String,
    size: u64,
) -> Result<String, String> {
    let session = session_for(&space_id, epoch).map_err(readable)?;
    let key = session.key();
    let attachments = db::get_attachments_dir(&app)?;
    let request = UploadRequest {
        mime_type: crate::vault_write::normalized_mime(name.as_deref(), &mime_type),
        name,
        declared_len: size,
    };
    session
        .uploads
        .begin(key, &attachments, request)
        .map_err(|e| readable(SessionError::from(e)))
}

#[tauri::command]
pub async fn session_upload_document(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    uri: String,
    name: Option<String>,
    mime_type: String,
) -> Result<UploadReceipt, String> {
    #[cfg(target_os = "android")]
    {
        let session = session_for(&space_id, epoch).map_err(readable)?;
        let attachments = db::get_attachments_dir(&app)?;
        tauri::async_runtime::spawn_blocking(move || {
            use std::io::Read;
            let result = (|| {
                session.ensure_open().map_err(readable)?;
                let mut source = crate::commands::document_files::open_reader(&uri)?;
                let limit = crate::vault::MAX_OBJECT_PLAINTEXT;
                let length =
                    std::io::copy(&mut source.by_ref().take(limit + 1), &mut std::io::sink())
                        .map_err(|error| error.to_string())?;
                if length == 0 {
                    return Err(crate::commands::document_files::EMPTY_DOCUMENT.into());
                }
                if length > limit {
                    return Err("The selected document exceeds the protected file limit".into());
                }
                drop(source);
                let mut source = crate::commands::document_files::open_reader(&uri)?;
                let upload = session
                    .uploads
                    .begin(
                        session.key(),
                        &attachments,
                        UploadRequest {
                            mime_type: crate::vault_write::normalized_mime(
                                name.as_deref(),
                                &mime_type,
                            ),
                            name,
                            declared_len: length,
                        },
                    )
                    .map_err(|error| readable(error.into()))?;
                let streamed = (|| {
                    let mut buffer = Zeroizing::new(vec![0u8; 64 * 1024]);
                    loop {
                        session.ensure_open().map_err(readable)?;
                        let read = source
                            .read(&mut buffer)
                            .map_err(|error| error.to_string())?;
                        if read == 0 {
                            break;
                        }
                        session
                            .uploads
                            .push(&upload, Zeroizing::new(buffer[..read].to_vec()))
                            .map_err(|error| readable(error.into()))?;
                    }
                    session.ensure_open().map_err(readable)?;
                    let summary = session
                        .uploads
                        .finish(&upload)
                        .map_err(|error| readable(error.into()))?;
                    Ok(receipt_of(upload.clone(), summary))
                })();
                if streamed.is_err() {
                    session.uploads.cancel(&upload);
                }
                streamed
            })();
            if result.is_err() {
                log::warn!("Protected document import failed");
            }
            result
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, space_id, epoch, uri, name, mime_type);
        Err("Native document uploads are available on Android".into())
    }
}

#[tauri::command]
pub async fn session_upload_chunk(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| format!("missing {name}"))
    };
    let space_id = header("x-space-id")?;
    let upload_id = header("x-upload-id")?;
    let epoch = header("x-epoch")?.parse::<u64>().ok();
    let chunk = super::upload_chunk::decode(request.body())?;
    let session = session_for(&space_id, epoch).map_err(readable)?;
    tokio::task::spawn_blocking(move || session.uploads.push(&upload_id, chunk))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| readable(SessionError::from(e)))
}

#[tauri::command]
pub async fn session_upload_finish(
    space_id: String,
    epoch: Option<u64>,
    upload_id: String,
) -> Result<UploadReceipt, String> {
    let session = session_for(&space_id, epoch).map_err(readable)?;
    let id = upload_id.clone();
    let summary = tokio::task::spawn_blocking(move || session.uploads.finish(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| readable(SessionError::from(e)))?;
    Ok(receipt_of(upload_id, summary))
}

fn receipt_of(upload_id: String, summary: crate::vault_stream::UploadSummary) -> UploadReceipt {
    UploadReceipt {
        upload_id,
        content_hash: summary.content_hash,
        byte_size: summary.byte_size,
        has_thumbnail: summary.has_thumbnail,
        capture_date: None,
    }
}

#[tauri::command]
pub async fn session_upload_path(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    path: String,
    location_choice: Option<crate::privacy::LocationChoice>,
) -> Result<UploadReceipt, String> {
    let session = session_for(&space_id, epoch).map_err(readable)?;
    let attachments = db::get_attachments_dir(&app)?;
    let pool = db::get_pool(&app)?;
    let (source, capture_date) = tokio::task::spawn_blocking(move || {
        let source = crate::commands::ingest::read_source_file(std::path::Path::new(&path))?;
        let capture_date =
            crate::media::capture_date::capture_date_ms(&source.bytes, &source.mime_type);
        Ok::<_, String>((source, capture_date))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| "That file couldn't be read".to_string())?;
    let crate::commands::ingest::SourceFile {
        bytes,
        name,
        mime_type,
    } = source;
    let bytes = Zeroizing::new(
        crate::privacy::prepare_for_storage(&pool, bytes, &mime_type, location_choice).await?,
    );
    tokio::task::spawn_blocking(move || {
        let mut receipt = seal_bytes(&session, &attachments, Some(name), &mime_type, &bytes)?;
        receipt.capture_date = capture_date;
        Ok(receipt)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn seal_bytes(
    session: &Session,
    attachments: &std::path::Path,
    name: Option<String>,
    mime_type: &str,
    bytes: &[u8],
) -> Result<UploadReceipt, String> {
    session.ensure_open().map_err(readable)?;
    let upload = session
        .uploads
        .begin(
            session.key(),
            attachments,
            UploadRequest {
                mime_type: crate::vault_write::normalized_mime(name.as_deref(), mime_type),
                name,
                declared_len: bytes.len() as u64,
            },
        )
        .map_err(|error| readable(error.into()))?;
    let sealed = (|| {
        for chunk in bytes.chunks(1024 * 1024) {
            session.ensure_open().map_err(readable)?;
            session
                .uploads
                .push(&upload, Zeroizing::new(chunk.to_vec()))
                .map_err(|error| readable(error.into()))?;
        }
        session.ensure_open().map_err(readable)?;
        session
            .uploads
            .finish(&upload)
            .map_err(|error| readable(error.into()))
    })();
    match sealed {
        Ok(summary) => Ok(receipt_of(upload, summary)),
        Err(error) => {
            session.uploads.cancel(&upload);
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn session_upload_cancel(
    space_id: String,
    epoch: Option<u64>,
    upload_id: String,
) -> Result<(), String> {
    let session = session_for(&space_id, epoch).map_err(readable)?;
    session.uploads.cancel(&upload_id);
    Ok(())
}

#[tauri::command]
pub async fn session_create_memory(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    input: NewMemoryInput,
) -> Result<WriteResult, String> {
    if input.kind == "voice" || (input.kind == "counter") != input.counter.is_some() {
        return Err("This kind of memory can't be created this way".to_string());
    }
    let scope = WriteScope::open(&app).await?;
    let session = session_for(&space_id, epoch).map_err(readable)?;
    let files = claim_uploads(&session, &input.files).map_err(readable)?;
    let staged = staged_ids_of(&files);
    let aggregate = blank_aggregate(&input, &files);
    let draft = MemoryDraft {
        aggregate,
        new_files: files,
        tag_spellings: input.tags.clone(),
    };
    let outcome = create_memory(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        draft,
    )
    .await;
    repair_after_write(&app, &outcome).await;
    finish_write(&scope, &staged, outcome)
}

#[tauri::command]
pub async fn session_save_memory(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    aggregate: MemoryAggregateV1,
    add_files: Option<Vec<UploadedFile>>,
    tag_names: Option<Vec<String>>,
) -> Result<WriteResult, String> {
    let scope = WriteScope::open(&app).await?;
    let session = session_for(&space_id, epoch).map_err(readable)?;
    let files = claim_uploads(&session, &add_files.unwrap_or_default()).map_err(readable)?;
    let staged = staged_ids_of(&files);
    let mut aggregate = aggregate;
    attach_files(&mut aggregate, &files, now_ms());
    let draft = MemoryDraft {
        aggregate,
        new_files: files,
        tag_spellings: tag_names.unwrap_or_default(),
    };
    let outcome = save_memory(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        draft,
    )
    .await;
    repair_after_write(&app, &outcome).await;
    finish_write(&scope, &staged, outcome)
}

#[tauri::command]
pub async fn session_patch_memory(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_id: String,
    patch: crate::vault_write::MemoryPatch,
    add_files: Option<Vec<UploadedFile>>,
    expected_heads: Option<Vec<String>>,
) -> Result<WriteResult, String> {
    let scope = WriteScope::open(&app).await?;
    let session = session_for(&space_id, epoch).map_err(readable)?;
    let files = claim_uploads(&session, &add_files.unwrap_or_default()).map_err(readable)?;
    let staged = staged_ids_of(&files);
    let removed_explicit = removed_row_tags(&session, &memory_id, &patch);
    let outcome = crate::vault_write::patch_memory(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        &memory_id,
        patch,
        files,
        expected_heads,
    )
    .await;
    repair_after_write(&app, &outcome).await;
    let mut result = finish_write(&scope, &staged, outcome)?;
    result.removed_explicit = removed_explicit;
    Ok(result)
}

fn removed_row_tags(
    session: &crate::vault_session::Session,
    memory_id: &str,
    patch: &crate::vault_write::MemoryPatch,
) -> Option<Vec<String>> {
    let edit = patch.tags.as_ref()?;
    if edit.placement != crate::vault_write::TagPlacement::Row || edit.remove.is_empty() {
        return None;
    }
    let memory = session.projection.get(memory_id)?;
    Some(crate::vault_write::explicit_among(
        &memory.aggregate,
        &edit.remove,
    ))
}

#[tauri::command]
pub async fn session_trash_memories(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_ids: Vec<String>,
) -> Result<WriteResult, String> {
    let scope = WriteScope::open(&app).await?;
    trash_memories(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        &memory_ids,
    )
    .await
    .map(result_of)
    .map_err(readable)
}

#[tauri::command]
pub async fn session_restore_memories(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_ids: Vec<String>,
) -> Result<WriteResult, String> {
    let scope = WriteScope::open(&app).await?;
    restore_memories(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        &memory_ids,
    )
    .await
    .map(result_of)
    .map_err(readable)
}

#[tauri::command]
pub async fn session_delete_trashed(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_ids: Vec<String>,
) -> Result<WriteResult, String> {
    let scope = WriteScope::open(&app).await?;
    delete_trashed(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        &memory_ids,
    )
    .await
    .map(result_of)
    .map_err(readable)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PosterReceipt {
    pub thumbnail_id: String,
    pub stored: bool,
}

#[tauri::command]
pub async fn session_set_poster(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_id: String,
    content_hash: String,
    bytes_base64: String,
) -> Result<PosterReceipt, String> {
    let jpeg = Zeroizing::new(
        base64::engine::general_purpose::STANDARD
            .decode(bytes_base64.as_bytes())
            .map_err(|e| format!("Failed to decode poster bytes: {e}"))?,
    );
    let scope = WriteScope::open(&app).await?;
    let outcome = attach_poster(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        &memory_id,
        &content_hash,
        jpeg,
    )
    .await
    .map_err(readable)?;
    Ok(PosterReceipt {
        thumbnail_id: outcome.thumbnail_id,
        stored: outcome.stored,
    })
}

#[tauri::command]
pub async fn session_move_in(
    app: AppHandle,
    space_id: String,
    epoch: u64,
    memory_ids: Vec<String>,
) -> Result<(), String> {
    let scope = WriteScope::open(&app).await?;
    move_in_with_session(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(Some(epoch)),
        &memory_ids,
    )
    .await
    .map_err(readable)?;
    forget_vectors(&app, &memory_ids);
    crate::scheduler::sync_os_alarms(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn session_move_out(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_ids: Vec<String>,
    destination_space_id: Option<String>,
) -> Result<Vec<MovedMemory>, String> {
    let scope = WriteScope::open(&app).await?;
    move_out_to_space(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch_of(epoch),
        &memory_ids,
        destination_space_id.as_deref(),
    )
    .await
    .map(moved_of)
    .map_err(readable)
}

#[tauri::command]
pub async fn session_move_to_space(
    app: AppHandle,
    from_space_id: String,
    from_epoch: Option<u64>,
    to_space_id: String,
    to_epoch: Option<u64>,
    memory_ids: Vec<String>,
) -> Result<Vec<MovedMemory>, String> {
    let scope = WriteScope::open(&app).await?;
    move_between_spaces(
        &scope.context(),
        &SESSIONS,
        &from_space_id,
        epoch_of(from_epoch),
        &to_space_id,
        epoch_of(to_epoch),
        &memory_ids,
    )
    .await
    .map(moved_of)
    .map_err(readable)
}

#[tauri::command]
pub async fn session_move_to_locked_space(
    app: AppHandle,
    from_space_id: String,
    from_epoch: u64,
    to_space_id: String,
    password: String,
    memory_ids: Vec<String>,
) -> Result<Vec<MovedMemory>, String> {
    SESSIONS
        .get(&from_space_id, Some(SessionEpoch(from_epoch)))
        .map_err(readable)?;
    if from_space_id == to_space_id || password.trim().is_empty() || memory_ids.is_empty() {
        return Err("Choose another protected space and enter its password".into());
    }
    let password = Zeroizing::new(password);
    let ticket = begin_attempt(&app)?;
    let scope = WriteScope::open(&app).await?;
    let key = match unlock_key_only(&scope.pool, &to_space_id, &password).await {
        Ok(key) => {
            ticket.succeeded();
            key
        }
        Err(SessionError::WrongPassword) => return Err(ticket.rejected()),
        Err(error) => return Err(readable(error)),
    };
    move_to_locked_space(
        &scope.context(),
        &SESSIONS,
        &from_space_id,
        SessionEpoch(from_epoch),
        key,
        &memory_ids,
    )
    .await
    .map(moved_of)
    .map_err(readable)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedProtectionView {
    pub pending: usize,
    pub finished: bool,
    pub space_id: String,
    pub slug: String,
    pub moved: Vec<MovedMemory>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RetiredMatch {
    pub space_id: Option<String>,
    pub slug: Option<String>,
    pub name: Option<String>,
    pub moved: usize,
    pub vault_space_id: String,
    pub waiting: usize,
}

pub(crate) async fn salvage_on_this_device(
    app: &AppHandle,
    key: &std::sync::Arc<crate::vault::UnlockedSpace>,
) -> RetiredMatch {
    let mut found = RetiredMatch {
        space_id: None,
        slug: None,
        name: None,
        moved: 0,
        vault_space_id: key.space_id().to_hex(),
        waiting: 0,
    };
    let Ok(scope) = WriteScope::open(app).await else {
        return found;
    };
    match crate::vault_write::salvage_retired(&scope.context(), key).await {
        Ok(salvaged) => {
            found.moved = salvaged.moved;
            found.waiting = salvaged.waiting;
            if let Some(space_id) = salvaged.space_id {
                let row: Option<(String, Option<String>)> =
                    sqlx::query_as("SELECT slug, name FROM spaces WHERE id = $1")
                        .bind(&space_id)
                        .fetch_optional(&scope.pool)
                        .await
                        .ok()
                        .flatten();
                if let Some((slug, name)) = row {
                    found.slug = Some(slug);
                    found.name = name;
                }
                found.space_id = Some(space_id);
            }
        }
        Err(_) => log::warn!(
            "[vault_write] versions written here before protection was removed wait for the next unlock"
        ),
    }
    found
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PendingRemoval {
    pub vault_space_id: String,
    pub space_id: Option<String>,
    pub slug: Option<String>,
    pub name: Option<String>,
    pub remaining: i64,
}

#[tauri::command]
pub async fn pending_removals(app: AppHandle) -> Result<Vec<PendingRemoval>, String> {
    let pool = db::get_pool(&app)?;
    read_pending_removals(&pool)
        .await
        .map_err(|e| e.to_string())
}

async fn read_pending_removals(pool: &SqlitePool) -> Result<Vec<PendingRemoval>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.vault_space_id, r.plain_space_id AS space_id, s.slug, s.name,
                (SELECT count(*) FROM vault_restore_journal j
                 WHERE j.vault_space_id = r.vault_space_id AND j.placed = 0
                   AND j.role = 'original') AS remaining
         FROM vault_restore_runs r LEFT JOIN spaces s ON s.id = r.plain_space_id
         ORDER BY r.rowid",
    )
    .fetch_all(pool)
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoringAttachment {
    pub attachment_id: String,
    pub vault_space_id: String,
}

#[tauri::command]
pub async fn restoring_attachments(app: AppHandle) -> Result<Vec<RestoringAttachment>, String> {
    let pool = db::get_pool(&app)?;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT attachment_id, MIN(vault_space_id) FROM vault_restore_journal
         WHERE placed = 0 GROUP BY attachment_id",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(attachment_id, vault_space_id)| RestoringAttachment {
            attachment_id,
            vault_space_id,
        })
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumedRemoval {
    pub placed: usize,
    pub remaining: usize,
    pub finished: bool,
    pub survivors: usize,
}

#[tauri::command]
pub async fn resume_removal(
    app: AppHandle,
    vault_space_id: String,
    password: String,
) -> Result<ResumedRemoval, String> {
    if password.trim().is_empty() {
        return Err("Enter this Space's password".into());
    }
    let password = Zeroizing::new(password);
    let scope = WriteScope::open(&app).await?;
    let pending = crate::vault_write::restore_run_open(&scope.pool, &vault_space_id)
        .await
        .map_err(readable)?;
    if !pending {
        return Err("Nothing of this space is waiting to be restored".into());
    }
    let ticket = begin_attempt(&app)?;
    let key = match crate::vault_session::retired_key(&scope.pool, &vault_space_id, &password).await
    {
        Ok(key) => {
            ticket.succeeded();
            key
        }
        Err(SessionError::WrongPassword) => return Err(ticket.rejected()),
        Err(error) => return Err(readable(error)),
    };
    let drained = crate::vault_write::resume_restore(
        &scope.context(),
        &key,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .map_err(readable)?;
    log::info!(
        "Resumed restoring a Space: {} journal entries placed, {} left",
        drained.placed,
        drained.remaining
    );
    let remaining = if drained.remaining == 0 {
        0
    } else {
        read_pending_removals(&scope.pool)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|run| run.vault_space_id == vault_space_id)
            .map_or(0, |run| run.remaining as usize)
    };
    Ok(ResumedRemoval {
        placed: drained.placed,
        remaining,
        finished: drained.finished,
        survivors: drained.survivors,
    })
}

#[cfg(test)]
mod removal_count_tests {
    use super::read_pending_removals;

    #[tokio::test]
    async fn pending_removals_count_only_unplaced_originals() {
        let temp = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&temp.path().join("test.db")).await;
        let mixed = "a".repeat(32);
        let only_thumbnails = "b".repeat(32);
        sqlx::query("INSERT INTO vault_restore_runs (vault_space_id) VALUES ($1), ($2)")
            .bind(&mixed)
            .bind(&only_thumbnails)
            .execute(&pool)
            .await
            .unwrap();
        for (vault, role, placed, count) in [
            (&mixed, "original", 0, 4),
            (&mixed, "thumbnail", 0, 5),
            (&mixed, "original", 1, 1),
            (&mixed, "original", 2, 1),
            (&only_thumbnails, "thumbnail", 0, 2),
        ] {
            for index in 0..count {
                sqlx::query(
                    "INSERT INTO vault_restore_journal
                     (vault_space_id, attachment_id, content_hash, role, object_id,
                      object_ref_json, relpath, mime_type, placed)
                     VALUES ($1, $2, 'hash', $3, 'object', '{}', 'path', 'text/plain', $4)",
                )
                .bind(vault)
                .bind(format!("{vault}-{role}-{placed}-{index}"))
                .bind(role)
                .bind(placed)
                .execute(&pool)
                .await
                .unwrap();
            }
        }

        let counts: Vec<_> = read_pending_removals(&pool)
            .await
            .unwrap()
            .into_iter()
            .map(|run| (run.vault_space_id, run.remaining))
            .collect();
        assert_eq!(counts, [(mixed, 4), (only_thumbnails, 0)]);
    }
}

#[tauri::command]
pub async fn session_remove_protection(
    app: AppHandle,
    space_id: String,
    epoch: u64,
    password: String,
) -> Result<RemovedProtectionView, String> {
    let epoch = SessionEpoch(epoch);
    SESSIONS.get(&space_id, Some(epoch)).map_err(readable)?;
    if password.trim().is_empty() {
        return Err("Enter this Space's password".into());
    }
    let password = Zeroizing::new(password);
    let ticket = begin_attempt(&app)?;
    let scope = WriteScope::open(&app).await?;
    match unlock_key_only(&scope.pool, &space_id, &password).await {
        Ok(_) => ticket.succeeded(),
        Err(SessionError::WrongPassword) => return Err(ticket.rejected()),
        Err(error) => return Err(readable(error)),
    }
    let removed =
        crate::vault_write::remove_protection(&scope.context(), &SESSIONS, &space_id, epoch)
            .await
            .map_err(readable)?;
    log::info!(
        "Removed protection from a space ({} memories)",
        removed.renamed.len()
    );
    crate::webview_history::forget_main(&app).await;
    Ok(RemovedProtectionView {
        pending: removed.pending,
        finished: removed.finished,
        space_id: removed.space_id,
        slug: removed.slug,
        moved: removed
            .renamed
            .into_iter()
            .map(|(old_id, new_id)| MovedMemory { old_id, new_id })
            .collect(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePreview {
    pub confirmation: String,
    pub live: usize,
    pub trashed: usize,
}

#[tauri::command]
pub async fn session_delete_preview(space_id: String, epoch: u64) -> Result<DeletePreview, String> {
    let session = SESSIONS
        .get(&space_id, Some(SessionEpoch(epoch)))
        .map_err(readable)?;
    let live = session.projection.list().count();
    let trashed = session.projection.trashed().count();
    Ok(DeletePreview {
        confirmation: crate::vault_write::confirmation_of(&session.projection),
        live,
        trashed,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurvivorItem {
    pub version_id: String,
    pub title: Option<String>,
    pub kind: String,
}

async fn deleted_key(
    app: &AppHandle,
    pool: &sqlx::SqlitePool,
    vault_space_id: &str,
    password: &str,
) -> Result<std::sync::Arc<crate::vault::UnlockedSpace>, String> {
    if password.trim().is_empty() {
        return Err("Enter this Space's password".into());
    }
    let ticket = begin_attempt(app)?;
    match crate::vault_session::retired_key(pool, vault_space_id, password).await {
        Ok(key) => {
            ticket.succeeded();
            Ok(key)
        }
        Err(SessionError::WrongPassword) => Err(ticket.rejected()),
        Err(error) => Err(readable(error)),
    }
}

#[tauri::command]
pub async fn deleted_space_survivors(
    app: AppHandle,
    vault_space_id: String,
    password: String,
) -> Result<Vec<SurvivorItem>, String> {
    let password = Zeroizing::new(password);
    let scope = WriteScope::open(&app).await?;
    let key = deleted_key(&app, &scope.pool, &vault_space_id, &password).await?;
    let found = crate::vault_write::deleted_survivors(&scope.context(), &key)
        .await
        .map_err(readable)?;
    Ok(found
        .into_iter()
        .map(|survivor| SurvivorItem {
            version_id: survivor.version_id,
            title: survivor.title,
            kind: survivor.kind,
        })
        .collect())
}

#[tauri::command]
pub async fn recover_deleted_space(
    app: AppHandle,
    vault_space_id: String,
    password: String,
    keep: bool,
    version_ids: Vec<String>,
) -> Result<ResumedRemoval, String> {
    let password = Zeroizing::new(password);
    let scope = WriteScope::open(&app).await?;
    let key = deleted_key(&app, &scope.pool, &vault_space_id, &password).await?;
    let drained = crate::vault_write::recover_deleted(
        &scope.context(),
        &key,
        keep,
        &version_ids,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .map_err(readable)?;
    log::info!(
        "Settled a deleted space's remaining versions: kept {keep}, {} files placed, {} left",
        drained.placed,
        drained.remaining
    );
    Ok(ResumedRemoval {
        placed: drained.placed,
        remaining: drained.remaining,
        finished: drained.finished,
        survivors: drained.survivors,
    })
}

#[tauri::command]
pub async fn session_delete_protected_space(
    app: AppHandle,
    space_id: String,
    epoch: u64,
    password: String,
    confirmation: String,
) -> Result<(), String> {
    let epoch = SessionEpoch(epoch);
    SESSIONS.get(&space_id, Some(epoch)).map_err(readable)?;
    if password.trim().is_empty() {
        return Err("Enter this Space's password".into());
    }
    let password = Zeroizing::new(password);
    let ticket = begin_attempt(&app)?;
    let scope = WriteScope::open(&app).await?;
    match unlock_key_only(&scope.pool, &space_id, &password).await {
        Ok(_) => ticket.succeeded(),
        Err(SessionError::WrongPassword) => return Err(ticket.rejected()),
        Err(error) => return Err(readable(error)),
    }
    let deleted = crate::vault_write::delete_protected_space(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch,
        &confirmation,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .map_err(readable)?;
    log::info!("Deleted a protected space ({deleted} memories)");
    crate::webview_history::forget_main(&app).await;
    Ok(())
}

fn moved_of(outcome: crate::vault_write::MoveOutcome) -> Vec<MovedMemory> {
    outcome
        .moved
        .into_iter()
        .map(|(old_id, new_id)| MovedMemory { old_id, new_id })
        .collect()
}

#[tauri::command]
pub async fn lock_space(
    app: AppHandle,
    space_id: String,
    password: String,
) -> Result<(), super::protect::ProtectFailure> {
    if password.trim().is_empty() {
        return Err("Password is required".to_string().into());
    }
    let pool = db::get_pool(&app)?;
    let request = ProtectRequest {
        space_id: space_id.clone(),
        password,
        device: local_device_id(&pool).await?,
        kdf: KdfParams::DEFAULT,
    };
    let protection = protect_space_borrowing(&pool, &dirs_for(&app)?, request, &SESSIONS).await;
    crate::scheduler::sync_os_alarms(&app).await;
    match protection {
        Ok(report) => {
            SESSIONS.release(&space_id);
            crate::webview_history::forget_main(&app).await;
            forget_vectors(&app, &report.memory_ids);
            if let Ok(ids) = memories_touching_vault(&pool, &report.vault_space_id).await {
                forget_vectors(&app, &ids);
            }
            log::info!(
                "[lock_space] protected a space as vault {} with {} memories and {} sealed files ({} files were missing)",
                report.vault_space_id,
                report.memories,
                report.sealed_objects,
                report.missing_files
            );
            Ok(())
        }
        Err(error @ ProtectError::UnknownSpace(_)) => Err(error.into()),
        Err(error @ ProtectError::Conflicts(_)) => Err(error.into()),
        Err(error) => {
            log::error!("[lock_space] failed: {error}");
            Err(error.into())
        }
    }
}

#[tauri::command]
pub async fn resolve_locked_spaces_by_password(
    app: AppHandle,
    password: String,
) -> Result<Vec<LockedSpaceCandidate>, String> {
    if password.trim().is_empty() {
        return Ok(vec![]);
    }
    let ticket = begin_attempt(&app)?;
    let pool = db::get_pool(&app)?;
    let matches = candidates_for_password(&pool, &password)
        .await
        .map_err(readable)?;
    if matches.is_empty() {
        let message = ticket.rejected();
        log::info!("[resolve_locked_spaces_by_password] no protected space matched: {message}");
    } else {
        ticket.succeeded();
    }
    Ok(matches)
}

async fn candidates_for_password(
    pool: &SqlitePool,
    password: &str,
) -> SessionResult<Vec<LockedSpaceCandidate>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT space_id FROM vault_spaces ORDER BY space_id")
            .fetch_all(pool)
            .await?;
    let mut matches = Vec::new();
    for space_id in ids {
        let key = match unlock_key_only(pool, &space_id, password).await {
            Ok(key) => key,
            Err(SessionError::WrongPassword) => continue,
            Err(other) => return Err(other),
        };
        let mut conn = pool.acquire().await?;
        let (input, _) = load_sealed(&mut conn, &key).await?;
        let space = input.space.clone();
        let count = Projection::build(input).len();
        matches.push(LockedSpaceCandidate {
            id: space_id,
            slug: space.slug,
            name: space.name,
            icon: space.icon,
            image_attachment_id: None,
            memory_count: count as i64,
        });
    }
    Ok(matches)
}

#[tauri::command]
pub async fn add_memories_to_locked_space(
    app: AppHandle,
    space_id: String,
    memory_ids: Vec<String>,
    password: String,
) -> Result<(), String> {
    if password.trim().is_empty() {
        return Err("Password is required".to_string());
    }
    if memory_ids.is_empty() {
        return Ok(());
    }
    let ticket = begin_attempt(&app)?;
    let scope = WriteScope::open(&app).await?;
    let key = match unlock_key_only(&scope.pool, &space_id, &password).await {
        Ok(key) => {
            ticket.succeeded();
            key
        }
        Err(SessionError::WrongPassword) => return Err(ticket.rejected()),
        Err(other) => return Err(readable(other)),
    };
    let context = scope.context();
    let moved_ids = memory_ids.clone();
    let outcome = if SESSIONS.get(&space_id, None).is_ok() {
        move_in_with_session(&context, &SESSIONS, &space_id, None, &memory_ids)
            .await
            .map(|_| ())
    } else {
        move_in_with_key(&context, &SESSIONS, &key, &memory_ids)
            .await
            .map(|_| ())
    };
    crate::scheduler::sync_os_alarms(&app).await;
    outcome.map_err(readable)?;
    forget_vectors(&app, &moved_ids);
    if let Ok(ids) = memories_touching_vault(&scope.pool, &space_id).await {
        forget_vectors(&app, &ids);
    }
    crate::webview_history::forget_main(&app).await;
    Ok(())
}

#[cfg(test)]
pub(crate) fn blank_for_tests(kind: &str) -> MemoryAggregateV1 {
    let input = NewMemoryInput {
        kind: kind.to_string(),
        title: None,
        body: None,
        description: None,
        source_url: None,
        tags: vec![],
        task_texts: if kind == "todo" {
            vec![crate::vault_write::fresh_id()]
        } else {
            vec![]
        },
        files: vec![],
        capture_date: None,
        counter: None,
    };
    blank_aggregate(&input, &[])
}

#[cfg(test)]
mod capture_date_tests {
    use super::*;
    use crate::aggregate::{DateSource, Package};

    fn new_photo(json_tail: &str) -> NewMemoryInput {
        serde_json::from_str(&format!(r#"{{"kind":"file","files":[]{json_tail}}}"#)).unwrap()
    }

    #[test]
    fn a_sealed_photo_is_dated_when_it_was_taken() {
        let taken = 1_626_255_015_000;
        let aggregate = blank_aggregate(&new_photo(&format!(r#","captureDate":{taken}"#)), &[]);

        assert_eq!(aggregate.memory.date_at, taken);
        assert_eq!(aggregate.memory.date_source, DateSource::Capture);
        assert!(aggregate.memory.created_at > taken);
    }

    #[test]
    fn a_sealed_counter_starts_like_a_library_counter() {
        let input: NewMemoryInput = serde_json::from_str(
            r#"{"kind":"counter","title":"Walks","counter":{"kind":"decrease","startDate":"2026-11-17","targetDate":"2026-12-24","timezone":"Europe/Madrid","scene":"room"}}"#,
        )
        .unwrap();
        let mut aggregate = blank_aggregate(&input, &[]);
        aggregate.memory.id = "sealed-counter".to_string();
        let counter = aggregate.counter.clone().expect("a counter record");

        assert_eq!(aggregate.memory.kind, "counter");
        assert_eq!(counter.target_date.as_deref(), Some("2026-12-24"));
        assert_eq!(counter.continue_as_since, 1);
        assert_eq!((counter.total_count, counter.current_streak), (0, 0));
        aggregate.validate().unwrap();
    }

    #[test]
    fn a_sealed_memory_without_a_capture_date_is_dated_when_saved() {
        let aggregate = blank_aggregate(&new_photo(""), &[]);

        assert_eq!(aggregate.memory.date_at, aggregate.memory.created_at);
        assert_eq!(aggregate.memory.date_source, DateSource::Saved);
    }
}
