use std::path::Path;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::lab::{delete_for_good, second_vault, with_file, Lab};
use crate::aggregate::FileRecord;
use crate::commands::spaces::protect::tests::fixture::cheap_kdf;
use crate::commands::spaces::protect::{
    protect_space_borrowing, ProtectError, ProtectRequest, SpaceReport,
};
use crate::sync::resolution::{Choice, Outcome, Pick};
use crate::sync::versions::DeviceId;
use crate::vault::{put_blob, UnlockedSpace};
use crate::vault_conflicts::{detect_on_unlock, list_protected};
use crate::vault_locks::{
    attachment_lock, memory_lock, repair_plain_files_of_session, route_attachment, Lock, Route,
};
use crate::vault_session::{unlock_space, MediaContext, Session};
use crate::vault_write::seal::seal_aggregate;
use crate::vault_write::{
    collect_garbage, create_memory, delete_trashed, move_between_spaces, move_in_with_key,
    move_in_with_session, move_out_to_library, reconcile_session_holds, resolve_protected,
    restore_memories, save_memory, trash_memories, MemoryDraft, Original, PortableFile,
    WriteContext, HELD_FILE_LOCKED_MESSAGE,
};

async fn legacy_held() -> Lab {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let mut conn = lab.world.pool.acquire().await.unwrap();
    crate::vault_locks::simulate_legacy_hold(&mut conn, &shared.attachment_id, &lab.vault_id)
        .await
        .unwrap();
    drop(conn);
    std::fs::remove_file(lab.world.attachment_file(&shared.relpath)).unwrap();
    crate::commands::spaces::protect::finish_after_commit(
        &lab.world.pool,
        &lab.world.dirs,
        &|_| {},
    )
    .await
    .unwrap();
    lab
}

const SECOND_PASSWORD: &str = "second synthetic password";
const MAGIC: std::ops::Range<usize> = 24..64;

#[tokio::test]
async fn protecting_a_twin_keeps_the_plain_memory_readable_while_locked() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    assert_eq!(holders_of(&lab, &shared).await, Vec::<String>::new());
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(
        memory_lock(&lab.world.pool, "unprotected-1").await.unwrap(),
        Lock::Open
    );
    let session = lab.unlock().await;
    repair_plain_files_of_session(&lab.world.pool, &lab.world.dirs, &session)
        .await
        .unwrap();
    lab.sessions.release_all();
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(
        memory_lock(&lab.world.pool, "unprotected-1").await.unwrap(),
        Lock::Open
    );
}

struct SharedFile {
    attachment_id: String,
    relpath: String,
    hash: String,
    bytes: Vec<u8>,
}

impl SharedFile {
    fn of(lab: &Lab) -> Self {
        let file = lab
            .seeded
            .files
            .iter()
            .find(|file| file.attachment_id == lab.seeded.shared_attachment_id)
            .unwrap();
        Self {
            attachment_id: file.attachment_id.clone(),
            relpath: file.relpath.clone(),
            hash: file.content_hash.clone(),
            bytes: file.bytes.clone(),
        }
    }

    fn magic(&self) -> &[u8] {
        &self.bytes[MAGIC]
    }
}

fn holder_in(session: &Session, shared: &SharedFile) -> String {
    session
        .projection
        .list()
        .find(|memory| {
            memory
                .aggregate
                .files
                .iter()
                .any(|file| file.content_hash == shared.hash)
        })
        .map(|memory| memory.aggregate.memory.id.clone())
        .expect("a memory in the vault carries the shared file")
}

fn plaintext_copies(root: &Path, magic: &[u8]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if bytes.windows(magic.len()).any(|window| window == magic) {
                let relative = path.strip_prefix(root).unwrap().display().to_string();
                found.push((relative, hex::encode(Sha256::digest(&bytes))));
            }
        }
    }
    found.sort();
    found
}

async fn holders_of(lab: &Lab, shared: &SharedFile) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT vault_space_id FROM held_attachments WHERE attachment_id = $1
          ORDER BY vault_space_id",
    )
    .bind(&shared.attachment_id)
    .fetch_all(&lab.world.pool)
    .await
    .unwrap()
}

fn only_library_copy(lab: &Lab, shared: &SharedFile) -> Vec<(String, String)> {
    let attachments = Path::new("local/attachments");
    vec![(
        attachments.join(&shared.relpath).display().to_string(),
        shared.hash.clone(),
    )]
    .into_iter()
    .filter(|_| lab.world.attachment_file(&shared.relpath).exists())
    .collect()
}

async fn assert_back_in_the_library(lab: &Lab, shared: &SharedFile, plain_memories: &[&str]) {
    assert_eq!(holders_of(lab, shared).await, Vec::<String>::new());
    assert_eq!(
        plaintext_copies(&lab.world.root, shared.magic()),
        only_library_copy(lab, shared)
    );
    assert_eq!(
        plaintext_copies(&lab.world.root, shared.magic())[0].1,
        shared.hash
    );
    let served = std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap();
    assert_eq!(served, shared.bytes);
    assert_eq!(
        attachment_lock(&lab.world.pool, &shared.attachment_id)
            .await
            .unwrap(),
        Lock::Open
    );
    assert!(matches!(
        route_attachment(&lab.world.pool, &lab.sessions, &shared.attachment_id, false)
            .await
            .unwrap(),
        Route::Plain
    ));
    for memory_id in plain_memories {
        assert_eq!(
            memory_lock(&lab.world.pool, memory_id).await.unwrap(),
            Lock::Open,
            "{memory_id}"
        );
    }
}

