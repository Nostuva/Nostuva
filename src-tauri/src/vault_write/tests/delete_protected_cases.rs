use sha2::{Digest, Sha256};

use super::lab::Lab;
use super::trio::Trio;
use crate::commands::spaces::protect::tests::fixture::{s, VAULT_PASSWORD};
use crate::vault_session::{unlock_space, unlock_with_password, SessionError};
use crate::vault_write::delete_protected_space;

#[tokio::test]
async fn deleting_a_protected_space_deletes_its_memories_and_keeps_files_other_memories_use() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let pool = &lab.world.pool;
    let memories = lab.world.count("SELECT count(*) FROM memories").await;
    let spaces = lab.world.count("SELECT count(*) FROM spaces").await;

    let deleted = delete_protected_space(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &super::delete_protected_cases::shown(&session),
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();
    drop(session);

    assert!(deleted > 0);
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        memories
    );
    assert_eq!(lab.world.count("SELECT count(*) FROM spaces").await, spaces);
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM held_attachments")
            .await,
        0
    );
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_objects").await,
        0
    );
    let shared: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id WHERE ma.memory_id = 'unprotected-1'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!shared.is_empty());
    for (hash, relpath) in shared {
        let bytes = std::fs::read(lab.world.dirs.attachments.join(relpath)).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }
    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    assert!(matches!(
        unlock_space(&lab.sessions, pool, &lab.vault_id, VAULT_PASSWORD).await,
        Err(SessionError::UnknownSpace)
    ));
    assert!(unlock_with_password(&lab.sessions, pool, VAULT_PASSWORD)
        .await
        .unwrap()
        .is_none());
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn a_peer_sees_the_deleted_space_retire_and_gets_no_plain_copies() {
    let trio = Trio::new().await;
    let memories = trio.b.world.count("SELECT count(*) FROM memories").await;
    let session = trio.a.unlock().await;
    delete_protected_space(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &super::delete_protected_cases::shown(&session),
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();
    drop(session);

    trio.b.pull_from(&trio.a).await;

    assert!(matches!(
        unlock_space(
            &trio.b.sessions,
            &trio.b.world.pool,
            &trio.b.vault_id,
            VAULT_PASSWORD
        )
        .await,
        Err(SessionError::UnknownSpace)
    ));
    assert_eq!(
        trio.b.world.count("SELECT count(*) FROM memories").await,
        memories
    );
}

pub(super) fn shown(session: &crate::vault_session::Session) -> String {
    crate::vault_write::confirmation_of(&session.projection)
}

fn disk() -> crate::sync::exchange::disk::HostDisk {
    crate::sync::exchange::disk::HostDisk
}

#[tokio::test]
async fn a_delete_with_ids_other_than_the_ones_shown_changes_nothing() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let blobs = lab.blob_count().await;
    let mut confirmed = shown(&session);
    confirmed.push('0');

    let refused = delete_protected_space(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &confirmed,
        &disk(),
    )
    .await;

    assert!(refused.is_err());
    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        0
    );
    drop(session);
    assert!(lab.reopened().await.projection.len() > 0);
}

#[tokio::test]
async fn a_kill_before_the_delete_commits_changes_nothing() {
    let lab = Lab::protected().await;
    let blobs = lab.blob_count().await;
    let plain = lab.world.count("SELECT count(*) FROM memories").await;

    super::remove_protection_cases::kill_delete_at("before-commit", &lab);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();

    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        plain
    );
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        0
    );
    assert!(lab.unlock().await.projection.len() > 0);
}

#[tokio::test]
async fn a_kill_after_the_delete_commits_deletes_only_what_was_shown_and_finishes_with_the_password(
) {
    let lab = Lab::protected().await;
    let plain = lab.world.count("SELECT count(*) FROM memories").await;
    let shared: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id WHERE ma.memory_id = 'unprotected-1'",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap();

    super::remove_protection_cases::kill_delete_at("committed", &lab);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        1
    );
    assert!(matches!(
        unlock_space(
            &lab.sessions,
            &lab.world.pool,
            &lab.vault_id,
            VAULT_PASSWORD
        )
        .await,
        Err(SessionError::UnknownSpace)
    ));
    let key = crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();

    let finished = crate::vault_write::resume_restore(&lab.ctx(), &key, &disk())
        .await
        .unwrap();

    assert!(finished.finished);
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        plain
    );
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        0
    );
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_objects").await,
        0
    );
    for (hash, relpath) in shared {
        let bytes = std::fs::read(lab.world.dirs.attachments.join(relpath)).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }
}

