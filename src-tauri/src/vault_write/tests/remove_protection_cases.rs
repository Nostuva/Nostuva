use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use super::lab::Lab;
use super::trio::Trio;
use crate::commands::spaces::protect::tests::fixture::{s, HEX_SPACE_ID, VAULT_PASSWORD};
use crate::vault_session::{unlock_space, unlock_with_password, SessionError};
use crate::vault_write::remove_protection;

fn inside_link_and_trashed_video() -> Vec<String> {
    vec![
        format!(
            "INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type)
             SELECT 'inside-link', note.id, image.id, 'related'
             FROM memories note JOIN space_memories sn ON sn.memory_id = note.id AND sn.space_id = '{HEX_SPACE_ID}',
                  memories image JOIN space_memories si ON si.memory_id = image.id AND si.space_id = '{HEX_SPACE_ID}'
             WHERE note.type = 'note' AND image.type = 'image'
             ORDER BY note.id, image.id LIMIT 1"
        ),
        format!(
            "UPDATE memories SET deleted_at = 1700000000000 WHERE type = 'video'
             AND id IN (SELECT memory_id FROM space_memories WHERE space_id = '{HEX_SPACE_ID}')"
        ),
    ]
}

async fn titles(lab: &Lab) -> BTreeMap<String, Option<String>> {
    let session = lab.current();
    session
        .projection
        .list()
        .chain(session.projection.trashed())
        .map(|memory| {
            (
                memory.aggregate.memory.id.clone(),
                memory.aggregate.memory.title.clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn removing_protection_gives_back_an_ordinary_space_with_every_memory_under_new_ids() {
    let lab = Lab::protected_after(&inside_link_and_trashed_video()).await;
    let session = lab.unlock().await;
    let video = lab.memory_id("video");
    let linking = session
        .projection
        .list()
        .find(|memory| !memory.aggregate.outgoing_links.is_empty())
        .expect("a note in the vault links to an image in the vault");
    let note = linking.aggregate.memory.id.clone();
    let image = linking.aggregate.outgoing_links[0].target_memory_id.clone();
    assert!(session.projection.get(&image).is_some());
    let before = titles(&lab).await;
    let name = session.projection.space.name.clone();

    let removed = remove_protection(&lab.ctx(), &lab.sessions, &lab.vault_id, session.epoch)
        .await
        .unwrap();
    drop(session);

    assert_eq!(removed.renamed.len(), before.len());
    let pool = &lab.world.pool;
    for (old_id, title) in &before {
        let new_id = &removed.renamed[old_id];
        assert_ne!(new_id, old_id);
        let (kept_title, member): (Option<String>, i64) = sqlx::query_as(
            "SELECT title, (SELECT count(*) FROM space_memories WHERE memory_id = m.id AND space_id = $2)
             FROM memories m WHERE id = $1",
        )
        .bind(new_id)
        .bind(&removed.space_id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(&kept_title, title);
        assert_eq!(member, 1);
        assert_eq!(
            lab.world
                .count(&format!(
                    "SELECT count(*) FROM memories WHERE id = '{old_id}'"
                ))
                .await,
            0
        );
    }
    let trashed: Option<i64> = sqlx::query_scalar("SELECT deleted_at FROM memories WHERE id = $1")
        .bind(&removed.renamed[&video])
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(trashed, Some(1_700_000_000_000));
    let link_target: String =
        sqlx::query_scalar("SELECT target_memory_id FROM memory_links WHERE source_memory_id = $1")
            .bind(&removed.renamed[&note])
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(link_target, removed.renamed[&image]);
    let space_name: Option<String> = sqlx::query_scalar("SELECT name FROM spaces WHERE id = $1")
        .bind(&removed.space_id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(space_name, name);
    let (icon, cover_hash, cover_path): (Option<String>, String, String) = sqlx::query_as(
        "SELECT s.icon, a.content_hash, a.storage_relpath FROM spaces s
         JOIN attachments a ON a.id = s.image_attachment_id WHERE s.id = $1",
    )
    .bind(&removed.space_id)
    .fetch_one(pool)
    .await
    .expect("the cover comes back as a library file");
    assert_eq!(icon.as_deref(), Some(s("space-icon").as_str()));
    let cover = std::fs::read(lab.world.dirs.attachments.join(cover_path)).unwrap();
    assert_eq!(hex::encode(Sha256::digest(&cover)), cover_hash);
    assert_eq!(
        lab.world
            .count(&format!(
                "SELECT count(*) FROM space_locked_tags WHERE space_id = '{}'",
                removed.space_id
            ))
            .await,
        1
    );

    let files: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id WHERE ma.memory_id = $1",
    )
    .bind(&removed.renamed[&image])
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!files.is_empty());
    for (hash, relpath) in files {
        let bytes = std::fs::read(lab.world.dirs.attachments.join(relpath)).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }

    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_objects").await,
        0
    );
    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    assert!(matches!(
        unlock_space(&lab.sessions, pool, &lab.vault_id, VAULT_PASSWORD).await,
        Err(SessionError::UnknownSpace)
    ));
    assert!(unlock_with_password(&lab.sessions, pool, VAULT_PASSWORD)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn a_conflicted_memory_keeps_the_space_protected_and_nothing_changes() {
    let trio = Trio::new().await;
    let id = trio.memory_id("note");
    trio.a.unlock().await;
    trio.b.unlock().await;
    trio.a.edit(&id, "removal-a").await;
    trio.b.edit(&id, "removal-b").await;
    trio.a.relock();
    trio.b.relock();
    trio.a.exchange_with(&trio.b).await;
    let session = trio.b.unlock().await;
    let blobs = trio.b.blob_count().await;
    let spaces = trio.b.world.count("SELECT count(*) FROM spaces").await;

    let refused = remove_protection(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        session.epoch,
    )
    .await;

    assert!(matches!(refused, Err(SessionError::Invalid(_))));
    assert_eq!(trio.b.blob_count().await, blobs);
    assert_eq!(
        trio.b.world.count("SELECT count(*) FROM spaces").await,
        spaces
    );
    assert!(trio.b.sessions.get(&trio.b.vault_id, None).is_ok());
}

#[tokio::test]
async fn a_peer_sees_the_vault_retire_and_gets_the_memories_back_as_plain() {
    let trio = Trio::new().await;
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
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
    for new_id in removed.renamed.values() {
        assert_eq!(
            trio.b
                .world
                .count(&format!(
                    "SELECT count(*) FROM memories WHERE id = '{new_id}'"
                ))
                .await,
            1
        );
    }
    assert_eq!(
        trio.b
            .world
            .count(&format!(
                "SELECT count(*) FROM spaces WHERE id = '{}'",
                removed.space_id
            ))
            .await,
        1
    );
}

const CRASH_ROOT: &str = "NOSTUVA_REMOVAL_CRASH_ROOT";
const CRASH_LATE: &str = "NOSTUVA_REMOVAL_CRASH_LATE";
const CRASH_DELETE: &str = "NOSTUVA_REMOVAL_CRASH_DELETE";
const CRASH_VAULT: &str = "NOSTUVA_REMOVAL_CRASH_VAULT";
const CRASH_STAGE: &str = "NOSTUVA_REMOVAL_CRASH_STAGE";
const CRASH_READY: &str = "removal-reached-the-crash-point";
const CRASH_CHILD: &str = "vault_write::tests::remove_protection_cases::removal_crash_child";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removal_crash_child() {
    use crate::commands::spaces::protect::tests::fixture::World;
    use crate::commands::spaces::protect::Stage;
    use crate::vault_write::{remove_protection_observed, WriteContext};

    let (Ok(root), Ok(vault_id), Ok(stage)) = (
        std::env::var(CRASH_ROOT),
        std::env::var(CRASH_VAULT),
        std::env::var(CRASH_STAGE),
    ) else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let world = World::open(&root).await;
    let sessions = crate::vault_session::Sessions::default();
    let device = crate::sync::versions::DeviceId::parse("test-device-a").unwrap();
    let ctx = WriteContext {
        pool: &world.pool,
        dirs: &world.dirs,
        device: &device,
    };
    let session = unlock_space(&sessions, &world.pool, &vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    let placed_before_kill: Option<usize> =
        stage.strip_prefix("restored-").map(|n| n.parse().unwrap());
    let target = match stage.as_str() {
        "committed" => Stage::Committed,
        "file-written" => Stage::FileWritten,
        "file-renamed" => Stage::FileRenamed,
        "files-placed" => Stage::FilesPlaced,
        "before-fence" => Stage::BeforeFence,
        _ if placed_before_kill.is_some() => Stage::RestoredFile,
        _ => Stage::BeforeCommit,
    };
    let seen = std::sync::atomic::AtomicUsize::new(0);
    let ready = root.join(CRASH_READY);
    let late = std::env::var(CRASH_LATE).ok().map(std::path::PathBuf::from);
    let database = root.join("config/memories.db");
    let deleting = std::env::var(CRASH_DELETE).is_ok();
    let confirmed = super::delete_protected_cases::shown(&session);
    let observe = |reached| {
        if reached == target {
            if let Some(late) = &late {
                insert_blobs(&database, late);
            }
        }
        let count = if reached == target {
            seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
        } else {
            0
        };
        if reached == target && placed_before_kill.is_none_or(|n| count == n) {
            std::fs::write(&ready, b"ready").unwrap();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    };
    if deleting {
        let _ = crate::vault_write::delete_protected_space_observed(
            &ctx,
            &sessions,
            &vault_id,
            session.epoch,
            &confirmed,
            &crate::sync::exchange::disk::HostDisk,
            &observe,
        )
        .await;
    } else {
        let _ =
            remove_protection_observed(&ctx, &sessions, &vault_id, session.epoch, &observe).await;
    }
}

type LateBlob = (String, String, i64, String);

fn insert_blobs(database: &std::path::Path, late: &std::path::Path) {
    let rows: Vec<LateBlob> = serde_json::from_slice(&std::fs::read(late).unwrap()).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", database.display()))
                    .await
                    .unwrap();
                for (blob_id, space_id, len, bytes) in &rows {
                    sqlx::query(
                        "INSERT INTO vault_blobs (blob_id, space_id, padded_len, bytes) VALUES ($1, $2, $3, $4)",
                    )
                    .bind(blob_id)
                    .bind(space_id)
                    .bind(len)
                    .bind(hex::decode(bytes).unwrap())
                    .execute(&pool)
                    .await
                    .unwrap();
                }
                pool.close().await;
            });
        });
    });
}

pub(super) fn kill_removal_at(stage: &str, lab: &Lab) {
    kill_removal_in(lab._dir.path(), &lab.vault_id, stage, None);
}

pub(super) fn kill_delete_at(stage: &str, lab: &Lab) {
    kill_child(lab._dir.path(), &lab.vault_id, stage, None, true);
}

fn kill_removal_in(
    root: &std::path::Path,
    vault_id: &str,
    stage: &str,
    late: Option<&std::path::Path>,
) {
    kill_child(root, vault_id, stage, late, false);
}

fn kill_child(
    root: &std::path::Path,
    vault_id: &str,
    stage: &str,
    late: Option<&std::path::Path>,
    deleting: bool,
) {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    if deleting {
        command.env(CRASH_DELETE, "1");
    }
    if let Some(late) = late {
        command.env(CRASH_LATE, late);
    }
    let mut child = command
        .args(["--exact", CRASH_CHILD, "--nocapture", "--test-threads=1"])
        .env(CRASH_ROOT, root)
        .env(CRASH_VAULT, vault_id)
        .env(CRASH_STAGE, stage)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let ready = root.join(CRASH_READY);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !ready.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "the child never reached {stage}"
        );
        assert!(
            child.try_wait().unwrap().is_none(),
            "the child exited before {stage}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
}

#[tokio::test]
async fn a_crash_before_commit_leaves_the_space_protected_and_unchanged() {
    let lab = Lab::protected().await;
    let blobs = lab.blob_count().await;
    let memories = lab.world.count("SELECT count(*) FROM memories").await;

    kill_removal_at("before-commit", &lab);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();

    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        memories
    );
    assert!(lab.unlock().await.projection.len() > 0);
}