async fn attachment_row_count(lab: &Lab, shared: &SharedFile) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM attachments WHERE id = $1 OR content_hash = $2")
        .bind(&shared.attachment_id)
        .bind(&shared.hash)
        .fetch_one(&lab.world.pool)
        .await
        .unwrap()
}

async fn assert_no_plain_trace(lab: &Lab, shared: &SharedFile) {
    assert_eq!(attachment_row_count(lab, shared).await, 0);
    assert_eq!(holders_of(lab, shared).await, Vec::<String>::new());
    assert!(!lab.world.attachment_file(&shared.relpath).exists());
    assert!(plaintext_copies(&lab.world.root, shared.magic()).is_empty());
}

async fn assert_sealed_everywhere(lab: &Lab, shared: &SharedFile) {
    assert!(plaintext_copies(&lab.world.root, shared.magic()).is_empty());
    assert!(!lab.world.attachment_file(&shared.relpath).exists());
    assert!(attachment_lock(&lab.world.pool, &shared.attachment_id)
        .await
        .unwrap()
        .is_locked());
}

async fn sealed_objects(lab: &Lab, object_id: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM vault_objects WHERE object_id = $1")
        .bind(object_id)
        .fetch_one(&lab.world.pool)
        .await
        .unwrap()
}

async fn unlock_second(lab: &Lab, space_id: &str) -> Arc<Session> {
    unlock_space(&lab.sessions, &lab.world.pool, space_id, SECOND_PASSWORD)
        .await
        .unwrap()
}

async fn collect(lab: &Lab, space_id: &str) {
    collect_garbage(&lab.ctx(), &lab.sessions, space_id, None)
        .await
        .unwrap();
}

async fn served_from(lab: &Lab, shared: &SharedFile) -> Option<(String, Vec<u8>)> {
    let Route::Vault { session, media_id } =
        route_attachment(&lab.world.pool, &lab.sessions, &shared.attachment_id, false)
            .await
            .unwrap()
    else {
        return None;
    };
    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    let slice = session.read_media(&context, &media_id, None).await.unwrap();
    Some((session.space_id().to_string(), slice.bytes.to_vec()))
}

#[tokio::test]
async fn deleting_the_vault_copy_restores_the_file_to_the_library() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    assert_sealed_everywhere(&lab, &shared).await;
    let holder = holder_in(&session, &shared);

    delete_for_good(&lab, &lab.vault_id, &holder).await;
    collect(&lab, &lab.vault_id).await;

    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
    let reopened = lab.reopened().await;
    assert!(reopened.projection.get(&holder).is_none());
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn trashing_a_legacy_vault_copy_repairs_the_plain_twin_immediately() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let holder = holder_in(&session, &shared);
    let ids = [holder.clone()];

    trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;

    let reopened = lab.reopened().await;
    assert!(reopened.projection.get_trashed(&holder).is_some());
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;

    restore_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;

    trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    delete_trashed(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn editing_the_file_out_of_the_vault_copy_restores_it_to_the_library() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let holder = holder_in(&session, &shared);
    let mut aggregate = session.projection.get(&holder).unwrap().aggregate.clone();
    aggregate
        .files
        .retain(|file| file.content_hash != shared.hash);
    aggregate
        .attachments
        .retain(|link| link.content_hash != shared.hash);

    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    collect(&lab, &lab.vault_id).await;

    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn moving_a_protected_twin_between_vaults_keeps_plain_copies_readable() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    let second = unlock_second(&lab, &second_id).await;
    let moved = move_between_spaces(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(first.epoch),
        &second_id,
        Some(second.epoch),
        &[holder],
    )
    .await
    .unwrap();
    collect(&lab, &lab.vault_id).await;
    assert_eq!(
        serves_from(&lab, &second_id, &shared).await,
        Some(shared.bytes.clone())
    );
    lab.sessions.release_all();
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(
        memory_lock(&lab.world.pool, "unprotected-1").await.unwrap(),
        Lock::Open
    );
    unlock_second(&lab, &second_id).await;
    delete_for_good(&lab, &second_id, &moved.moved[0].1).await;
    collect(&lab, &second_id).await;
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
}

