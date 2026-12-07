use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::lab::{created_draft, edited, memory_in, Lab, KINDS};
use crate::commands::spaces::protect::tests::fixture::{s, World, VAULT_PASSWORD};
use crate::vault_session::{unlock_space, Sessions};
use crate::vault_write::{create_memory, save_memory, trash_memories, MemoryDraft, WriteContext};

const ROOT_ENV: &str = "NOSTUVA_B11_CRASH_ROOT";
const VAULT_ENV: &str = "NOSTUVA_B11_CRASH_VAULT";
const READY: &str = "B11-EDITS-DONE";

#[tokio::test]
async fn unlocked_edits_child() {
    let (Ok(root), Ok(vault_id)) = (std::env::var(ROOT_ENV), std::env::var(VAULT_ENV)) else {
        return;
    };
    let world = World::open(Path::new(&root)).await;
    let sessions = Sessions::default();
    let device = crate::sync::versions::DeviceId::parse("test-device-a").unwrap();
    let ctx = WriteContext {
        pool: &world.pool,
        dirs: &world.dirs,
        device: &device,
    };
    let session = unlock_space(&sessions, &world.pool, &vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    for kind in KINDS {
        let id = session
            .projection
            .list()
            .find(|m| m.aggregate.memory.kind == kind)
            .map(|m| m.aggregate.memory.id.clone())
            .unwrap();
        save_memory(
            &ctx,
            &sessions,
            &vault_id,
            None,
            MemoryDraft {
                aggregate: edited(
                    kind,
                    memory_in(&sessions.get(&vault_id, None).unwrap(), &id),
                ),
                new_files: Vec::new(),
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
        let (aggregate, files) = created_draft(kind);
        create_memory(
            &ctx,
            &sessions,
            &vault_id,
            None,
            MemoryDraft {
                aggregate,
                new_files: files,
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
    }
    let doomed = sessions
        .get(&vault_id, None)
        .unwrap()
        .projection
        .list()
        .find(|m| {
            m.aggregate
                .memory
                .title
                .as_deref()
                .is_some_and(|title| title.contains("created-title-link"))
        })
        .map(|m| m.aggregate.memory.id.clone())
        .unwrap();
    trash_memories(&ctx, &sessions, &vault_id, None, &[doomed])
        .await
        .unwrap();
    println!("{READY}");
    tokio::time::sleep(Duration::from_secs(3600)).await;
}

#[tokio::test]
async fn kill_nine_while_unlocked_leaves_ciphertext_only() {
    if std::env::var(ROOT_ENV).is_ok() {
        return;
    }
    let lab = Lab::protected().await;
    let blobs_before = lab.blob_count().await;
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "vault_write::tests::crash_cases::unlocked_edits_child",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROOT_ENV, &lab.world.root)
        .env(VAULT_ENV, &lab.vault_id)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains(READY) {
                let _ = tx.send(());
                return;
            }
        }
    });
    let ready = rx.recv_timeout(Duration::from_secs(180));

    child.kill().unwrap();
    child.wait().unwrap();

    ready.expect("the child finished its unlocked edits");
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after kill -9 while unlocked"
    );
    assert!(lab.blob_count().await > blobs_before + KINDS.len() as i64 * 2);
    let survivor = unlock_space(
        &lab.sessions,
        &lab.world.pool,
        &lab.vault_id,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    let edited_titles = survivor
        .projection
        .list()
        .filter(|m| {
            m.aggregate
                .memory
                .title
                .as_deref()
                .is_some_and(|title| title.starts_with(&s("edited-title-")))
        })
        .count();
    assert_eq!(edited_titles, KINDS.len());
    assert_eq!(
        survivor
            .projection
            .list()
            .filter(|m| m
                .aggregate
                .memory
                .title
                .as_deref()
                .is_some_and(|t| t.contains("created-title-")))
            .count(),
        KINDS.len() - 1
    );
}