#[tokio::test]
async fn a_crash_after_commit_resumes_with_the_password_and_places_every_file() {
    let lab = Lab::protected().await;
    let memories = lab.world.count("SELECT count(*) FROM memories").await;

    kill_removal_at("committed", &lab);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();
    assert!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
            .await
            > 0
    );
    assert!(missing_library_files(&lab).await > 0);
    assert!(lab.world.count("SELECT count(*) FROM memories").await > memories);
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

    let resumed = resume_with_password(&lab).await;

    assert!(resumed.placed > 0);
    assert_eq!(resumed.remaining, 0);
    assert_eq!(missing_library_files(&lab).await, 0);
    assert_every_library_file_is_whole(&lab).await;
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_objects").await,
        0
    );
}

async fn resume_with_password(lab: &Lab) -> crate::vault_write::Drained {
    let key = crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    crate::vault_write::resume_restore(&lab.ctx(), &key, &crate::sync::exchange::disk::HostDisk)
        .await
        .unwrap()
}

async fn library_files(lab: &Lab) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT DISTINCT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap()
}

async fn missing_library_files(lab: &Lab) -> usize {
    library_files(lab)
        .await
        .iter()
        .filter(|(_, relpath)| !lab.world.dirs.attachments.join(relpath).is_file())
        .count()
}

async fn assert_every_library_file_is_whole(lab: &Lab) {
    let files = library_files(lab).await;
    assert!(!files.is_empty());
    for (hash, relpath) in files {
        let bytes = std::fs::read(lab.world.dirs.attachments.join(&relpath))
            .unwrap_or_else(|_| panic!("{relpath} was not put back"));
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }
}

#[tokio::test]
async fn a_file_that_cannot_be_placed_after_commit_still_closes_the_space_and_resumes_later() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let image = session
        .projection
        .list()
        .find(|memory| memory.aggregate.memory.kind == "image")
        .unwrap();
    let file = image.aggregate.files[0].clone();
    let relpath = crate::storage_paths::attachment_relpath(&file.content_hash, &file.mime_type);
    let blocked = lab.world.dirs.attachments.join(&relpath);
    std::fs::create_dir_all(&blocked).unwrap();

    let removed = remove_protection(&lab.ctx(), &lab.sessions, &lab.vault_id, session.epoch)
        .await
        .expect("a committed removal reports success");
    drop(session);

    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    assert!(!removed.renamed.is_empty());
    assert!(removed.pending > 0);
    assert_eq!(
        walkdir_count(&lab.world.dirs.attachments, ".part"),
        0,
        "a failed placement left a decrypted scratch file"
    );
    std::fs::remove_dir(&blocked).unwrap();
    assert_eq!(resume_with_password(&lab).await.remaining, 0);
    let bytes = std::fs::read(&blocked).unwrap();
    assert_eq!(hex::encode(Sha256::digest(&bytes)), file.content_hash);
}

#[tokio::test]
async fn an_edit_against_a_later_delete_is_a_hidden_conflict_and_keeps_the_space_protected() {
    let trio = Trio::new().await;
    let id = trio.memory_id("note");
    trio.a.unlock().await;
    trio.b.unlock().await;
    trio.a.edit(&id, "edited-before-the-delete").await;
    trio.b.delete(&id).await;
    trio.a.relock();
    trio.b.relock();
    trio.b.pull_from(&trio.a).await;
    let session = trio.b.unlock_without_detection().await;
    assert!(session.projection.find_including_trashed(&id).is_none());
    let blobs = trio.b.blob_count().await;

    let refused = remove_protection(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        session.epoch,
    )
    .await;

    assert!(matches!(refused, Err(SessionError::Invalid(_))));
    assert_eq!(trio.b.blob_count().await, blobs);
    assert!(trio.b.sessions.get(&trio.b.vault_id, None).is_ok());
}

async fn offline_edit_and_new_memory(replica: &super::trio::Replica, edited: &str) -> String {
    use crate::vault_write::{create_memory, MemoryDraft};
    replica.edit(edited, "offline-edit").await;
    let (aggregate, files) = super::lab::created_draft("note");
    let title = aggregate.memory.title.clone().unwrap();
    create_memory(
        &replica.ctx(),
        &replica.sessions,
        &replica.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: files,
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    title
}

async fn plain_titles_in(replica: &super::trio::Replica, space_id: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT m.title FROM memories m JOIN space_memories sm ON sm.memory_id = m.id
         WHERE sm.space_id = $1 AND m.title IS NOT NULL ORDER BY m.title",
    )
    .bind(space_id)
    .fetch_all(&replica.world.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn versions_an_unlocked_device_wrote_offline_move_into_the_new_space_when_the_retirement_arrives(
) {
    let trio = Trio::new().await;
    let note = trio.memory_id("note");
    trio.b.unlock().await;
    let created = offline_edit_and_new_memory(&trio.b, &note).await;
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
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
    assert_eq!(refreshed.retired.len(), 1);
    assert!(trio.b.sessions.get(&trio.b.vault_id, None).is_err());
    let salvaged = crate::vault_write::salvage_retired(&trio.b.ctx(), &refreshed.retired[0])
        .await
        .unwrap();

    assert_eq!(salvaged.moved, 2);
    assert_eq!(
        salvaged.space_id.as_deref(),
        Some(removed.space_id.as_str())
    );
    let titles = plain_titles_in(&trio.b, &removed.space_id).await;
    assert!(titles.contains(&created));
    assert!(titles.contains(&s("offline-edit-title")));
    assert_eq!(
        crate::vault_write::salvage_retired(&trio.b.ctx(), &refreshed.retired[0])
            .await
            .unwrap()
            .moved,
        0
    );
}

#[tokio::test]
async fn versions_a_locked_device_wrote_offline_move_out_when_it_types_the_old_password() {
    let trio = Trio::new().await;
    let note = trio.memory_id("note");
    trio.b.unlock().await;
    let created = offline_edit_and_new_memory(&trio.b, &note).await;
    trio.b.relock();
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);
    trio.b.pull_from(&trio.a).await;

    let retired = crate::vault_session::retired_with_password(&trio.b.world.pool, VAULT_PASSWORD)
        .await
        .unwrap();
    assert_eq!(retired.len(), 1);
    crate::vault_write::salvage_retired(&trio.b.ctx(), &retired[0])
        .await
        .unwrap();

    let titles = plain_titles_in(&trio.b, &removed.space_id).await;
    assert!(titles.contains(&created));
    assert!(titles.contains(&s("offline-edit-title")));
}

fn member_of_kind(kind: &str) -> String {
    format!(
        "(SELECT m.id FROM memories m JOIN space_memories sm ON sm.memory_id = m.id
          WHERE sm.space_id = '{HEX_SPACE_ID}' AND m.type = '{kind}' ORDER BY m.id LIMIT 1)"
    )
}