#[tokio::test]
async fn the_same_file_in_another_protected_space_survives_the_delete() {
    use crate::vault_write::{create_memory, MemoryDraft};
    let lab = Lab::protected().await;
    let second = super::lab::second_vault(&lab, "second password").await;
    let second_session = unlock_space(&lab.sessions, &lab.world.pool, &second, "second password")
        .await
        .unwrap();
    let (aggregate, files) = super::lab::created_draft("image");
    let bytes = super::lab::plain_bytes(&files[0].original);
    for (space, epoch) in [
        (second.clone(), second_session.epoch),
        (lab.vault_id.clone(), lab.unlock().await.epoch),
    ] {
        let (aggregate, files) = (aggregate.clone(), super::lab::created_draft("image").1);
        create_memory(
            &lab.ctx(),
            &lab.sessions,
            &space,
            Some(epoch),
            MemoryDraft {
                aggregate,
                new_files: files,
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
    }
    let second_objects = format!("SELECT count(*) FROM vault_objects WHERE space_id = '{second}'");
    let kept = lab.world.count(&second_objects).await;
    let session = lab.current();

    delete_protected_space(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &shown(&session),
        &disk(),
    )
    .await
    .unwrap();
    drop(session);

    assert_eq!(lab.world.count(&second_objects).await, kept);
    let reopened = unlock_space(&lab.sessions, &lab.world.pool, &second, "second password")
        .await
        .unwrap();
    let copy = reopened
        .projection
        .list()
        .find(|memory| memory.aggregate.memory.kind == "image")
        .expect("the other space keeps its memory");
    let reference = copy
        .lineage
        .object_refs
        .iter()
        .find(|reference| reference.role == crate::vault::ObjectRole::Original)
        .unwrap();
    assert!(crate::vault_files::object_path(
        &lab.world.dirs.attachments,
        &reference.object_id.to_hex()
    )
    .unwrap()
    .is_file());
    assert_eq!(reference.content_hash, hex::encode(Sha256::digest(&bytes)));
}

async fn deleted_with_an_offline_edit() -> (Trio, std::sync::Arc<crate::vault::UnlockedSpace>) {
    deleted_with_an_offline_edit_of("note").await
}

async fn deleted_with_an_offline_edit_of(
    kind: &str,
) -> (Trio, std::sync::Arc<crate::vault::UnlockedSpace>) {
    let trio = Trio::new().await;
    let edited = trio.memory_id(kind);
    trio.b.unlock().await;
    trio.b.edit(&edited, "offline-edit").await;
    let session = trio.a.unlock().await;
    delete_protected_space(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &shown(&session),
        &disk(),
    )
    .await
    .unwrap();
    drop(session);
    trio.b.pull_from(&trio.a).await;
    let refreshed = crate::vault_conflicts::refresh_unlocked_reporting(
        &trio.b.world.pool,
        &trio.b.device,
        &trio.b.sessions,
    )
    .await
    .unwrap();
    let key = refreshed.retired[0].clone();
    let salvaged = crate::vault_write::salvage_retired(&trio.b.ctx(), &key)
        .await
        .unwrap();
    assert_eq!(salvaged.moved, 0, "nothing moves without a choice");
    assert_eq!(salvaged.waiting, 1);
    (trio, key)
}

async fn plain_titled(replica: &super::trio::Replica, title: &str) -> i64 {
    replica
        .world
        .count(&format!(
            "SELECT count(*) FROM memories WHERE title = '{title}' AND deleted_at IS NULL"
        ))
        .await
}

#[tokio::test]
async fn an_offline_edit_of_a_deleted_space_moves_to_the_library_when_chosen() {
    let (trio, key) = deleted_with_an_offline_edit().await;
    let found = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].title.as_deref(),
        Some(s("offline-edit-title").as_str())
    );
    assert!(crate::vault_write::recover_deleted(
        &trio.b.ctx(),
        &key,
        true,
        &["not-shown".to_string()],
        &disk()
    )
    .await
    .is_err());
    assert_eq!(plain_titled(&trio.b, &s("offline-edit-title")).await, 0);

    let ids: Vec<String> = found.iter().map(|item| item.version_id.clone()).collect();
    let finished = crate::vault_write::recover_deleted(&trio.b.ctx(), &key, true, &ids, &disk())
        .await
        .unwrap();

    assert!(finished.finished);
    assert_eq!(plain_titled(&trio.b, &s("offline-edit-title")).await, 1);
    let in_a_space: i64 = trio
        .b
        .world
        .count(&format!(
            "SELECT count(*) FROM space_memories sm JOIN memories m ON m.id = sm.memory_id WHERE m.title = '{}'",
            s("offline-edit-title")
        ))
        .await;
    assert_eq!(in_a_space, 0, "it lands in the library");
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_retired")
            .await,
        1
    );
}