#[tokio::test]
async fn moving_out_one_of_two_protected_twins_keeps_both_plain_and_protected_copies_readable() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    unlock_second(&lab, &second_id).await;
    let file = PortableFile {
        record: FileRecord {
            content_hash: shared.hash.clone(),
            mime_type: "application/pdf".into(),
            byte_size: shared.bytes.len() as i64,
            width: None,
            height: None,
            original_name: Some("same.pdf".into()),
            created_at: 5,
            thumbnail: None,
        },
        original: Original::bytes(shared.bytes.clone()),
        thumbnail: None,
    };
    create_memory(
        &lab.ctx(),
        &lab.sessions,
        &second_id,
        None,
        MemoryDraft {
            aggregate: with_file(super::lab::blank("file"), &file),
            new_files: vec![file],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let moved = move_out_to_library(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &[holder])
        .await
        .unwrap();
    assert_eq!(
        memory_lock(&lab.world.pool, &moved.moved[0].1)
            .await
            .unwrap(),
        Lock::Open
    );
    assert_eq!(
        serves_from(&lab, &second_id, &shared).await,
        Some(shared.bytes.clone())
    );
    lab.sessions.release_all();
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(holders_of(&lab, &shared).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_peer_deleting_the_vault_copy_while_locked_restores_the_file_on_unlock() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let holder = holder_in(&session, &shared);
    let lineage = session.projection.get(&holder).unwrap().lineage.clone();
    let sealed_original = lineage
        .object_refs
        .iter()
        .find(|reference| reference.content_hash == shared.hash)
        .unwrap()
        .object_id
        .to_hex();
    let key = session.key();
    let tombstone =
        crate::vault_write::seal::seal_tombstone(&lab.ctx(), &key, &holder, &lineage).unwrap();
    lab.sessions.release_all();
    {
        let mut conn = lab.world.pool.acquire().await.unwrap();
        put_blob(&mut conn, &tombstone).await.unwrap();
    }
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    assert_sealed_everywhere(&lab, &shared).await;

    let unlocked = lab.unlock().await;
    assert!(unlocked.projection.get(&holder).is_none());
    collect(&lab, &lab.vault_id).await;
    assert_eq!(
        holders_of(&lab, &shared).await,
        vec![lab.vault_id.clone()],
        "garbage collection alone never releases a hold"
    );
    assert_eq!(sealed_objects(&lab, &sealed_original).await, 1);

    let restored = reconcile_session_holds(&lab.world.pool, &lab.world.dirs.attachments, &unlocked)
        .await
        .unwrap();
    assert_eq!(restored, 1);
    collect(&lab, &lab.vault_id).await;

    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
    assert_eq!(sealed_objects(&lab, &sealed_original).await, 0);
}

#[tokio::test]
async fn unlocking_after_a_peer_delete_restores_through_the_regular_hold_pass() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let holder = holder_in(&session, &shared);
    let lineage = session.projection.get(&holder).unwrap().lineage.clone();
    let tombstone =
        crate::vault_write::seal::seal_tombstone(&lab.ctx(), &session.key(), &holder, &lineage)
            .unwrap();
    lab.sessions.release_all();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    put_blob(&mut conn, &tombstone).await.unwrap();
    drop(conn);

    let unlocked = lab.unlock().await;
    repair_plain_files_of_session(&lab.world.pool, &lab.world.dirs, &unlocked)
        .await
        .unwrap();
    collect(&lab, &lab.vault_id).await;

    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn a_reimport_of_held_bytes_gets_the_file_back_when_the_vault_copy_is_deleted() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let holder = holder_in(&session, &shared);
    lab.world
        .execute("INSERT INTO memories (id, type, title) VALUES ('reimported', 'file', 'again')")
        .await;
    sqlx::query(
        "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('reimported', $1)",
    )
    .bind(&shared.attachment_id)
    .execute(&lab.world.pool)
    .await
    .unwrap();
    assert!(memory_lock(&lab.world.pool, "reimported")
        .await
        .unwrap()
        .is_locked());
    assert_sealed_everywhere(&lab, &shared).await;

    delete_for_good(&lab, &lab.vault_id, &holder).await;
    collect(&lab, &lab.vault_id).await;

    assert_back_in_the_library(&lab, &shared, &["unprotected-1", "reimported"]).await;
}

#[tokio::test]
async fn a_write_repairs_legacy_holds_even_when_it_edits_another_memory() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    lab.unlock().await;
    delete_for_good(&lab, &lab.vault_id, &lab.memory_id("todo")).await;
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
    assert_eq!(
        serves_from(&lab, &lab.vault_id, &shared).await,
        Some(shared.bytes.clone())
    );
}

#[tokio::test]
async fn moving_a_plain_twin_into_another_vault_does_not_lock_its_neighbour() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    unlock_second(&lab, &second_id).await;
    lab.world
        .execute("INSERT INTO memories (id, type, title) VALUES ('shows-held', 'image', 'again')")
        .await;
    sqlx::query(
        "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('shows-held', $1)",
    )
    .bind(&shared.attachment_id)
    .execute(&lab.world.pool)
    .await
    .unwrap();
    move_in_with_session(
        &lab.ctx(),
        &lab.sessions,
        &second_id,
        None,
        &["shows-held".into()],
    )
    .await
    .unwrap();
    delete_for_good(&lab, &lab.vault_id, &holder).await;
    collect(&lab, &lab.vault_id).await;
    collect(&lab, &second_id).await;
    assert_eq!(
        serves_from(&lab, &second_id, &shared).await,
        Some(shared.bytes.clone())
    );
    lab.sessions.release_all();
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(
        memory_lock(&lab.world.pool, "unprotected-1").await.unwrap(),
        Lock::Open
    );
}