#[tokio::test]
async fn every_kind_of_reference_points_at_the_new_ids_after_removal() {
    let note = member_of_kind("note");
    let image = member_of_kind("image");
    let lab = Lab::protected_after(&[
        format!("INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('forward', {note}, {image})"),
        format!("INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('backward', {image}, {note})"),
        format!("INSERT OR REPLACE INTO space_memory_layouts (space_id, memory_id, x, y, is_pinned, updated_at) VALUES ('{HEX_SPACE_ID}', {note}, 12.5, 30.0, 1, 5)"),
        format!("UPDATE memories SET is_pinned = 1 WHERE id = {note}"),
        "INSERT INTO spaces (id, name, slug) VALUES ('other-space-1', 'Other', 'other-1')".to_string(),
        format!("INSERT INTO space_memories (space_id, memory_id) VALUES ('other-space-1', {image})"),
    ])
    .await;
    let session = lab.unlock().await;
    let find = |kind: &str| {
        session
            .projection
            .list()
            .filter(|memory| memory.aggregate.memory.kind == kind)
            .map(|memory| memory.aggregate.memory.id.clone())
            .min()
            .unwrap()
    };
    let (old_note, old_image) = (find("note"), find("image"));

    let removed = remove_protection(&lab.ctx(), &lab.sessions, &lab.vault_id, session.epoch)
        .await
        .unwrap();
    drop(session);
    let (note, image) = (&removed.renamed[&old_note], &removed.renamed[&old_image]);
    let pool = &lab.world.pool;

    let links: Vec<(String, String)> = sqlx::query_as(
        "SELECT source_memory_id, target_memory_id FROM memory_links
         WHERE source_memory_id IN ($1, $2) AND target_memory_id IN ($1, $2) ORDER BY source_memory_id",
    )
    .bind(note)
    .bind(image)
    .fetch_all(pool)
    .await
    .unwrap();
    let mut expected = vec![(note.clone(), image.clone()), (image.clone(), note.clone())];
    expected.sort();
    assert_eq!(links, expected);
    let layout: (f64, f64, bool) = sqlx::query_as(
        "SELECT x, y, is_pinned FROM space_memory_layouts WHERE space_id = $1 AND memory_id = $2",
    )
    .bind(&removed.space_id)
    .bind(note)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(layout, (12.5, 30.0, true));
    let pinned: bool = sqlx::query_scalar("SELECT is_pinned FROM memories WHERE id = $1")
        .bind(note)
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(pinned);
    assert_eq!(
        lab.world
            .count(&format!("SELECT count(*) FROM space_memories WHERE space_id = 'other-space-1' AND memory_id = '{image}'"))
            .await,
        1
    );
    let bodies: Vec<Option<String>> =
        sqlx::query_scalar("SELECT body FROM memories WHERE body LIKE '%attachment://%'")
            .fetch_all(pool)
            .await
            .unwrap();
    for body in bodies.into_iter().flatten() {
        for reference in body.split("attachment://").skip(1) {
            let id: String = reference
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            assert_eq!(
                lab.world
                    .count(&format!(
                        "SELECT count(*) FROM attachments WHERE id = '{id}'"
                    ))
                    .await,
                1,
                "an embedded file names {id}"
            );
        }
    }
    let shared: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT a.id) FROM attachments a JOIN memory_attachments ma ON ma.attachment_id = a.id
         WHERE a.content_hash IN (SELECT a2.content_hash FROM attachments a2
           JOIN memory_attachments m2 ON m2.attachment_id = a2.id WHERE m2.memory_id = 'unprotected-1')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(shared, 1);
}

async fn thumbnail_rows(
    lab: &Lab,
) -> BTreeMap<String, (String, Option<i64>, Option<i64>, Vec<u8>)> {
    let rows: Vec<(String, String, Option<i64>, Option<i64>, String)> = sqlx::query_as(
        "SELECT a.content_hash, t.mime_type, t.width, t.height, t.storage_relpath
         FROM attachment_thumbs t JOIN attachments a ON a.id = t.attachment_id",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(hash, mime, width, height, relpath)| {
            let bytes = std::fs::read(lab.world.dirs.attachments.join(relpath)).unwrap_or_default();
            (hash, (mime, width, height, bytes))
        })
        .collect()
}

#[tokio::test]
async fn saved_thumbnails_and_the_cover_thumbnail_come_back_as_they_were_sealed_even_after_a_crash()
{
    for crash in [false, true] {
        let lab = Lab::protected().await;
        let session = lab.unlock().await;
        let mut sealed: BTreeMap<String, (String, Option<i64>, Option<i64>)> = session
            .projection
            .list()
            .flat_map(|memory| memory.aggregate.files.iter())
            .filter_map(|file| {
                file.thumbnail.as_ref().map(|thumb| {
                    (
                        file.content_hash.clone(),
                        (thumb.mime_type.clone(), thumb.width, thumb.height),
                    )
                })
            })
            .collect();
        let mut conn = lab.world.pool.acquire().await.unwrap();
        let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
            .await
            .unwrap();
        drop(conn);
        if let Some(cover) = profile.space.image.as_ref() {
            if let Some(thumb) = cover.thumbnail.as_ref() {
                sealed.insert(
                    cover.content_hash.clone(),
                    (thumb.mime_type.clone(), thumb.width, thumb.height),
                );
            }
        }
        assert!(!sealed.is_empty());
        let shared_before = thumbnail_rows(&lab).await;

        if crash {
            drop(session);
            lab.sessions.release_all();
            kill_removal_at("committed", &lab);
            crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
                .await
                .unwrap();
            resume_with_password(&lab).await;
        } else {
            remove_protection(&lab.ctx(), &lab.sessions, &lab.vault_id, session.epoch)
                .await
                .unwrap();
        }

        let after = thumbnail_rows(&lab).await;
        for (hash, (mime, width, height)) in &sealed {
            let (kept_mime, kept_width, kept_height, bytes) = after
                .get(hash)
                .unwrap_or_else(|| panic!("crash={crash}: no thumbnail for {hash}"));
            assert_eq!((kept_mime, kept_width, kept_height), (mime, width, height));
            assert!(
                !bytes.is_empty(),
                "crash={crash}: the thumbnail file for {hash} is missing"
            );
        }
        for (hash, before) in &shared_before {
            assert_eq!(
                after.get(hash),
                Some(before),
                "a healthy thumbnail was replaced"
            );
        }
    }
}

#[tokio::test]
async fn a_retired_vault_takes_no_superseded_versions_back_from_a_peer_that_was_away() {
    let trio = Trio::new().await;
    let session = trio.a.unlock().await;
    remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);
    let collected = trio.a.blob_count().await;

    trio.a.pull_from(&trio.b).await;

    assert_eq!(trio.a.blob_count().await, collected);
}

#[tokio::test]
async fn every_version_written_offline_on_two_devices_is_kept_once_on_each() {
    let trio = Trio::new().await;
    let note = trio.memory_id("note");
    trio.b.unlock().await;
    trio.c.unlock().await;
    trio.b.edit(&note, "edit-on-b").await;
    trio.c.edit(&note, "edit-on-c").await;
    trio.b.exchange_with(&trio.c).await;
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);

    let mut salvaged = Vec::new();
    for replica in [&trio.b, &trio.c] {
        replica.pull_from(&trio.a).await;
        let refreshed = crate::vault_conflicts::refresh_unlocked_reporting(
            &replica.world.pool,
            &replica.device,
            &replica.sessions,
        )
        .await
        .unwrap();
        let key = refreshed.retired[0].clone();
        assert_eq!(
            crate::vault_write::salvage_retired(&replica.ctx(), &key)
                .await
                .unwrap()
                .moved,
            2
        );
        assert_eq!(
            crate::vault_write::salvage_retired(&replica.ctx(), &key)
                .await
                .unwrap()
                .moved,
            0
        );
        let ids: Vec<(String, String)> = sqlx::query_as(
            "SELECT m.id, m.title FROM memories m JOIN space_memories sm ON sm.memory_id = m.id
             WHERE sm.space_id = $1 AND (m.title = $2 OR m.title = $3) ORDER BY m.id",
        )
        .bind(&removed.space_id)
        .bind(s("edit-on-b-title"))
        .bind(s("edit-on-c-title"))
        .fetch_all(&replica.world.pool)
        .await
        .unwrap();
        assert_eq!(ids.len(), 2);
        salvaged.push(ids);
    }
    assert_eq!(salvaged[0], salvaged[1]);
}

#[tokio::test]
async fn a_cover_file_shared_with_memories_is_placed_once_and_every_file_comes_back() {
    let lab = Lab::protected_after(&[format!(
        "INSERT INTO memory_attachments (memory_id, attachment_id)
         SELECT sm.memory_id, s.image_attachment_id FROM space_memories sm JOIN spaces s ON s.id = sm.space_id
         JOIN memories m ON m.id = sm.memory_id
         WHERE s.id = '{HEX_SPACE_ID}' AND m.type IN ('note', 'link')"
    )])
    .await;
    let session = lab.unlock().await;

    remove_protection(&lab.ctx(), &lab.sessions, &lab.vault_id, session.epoch)
        .await
        .unwrap();
    drop(session);

    let files: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap();
    for (hash, relpath) in files {
        let bytes = std::fs::read(lab.world.dirs.attachments.join(&relpath))
            .unwrap_or_else(|_| panic!("{relpath} is missing"));
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }
}