#[tokio::test]
async fn an_offline_edit_of_a_deleted_space_is_deleted_only_when_chosen() {
    let (trio, key) = deleted_with_an_offline_edit().await;
    let ids: Vec<String> = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.version_id)
        .collect();

    let finished = crate::vault_write::recover_deleted(&trio.b.ctx(), &key, false, &ids, &disk())
        .await
        .unwrap();

    assert!(finished.finished);
    assert_eq!(plain_titled(&trio.b, &s("offline-edit-title")).await, 0);
    assert!(crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_retired")
            .await,
        1
    );
    let objects = format!(
        "SELECT count(*) FROM vault_objects WHERE space_id = '{}'",
        trio.b.vault_id
    );
    assert_eq!(trio.b.world.count(&objects).await, 0);
}

#[tokio::test]
async fn an_edit_that_syncs_in_after_the_confirmation_was_shown_stops_the_delete() {
    let trio = Trio::new().await;
    let note = trio.memory_id("note");
    let session = trio.a.unlock().await;
    let confirmation = shown(&session);
    trio.b.unlock().await;
    trio.b.edit(&note, "edited-after-confirmation").await;
    trio.a.pull_from(&trio.b).await;
    crate::vault_conflicts::refresh_unlocked_reporting(
        &trio.a.world.pool,
        &trio.a.device,
        &trio.a.sessions,
    )
    .await
    .unwrap();
    let blobs = trio.a.blob_count().await;
    let refreshed = trio.a.session();
    assert_eq!(
        refreshed.epoch, session.epoch,
        "the refresh keeps the epoch"
    );
    drop(session);

    let refused = delete_protected_space(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        refreshed.epoch,
        &confirmation,
        &disk(),
    )
    .await;

    assert!(refused.is_err());
    assert_eq!(trio.a.blob_count().await, blobs);
    let titles: Vec<String> = trio
        .a
        .session()
        .projection
        .list()
        .filter_map(|memory| memory.aggregate.memory.title.clone())
        .collect();
    assert!(
        titles.contains(&s("edited-after-confirmation-title")),
        "{titles:?}"
    );
}

type BlobRow = (String, String, i64, Vec<u8>);

async fn blobs_missing_from(
    into: &super::trio::Replica,
    from: &super::trio::Replica,
) -> Vec<BlobRow> {
    let known: Vec<String> = sqlx::query_scalar("SELECT blob_id FROM vault_blobs")
        .fetch_all(&into.world.pool)
        .await
        .unwrap();
    let rows: Vec<BlobRow> =
        sqlx::query_as("SELECT blob_id, space_id, padded_len, bytes FROM vault_blobs")
            .fetch_all(&from.world.pool)
            .await
            .unwrap();
    rows.into_iter()
        .filter(|(blob_id, ..)| !known.contains(blob_id))
        .collect()
}

fn insert_now(database: &std::path::Path, rows: &[BlobRow]) {
    std::thread::scope(|scope| {
        scope.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let pool =
                        sqlx::SqlitePool::connect(&format!("sqlite://{}", database.display()))
                            .await
                            .unwrap();
                    for (blob_id, space_id, len, bytes) in rows {
                        sqlx::query(
                            "INSERT INTO vault_blobs (blob_id, space_id, padded_len, bytes) VALUES ($1, $2, $3, $4)",
                        )
                        .bind(blob_id)
                        .bind(space_id)
                        .bind(len)
                        .bind(bytes)
                        .execute(&pool)
                        .await
                        .unwrap();
                    }
                    pool.close().await;
                });
        });
    });
}