const PLAIN_SPACE: &str = "abcdefabcdefabcdefabcdefabcdef01";
const PROTECT_PASSWORD: &str = "third synthetic password";
const LAST_PLAIN_USER: &str = "unprotected-1";

async fn serves_from(lab: &Lab, vault_id: &str, shared: &SharedFile) -> Option<Vec<u8>> {
    let session = lab.sessions.get(vault_id, None).ok()?;
    let media_id = session.media_id_for(&shared.hash, false)?;
    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    let slice = session.read_media(&context, &media_id, None).await.ok()?;
    Some(slice.bytes.to_vec())
}

fn names_the_file(session: &Session, memory_id: &str, shared: &SharedFile) -> bool {
    session.projection.get(memory_id).is_some_and(|memory| {
        memory
            .aggregate
            .files
            .iter()
            .any(|file| file.content_hash == shared.hash)
    })
}

async fn unlocked_second_vault(lab: &Lab) -> String {
    let second_id = second_vault(lab, SECOND_PASSWORD).await;
    unlock_second(lab, &second_id).await;
    second_id
}

async fn second_vault_key_while_locked(lab: &Lab) -> (String, Arc<UnlockedSpace>) {
    let second_id = second_vault(lab, SECOND_PASSWORD).await;
    let session = unlock_second(lab, &second_id).await;
    let key = session.key();
    lab.sessions.release(&second_id);
    (second_id, key)
}

async fn plain_space_with_the_last_plain_user(lab: &Lab) {
    lab.world
        .execute(&format!(
            "INSERT INTO spaces (id, name, slug) VALUES ('{PLAIN_SPACE}', 'plain two', 'plain-two')"
        ))
        .await;
    lab.world
        .execute(&format!(
            "INSERT INTO space_memories (space_id, memory_id, position) VALUES ('{PLAIN_SPACE}', '{LAST_PLAIN_USER}', 0)"
        ))
        .await;
}

async fn protect_the_plain_space(lab: &Lab) -> Result<SpaceReport, ProtectError> {
    protect_space_borrowing(
        &lab.world.pool,
        &lab.world.dirs,
        ProtectRequest {
            space_id: PLAIN_SPACE.to_string(),
            password: PROTECT_PASSWORD.to_string(),
            device: lab.device.clone(),
            kdf: cheap_kdf(),
        },
        &lab.sessions,
    )
    .await
}

async fn assert_target_keeps_the_file_after_the_first_vault_lets_go(
    lab: &Lab,
    shared: &SharedFile,
    holder: &str,
    target: &str,
    target_password: &str,
) {
    assert_no_plain_trace(lab, shared).await;
    assert_eq!(
        serves_from(lab, target, shared).await.as_deref(),
        Some(shared.bytes.as_slice()),
        "the target vault serves the moved memory's file"
    );

    delete_for_good(&lab, &lab.vault_id, holder).await;
    for vault in [lab.vault_id.as_str(), target] {
        if lab.sessions.get(vault, None).is_ok() {
            collect(lab, vault).await;
        }
    }

    assert_no_plain_trace(lab, shared).await;
    assert_eq!(
        serves_from(lab, target, shared).await.as_deref(),
        Some(shared.bytes.as_slice()),
        "the target vault still serves it after the first vault copy is gone"
    );

    lab.sessions.release_all();
    unlock_space(&lab.sessions, &lab.world.pool, target, target_password)
        .await
        .unwrap();
    assert_eq!(
        serves_from(lab, target, shared).await.as_deref(),
        Some(shared.bytes.as_slice()),
        "only the target vault is unlocked"
    );
    assert_no_plain_trace(lab, shared).await;
}

#[tokio::test]
async fn moving_in_the_last_plain_user_of_a_held_file_into_another_unlocked_vault_keeps_the_file() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let second_id = unlocked_second_vault(&lab).await;

    move_in_with_session(
        &lab.ctx(),
        &lab.sessions,
        &second_id,
        None,
        &[LAST_PLAIN_USER.to_string()],
    )
    .await
    .unwrap();

    let second = lab.sessions.get(&second_id, None).unwrap();
    assert!(names_the_file(&second, LAST_PLAIN_USER, &shared));
    assert_target_keeps_the_file_after_the_first_vault_lets_go(
        &lab,
        &shared,
        &holder,
        &second_id,
        SECOND_PASSWORD,
    )
    .await;
}