#[tokio::test]
async fn limit_a_pull_cut_after_the_vault_step_hides_the_space_until_the_next_pull_completes_it() {
    use crate::sync::exchange::tests::fixture::{pull_contexts, FailAt};
    use crate::sync::exchange::FaultPoint;

    let trio = Trio::new().await;
    let memories = trio.b.world.count("SELECT count(*) FROM memories").await;
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);

    let cut = FailAt::arm(FaultPoint::ProofPlanned);
    let interrupted = pull_contexts(
        &trio.b.sync_context().with_faults(cut.clone()),
        &trio.a.sync_context(),
    )
    .await;
    assert!(interrupted.is_err() && cut.fired());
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

    trio.b.pull_from(&trio.a).await;

    for new_id in removed.renamed.values() {
        assert_eq!(
            trio.b
                .world
                .count(&format!(
                    "SELECT count(*) FROM memories WHERE id = '{new_id}'"
                ))
                .await,
            1
        );
    }
}

#[tokio::test]
async fn a_kill_before_commit_leaves_no_decrypted_file_and_changes_nothing() {
    let lab = Lab::protected().await;
    let memories = lab.world.count("SELECT count(*) FROM memories").await;
    let blobs = lab.blob_count().await;

    kill_removal_at("before-commit", &lab);

    for dir in ["restore", "restore-thumbs"] {
        let path = lab.world.dirs.attachments.join("vault").join(dir);
        assert_eq!(
            std::fs::read_dir(&path).map(|dir| dir.count()).unwrap_or(0),
            0,
            "{dir}"
        );
    }
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
            .await,
        0
    );
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        memories
    );
    assert_eq!(lab.blob_count().await, blobs);
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn a_salvage_that_fails_leaves_the_vault_open_to_sync_and_its_retry_finishes() {
    use crate::vault_write::{create_memory, MemoryDraft};
    let trio = Trio::new().await;
    trio.b.unlock().await;
    let (aggregate, files) = super::lab::created_draft("image");
    let title = aggregate.memory.title.clone().unwrap();
    create_memory(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: files,
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let session = trio.b.session();
    let created = session
        .projection
        .list()
        .find(|memory| memory.aggregate.memory.title.as_deref() == Some(title.as_str()))
        .unwrap();
    let object = created.lineage.object_refs[0].object_id.to_hex();
    drop(session);
    let path = crate::vault_files::object_path(&trio.b.world.dirs.attachments, &object).unwrap();
    let kept = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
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

    let refused = crate::vault_write::salvage_retired(&trio.b.ctx(), &key).await;
    assert!(
        refused.is_err(),
        "a version whose file isn't here is not salvaged yet"
    );
    assert!(!plain_titles_in(&trio.b, &removed.space_id)
        .await
        .contains(&title));
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_retired")
            .await,
        0
    );

    std::fs::write(&path, kept).unwrap();
    crate::vault_write::salvage_retired(&trio.b.ctx(), &key)
        .await
        .unwrap();
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
            .await,
        0
    );
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_retired")
            .await,
        1
    );
    assert!(plain_titles_in(&trio.b, &removed.space_id)
        .await
        .contains(&title));
}

#[tokio::test]
async fn a_salvaged_memory_keeps_its_link_to_a_memory_the_remover_converted() {
    let note = member_of_kind("note");
    let image = member_of_kind("image");
    let trio = Trio::new_after(&[format!(
        "INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('note-to-image', {note}, {image})"
    )])
    .await;
    let session = trio.b.unlock().await;
    let source = session
        .projection
        .list()
        .find(|memory| !memory.aggregate.outgoing_links.is_empty())
        .unwrap();
    let (old_note, old_image) = (
        source.aggregate.memory.id.clone(),
        source.aggregate.outgoing_links[0].target_memory_id.clone(),
    );
    drop(session);
    trio.b.edit(&old_note, "linked-edit").await;
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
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

    crate::vault_write::salvage_retired(&trio.b.ctx(), &refreshed.retired[0])
        .await
        .unwrap();

    let target: String = sqlx::query_scalar(
        "SELECT l.target_memory_id FROM memory_links l JOIN memories m ON m.id = l.source_memory_id
         WHERE m.title = $1",
    )
    .bind(s("linked-edit-title"))
    .fetch_one(&trio.b.world.pool)
    .await
    .unwrap();
    assert_eq!(target, removed.renamed[&old_image]);
}

#[tokio::test]
async fn a_link_whose_target_arrives_after_the_salvage_is_put_back_by_the_next_pull() {
    use crate::sync::exchange::tests::fixture::{pull_contexts, FailAt};
    use crate::sync::exchange::FaultPoint;

    let note = member_of_kind("note");
    let image = member_of_kind("image");
    let link = member_of_kind("link");
    let trio = Trio::new_after(&[format!(
        "INSERT INTO memory_links (id, source_memory_id, target_memory_id, deleted_at) VALUES ('note-to-image', {note}, {image}, NULL), ('deleted-note-to-link', {note}, {link}, 1790000000500)"
    )])
    .await;
    let session = trio.b.unlock().await;
    let source = session
        .projection
        .list()
        .find(|memory| {
            memory
                .aggregate
                .outgoing_links
                .iter()
                .any(|link| link.deleted_at.is_some())
        })
        .unwrap();
    let old_note = source.aggregate.memory.id.clone();
    let target_of = |deleted: bool| {
        source
            .aggregate
            .outgoing_links
            .iter()
            .find(|link| link.deleted_at.is_some() == deleted)
            .unwrap()
            .target_memory_id
            .clone()
    };
    let (old_image, old_link) = (target_of(false), target_of(true));
    drop(session);
    trio.b.edit(&old_note, "edited-before-the-cut").await;
    trio.b.relock();
    let session = trio.a.unlock().await;
    let removed = remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);
    let cut = FailAt::arm(FaultPoint::ProofPlanned);
    assert!(pull_contexts(
        &trio.b.sync_context().with_faults(cut.clone()),
        &trio.a.sync_context()
    )
    .await
    .is_err());
    let retired = crate::vault_session::retired_with_password(&trio.b.world.pool, VAULT_PASSWORD)
        .await
        .unwrap();
    crate::vault_write::salvage_retired(&trio.b.ctx(), &retired[0])
        .await
        .unwrap();
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_pending_links")
            .await,
        2
    );

    trio.b.pull_from(&trio.a).await;

    let links: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT l.target_memory_id, l.deleted_at FROM memory_links l JOIN memories m ON m.id = l.source_memory_id
         WHERE m.title = $1 ORDER BY l.deleted_at IS NOT NULL",
    )
    .bind(s("edited-before-the-cut-title"))
    .fetch_all(&trio.b.world.pool)
    .await
    .unwrap();
    assert_eq!(
        links,
        vec![
            (removed.renamed[&old_image].clone(), None),
            (removed.renamed[&old_link].clone(), Some(1_790_000_000_500)),
        ]
    );
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_pending_links")
            .await,
        0
    );
}

#[tokio::test]
async fn a_peer_that_held_the_vault_keeps_only_the_retirement_once_it_authenticates() {
    let trio = Trio::new().await;
    let session = trio.a.unlock().await;
    remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);
    trio.b.pull_from(&trio.a).await;
    assert!(trio.b.blob_count().await > trio.a.blob_count().await);

    let retired = crate::vault_session::retired_with_password(&trio.b.world.pool, VAULT_PASSWORD)
        .await
        .unwrap();
    crate::vault_write::salvage_retired(&trio.b.ctx(), &retired[0])
        .await
        .unwrap();

    assert_eq!(trio.b.blob_count().await, trio.a.blob_count().await);
    assert_eq!(
        trio.b
            .world
            .count("SELECT count(*) FROM vault_objects")
            .await,
        0
    );
}

struct NearlyFullDisk;

impl crate::sync::exchange::disk::DiskSpace for NearlyFullDisk {
    fn available_bytes(&self, _path: &std::path::Path) -> std::io::Result<u64> {
        Ok(1024 * 1024)
    }
}

#[tokio::test]
async fn a_disk_without_room_for_the_restored_files_refuses_before_anything_changes() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let blobs = lab.blob_count().await;
    let memories = lab.world.count("SELECT count(*) FROM memories").await;
    let spaces = lab.world.count("SELECT count(*) FROM spaces").await;

    let refused = crate::vault_write::remove_protection_on(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &|_| {},
        &NearlyFullDisk,
    )
    .await;

    match refused {
        Err(SessionError::Invalid(message)) => {
            assert!(message.contains("free space"), "{message}");
            assert!(message.contains("Nothing was changed"), "{message}");
        }
        other => panic!(
            "expected a refusal, got {:?}",
            other.map(|done| done.space_id)
        ),
    }
    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        memories
    );
    assert_eq!(lab.world.count("SELECT count(*) FROM spaces").await, spaces);
    let restore = crate::vault_files::restore_dir(&lab.world.dirs.attachments);
    assert_eq!(
        std::fs::read_dir(&restore)
            .map(|dir| dir.count())
            .unwrap_or(0),
        0
    );
    assert!(lab.sessions.get(&lab.vault_id, None).is_ok());
}

#[tokio::test]
async fn a_kill_between_files_or_mid_file_resumes_without_redoing_anything() {
    for stage in ["restored-1", "file-written", "restored-2"] {
        let lab = Lab::protected().await;
        kill_removal_at(&stage, &lab);
        crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
            .await
            .unwrap();
        let left = lab
            .world
            .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
            .await as usize;
        let parts = walkdir_count(&lab.world.dirs.attachments, ".part");
        assert_eq!(parts, 0, "{stage}: a stray .part file survived the restart");

        let resumed = resume_with_password(&lab).await;

        assert_eq!(
            resumed.placed, left,
            "{stage}: only what was left is redone"
        );
        assert_eq!(resumed.remaining, 0);
        assert_every_library_file_is_whole(&lab).await;
        assert_eq!(
            lab.world
                .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
                .await,
            0
        );
    }
}