async fn a_version_arriving_at_the_write_changes_nothing(keep: bool) {
    let (trio, key) = deleted_with_an_offline_edit().await;
    let image = trio.memory_id("image");
    trio.c.unlock().await;
    trio.c.edit(&image, "late-edit").await;
    let shown: Vec<String> = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.version_id)
        .collect();
    let late = blobs_missing_from(&trio.b, &trio.c).await;
    assert!(!late.is_empty());
    let database = trio.b.world.root.join("config/memories.db");
    let arrived = std::sync::atomic::AtomicBool::new(false);
    let arrive = |stage| {
        if stage == crate::commands::spaces::protect::Stage::BeforeFence
            && !arrived.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            insert_now(&database, &late);
        }
    };

    let refused = crate::vault_write::recover_deleted_observed(
        &trio.b.ctx(),
        &key,
        keep,
        &shown,
        &disk(),
        &arrive,
    )
    .await;

    assert!(arrived.load(std::sync::atomic::Ordering::SeqCst));
    assert!(refused.is_err(), "keep = {keep}");
    assert_eq!(plain_titled(&trio.b, &s("offline-edit-title")).await, 0);
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_retired")
            .await,
        0
    );
    assert_eq!(
        crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn a_version_arriving_while_moving_to_the_library_changes_nothing() {
    a_version_arriving_at_the_write_changes_nothing(true).await;
}

#[tokio::test]
async fn a_version_arriving_while_deleting_changes_nothing() {
    a_version_arriving_at_the_write_changes_nothing(false).await;
}

#[tokio::test]
async fn moving_a_chosen_memory_to_the_library_restores_only_its_own_tags() {
    let trio = Trio::new().await;
    let session = trio.b.unlock().await;
    let private = s("user-tag").to_lowercase();
    let untagged = session
        .projection
        .list()
        .find(|memory| memory.aggregate.tags.is_empty())
        .expect("a memory without tags")
        .aggregate
        .memory
        .id
        .clone();
    drop(session);
    trio.b.edit(&untagged, "untagged-edit").await;
    let ordinary_spelling = s("user-tag").to_uppercase();
    sqlx::query(
        "INSERT OR REPLACE INTO tag_meta (tag_name, color, tag_key) VALUES ($1, '#000000', $2)",
    )
    .bind(&ordinary_spelling)
    .bind(&private)
    .execute(&trio.b.world.pool)
    .await
    .unwrap();
    let session = trio.a.unlock().await;
    delete_protected_space(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &shown(&session),
        &disk(),
    )
    .await
    .unwrap();
    drop(session);
    trio.b.pull_from(&trio.a).await;
    let refreshed = crate::vault_conflicts::refresh_unlocked_reporting(
        &trio.b.world.pool,
        &trio.b.device,
        &trio.b.sessions,
    )
    .await
    .unwrap();
    let key = refreshed.retired[0].clone();
    crate::vault_write::salvage_retired(&trio.b.ctx(), &key)
        .await
        .unwrap();
    let ids: Vec<String> = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.version_id)
        .collect();
    let locked = s("locked-tag").to_lowercase();

    crate::vault_write::recover_deleted(&trio.b.ctx(), &key, true, &ids, &disk())
        .await
        .unwrap();

    assert_eq!(plain_titled(&trio.b, &s("untagged-edit-title")).await, 1);
    let (name, color): (String, Option<String>) =
        sqlx::query_as("SELECT tag_name, color FROM tag_meta WHERE tag_key = $1")
            .bind(&private)
            .fetch_one(&trio.b.world.pool)
            .await
            .unwrap();
    assert_eq!(
        (name.as_str(), color.as_deref()),
        (ordinary_spelling.as_str(), Some("#000000"))
    );
    assert_eq!(
        trio.b
            .world
            .count(&format!(
                "SELECT count(*) FROM tag_meta WHERE tag_key = '{locked}'"
            ))
            .await,
        0,
        "a private tag only an unchosen memory used stays private"
    );
}

struct Full;

impl crate::sync::exchange::disk::DiskSpace for Full {
    fn available_bytes(&self, _path: &std::path::Path) -> std::io::Result<u64> {
        Ok(0)
    }
}

