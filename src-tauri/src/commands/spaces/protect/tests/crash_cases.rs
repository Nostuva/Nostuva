use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::fixture::*;
use crate::commands::spaces::protect::{protect_space, protect_space_observed, recover, Stage};

const ROOT_VARIABLE: &str = "NOSTUVA_CRASH_ROOT";
const STAGE_VARIABLE: &str = "NOSTUVA_CRASH_STAGE";
const READY_FILE: &str = "reached-the-crash-point";
const CHILD_TEST: &str = "commands::spaces::protect::tests::crash_cases::crash_child";

const STAGES: [(&str, Stage); 6] = [
    ("objects-staged", Stage::ObjectsStaged),
    ("before-commit", Stage::BeforeCommit),
    ("committed", Stage::Committed),
    ("files-scrubbed", Stage::FilesScrubbed),
    ("search-index-rebuilt", Stage::SearchIndexRebuilt),
    ("vacuumed", Stage::Vacuumed),
];

fn stage_named(name: &str) -> Stage {
    STAGES
        .iter()
        .find(|(label, _)| *label == name)
        .map(|(_, stage)| *stage)
        .expect("a known crash stage")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn crash_child() {
    let (Ok(root), Ok(stage)) = (std::env::var(ROOT_VARIABLE), std::env::var(STAGE_VARIABLE))
    else {
        return;
    };
    let root = PathBuf::from(root);
    let world = World::open(&root).await;
    world.seed_space(PLAIN_SPACE_ID, 1_000).await;
    let target = stage_named(&stage);
    let ready = root.join(READY_FILE);
    let _ = protect_space_observed(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
        &|reached| {
            if reached == target {
                std::fs::write(&ready, b"ready").unwrap();
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        },
    )
    .await;
}

fn run_child_and_kill_it_at(stage: &str, root: &Path) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD_TEST, "--nocapture", "--test-threads=1"])
        .env(ROOT_VARIABLE, root)
        .env(STAGE_VARIABLE, stage)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let ready = root.join(READY_FILE);
    let deadline = Instant::now() + Duration::from_secs(120);
    while !ready.exists() {
        assert!(Instant::now() < deadline, "the child never reached {stage}");
        assert!(
            child.try_wait().unwrap().is_none(),
            "the child exited before {stage}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success(), "the child was killed, not finished");
    std::fs::remove_file(ready).unwrap();
}

async fn killed_at(stage: &str) -> (tempfile::TempDir, World) {
    let dir = tempfile::tempdir().unwrap();
    run_child_and_kill_it_at(stage, dir.path());
    let world = World::open(dir.path()).await;
    (dir, world)
}

async fn vault_object_files(world: &World) -> usize {
    let objects = world.dirs.attachments.join("vault/objects");
    let mut count = 0;
    let mut pending = vec![objects];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                pending.push(entry.path());
            } else {
                count += 1;
            }
        }
    }
    count
}

async fn assert_fully_protected(world: &World) {
    assert_eq!(world.sentinel_hits(), Vec::<String>::new());
    assert_eq!(world.count("SELECT COUNT(*) FROM spaces").await, 0);
    assert_eq!(world.count("SELECT COUNT(*) FROM vault_spaces").await, 1);
    assert_eq!(world.count("SELECT COUNT(*) FROM vault_blobs").await, 7);
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM vault_conversions WHERE stage = 'complete'")
            .await,
        1
    );
    let vault_hex = only_vault_space(world).await;
    let opened = open_vault(world, &vault_hex).await;
    assert_eq!(opened.memories.len(), 6);
    let object_rows = world.count("SELECT COUNT(*) FROM vault_objects").await as usize;
    assert_eq!(vault_object_files(world).await, object_rows);
    let staging = world.dirs.attachments.join("vault/staging");
    assert!(!staging.exists() || std::fs::read_dir(staging).unwrap().next().is_none());
}

async fn assert_still_plain_and_retryable(world: &World) {
    assert_eq!(world.count("SELECT COUNT(*) FROM vault_spaces").await, 0);
    assert_eq!(world.count("SELECT COUNT(*) FROM spaces").await, 1);
    assert!(world.count("SELECT COUNT(*) FROM memories").await > 1);
    assert_eq!(vault_object_files(world).await, 0);
    let staging = world.dirs.attachments.join("vault/staging");
    assert!(!staging.exists() || std::fs::read_dir(staging).unwrap().next().is_none());
    assert!(
        !world.sentinel_hits().is_empty(),
        "nothing was protected yet"
    );
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();
    assert_fully_protected(world).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_with_objects_staged_leaves_no_orphans_after_recovery() {
    let (_dir, world) = killed_at("objects-staged").await;
    let staged = world.dirs.attachments.join("vault/staging");
    assert!(std::fs::read_dir(&staged).unwrap().next().is_some());
    recover(&world.pool, &world.dirs).await.unwrap();
    assert_still_plain_and_retryable(&world).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_inside_the_transaction_rolls_back_completely() {
    let (_dir, world) = killed_at("before-commit").await;
    recover(&world.pool, &world.dirs).await.unwrap();
    assert_still_plain_and_retryable(&world).await;
}

async fn kill_then_recover_protects_everything(stage: &str) {
    let (_dir, world) = killed_at(stage).await;
    let before = world.sentinel_hits();
    println!("hits right after the kill at {stage}: {before:#?}");
    assert_eq!(world.count("SELECT COUNT(*) FROM vault_spaces").await, 1);
    assert_eq!(world.count("SELECT COUNT(*) FROM spaces").await, 0);
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM vault_conversions WHERE stage <> 'complete'")
            .await,
        1,
        "the protection stays unfinished until recovery has run"
    );
    recover(&world.pool, &world.dirs).await.unwrap();
    assert_fully_protected(&world).await;
    recover(&world.pool, &world.dirs).await.unwrap();
    assert_fully_protected(&world).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_right_after_the_commit_is_finished_by_recovery() {
    kill_then_recover_protects_everything("committed").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_after_the_files_were_scrubbed_is_finished_by_recovery() {
    kill_then_recover_protects_everything("files-scrubbed").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_after_the_search_index_rebuild_is_finished_by_recovery() {
    kill_then_recover_protects_everything("search-index-rebuilt").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_after_the_vacuum_is_finished_by_recovery() {
    kill_then_recover_protects_everything("vacuumed").await;
}