fn walkdir_count(root: &std::path::Path, suffix: &str) -> usize {
    let mut count = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.to_string_lossy().ends_with(suffix) {
                count += 1;
            }
        }
    }
    count
}

async fn add_files_like_the_largest(lab: &Lab, count: usize) {
    use super::lab::{blank, with_file};
    use crate::vault_write::{create_memory, MemoryDraft, Original, PortableFile};
    for index in 0..count {
        let bytes = format!("{}-large-file-{index} ", s("filler"))
            .repeat(10_000)
            .into_bytes();
        let file = PortableFile {
            record: crate::aggregate::FileRecord {
                content_hash: hex::encode(Sha256::digest(&bytes)),
                mime_type: "application/pdf".to_string(),
                byte_size: bytes.len() as i64,
                width: None,
                height: None,
                original_name: Some(s(&format!("large-{index}-name"))),
                created_at: 5,
                thumbnail: None,
            },
            original: Original::bytes(bytes),
            thumbnail: None,
        };
        create_memory(
            &lab.ctx(),
            &lab.sessions,
            &lab.vault_id,
            Some(lab.current().epoch),
            MemoryDraft {
                aggregate: with_file(blank("file"), &file),
                new_files: vec![file],
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
    }
}

struct Room(std::sync::atomic::AtomicU64);

impl crate::sync::exchange::disk::DiskSpace for Room {
    fn available_bytes(&self, _path: &std::path::Path) -> std::io::Result<u64> {
        Ok(self.0.load(std::sync::atomic::Ordering::SeqCst))
    }
}

#[tokio::test]
async fn a_space_many_times_larger_than_free_space_is_unprotected_one_file_at_a_time() {
    use crate::vault_write::remove_protection_on;
    let lab = Lab::protected().await;
    lab.unlock().await;
    add_files_like_the_largest(&lab, 6).await;
    let session = lab.current();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
        .await
        .unwrap();
    drop(conn);
    let references: Vec<crate::vault::ObjectRef> = session
        .projection
        .list()
        .flat_map(|memory| memory.lineage.object_refs.iter().cloned())
        .chain(profile.object_refs.iter().cloned())
        .collect();
    let total: u64 = references
        .iter()
        .map(|reference| reference.plaintext_len)
        .sum();
    let largest_pair = references
        .iter()
        .filter(|r| r.role == crate::vault::ObjectRole::Original)
        .map(|original| {
            original.plaintext_len
                + references
                    .iter()
                    .filter(|r| {
                        r.role == crate::vault::ObjectRole::Thumbnail
                            && r.content_hash == original.content_hash
                    })
                    .map(|r| r.plaintext_len)
                    .max()
                    .unwrap_or(0)
        })
        .max()
        .unwrap();
    let room = Room(std::sync::atomic::AtomicU64::new(
        largest_pair + crate::sync::exchange::disk::MIN_FREE_AFTER_TRANSFER,
    ));
    assert!(
        total >= 4 * largest_pair,
        "the Space ({total} bytes) is many times the free room for files ({largest_pair})"
    );

    let removed = remove_protection_on(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &|_| {},
        &room,
    )
    .await
    .unwrap();

    assert_eq!(removed.pending, 0);
    assert_every_library_file_is_whole(&lab).await;
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_objects").await,
        0
    );
}

#[tokio::test]
async fn running_out_of_room_mid_way_keeps_the_rest_for_later_and_loses_nothing() {
    use crate::vault_write::remove_protection_on;
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let room = Room(std::sync::atomic::AtomicU64::new(u64::MAX / 2));
    let shrink = |stage| {
        if stage == crate::commands::spaces::protect::Stage::RestoredFile {
            room.0.store(1, std::sync::atomic::Ordering::SeqCst);
        }
    };

    let removed = remove_protection_on(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &shrink,
        &room,
    )
    .await
    .unwrap();
    drop(session);

    assert!(removed.pending > 0);
    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    assert!(lab.world.count("SELECT count(*) FROM vault_objects").await > 0);
    let resumed = resume_with_password(&lab).await;
    assert_eq!(resumed.placed, removed.pending);
    assert_eq!(resumed.remaining, 0);
    assert_every_library_file_is_whole(&lab).await;
}

#[tokio::test]
async fn a_peer_syncing_during_an_unfinished_removal_gets_the_files_once_it_finishes() {
    use crate::vault_write::remove_protection_on;
    let trio = Trio::new().await;
    let session = trio.a.unlock().await;
    let room = Room(std::sync::atomic::AtomicU64::new(u64::MAX / 2));
    let shrink = |stage| {
        if stage == crate::commands::spaces::protect::Stage::RestoredFile {
            room.0.store(1, std::sync::atomic::Ordering::SeqCst);
        }
    };
    let removed = remove_protection_on(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &shrink,
        &room,
    )
    .await
    .unwrap();
    drop(session);
    assert!(removed.pending > 0);

    trio.b.pull_from(&trio.a).await;

    let key =
        crate::vault_session::retired_key(&trio.a.world.pool, &trio.a.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    crate::vault_write::resume_restore(&trio.a.ctx(), &key, &crate::sync::exchange::disk::HostDisk)
        .await
        .unwrap();
    trio.b.pull_from(&trio.a).await;

    for new_id in removed.renamed.values() {
        assert_eq!(
            trio.b
                .world
                .count(&format!(
                    "SELECT count(*) FROM memories WHERE id = '{new_id}'"
                ))
                .await,
            1
        );
    }
    let files: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id
         JOIN memories m ON m.id = ma.memory_id",
    )
    .fetch_all(&trio.b.world.pool)
    .await
    .unwrap();
    assert!(!files.is_empty());
    for (hash, relpath) in files {
        let bytes = std::fs::read(trio.b.world.dirs.attachments.join(&relpath))
            .unwrap_or_else(|_| panic!("{relpath} never reached the peer"));
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }
}

struct Countdown(std::sync::atomic::AtomicUsize);

impl crate::sync::exchange::disk::DiskSpace for Countdown {
    fn available_bytes(&self, _path: &std::path::Path) -> std::io::Result<u64> {
        let left = self.0.load(std::sync::atomic::Ordering::SeqCst);
        if left == 0 {
            return Ok(0);
        }
        self.0.store(left - 1, std::sync::atomic::Ordering::SeqCst);
        Ok(u64::MAX / 2)
    }
}

async fn commit_with_every_file_waiting(lab: &Lab) {
    let session = lab.unlock().await;
    let removed = crate::vault_write::remove_protection_on(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        session.epoch,
        &|_| {},
        &Countdown(std::sync::atomic::AtomicUsize::new(1)),
    )
    .await
    .unwrap();
    assert_eq!(removed.pending, pending(lab).await);
    assert!(removed.pending > 0);
}

async fn pending(lab: &Lab) -> usize {
    lab.world
        .count("SELECT count(*) FROM vault_restore_journal WHERE placed = 0")
        .await as usize
}

fn sealed_files_without_a_row(lab: &Lab) -> Vec<String> {
    let objects = lab.world.dirs.attachments.join("vault").join("objects");
    let mut found = Vec::new();
    let mut pending_dirs = vec![objects];
    while let Some(dir) = pending_dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending_dirs.push(path);
            } else {
                found.push(path.file_name().unwrap().to_string_lossy().to_string());
            }
        }
    }
    found
}

async fn orphaned_sealed_files(lab: &Lab) -> Vec<String> {
    let mut orphans = Vec::new();
    for name in sealed_files_without_a_row(lab) {
        let known = lab
            .world
            .count(&format!(
                "SELECT count(*) FROM vault_objects WHERE object_id = '{name}'"
            ))
            .await;
        if known == 0 {
            orphans.push(name);
        }
    }
    orphans
}

#[tokio::test]
async fn resuming_an_active_vault_or_with_a_wrong_password_changes_nothing() {
    let lab = Lab::protected().await;
    assert!(matches!(
        crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD).await,
        Err(SessionError::UnknownSpace)
    ));
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_retired").await,
        0
    );
    assert!(lab.unlock().await.projection.len() > 0);
    lab.sessions.release_all();

    commit_with_every_file_waiting(&lab).await;
    let waiting = pending(&lab).await;
    assert!(matches!(
        crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, "not the password").await,
        Err(SessionError::WrongPassword)
    ));
    assert_eq!(pending(&lab).await, waiting);
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_retired").await,
        0
    );
    assert!(missing_library_files(&lab).await > 0);
}

#[tokio::test]
async fn a_kill_after_a_file_is_renamed_finishes_it_with_only_the_reserve_free() {
    let lab = Lab::protected().await;
    kill_removal_at("file-renamed", &lab);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();
    let (object_id, relpath, hash): (String, String, String) = sqlx::query_as(
        "SELECT object_id, relpath, content_hash FROM vault_restore_journal
         WHERE placed = 0 ORDER BY id LIMIT 1",
    )
    .fetch_one(&lab.world.pool)
    .await
    .unwrap();
    let waiting = pending(&lab).await;
    let only_the_reserve = Room(std::sync::atomic::AtomicU64::new(
        crate::sync::exchange::disk::MIN_FREE_AFTER_TRANSFER,
    ));
    let key = crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();

    let refused = crate::vault_write::resume_restore(&lab.ctx(), &key, &only_the_reserve).await;

    assert!(refused.is_err(), "the next file still needs room");
    assert_eq!(pending(&lab).await, waiting - 1);
    let bytes = std::fs::read(lab.world.dirs.attachments.join(&relpath)).unwrap();
    assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    assert!(
        !crate::vault_files::object_path(&lab.world.dirs.attachments, &object_id)
            .unwrap()
            .exists()
    );
    resume_with_password(&lab).await;
    assert_every_library_file_is_whole(&lab).await;
}