async fn storage(
    replica: &super::trio::Replica,
) -> (Vec<(i64, i64)>, Vec<String>, Vec<String>, i64) {
    let journal = sqlx::query_as("SELECT id, placed FROM vault_restore_journal ORDER BY id")
        .fetch_all(&replica.world.pool)
        .await
        .unwrap();
    let objects = sqlx::query_scalar("SELECT object_id FROM vault_objects ORDER BY object_id")
        .fetch_all(&replica.world.pool)
        .await
        .unwrap();
    let mut files = Vec::new();
    let mut pending = vec![replica.world.dirs.attachments.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(
                    path.strip_prefix(&replica.world.dirs.attachments)
                        .unwrap()
                        .display()
                        .to_string(),
                );
            }
        }
    }
    files.sort();
    let memories = replica.world.count("SELECT count(*) FROM memories").await;
    (journal, objects, files, memories)
}

#[tokio::test]
async fn a_stale_choice_while_files_wait_changes_nothing_on_disk_or_in_the_database() {
    let (trio, key) = deleted_with_an_offline_edit_of("image").await;
    let shown: Vec<String> = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.version_id)
        .collect();
    let waiting =
        crate::vault_write::recover_deleted(&trio.b.ctx(), &key, true, &shown, &Full).await;
    assert!(waiting.is_err(), "no room to place the file yet");
    assert!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
            .await
            > 0
    );
    let before = storage(&trio.b).await;

    let stale =
        crate::vault_write::recover_deleted(&trio.b.ctx(), &key, true, &shown, &disk()).await;

    assert!(stale.is_err());
    assert_eq!(storage(&trio.b).await, before);
}

#[tokio::test]
async fn a_move_refused_inside_its_transaction_leaves_no_fence_and_no_run() {
    let (trio, key) = deleted_with_an_offline_edit().await;
    let ids: Vec<String> = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.version_id)
        .collect();
    sqlx::query(&format!(
        "CREATE TRIGGER refuse_the_copy BEFORE INSERT ON memories WHEN NEW.title = '{}'
         BEGIN SELECT RAISE(ABORT, 'refused inside the transaction'); END",
        s("offline-edit-title")
    ))
    .execute(&trio.b.world.pool)
    .await
    .unwrap();

    let refused =
        crate::vault_write::recover_deleted(&trio.b.ctx(), &key, true, &ids, &disk()).await;

    assert!(refused.is_err());
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_retired")
            .await,
        0
    );
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        0
    );
    assert_eq!(plain_titled(&trio.b, &s("offline-edit-title")).await, 0);
    assert_eq!(
        crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query("DROP TRIGGER refuse_the_copy")
        .execute(&trio.b.world.pool)
        .await
        .unwrap();
    let finished = crate::vault_write::recover_deleted(&trio.b.ctx(), &key, true, &ids, &disk())
        .await
        .unwrap();
    assert!(finished.finished);
    assert_eq!(plain_titled(&trio.b, &s("offline-edit-title")).await, 1);
}

async fn run_open_at_commit(keep: bool) {
    let (trio, key) = deleted_with_an_offline_edit().await;
    let ids: Vec<String> = crate::vault_write::deleted_survivors(&trio.b.ctx(), &key)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.version_id)
        .collect();
    let database = trio.b.world.root.join("config/memories.db");
    let seen = std::sync::Mutex::new(None);
    let observe = |stage| {
        if stage != crate::commands::spaces::protect::Stage::Committed {
            return;
        }
        let runs = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap()
                        .block_on(async {
                            let pool = sqlx::SqlitePool::connect(&format!(
                                "sqlite://{}",
                                database.display()
                            ))
                            .await
                            .unwrap();
                            let runs: i64 =
                                sqlx::query_scalar("SELECT count(*) FROM vault_restore_runs")
                                    .fetch_one(&pool)
                                    .await
                                    .unwrap();
                            pool.close().await;
                            runs
                        })
                })
                .join()
                .unwrap()
        });
        *seen.lock().unwrap() = Some(runs);
    };

    let finished = crate::vault_write::recover_deleted_observed(
        &trio.b.ctx(),
        &key,
        keep,
        &ids,
        &disk(),
        &observe,
    )
    .await
    .unwrap();

    assert_eq!(
        *seen.lock().unwrap(),
        Some(1),
        "keep = {keep}: a kill here resumes"
    );
    assert!(finished.finished);
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_restore_runs")
            .await,
        0
    );
}

#[tokio::test]
async fn moving_text_only_versions_holds_a_run_until_it_is_final() {
    run_open_at_commit(true).await;
}

#[tokio::test]
async fn deleting_text_only_versions_holds_a_run_until_it_is_final() {
    run_open_at_commit(false).await;
}