#[tokio::test]
async fn moving_in_the_last_plain_user_of_a_held_file_into_the_holding_vault_reuses_its_object() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let original = first
        .projection
        .get(&holder)
        .unwrap()
        .lineage
        .object_refs
        .iter()
        .find(|reference| reference.content_hash == shared.hash)
        .unwrap()
        .object_id
        .to_hex();
    let objects_before = lab.world.count("SELECT COUNT(*) FROM vault_objects").await;

    move_in_with_session(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &[LAST_PLAIN_USER.to_string()],
    )
    .await
    .unwrap();

    let moved = lab.current();
    assert!(names_the_file(&moved, LAST_PLAIN_USER, &shared));
    let moved_refs = &moved
        .projection
        .get(LAST_PLAIN_USER)
        .unwrap()
        .lineage
        .object_refs;
    assert!(moved_refs
        .iter()
        .any(|reference| reference.object_id.to_hex() == original));
    assert_eq!(
        lab.world.count("SELECT COUNT(*) FROM vault_objects").await,
        objects_before,
        "the existing object is reused, nothing is sealed twice"
    );

    delete_for_good(&lab, &lab.vault_id, &holder).await;
    collect(&lab, &lab.vault_id).await;

    assert_eq!(sealed_objects(&lab, &original).await, 1);
    assert_no_plain_trace(&lab, &shared).await;
    assert_eq!(
        serves_from(&lab, &lab.vault_id, &shared).await.as_deref(),
        Some(shared.bytes.as_slice())
    );

    lab.reopened().await;
    assert_eq!(
        serves_from(&lab, &lab.vault_id, &shared).await.as_deref(),
        Some(shared.bytes.as_slice())
    );
}

struct Frozen {
    rows: std::collections::BTreeMap<String, Vec<String>>,
    files: std::collections::BTreeMap<String, String>,
}

async fn freeze(lab: &Lab) -> Frozen {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table'
           AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'memories_fts%' ORDER BY name",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap();
    let mut rows = std::collections::BTreeMap::new();
    for table in tables {
        let columns: Vec<String> =
            sqlx::query_scalar(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .fetch_all(&lab.world.pool)
                .await
                .unwrap();
        let line = columns
            .iter()
            .map(|column| format!("quote(\"{column}\")"))
            .collect::<Vec<_>>()
            .join(" || '|' || ");
        let mut lines: Vec<String> = sqlx::query_scalar(&format!("SELECT {line} FROM \"{table}\""))
            .fetch_all(&lab.world.pool)
            .await
            .unwrap();
        lines.sort();
        rows.insert(table, lines);
    }
    let mut files = std::collections::BTreeMap::new();
    let mut pending = vec![lab.world.root.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(&lab.world.root)
                .unwrap()
                .display()
                .to_string();
            if relative.starts_with("config/memories.db") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            files.insert(relative, hex::encode(Sha256::digest(&bytes)));
        }
    }
    Frozen { rows, files }
}

fn assert_unchanged(before: &Frozen, after: &Frozen) {
    assert_eq!(before.rows, after.rows, "database rows changed");
    assert_eq!(before.files, after.files, "files changed");
}

#[tokio::test]
async fn adding_the_last_plain_user_to_a_locked_vault_is_refused_while_every_holder_is_locked() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let (second_id, key) = second_vault_key_while_locked(&lab).await;
    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    let before = freeze(&lab).await;

    let refused = move_in_with_key(
        &lab.ctx(),
        &lab.sessions,
        &key,
        &[LAST_PLAIN_USER.to_string()],
    )
    .await
    .err()
    .expect("the write is refused");

    assert_eq!(refused.to_string(), HELD_FILE_LOCKED_MESSAGE);
    assert_unchanged(&before, &freeze(&lab).await);
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    assert_sealed_everywhere(&lab, &shared).await;
    assert_eq!(
        lab.world
            .count(&format!(
                "SELECT COUNT(*) FROM vault_blobs WHERE space_id = '{second_id}'"
            ))
            .await,
        1,
        "only the profile blob of the target"
    );
}

#[tokio::test]
async fn adding_the_last_plain_user_to_a_locked_vault_works_while_a_holder_is_unlocked() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let (second_id, key) = second_vault_key_while_locked(&lab).await;

    move_in_with_key(
        &lab.ctx(),
        &lab.sessions,
        &key,
        &[LAST_PLAIN_USER.to_string()],
    )
    .await
    .unwrap();

    let second = unlock_second(&lab, &second_id).await;
    assert!(names_the_file(&second, LAST_PLAIN_USER, &shared));
    assert_target_keeps_the_file_after_the_first_vault_lets_go(
        &lab,
        &shared,
        &holder,
        &second_id,
        SECOND_PASSWORD,
    )
    .await;
}

#[tokio::test]
async fn protecting_a_space_with_the_last_plain_user_is_refused_while_every_holder_is_locked() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    plain_space_with_the_last_plain_user(&lab).await;
    let before = freeze(&lab).await;

    let refused = protect_the_plain_space(&lab)
        .await
        .err()
        .expect("the protection is refused");

    assert_eq!(refused.to_string(), HELD_FILE_LOCKED_MESSAGE);
    assert_unchanged(&before, &freeze(&lab).await);
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    assert_sealed_everywhere(&lab, &shared).await;
}

#[tokio::test]
async fn protecting_a_space_with_the_last_plain_user_works_while_a_holder_is_unlocked() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);

    plain_space_with_the_last_plain_user(&lab).await;

    let report = protect_the_plain_space(&lab).await.unwrap();

    assert_eq!(report.missing_files, 0);
    assert!(report.sealed_objects > 0);
    let third = report.vault_space_id.clone();
    let session = unlock_space(&lab.sessions, &lab.world.pool, &third, PROTECT_PASSWORD)
        .await
        .unwrap();
    assert!(names_the_file(&session, LAST_PLAIN_USER, &shared));
    assert_target_keeps_the_file_after_the_first_vault_lets_go(
        &lab,
        &shared,
        &holder,
        &third,
        PROTECT_PASSWORD,
    )
    .await;
}