#[tokio::test]
async fn a_kill_between_recording_a_file_and_removing_its_encrypted_copy_frees_it_on_the_next_start(
) {
    let lab = Lab::protected().await;
    kill_removal_at("restored-1", &lab);
    let leftover = orphaned_sealed_files(&lab).await;
    assert_eq!(leftover.len(), 1, "the kill left one encrypted copy behind");

    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();

    assert_eq!(orphaned_sealed_files(&lab).await, Vec::<String>::new());
    resume_with_password(&lab).await;
    assert_every_library_file_is_whole(&lab).await;
    assert_eq!(orphaned_sealed_files(&lab).await, Vec::<String>::new());
}

#[tokio::test]
async fn two_resumes_at_once_place_each_file_once_and_leave_no_scratch_file() {
    let lab = Lab::protected().await;
    commit_with_every_file_waiting(&lab).await;
    let key = crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    let ctx = lab.ctx();
    let disk = crate::sync::exchange::disk::HostDisk;

    let (first, second) = tokio::join!(
        crate::vault_write::resume_restore(&ctx, &key, &disk),
        crate::vault_write::resume_restore(&ctx, &key, &disk)
    );

    let placed: usize = [&first, &second]
        .iter()
        .filter_map(|outcome| outcome.as_ref().ok())
        .map(|drained| drained.placed)
        .sum();
    assert!(first.is_ok() || second.is_ok());
    assert!(placed > 0);
    assert_eq!(pending(&lab).await, 0);
    assert_eq!(walkdir_count(&lab.world.dirs.attachments, ".part"), 0);
    assert_every_library_file_is_whole(&lab).await;
    assert_eq!(orphaned_sealed_files(&lab).await, Vec::<String>::new());
}