#[tokio::test]
async fn resolving_a_protected_conflict_that_drops_a_held_file_never_loses_it() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let holder = holder_in(&session, &shared);
    let projected = session.projection.get(&holder).unwrap();
    let lineage = projected.lineage.clone();
    let original = lineage
        .object_refs
        .iter()
        .find(|reference| reference.content_hash == shared.hash)
        .unwrap()
        .object_id
        .to_hex();

    let mut mine = projected.aggregate.clone();
    mine.memory.title = Some("kept the file".to_string());
    mine.memory.updated_at += 1;
    let mut theirs = projected.aggregate.clone();
    theirs.memory.title = Some("dropped the file".to_string());
    theirs.memory.updated_at += 2;
    theirs.files.retain(|file| file.content_hash != shared.hash);
    theirs
        .attachments
        .retain(|link| link.content_hash != shared.hash);
    let other_device = DeviceId::parse("test-device-b").unwrap();
    let other = WriteContext {
        pool: &lab.world.pool,
        dirs: &lab.world.dirs,
        device: &other_device,
    };
    let key = session.key();
    let local_version = seal_aggregate(
        &lab.ctx(),
        &key,
        mine,
        lineage.object_refs.clone(),
        Vec::new(),
        Some(&lineage),
    )
    .unwrap();
    let remote_version = seal_aggregate(
        &other,
        &key,
        theirs,
        lineage
            .object_refs
            .iter()
            .filter(|reference| reference.content_hash != shared.hash)
            .cloned()
            .collect(),
        Vec::new(),
        Some(&lineage),
    )
    .unwrap();
    {
        let mut conn = lab.world.pool.acquire().await.unwrap();
        put_blob(&mut conn, &local_version.prepared.blobs[0])
            .await
            .unwrap();
        put_blob(&mut conn, &remote_version.prepared.blobs[0])
            .await
            .unwrap();
    }
    lab.sessions.release_all();
    let reopened = lab.unlock().await;
    detect_on_unlock(&lab.world.pool, &lab.device, &reopened)
        .await
        .unwrap();
    let entries = list_protected(&lab.world.pool, &lab.sessions, &lab.device)
        .await
        .unwrap();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];

    let outcome = resolve_protected(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        Pick {
            conflict_id: &entry.conflict_id,
            expected_local: &entry.mine.as_ref().unwrap().version_id,
            expected_remote: &entry.theirs.as_ref().unwrap().version_id,
            choice: Choice::Theirs,
        },
    )
    .await
    .unwrap();
    assert!(matches!(outcome, Outcome::Resolved { .. }));
    assert!(!names_the_file(&lab.current(), &holder, &shared));
    collect(&lab, &lab.vault_id).await;

    assert_eq!(
        sealed_objects(&lab, &original).await,
        1,
        "the object waits for the restore"
    );
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    assert_sealed_everywhere(&lab, &shared).await;

    lab.sessions.release_all();
    let unlocked = lab.unlock().await;
    repair_plain_files_of_session(&lab.world.pool, &lab.world.dirs, &unlocked)
        .await
        .unwrap();
    collect(&lab, &lab.vault_id).await;

    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
    let lab_check = lab.reopened().await;
    assert!(!names_the_file(&lab_check, &holder, &shared));
    collect(&lab, &lab.vault_id).await;
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

async fn name_of(lab: &Lab, shared: &SharedFile) -> String {
    sqlx::query_scalar("SELECT original_name FROM attachments WHERE id = $1")
        .bind(&shared.attachment_id)
        .fetch_one(&lab.world.pool)
        .await
        .unwrap()
}

async fn assert_database_names_nothing_of(lab: &Lab, shared: &SharedFile, name: &str) {
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&lab.world.pool)
        .await
        .unwrap();
    for needle in [name, shared.hash.as_str(), shared.relpath.as_str()] {
        assert_eq!(
            plaintext_copies(&lab.world.root, needle.as_bytes()),
            Vec::<(String, String)>::new(),
            "{needle} is still readable in the data folder"
        );
    }
}

#[tokio::test]
async fn protecting_the_last_plain_user_of_a_held_file_leaves_no_name_or_fingerprint_behind() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let name = name_of(&lab, &shared).await;
    assert_eq!(attachment_row_count(&lab, &shared).await, 1);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    plain_space_with_the_last_plain_user(&lab).await;

    let report = protect_the_plain_space(&lab).await.unwrap();

    assert_eq!(report.missing_files, 0);
    assert_no_plain_trace(&lab, &shared).await;
    assert_database_names_nothing_of(&lab, &shared, &name).await;
    let third = unlock_space(
        &lab.sessions,
        &lab.world.pool,
        &report.vault_space_id,
        PROTECT_PASSWORD,
    )
    .await
    .unwrap();
    assert!(names_the_file(&third, LAST_PLAIN_USER, &shared));
    assert!(names_the_file(&first, &holder, &shared));
}