#[tokio::test]
async fn deleting_a_restored_memory_while_its_thumbnail_waits_does_not_stop_the_rest() {
    let lab = Lab::protected().await;
    commit_with_every_file_waiting(&lab).await;
    let order: Vec<(String, String)> = sqlx::query_as(
        "SELECT attachment_id, role FROM vault_restore_journal WHERE placed = 0 ORDER BY id",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap();
    let only_an_image: Vec<String> = sqlx::query_scalar(
        "SELECT ma.attachment_id FROM memory_attachments ma JOIN memories m ON m.id = ma.memory_id
         WHERE m.type = 'image'
           AND (SELECT count(*) FROM memory_attachments o WHERE o.attachment_id = ma.attachment_id) = 1",
    )
    .fetch_all(&lab.world.pool)
    .await
    .unwrap();
    let (position, attachment_id) = order
        .iter()
        .enumerate()
        .find(|(_, (attachment, role))| {
            role == "original"
                && only_an_image.contains(attachment)
                && order
                    .iter()
                    .any(|(other, kind)| other == attachment && kind == "thumbnail")
        })
        .map(|(position, (attachment, _))| (position, attachment.clone()))
        .expect("an image file with a saved thumbnail");
    let key = crate::vault_session::retired_key(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    let stopped = crate::vault_write::resume_restore(
        &lab.ctx(),
        &key,
        &Countdown(std::sync::atomic::AtomicUsize::new(position + 1)),
    )
    .await;
    assert!(stopped.is_err());
    let thumbnail_relpath: String = sqlx::query_scalar(
        "SELECT relpath FROM vault_restore_journal WHERE attachment_id = $1 AND role = 'thumbnail'",
    )
    .bind(&attachment_id)
    .fetch_one(&lab.world.pool)
    .await
    .unwrap();
    let memories: Vec<String> =
        sqlx::query_scalar("SELECT memory_id FROM memory_attachments WHERE attachment_id = $1")
            .bind(&attachment_id)
            .fetch_all(&lab.world.pool)
            .await
            .unwrap();
    let vectors = crate::vectors::VectorIndex::new();
    let env = crate::trash::TrashEnv {
        pool: &lab.world.pool,
        attachments_dir: &lab.world.dirs.attachments,
        vectors: &vectors,
    };
    crate::trash::trash_memories(&lab.world.pool, &memories, 1)
        .await
        .unwrap();
    crate::trash::delete_permanently(&env, crate::trash::Selection::Ids(&memories))
        .await
        .unwrap();
    assert_eq!(
        lab.world
            .count(&format!(
                "SELECT count(*) FROM attachments WHERE id = '{attachment_id}'"
            ))
            .await,
        0
    );

    let finished = resume_with_password(&lab).await;

    assert_eq!(finished.remaining, 0);
    assert!(!lab.world.dirs.attachments.join(&thumbnail_relpath).exists());
    assert_every_library_file_is_whole(&lab).await;
    assert_eq!(orphaned_sealed_files(&lab).await, Vec::<String>::new());
}

#[tokio::test]
async fn protecting_the_space_again_while_files_wait_changes_nothing() {
    use crate::commands::spaces::protect::{protect_space, ProtectRequest};
    let lab = Lab::protected().await;
    commit_with_every_file_waiting(&lab).await;
    let plain_space: String = sqlx::query_scalar(
        "SELECT plain_space_id FROM vault_restore_journal WHERE plain_space_id IS NOT NULL LIMIT 1",
    )
    .fetch_one(&lab.world.pool)
    .await
    .unwrap();
    let memories = lab.world.count("SELECT count(*) FROM memories").await;
    let attachments = lab.world.count("SELECT count(*) FROM attachments").await;
    let waiting = pending(&lab).await;

    let refused = protect_space(
        &lab.world.pool,
        &lab.world.dirs,
        ProtectRequest {
            space_id: plain_space,
            password: "a new password".to_string(),
            device: lab.device.clone(),
            kdf: crate::commands::spaces::protect::tests::fixture::cheap_kdf(),
        },
    )
    .await;

    assert!(refused.is_err());
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        memories
    );
    assert_eq!(
        lab.world.count("SELECT count(*) FROM attachments").await,
        attachments
    );
    assert_eq!(pending(&lab).await, waiting);
    resume_with_password(&lab).await;
    assert_every_library_file_is_whole(&lab).await;
}

#[tokio::test]
async fn a_pull_while_files_wait_brings_back_no_restored_object_and_the_offline_edit_survives() {
    use crate::vault_write::remove_protection_on;
    let trio = Trio::new().await;
    let image = trio.memory_id("image");
    trio.b.unlock().await;
    trio.b.edit(&image, "offline-edit").await;
    let session = trio.a.unlock().await;
    let room = Room(std::sync::atomic::AtomicU64::new(u64::MAX / 2));
    let placed = std::sync::atomic::AtomicUsize::new(0);
    let shrink = |stage| {
        if stage == crate::commands::spaces::protect::Stage::RestoredFile
            && placed.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == 3
        {
            room.0.store(1, std::sync::atomic::Ordering::SeqCst);
        }
    };
    let removed = remove_protection_on(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &shrink,
        &room,
    )
    .await
    .unwrap();
    drop(session);
    assert!(removed.pending > 0);
    let reclaimed: Vec<String> =
        sqlx::query_scalar("SELECT object_id FROM vault_restore_journal WHERE placed = 1")
            .fetch_all(&trio.a.world.pool)
            .await
            .unwrap();
    assert!(!reclaimed.is_empty());

    trio.a.pull_from(&trio.b).await;

    for object_id in &reclaimed {
        assert_eq!(
            trio.a
                .world
                .count(&format!(
                    "SELECT count(*) FROM vault_objects WHERE object_id = '{object_id}'"
                ))
                .await,
            0,
            "a pull brought a restored file's encrypted copy back"
        );
        assert!(
            !crate::vault_files::object_path(&trio.a.world.dirs.attachments, object_id)
                .unwrap()
                .exists()
        );
    }
    let rows: Vec<String> = sqlx::query_scalar("SELECT object_id FROM vault_objects")
        .fetch_all(&trio.a.world.pool)
        .await
        .unwrap();
    for object_id in rows {
        assert!(
            crate::vault_files::object_path(&trio.a.world.dirs.attachments, &object_id)
                .unwrap()
                .is_file(),
            "a manifest row names a file that is gone"
        );
    }

    let key =
        crate::vault_session::retired_key(&trio.a.world.pool, &trio.a.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    let finished = crate::vault_write::resume_restore(
        &trio.a.ctx(),
        &key,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();

    assert_eq!(finished.remaining, 0);
    let titles = plain_titles_in(&trio.a, &removed.space_id).await;
    assert!(titles.contains(&s("offline-edit-title")), "{titles:?}");
    assert_eq!(
        trio.a
            .world
            .count("SELECT count(*) FROM vault_restore_journal")
            .await,
        0
    );
}

async fn open_runs(world: &crate::commands::spaces::protect::tests::fixture::World) -> i64 {
    world.count("SELECT count(*) FROM vault_restore_runs").await
}

#[tokio::test]
async fn a_kill_after_the_last_file_is_placed_still_asks_for_the_password_and_then_finishes() {
    let lab = Lab::protected().await;
    kill_removal_at("files-placed", &lab);
    crate::commands::spaces::protect::recover(&lab.world.pool, &lab.world.dirs)
        .await
        .unwrap();
    assert_eq!(pending(&lab).await, 0);
    assert_eq!(
        open_runs(&lab.world).await,
        1,
        "the run still asks for the password"
    );

    resume_with_password(&lab).await;

    assert_eq!(open_runs(&lab.world).await, 0);
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM vault_restore_journal")
            .await,
        0
    );
    assert_eq!(
        lab.world.count("SELECT count(*) FROM vault_retired").await,
        1
    );
    assert_every_library_file_is_whole(&lab).await;
    assert_eq!(orphaned_sealed_files(&lab).await, Vec::<String>::new());
}

#[cfg(unix)]
#[tokio::test]
async fn a_refused_delete_of_an_encrypted_copy_keeps_the_run_until_it_succeeds() {
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::protected().await;
    commit_with_every_file_waiting(&lab).await;
    let objects = lab.world.dirs.attachments.join("vault").join("objects");
    let folders: Vec<std::path::PathBuf> = std::fs::read_dir(&objects)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    let set_mode = |mode| {
        for folder in &folders {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    set_mode(0o555);

    let first = resume_with_password(&lab).await;

    set_mode(0o755);
    assert_eq!(first.remaining, 0);
    assert_eq!(open_runs(&lab.world).await, 1);
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT object_id FROM vault_restore_journal WHERE placed = 1")
            .fetch_all(&lab.world.pool)
            .await
            .unwrap();
    assert!(!kept.is_empty(), "the intent to delete stays");
    for object_id in &kept {
        assert!(
            crate::vault_files::object_path(&lab.world.dirs.attachments, object_id)
                .unwrap()
                .exists()
        );
    }

    resume_with_password(&lab).await;

    assert_eq!(open_runs(&lab.world).await, 0);
    assert_eq!(orphaned_sealed_files(&lab).await, Vec::<String>::new());
    assert_every_library_file_is_whole(&lab).await;
}

#[tokio::test]
async fn deleting_the_restored_copy_keeps_the_encrypted_file_an_offline_version_still_needs() {
    let trio = Trio::new().await;
    let image = trio.memory_id("image");
    trio.b.unlock().await;
    trio.b.edit(&image, "offline-edit").await;
    let session = trio.a.unlock().await;
    let removed = crate::vault_write::remove_protection_on(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &|_| {},
        &Countdown(std::sync::atomic::AtomicUsize::new(1)),
    )
    .await
    .unwrap();
    drop(session);
    assert!(removed.pending > 0);
    let converted = &removed.renamed[&image];
    let vectors = crate::vectors::VectorIndex::new();
    let env = crate::trash::TrashEnv {
        pool: &trio.a.world.pool,
        attachments_dir: &trio.a.world.dirs.attachments,
        vectors: &vectors,
    };
    let ids = vec![converted.clone()];
    crate::trash::trash_memories(&trio.a.world.pool, &ids, 1)
        .await
        .unwrap();
    crate::trash::delete_permanently(&env, crate::trash::Selection::Ids(&ids))
        .await
        .unwrap();

    trio.a.pull_from(&trio.b).await;
    let key =
        crate::vault_session::retired_key(&trio.a.world.pool, &trio.a.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    let finished = crate::vault_write::resume_restore(
        &trio.a.ctx(),
        &key,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();

    assert_eq!(finished.remaining, 0);
    let titles = plain_titles_in(&trio.a, &removed.space_id).await;
    assert!(titles.contains(&s("offline-edit-title")), "{titles:?}");
    let files: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.content_hash, a.storage_relpath FROM attachments a
         JOIN memory_attachments ma ON ma.attachment_id = a.id
         JOIN memories m ON m.id = ma.memory_id WHERE m.title = $1",
    )
    .bind(s("offline-edit-title"))
    .fetch_all(&trio.a.world.pool)
    .await
    .unwrap();
    assert!(!files.is_empty());
    for (hash, relpath) in files {
        let bytes = std::fs::read(trio.a.world.dirs.attachments.join(&relpath)).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
    }
    assert_eq!(open_runs(&trio.a.world).await, 0);
}

#[tokio::test]
async fn a_version_arriving_while_the_fence_goes_up_is_still_saved() {
    let trio = Trio::new().await;
    let image = trio.memory_id("image");
    trio.b.unlock().await;
    trio.b.edit(&image, "offline-edit").await;
    let known: Vec<String> = sqlx::query_scalar("SELECT blob_id FROM vault_blobs")
        .fetch_all(&trio.a.world.pool)
        .await
        .unwrap();
    let late: Vec<(String, String, i64, Vec<u8>)> =
        sqlx::query_as::<_, (String, String, i64, Vec<u8>)>(
            "SELECT blob_id, space_id, padded_len, bytes FROM vault_blobs",
        )
        .fetch_all(&trio.b.world.pool)
        .await
        .unwrap()
        .into_iter()
        .filter(|(blob_id, ..)| !known.contains(blob_id))
        .collect();
    assert!(!late.is_empty());
    let database = trio.a.world.root.join("config/memories.db");
    let arrived = std::sync::atomic::AtomicBool::new(false);
    let arrive = |stage| {
        if stage != crate::commands::spaces::protect::Stage::BeforeFence
            || arrived.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                runtime.block_on(async {
                    let pool = sqlx::SqlitePool::connect(&format!(
                        "sqlite://{}",
                        database.display()
                    ))
                    .await
                    .unwrap();
                    for (blob_id, space_id, len, bytes) in &late {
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
    };
    let session = trio.a.unlock().await;

    let removed = crate::vault_write::remove_protection_on(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &arrive,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();
    drop(session);

    assert!(arrived.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(removed.pending, 0);
    let titles = plain_titles_in(&trio.a, &removed.space_id).await;
    assert!(titles.contains(&s("offline-edit-title")), "{titles:?}");
    assert_eq!(open_runs(&trio.a.world).await, 0);
}

#[tokio::test]
async fn a_blob_arriving_after_the_fence_is_not_stored() {
    let trio = Trio::new().await;
    let image = trio.memory_id("image");
    trio.b.unlock().await;
    trio.b.edit(&image, "offline-edit").await;
    let session = trio.a.unlock().await;
    remove_protection(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);
    let blobs = trio.a.blob_count().await;
    sqlx::query("DELETE FROM vault_retired")
        .execute(&trio.a.world.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO vault_retired (space_id) VALUES ($1)")
        .bind(&trio.a.vault_id)
        .execute(&trio.a.world.pool)
        .await
        .unwrap();

    trio.a.pull_from(&trio.b).await;

    assert_eq!(trio.a.blob_count().await, blobs);
}

#[tokio::test]
async fn a_kill_at_the_fence_with_a_version_whose_file_is_still_coming_leaves_sync_open() {
    use crate::vault_write::{create_memory, MemoryDraft};
    let trio = Trio::new().await;
    trio.b.unlock().await;
    let (aggregate, files) = super::lab::created_draft("image");
    let title = aggregate.memory.title.clone().unwrap();
    create_memory(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: files,
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let known: Vec<String> = sqlx::query_scalar("SELECT blob_id FROM vault_blobs")
        .fetch_all(&trio.a.world.pool)
        .await
        .unwrap();
    let late: Vec<LateBlob> = sqlx::query_as::<_, (String, String, i64, Vec<u8>)>(
        "SELECT blob_id, space_id, padded_len, bytes FROM vault_blobs",
    )
    .fetch_all(&trio.b.world.pool)
    .await
    .unwrap()
    .into_iter()
    .filter(|(blob_id, ..)| !known.contains(blob_id))
    .map(|(blob_id, space_id, len, bytes)| (blob_id, space_id, len, hex::encode(bytes)))
    .collect();
    assert!(!late.is_empty());
    let late_file = trio.a._dir.path().join("late.json");
    std::fs::write(&late_file, serde_json::to_vec(&late).unwrap()).unwrap();

    kill_removal_in(
        trio.a._dir.path(),
        &trio.a.vault_id,
        "before-fence",
        Some(&late_file),
    );
    crate::commands::spaces::protect::recover(&trio.a.world.pool, &trio.a.world.dirs)
        .await
        .unwrap();

    let fences = "SELECT count(*) FROM vault_retired";
    assert_eq!(
        trio.a.world.count(fences).await,
        0,
        "no fence survived the kill"
    );
    assert_eq!(open_runs(&trio.a.world).await, 1);
    let space: String = sqlx::query_scalar("SELECT plain_space_id FROM vault_restore_runs")
        .fetch_one(&trio.a.world.pool)
        .await
        .unwrap();
    let key =
        crate::vault_session::retired_key(&trio.a.world.pool, &trio.a.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    let disk = crate::sync::exchange::disk::HostDisk;
    let waiting = crate::vault_write::resume_restore(&trio.a.ctx(), &key, &disk).await;
    assert!(waiting.is_err(), "the new version's file has not arrived");
    assert_eq!(trio.a.world.count(fences).await, 0);

    trio.a.pull_from(&trio.b).await;
    let finished = crate::vault_write::resume_restore(&trio.a.ctx(), &key, &disk)
        .await
        .unwrap();

    assert!(finished.finished);
    assert!(plain_titles_in(&trio.a, &space).await.contains(&title));
    assert_eq!(open_runs(&trio.a.world).await, 0);
    assert_eq!(trio.a.world.count(fences).await, 1);
}

#[test]
fn remove_protection_and_salvage_refuse_on_windows_and_run_elsewhere() {
    use crate::vault_write::{require_supported_platform, NOT_ON_WINDOWS};
    match require_supported_platform("windows") {
        Err(SessionError::Invalid(message)) => assert_eq!(message, NOT_ON_WINDOWS),
        other => panic!("Windows must refuse, got {other:?}"),
    }
    for os in ["macos", "linux", "android", "ios"] {
        assert!(require_supported_platform(os).is_ok(), "{os}");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn on_windows_removing_protection_changes_nothing() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let memories = lab.world.count("SELECT count(*) FROM memories").await;

    let refused = remove_protection(&lab.ctx(), &lab.sessions, &lab.vault_id, session.epoch).await;

    assert!(refused.is_err());
    assert_eq!(
        lab.world.count("SELECT count(*) FROM memories").await,
        memories
    );
    assert_eq!(open_runs(&lab.world).await, 0);
}

#[tokio::test]
async fn a_peer_supplies_a_file_whose_restored_copy_was_deleted_before_the_run_finished() {
    use std::sync::atomic::{AtomicU64, Ordering};

    let trio = Trio::new().await;
    let image = trio.memory_id("image");
    trio.b.unlock().await;
    trio.b.edit(&image, "offline-edit").await;
    let session = trio.a.unlock().await;
    let source = session
        .projection
        .find_including_trashed(&image)
        .unwrap()
        .lineage
        .object_refs
        .iter()
        .find(|reference| reference.role == crate::vault::ObjectRole::Original)
        .unwrap()
        .object_id
        .to_hex();
    let room = Room(AtomicU64::new(u64::MAX / 2));
    let stop_after_original = |stage| {
        if stage != crate::commands::spaces::protect::Stage::RestoredFile {
            return;
        }
        let placed = std::thread::scope(|scope| {
            scope.spawn(|| {
                tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
                    .block_on(async {
                        sqlx::query_scalar::<_, bool>(
                            "SELECT EXISTS(SELECT 1 FROM vault_restore_journal WHERE object_id = $1 AND placed = 1)"
                        )
                        .bind(&source)
                        .fetch_one(&trio.a.world.pool)
                        .await
                        .unwrap()
                    })
            }).join().unwrap()
        });
        if placed {
            room.0.store(1, Ordering::SeqCst);
        }
    };
    let removed = crate::vault_write::remove_protection_on(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &stop_after_original,
        &room,
    )
    .await
    .unwrap();
    drop(session);
    assert!(!removed.finished);
    assert!(
        !crate::vault_files::object_path(&trio.a.world.dirs.attachments, &source)
            .unwrap()
            .exists()
    );

    let ids = vec![removed.renamed[&image].clone()];
    let vectors = crate::vectors::VectorIndex::new();
    let env = crate::trash::TrashEnv {
        pool: &trio.a.world.pool,
        attachments_dir: &trio.a.world.dirs.attachments,
        vectors: &vectors,
    };
    crate::trash::trash_memories(&trio.a.world.pool, &ids, 1)
        .await
        .unwrap();
    crate::trash::delete_permanently(&env, crate::trash::Selection::Ids(&ids))
        .await
        .unwrap();

    trio.a.pull_from(&trio.b).await;
    let key =
        crate::vault_session::retired_key(&trio.a.world.pool, &trio.a.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    let finished = crate::vault_write::resume_restore(
        &trio.a.ctx(),
        &key,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .expect("the peer still has the original, so this removal should finish");
    assert!(finished.finished);
    assert!(plain_titles_in(&trio.a, &removed.space_id)
        .await
        .contains(&s("offline-edit-title")));
}

#[tokio::test]
async fn a_peer_supplies_a_saved_thumbnail_whose_restored_copy_went_missing() {
    use std::sync::atomic::{AtomicU64, Ordering};

    let trio = Trio::new().await;
    let image = trio.memory_id("image");
    trio.b.unlock().await;
    trio.b.edit(&image, "offline-edit").await;
    let session = trio.a.unlock().await;
    let references = session
        .projection
        .find_including_trashed(&image)
        .unwrap()
        .lineage
        .object_refs
        .clone();
    let original = references
        .iter()
        .find(|reference| reference.role == crate::vault::ObjectRole::Original)
        .unwrap()
        .clone();
    let thumbnail = references
        .iter()
        .find(|reference| {
            reference.role == crate::vault::ObjectRole::Thumbnail
                && reference.content_hash == original.content_hash
        })
        .expect("the image has a saved thumbnail")
        .object_id
        .to_hex();
    let room = Room(AtomicU64::new(u64::MAX / 2));
    let stop_after_thumbnail = |stage| {
        if stage != crate::commands::spaces::protect::Stage::RestoredFile {
            return;
        }
        let placed = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap()
                        .block_on(async {
                            sqlx::query_scalar::<_, bool>(
                                "SELECT EXISTS(SELECT 1 FROM vault_restore_journal WHERE object_id = $1 AND placed = 1)",
                            )
                            .bind(&thumbnail)
                            .fetch_one(&trio.a.world.pool)
                            .await
                            .unwrap()
                        })
                })
                .join()
                .unwrap()
        });
        if placed {
            room.0.store(1, Ordering::SeqCst);
        }
    };
    let removed = crate::vault_write::remove_protection_on(
        &trio.a.ctx(),
        &trio.a.sessions,
        &trio.a.vault_id,
        session.epoch,
        &stop_after_thumbnail,
        &room,
    )
    .await
    .unwrap();
    drop(session);
    assert!(!removed.finished);
    assert!(
        !crate::vault_files::object_path(&trio.a.world.dirs.attachments, &thumbnail)
            .unwrap()
            .exists()
    );
    let thumb_relpath: String = sqlx::query_scalar(
        "SELECT t.storage_relpath FROM attachment_thumbs t JOIN attachments a ON a.id = t.attachment_id
         WHERE a.content_hash = $1",
    )
    .bind(&original.content_hash)
    .fetch_one(&trio.a.world.pool)
    .await
    .unwrap();
    std::fs::remove_file(trio.a.world.dirs.attachments.join(&thumb_relpath)).unwrap();

    trio.a.pull_from(&trio.b).await;
    assert!(
        crate::vault_files::object_path(&trio.a.world.dirs.attachments, &thumbnail)
            .unwrap()
            .exists(),
        "the peer's sealed thumbnail came back"
    );
    let key =
        crate::vault_session::retired_key(&trio.a.world.pool, &trio.a.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    let finished = crate::vault_write::resume_restore(
        &trio.a.ctx(),
        &key,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();

    assert!(finished.finished);
    assert!(plain_titles_in(&trio.a, &removed.space_id)
        .await
        .contains(&s("offline-edit-title")));
    let (relpath, fingerprint): (String, String) = sqlx::query_as(
        "SELECT t.storage_relpath, t.content_sha256 FROM attachment_thumbs t
         JOIN attachments a ON a.id = t.attachment_id WHERE a.content_hash = $1",
    )
    .bind(&original.content_hash)
    .fetch_one(&trio.a.world.pool)
    .await
    .unwrap();
    let bytes = std::fs::read(trio.a.world.dirs.attachments.join(&relpath))
        .expect("the saved thumbnail is back");
    assert_eq!(crate::thumbnail_hash::of_bytes(&bytes), fingerprint);
}

#[tokio::test]
async fn a_cover_whose_encrypted_original_never_arrived_comes_from_a_peer_and_the_removal_finishes()
{
    let trio = Trio::new().await;
    let session = trio.b.unlock().await;
    let mut conn = trio.b.world.pool.acquire().await.unwrap();
    let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
        .await
        .unwrap();
    drop(conn);
    let cover_hash = profile
        .space
        .image
        .as_ref()
        .expect("the Space has a cover")
        .content_hash
        .clone();
    let cover = profile
        .object_refs
        .iter()
        .find(|reference| {
            reference.role == crate::vault::ObjectRole::Original
                && reference.content_hash == cover_hash
        })
        .unwrap()
        .object_id
        .to_hex();
    sqlx::query("DELETE FROM vault_objects WHERE object_id = $1")
        .bind(&cover)
        .execute(&trio.b.world.pool)
        .await
        .unwrap();
    std::fs::remove_file(
        crate::vault_files::object_path(&trio.b.world.dirs.attachments, &cover).unwrap(),
    )
    .unwrap();

    let removed = remove_protection(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        session.epoch,
    )
    .await
    .unwrap();
    drop(session);
    assert!(removed.pending > 0, "the cover waits for its file");

    trio.b.pull_from(&trio.a).await;
    assert!(
        crate::vault_files::object_path(&trio.b.world.dirs.attachments, &cover)
            .unwrap()
            .exists(),
        "the peer's cover original arrived"
    );
    let key =
        crate::vault_session::retired_key(&trio.b.world.pool, &trio.b.vault_id, VAULT_PASSWORD)
            .await
            .unwrap();
    let finished = crate::vault_write::resume_restore(
        &trio.b.ctx(),
        &key,
        &crate::sync::exchange::disk::HostDisk,
    )
    .await
    .unwrap();

    assert!(finished.finished);
    let (hash, relpath): (String, String) = sqlx::query_as(
        "SELECT a.content_hash, a.storage_relpath FROM spaces s
         JOIN attachments a ON a.id = s.image_attachment_id WHERE s.id = $1",
    )
    .bind(&removed.space_id)
    .fetch_one(&trio.b.world.pool)
    .await
    .unwrap();
    let bytes = std::fs::read(trio.b.world.dirs.attachments.join(relpath)).unwrap();
    assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
}