#[tokio::test]
async fn moving_in_the_last_plain_user_of_a_held_file_leaves_no_name_or_fingerprint_behind() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let name = name_of(&lab, &shared).await;
    lab.unlock().await;
    let second_id = unlocked_second_vault(&lab).await;

    move_in_with_session(
        &lab.ctx(),
        &lab.sessions,
        &second_id,
        None,
        &[LAST_PLAIN_USER.to_string()],
    )
    .await
    .unwrap();

    assert_no_plain_trace(&lab, &shared).await;
    assert_database_names_nothing_of(&lab, &shared, &name).await;
}

#[tokio::test]
async fn unlocking_repairs_active_legacy_twins_without_changing_vault_versions() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let before = lab.blob_count().await;
    let session = lab.unlock().await;
    assert_eq!(
        repair_plain_files_of_session(&lab.world.pool, &lab.world.dirs, &session)
            .await
            .unwrap(),
        1
    );
    assert_eq!(lab.blob_count().await, before);
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
    assert_eq!(
        serves_from(&lab, &lab.vault_id, &shared).await,
        Some(shared.bytes.clone())
    );
    assert_eq!(
        repair_plain_files_of_session(&lab.world.pool, &lab.world.dirs, &session)
            .await
            .unwrap(),
        0
    );
    lab.sessions.release_all();
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn startup_preserves_a_valid_plain_original_before_an_old_scrub_can_delete_it() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let mut conn = lab.world.pool.acquire().await.unwrap();
    crate::vault_locks::simulate_legacy_hold(&mut conn, &shared.attachment_id, &lab.vault_id)
        .await
        .unwrap();
    drop(conn);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(holders_of(&lab, &shared).await, Vec::<String>::new());
}

#[tokio::test]
async fn unrelated_unreadable_blobs_do_not_block_verified_plain_repair() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    sqlx::query("INSERT INTO vault_blobs (blob_id, space_id, padded_len, bytes) VALUES ($1, $2, 4096, zeroblob(4096))")
        .bind("cc".repeat(16)).bind(&lab.vault_id).execute(&lab.world.pool).await.unwrap();
    let session = lab.unlock().await;
    assert_eq!(session.projection.unreadable_blobs, 1);
    assert_eq!(
        reconcile_session_holds(&lab.world.pool, &lab.world.dirs.attachments, &session)
            .await
            .unwrap(),
        1
    );
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn a_missing_readable_sealed_source_preserves_the_hold_for_later_recovery() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let blobs: Vec<(String, Vec<u8>)> = sqlx::query_as("SELECT blob_id, bytes FROM vault_blobs")
        .fetch_all(&lab.world.pool)
        .await
        .unwrap();
    for (id, bytes) in blobs {
        if crate::vault::open_memory(&first.key(), &bytes).is_ok() {
            sqlx::query("UPDATE vault_blobs SET bytes = zeroblob(padded_len) WHERE blob_id = $1")
                .bind(id)
                .execute(&lab.world.pool)
                .await
                .unwrap();
        }
    }
    lab.sessions.release_all();
    let session = lab.unlock().await;
    assert!(session.projection.unreadable_blobs > 0);
    assert_eq!(
        reconcile_session_holds(&lab.world.pool, &lab.world.dirs.attachments, &session)
            .await
            .unwrap(),
        0
    );
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    assert!(!lab.world.attachment_file(&shared.relpath).exists());
}

#[tokio::test]
async fn a_pending_protection_scrub_keeps_a_later_plain_import() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    sqlx::query("INSERT INTO vault_conversion_scrub (kind, target) VALUES ('file', $1)")
        .bind(&shared.relpath)
        .execute(&lab.world.pool)
        .await
        .unwrap();
    crate::commands::spaces::protect::finish_after_commit(
        &lab.world.pool,
        &lab.world.dirs,
        &|_| {},
    )
    .await
    .unwrap();
    std::fs::remove_dir_all(
        lab.world
            .dirs
            .opened_copies
            .as_ref()
            .unwrap()
            .join(&shared.attachment_id),
    )
    .unwrap();
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn startup_does_not_unlock_a_corrupt_plain_original() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let mut conn = lab.world.pool.acquire().await.unwrap();
    crate::vault_locks::simulate_legacy_hold(&mut conn, &shared.attachment_id, &lab.vault_id)
        .await
        .unwrap();
    drop(conn);
    std::fs::write(
        lab.world.attachment_file(&shared.relpath),
        b"damaged original",
    )
    .unwrap();
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();
    assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
    let session = lab.unlock().await;
    assert_eq!(
        reconcile_session_holds(&lab.world.pool, &lab.world.dirs.attachments, &session)
            .await
            .unwrap(),
        1
    );
    assert_back_in_the_library(&lab, &shared, &["unprotected-1"]).await;
}

#[tokio::test]
async fn moving_out_clears_both_legacy_holders_after_verifying_the_sealed_copy() {
    let lab = Lab::protected().await;
    let shared = SharedFile::of(&lab);
    let first = lab.unlock().await;
    let holder = holder_in(&first, &shared);
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    unlock_second(&lab, &second_id).await;
    let file = PortableFile {
        record: FileRecord {
            content_hash: shared.hash.clone(),
            mime_type: "application/pdf".into(),
            byte_size: shared.bytes.len() as i64,
            width: None,
            height: None,
            original_name: Some("same.pdf".into()),
            created_at: 5,
            thumbnail: None,
        },
        original: Original::bytes(shared.bytes.clone()),
        thumbnail: None,
    };
    create_memory(
        &lab.ctx(),
        &lab.sessions,
        &second_id,
        None,
        MemoryDraft {
            aggregate: with_file(super::lab::blank("file"), &file),
            new_files: vec![file],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    for space in [&lab.vault_id, &second_id] {
        crate::vault_locks::simulate_legacy_hold(&mut conn, &shared.attachment_id, space)
            .await
            .unwrap();
    }
    drop(conn);
    std::fs::remove_file(lab.world.attachment_file(&shared.relpath)).unwrap();
    let moved = move_out_to_library(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &[holder])
        .await
        .unwrap();
    assert_eq!(
        memory_lock(&lab.world.pool, &moved.moved[0].1)
            .await
            .unwrap(),
        Lock::Open
    );
    assert_eq!(
        serves_from(&lab, &second_id, &shared).await,
        Some(shared.bytes.clone())
    );
    lab.sessions.release_all();
    assert_eq!(
        std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(holders_of(&lab, &shared).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_held_file_is_never_decrypted_before_commit_and_comes_back_when_the_removal_resumes() {
    use super::remove_protection_cases::kill_removal_at;
    for (stage, committed) in [("before-commit", false), ("committed", true)] {
        let lab = legacy_held().await;
        let shared = SharedFile::of(&lab);
        assert!(!lab.world.attachment_file(&shared.relpath).exists());

        kill_removal_at(stage, &lab);
        let restore =
            crate::vault_files::restore_path(&lab.world.dirs.attachments, &shared.attachment_id)
                .unwrap();
        assert!(
            !restore.exists(),
            "{stage}: nothing decrypted before the commit"
        );
        crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
            .await
            .unwrap();

        if committed {
            assert!(holders_of(&lab, &shared).await.is_empty());
            assert!(!lab.world.attachment_file(&shared.relpath).exists());
            let key = crate::vault_session::retired_key(
                &lab.world.pool,
                &lab.vault_id,
                crate::commands::spaces::protect::tests::fixture::VAULT_PASSWORD,
            )
            .await
            .unwrap();
            crate::vault_write::resume_restore(
                &lab.ctx(),
                &key,
                &crate::sync::exchange::disk::HostDisk,
            )
            .await
            .unwrap();
            assert_eq!(
                std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap(),
                shared.bytes
            );
        } else {
            assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);
            assert!(!lab.world.attachment_file(&shared.relpath).exists());
        }
    }
}

#[tokio::test]
async fn deleting_or_unprotecting_a_whole_vault_puts_a_held_file_back_for_the_plain_memory() {
    for unprotect in [false, true] {
        let lab = legacy_held().await;
        let shared = SharedFile::of(&lab);
        let session = lab.unlock().await;
        assert_eq!(holders_of(&lab, &shared).await, vec![lab.vault_id.clone()]);

        if unprotect {
            crate::vault_write::remove_protection(
                &lab.ctx(),
                &lab.sessions,
                &lab.vault_id,
                session.epoch,
            )
            .await
            .unwrap();
        } else {
            crate::vault_write::delete_protected_space(
                &lab.ctx(),
                &lab.sessions,
                &lab.vault_id,
                session.epoch,
                &super::delete_protected_cases::shown(&session),
                &crate::sync::exchange::disk::HostDisk,
            )
            .await
            .unwrap();
        }
        drop(session);

        assert!(holders_of(&lab, &shared).await.is_empty());
        let readable = std::fs::read(lab.world.attachment_file(&shared.relpath)).unwrap();
        assert_eq!(readable, shared.bytes);
    }
}

struct NoRoom;

impl crate::sync::exchange::disk::DiskSpace for NoRoom {
    fn available_bytes(&self, _path: &std::path::Path) -> std::io::Result<u64> {
        Ok(0)
    }
}

#[tokio::test]
async fn deleting_without_room_to_put_a_shared_file_back_changes_nothing() {
    let lab = legacy_held().await;
    let shared = SharedFile::of(&lab);
    let session = lab.unlock().await;
    let blobs = lab.blob_count().await;
    let holders = holders_of(&lab, &shared).await;
    let file_there = lab.world.attachment_file(&shared.relpath).exists();

    let refused = crate::vault_write::delete_protected_space(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &super::delete_protected_cases::shown(&session),
        &NoRoom,
    )
    .await;

    assert!(refused.is_err());
    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(holders_of(&lab, &shared).await, holders);
    assert_eq!(
        lab.world.attachment_file(&shared.relpath).exists(),
        file_there
    );
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_journal")
            .await,
        0
    );
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        0
    );
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_retired").await,
        0
    );
}
