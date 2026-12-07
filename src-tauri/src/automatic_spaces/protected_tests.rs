use super::{engine, protected, query::SpaceQuery};
use crate::commands::spaces::automatic::{hand_edit, save, HandEdit};
use crate::commands::spaces::protect::{
    protect_space,
    tests::fixture::{World, VAULT_PASSWORD},
};
use crate::search::blocks::{Block, BlockKind};
use crate::sync::versions::DeviceId;
use crate::vault_session::{unlock_space, Sessions};
use crate::vault_write::{
    keep_automatic_member, move_out_to_library, save_memory, MemoryDraft, WriteContext,
};

pub(super) const PRIVATE_QUERY: &str = "private-query-4a27fb79-unwritten-outside-seal";

struct Fixture {
    root: tempfile::TempDir,
    world: World,
    sessions: Sessions,
    device: DeviceId,
    vault_id: String,
}

impl Fixture {
    async fn new() -> Self {
        Self::seeded(false).await
    }

    async fn seeded(reminder: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let world = World::open(root.path()).await;
        crate::testing::record_applied_migrations(&world.pool).await;
        crate::testing::insert_memory(&world.pool, "old", Some("coast first"), None).await;
        crate::testing::insert_memory(&world.pool, "removed", Some("coast removed by hand"), None)
            .await;
        if reminder {
            crate::scheduler::os_alarms::testing::add_reminder(
                &world.pool,
                "old",
                "reminder-fixture",
                2_000_000_000_000,
            )
            .await;
        }
        let (id, _) = save(
            &world.pool,
            Some("Private collection".into()),
            SpaceQuery {
                blocks: vec![
                    Block::word("coast"),
                    Block {
                        kind: BlockKind::Text,
                        values: vec![PRIVATE_QUERY.into()],
                        negated: true,
                        exact: true,
                    },
                ],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        engine::recompute_space(&world.pool, &id, None)
            .await
            .unwrap();
        hand_edit(&world.pool, &id, &["removed".into()], HandEdit::Remove)
            .await
            .unwrap();
        let report = protect_space(&world.pool, &world.dirs, world.protect_request(&id))
            .await
            .unwrap();
        Self {
            root,
            world,
            sessions: Sessions::default(),
            device: DeviceId::parse("test-device-a").unwrap(),
            vault_id: report.vault_space_id,
        }
    }

    fn ctx(&self) -> WriteContext<'_> {
        WriteContext {
            pool: &self.world.pool,
            dirs: &self.world.dirs,
            device: &self.device,
        }
    }

    async fn unlock(&self) {
        unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.vault_id,
            VAULT_PASSWORD,
        )
        .await
        .unwrap();
    }

    async fn open(&self) -> protected::Review {
        protected::open_space(&self.ctx(), &self.sessions, &self.vault_id, None, None)
            .await
            .unwrap()
    }

    async fn review_query(&self, query: SpaceQuery) -> protected::Review {
        let session = self.sessions.get(&self.vault_id, None).unwrap();
        let mut conn = self.world.pool.acquire().await.unwrap();
        let mut profile = crate::vault_session::latest_profile(&mut conn, &session.key())
            .await
            .unwrap();
        profile.space.query_string =
            super::query::SavedQuery::new(query.pin(&chrono::Local::now()).unwrap())
                .encode()
                .unwrap();
        protected::review_projection(&session, &profile).unwrap()
    }

    async fn save_aggregate(&self, aggregate: crate::aggregate::MemoryAggregateV1) {
        save_memory(
            &self.ctx(),
            &self.sessions,
            &self.vault_id,
            None,
            MemoryDraft {
                aggregate,
                new_files: Vec::new(),
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
    }

    async fn edit(&self, id: &str, title: &str) {
        let session = self.sessions.get(&self.vault_id, None).unwrap();
        let mut aggregate = session.projection.get(id).unwrap().aggregate.clone();
        aggregate.memory.title = Some(title.into());
        save_memory(
            &self.ctx(),
            &self.sessions,
            &self.vault_id,
            None,
            MemoryDraft {
                aggregate,
                new_files: Vec::new(),
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn protection_seals_effective_members_and_only_open_collects_new_matches() {
    let fixture = Fixture::new().await;
    assert_eq!(fixture.world.count("SELECT COUNT(*) FROM spaces").await, 0);
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'removed'")
            .await,
        1
    );
    crate::testing::insert_memory(
        &fixture.world.pool,
        "new",
        Some("coast captured while locked"),
        None,
    )
    .await;
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'new'")
            .await,
        1
    );
    fixture.unlock().await;
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'new'")
            .await,
        1
    );
    let update = fixture.open().await;
    assert_eq!(update.joined, ["new"]);
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    assert_eq!(
        session
            .projection
            .list()
            .map(|memory| memory.aggregate.memory.id.as_str())
            .collect::<std::collections::BTreeSet<_>>(),
        ["new", "old"].into_iter().collect()
    );
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'new'")
            .await,
        0
    );
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'removed'")
            .await,
        1
    );
    crate::testing::insert_memory(
        &fixture.world.pool,
        "later",
        Some("coast after opening"),
        None,
    )
    .await;
    protected::review(
        &fixture.world.pool,
        &fixture.sessions,
        &fixture.vault_id,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'later'")
            .await,
        1
    );
    assert!(fixture.open().await.joined.contains(&"later".into()));
}

#[tokio::test]
async fn keep_dismisses_a_mismatch_until_that_memory_changes_and_unlink_never_rejoins() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    fixture.edit("old", "mountain").await;
    assert_eq!(fixture.open().await.mismatches[0].memory_id, "old");
    keep_automatic_member(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        "old",
    )
    .await
    .unwrap();
    assert!(fixture.open().await.mismatches.is_empty());
    fixture.edit("old", "another mountain").await;
    assert_eq!(fixture.open().await.mismatches[0].memory_id, "old");
    fixture.edit("old", "coast once more").await;
    let moved = move_out_to_library(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["old".into()],
    )
    .await
    .unwrap();
    let new_id = &moved.moved[0].1;
    assert_ne!(new_id, "old");
    fixture.sessions.release_all();
    fixture.unlock().await;
    assert!(!fixture.open().await.joined.contains(new_id));
    assert_eq!(
        fixture
            .world
            .count(&format!(
                "SELECT COUNT(*) FROM memories WHERE id = '{new_id}'"
            ))
            .await,
        1
    );
}

#[tokio::test]
async fn meaning_members_ignore_word_changes_but_are_flagged_when_the_pinned_date_fails() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    crate::testing::insert_memory(&fixture.world.pool, "meaning", Some("distant shore"), None)
        .await;
    crate::testing::insert_embedding(&fixture.world.pool, "meaning", "test-model", &[1.0, 0.0])
        .await;
    let query = [1.0, 0.0];
    let result = protected::open_space(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        Some(crate::search::memory_search::SemanticQuery {
            model_key: "test-model",
            embedding: &query,
        }),
    )
    .await
    .unwrap();
    assert!(result.joined.contains(&"meaning".into()));
    let date = fixture
        .sessions
        .get(&fixture.vault_id, None)
        .unwrap()
        .projection
        .get("meaning")
        .unwrap()
        .aggregate
        .memory
        .date_at;
    assert!(!fixture
        .review_query(date_query(date))
        .await
        .mismatches
        .iter()
        .any(|row| row.memory_id == "meaning"));
    assert!(fixture
        .review_query(date_query(date + 1))
        .await
        .mismatches
        .iter()
        .any(|row| row.memory_id == "meaning"));
    fixture
        .edit("meaning", "something else without those words")
        .await;
    assert!(!fixture
        .open()
        .await
        .mismatches
        .iter()
        .any(|row| row.memory_id == "meaning"));
}

#[tokio::test]
async fn protected_query_and_private_state_stay_inside_ciphertext_in_database_and_backup() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let moved = move_out_to_library(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["old".into()],
    )
    .await
    .unwrap();
    let fresh = &moved.moved[0].1;
    let snapshot = fixture.root.path().join("backup");
    std::fs::create_dir_all(&snapshot).unwrap();
    crate::commands::backup::build_archive(
        &fixture.world.pool,
        &fixture.world.dirs.attachments,
        &snapshot,
        None,
    )
    .await
    .unwrap();
    for file in [
        fixture.world.root.join("config/memories.db"),
        snapshot.join("database.sqlite"),
    ] {
        let bytes = std::fs::read(file).unwrap();
        assert!(!bytes
            .windows(PRIVATE_QUERY.len())
            .any(|part| part == PRIVATE_QUERY.as_bytes()));
        assert!(!bytes
            .windows(b"\"private_membership\"".len())
            .any(|part| part == b"\"private_membership\""));
    }
    let mut conn = fixture.world.pool.acquire().await.unwrap();
    let key = fixture.sessions.get(&fixture.vault_id, None).unwrap().key();
    let profile = crate::vault_session::latest_profile(&mut conn, &key)
        .await
        .unwrap();
    assert!(profile.space.query_string.contains(PRIVATE_QUERY));
    assert!(profile.private_membership.unwrap().removed.contains(fresh));
}

#[tokio::test]
async fn private_removals_merge_across_profiles_and_survive_collection() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let key = session.key();
    let base = {
        let mut conn = fixture.world.pool.acquire().await.unwrap();
        crate::vault_session::latest_profile(&mut conn, &key)
            .await
            .unwrap()
    };
    for (time, id) in [
        (base.space.updated_at + 1, "a-removed"),
        (base.space.updated_at + 2, "b-removed"),
    ] {
        let mut profile = base.clone();
        profile.space.updated_at = time;
        profile
            .private_membership
            .as_mut()
            .unwrap()
            .removed
            .insert(id.into());
        profile
            .record_revision(
                &crate::sync::versions::DeviceId::parse(id).unwrap(),
                Some(&base),
            )
            .unwrap();
        let blob = crate::vault::seal_profile(&key, &profile).unwrap();
        let mut conn = fixture.world.pool.acquire().await.unwrap();
        crate::vault::put_blob(&mut conn, &blob.bytes)
            .await
            .unwrap();
    }
    crate::vault_write::collect_garbage(&fixture.ctx(), &fixture.sessions, &fixture.vault_id, None)
        .await
        .unwrap();
    let merged = {
        let mut conn = fixture.world.pool.acquire().await.unwrap();
        crate::vault_session::latest_profile(&mut conn, &key)
            .await
            .unwrap()
    };
    let state = merged.private_membership.unwrap();
    assert!(state.removed.contains("a-removed"));
    assert!(state.removed.contains("b-removed"));
    assert!(state.removed.contains("removed"));
}

#[tokio::test]
async fn an_explicit_move_to_another_vault_ends_the_first_vaults_claim() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    sqlx::query("INSERT INTO spaces (id, slug, query_string) VALUES ('other', 'other', '')")
        .execute(&fixture.world.pool)
        .await
        .unwrap();
    let other = protect_space(
        &fixture.world.pool,
        &fixture.world.dirs,
        fixture.world.protect_request("other"),
    )
    .await
    .unwrap()
    .vault_space_id;
    unlock_space(
        &fixture.sessions,
        &fixture.world.pool,
        &other,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    let moved = crate::vault_write::move_between_spaces(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &other,
        None,
        &["old".into()],
    )
    .await
    .unwrap();
    fixture.sessions.release_all();
    unlock_space(
        &fixture.sessions,
        &fixture.world.pool,
        &other,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    let returned = move_out_to_library(
        &fixture.ctx(),
        &fixture.sessions,
        &other,
        None,
        &[moved.moved[0].1.clone()],
    )
    .await
    .unwrap()
    .moved[0]
        .1
        .clone();
    fixture.unlock().await;
    assert_eq!(fixture.open().await.joined, vec![returned]);
}

#[tokio::test]
async fn exact_link_page_text_stays_matching_after_protection() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    aggregate.memory.kind = "link".into();
    aggregate.memory.title = Some("A page".into());
    aggregate.memory.body = None;
    aggregate.memory.payload_json =
        Some(serde_json::json!({"readableText": "coast page text"}).to_string());
    save_memory(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert!(fixture.open().await.mismatches.is_empty());
}

#[tokio::test]
async fn hand_added_nonmatches_are_kept_and_an_explicit_readd_restores_a_removed_member() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    crate::testing::insert_memory(
        &fixture.world.pool,
        "manual",
        Some("unrelated mountains"),
        None,
    )
    .await;
    crate::vault_write::move_in_with_session(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["manual".into()],
    )
    .await
    .unwrap();
    assert!(fixture.open().await.mismatches.is_empty());
    let fresh = move_out_to_library(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["old".into()],
    )
    .await
    .unwrap()
    .moved[0]
        .1
        .clone();
    assert!(fixture.open().await.joined.is_empty());
    crate::vault_write::move_in_with_session(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &[fresh.clone()],
    )
    .await
    .unwrap();
    fixture.edit(&fresh, "a hand-kept unrelated member").await;
    assert!(fixture.open().await.mismatches.is_empty());
    fixture.sessions.release_all();
    fixture.unlock().await;
    assert!(fixture.open().await.mismatches.is_empty());
    assert!(fixture
        .sessions
        .get(&fixture.vault_id, None)
        .unwrap()
        .projection
        .get(&fresh)
        .is_some());
}

#[tokio::test]
async fn creating_a_nonmatch_inside_the_vault_is_a_durable_hand_addition() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    aggregate.memory.title = Some("A new unrelated orchard note".into());
    aggregate.memory.body = None;
    let created = crate::vault_write::create_memory(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap()
    .memory_ids[0]
        .clone();
    assert!(fixture.open().await.mismatches.is_empty());
    fixture.sessions.release_all();
    fixture.unlock().await;
    assert!(fixture.open().await.mismatches.is_empty());
    assert!(fixture
        .sessions
        .get(&fixture.vault_id, None)
        .unwrap()
        .projection
        .get(&created)
        .is_some());
}

#[tokio::test]
async fn keep_survives_trash_restore_and_schedule_changes_but_expires_for_date_or_text_edits() {
    let fixture = Fixture::seeded(true).await;
    fixture.unlock().await;
    fixture.edit("old", "orchard chosen to keep").await;
    keep_automatic_member(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        "old",
    )
    .await
    .unwrap();
    crate::vault_write::trash_memories(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["old".into()],
    )
    .await
    .unwrap();
    crate::vault_write::restore_memories(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["old".into()],
    )
    .await
    .unwrap();
    assert!(fixture.open().await.mismatches.is_empty());
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    aggregate.schedules[0].custom_title = Some("Changed reminder label".into());
    aggregate.schedules[0].custom_body = Some("Changed reminder body".into());
    aggregate.schedules[0].once_at = Some(2_100_000_000_000);
    save_memory(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert!(fixture.open().await.mismatches.is_empty());
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    aggregate.memory.date_at += 86_400_000;
    save_memory(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(fixture.open().await.mismatches.len(), 1);
    keep_automatic_member(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        "old",
    )
    .await
    .unwrap();
    fixture.edit("old", "orchard changed again").await;
    assert_eq!(fixture.open().await.mismatches.len(), 1);
}

#[tokio::test]
async fn an_unreadable_query_does_not_drop_the_private_removal_or_hand_addition_flag() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    {
        let mut conn = fixture.world.pool.acquire().await.unwrap();
        let mut profile = crate::vault_session::latest_profile(&mut conn, &session.key())
            .await
            .unwrap();
        let previous = profile.clone();
        let mut query: serde_json::Value =
            serde_json::from_str(&profile.space.query_string).unwrap();
        query["query"]["color"] = serde_json::json!("an unsupported future colour");
        profile.space.query_string = query.to_string();
        profile.space.updated_at += 1000;
        profile
            .record_revision(
                &crate::sync::versions::DeviceId::parse("remote-query").unwrap(),
                Some(&previous),
            )
            .unwrap();
        crate::vault::put_blob(
            &mut conn,
            &crate::vault::seal_profile(&session.key(), &profile)
                .unwrap()
                .bytes,
        )
        .await
        .unwrap();
    }
    let fresh = move_out_to_library(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["old".into()],
    )
    .await
    .unwrap()
    .moved[0]
        .1
        .clone();
    let mut conn = fixture.world.pool.acquire().await.unwrap();
    let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
        .await
        .unwrap();
    assert!(profile.private_membership.unwrap().blocks(&fresh));
    drop(conn);
    crate::vault_write::move_in_with_session(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &[fresh.clone()],
    )
    .await
    .unwrap();
    let mut conn = fixture.world.pool.acquire().await.unwrap();
    let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
        .await
        .unwrap();
    assert!(profile.private_membership.unwrap().manual.contains(&fresh));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_continually_enriched_candidate_does_not_block_other_open_time_matches() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    for id in ["unstable", "healthy"] {
        crate::testing::insert_memory(&fixture.world.pool, id, Some("coast fresh"), None).await;
    }
    let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
    let (ack, wait) = std::sync::mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    let pool = fixture.world.pool.clone();
    let changes = tokio::spawn(async move {
        while receive.recv().await.is_some() {
            sqlx::query("UPDATE memories SET updated_at = updated_at + 1 WHERE id = 'unstable'")
                .execute(&pool)
                .await
                .unwrap();
            ack.send(()).unwrap();
        }
    });
    let fault = |stage| {
        if matches!(
            stage,
            crate::commands::spaces::protect::Stage::ObjectsStaged
        ) {
            send.send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
        }
    };
    let result = crate::vault_write::move_in_automatic_observed(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["unstable".into(), "healthy".into()],
        &Default::default(),
        &fault,
    )
    .await
    .unwrap();
    drop(send);
    changes.await.unwrap();
    assert_eq!(result.memory_ids, vec!["healthy"]);
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'unstable'")
            .await,
        1
    );
    assert!(fixture
        .sessions
        .get(&fixture.vault_id, None)
        .unwrap()
        .projection
        .get("healthy")
        .is_some());
}

#[tokio::test]
async fn a_checked_unlock_session_skips_collection_until_another_library_change() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    crate::testing::insert_memory(&fixture.world.pool, "exact", Some("coast fresh"), None).await;
    crate::testing::insert_memory(&fixture.world.pool, "meaning", Some("distant shore"), None)
        .await;
    crate::testing::insert_embedding(&fixture.world.pool, "meaning", "test-model", &[1.0, 0.0])
        .await;
    assert_eq!(fixture.open().await.joined, vec!["exact"]);
    let embedding = [1.0, 0.0];
    let semantic = || {
        Some(crate::search::memory_search::SemanticQuery {
            model_key: "test-model",
            embedding: &embedding,
        })
    };
    let again = protected::open_space(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        semantic(),
    )
    .await
    .unwrap();
    assert!(again.joined.is_empty());
    sqlx::query("UPDATE memories SET title = 'coast still removed' WHERE id = 'removed'")
        .execute(&fixture.world.pool)
        .await
        .unwrap();
    let changed = protected::open_space(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        semantic(),
    )
    .await
    .unwrap();
    assert_eq!(changed.joined, vec!["meaning"]);
}

#[tokio::test]
async fn relocking_resets_the_open_time_check_even_when_the_library_is_unchanged() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    crate::testing::insert_memory(&fixture.world.pool, "meaning", Some("distant shore"), None)
        .await;
    crate::testing::insert_embedding(&fixture.world.pool, "meaning", "test-model", &[1.0, 0.0])
        .await;
    fixture.open().await;
    fixture.sessions.release_all();
    fixture.unlock().await;
    let embedding = [1.0, 0.0];
    let result = protected::open_space(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        Some(crate::search::memory_search::SemanticQuery {
            model_key: "test-model",
            embedding: &embedding,
        }),
    )
    .await
    .unwrap();
    assert_eq!(result.joined, vec!["meaning"]);
}

fn date_query(date: i64) -> SpaceQuery {
    SpaceQuery {
        blocks: vec![Block::word("coast"), Block::date("today")],
        pinned_dates: vec![crate::search::memory_search::PinnedDate {
            block_index: 1,
            from_ms: date,
            to_ms: date + 1,
        }],
        ..Default::default()
    }
}

#[tokio::test]
async fn a_pinned_date_filter_flags_an_exact_member_after_its_date_changes() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    let query = date_query(aggregate.memory.date_at);
    assert!(fixture
        .review_query(query.clone())
        .await
        .mismatches
        .is_empty());
    aggregate.memory.date_at += 1;
    fixture.save_aggregate(aggregate).await;
    assert_eq!(
        fixture.review_query(query).await.mismatches[0].memory_id,
        "old"
    );
}

#[tokio::test]
async fn colour_filters_recheck_sealed_palette_bins_and_expire_keep_when_the_palette_changes() {
    use crate::aggregate::{ColorRecord, SignalRecord};
    use crate::media::color::{quantize_lab, rgb_to_lab};
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    let (l, a, b) = quantize_lab(&rgb_to_lab([255, 0, 0]));
    aggregate.signals.push(SignalRecord {
        id: "palette".into(),
        signal_type: "color_palette".into(),
        producer: "local".into(),
        confidence: None,
        data_json: "{}".into(),
        version: None,
        created_at: 1,
        colors: vec![ColorRecord {
            lab_l: l.into(),
            lab_a: a.into(),
            lab_b: b.into(),
            weight: 1.0,
            hex_color: None,
        }],
    });
    fixture.save_aggregate(aggregate.clone()).await;
    let query = SpaceQuery {
        color: Some("red".into()),
        ..Default::default()
    };
    assert!(fixture
        .review_query(query.clone())
        .await
        .mismatches
        .is_empty());
    aggregate.signals.last_mut().unwrap().colors[0].lab_l += 3;
    fixture.save_aggregate(aggregate.clone()).await;
    assert_eq!(
        fixture.review_query(query.clone()).await.mismatches.len(),
        1
    );
    keep_automatic_member(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        "old",
    )
    .await
    .unwrap();
    assert!(fixture
        .review_query(query.clone())
        .await
        .mismatches
        .is_empty());
    aggregate.signals.last_mut().unwrap().colors[0].lab_a += 1;
    fixture.save_aggregate(aggregate).await;
    assert_eq!(fixture.review_query(query).await.mismatches.len(), 1);
}

#[tokio::test]
async fn protected_structured_tags_use_the_same_accent_and_negation_rules_as_library_search() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut aggregate = session.projection.get("old").unwrap().aggregate.clone();
    aggregate
        .tags
        .push(crate::aggregate::TagRecord::user("café"));
    fixture.save_aggregate(aggregate).await;
    let query = |block| SpaceQuery {
        blocks: vec![block],
        ..Default::default()
    };
    assert!(fixture
        .review_query(query(Block::tag("Café")))
        .await
        .mismatches
        .is_empty());
    assert_eq!(
        fixture
            .review_query(query(Block::tag("Cafe")))
            .await
            .mismatches
            .len(),
        1
    );
    assert_eq!(
        fixture
            .review_query(query(Block::tag("Café").negate()))
            .await
            .mismatches
            .len(),
        1
    );
    assert!(fixture
        .review_query(query(Block::tag("Cafe").negate()))
        .await
        .mismatches
        .is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_received_removal_after_staging_blocks_collection_inside_the_commit_transaction() {
    membership_change_after_staging(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_receive_hold_after_staging_blocks_collection_inside_the_commit_transaction() {
    membership_change_after_staging(false).await;
}

async fn membership_change_after_staging(sealed_phase_completed: bool) {
    use crate::commands::spaces::protect::Stage;
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    for id in ["racing", "healthy"] {
        crate::testing::insert_memory(&fixture.world.pool, id, Some("coast fresh"), None).await;
    }
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let pool = fixture.world.pool.clone();
    let key = session.key();
    let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
    let (ack, wait) = std::sync::mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    let changed = std::sync::atomic::AtomicBool::new(false);
    let remote = tokio::spawn(async move {
        receive.recv().await.unwrap();
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
        if sealed_phase_completed {
            let mut profile = crate::vault_session::latest_profile(&mut tx, &key)
                .await
                .unwrap();
            let previous = profile.clone();
            profile.space.updated_at += 1000;
            profile
                .private_membership
                .get_or_insert_default()
                .removed
                .insert("racing".into());
            profile
                .record_revision(
                    &crate::sync::versions::DeviceId::parse("remote").unwrap(),
                    Some(&previous),
                )
                .unwrap();
            crate::vault::put_blob(
                &mut tx,
                &crate::vault::seal_profile(&key, &profile).unwrap().bytes,
            )
            .await
            .unwrap();
        }
        sqlx::query("INSERT INTO automatic_space_pending_receives VALUES ('racing', 'remote')")
            .execute(&mut *tx)
            .await
            .unwrap();
        if sealed_phase_completed {
            sqlx::query("DELETE FROM automatic_space_pending_receives WHERE peer_id = 'remote'")
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("UPDATE automatic_space_library_clock SET revision = revision + 1")
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        tx.commit().await.unwrap();
        ack.send(()).unwrap();
    });
    let fault = |stage| {
        if matches!(stage, Stage::ObjectsStaged)
            && !changed.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            send.send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
        }
    };
    let result = crate::vault_write::move_in_automatic_observed(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["racing".into(), "healthy".into()],
        &Default::default(),
        &fault,
    )
    .await
    .unwrap();
    remote.await.unwrap();
    assert_eq!(result.memory_ids, vec!["healthy"]);
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'racing'")
            .await,
        1
    );
    assert!(fixture
        .sessions
        .get(&fixture.vault_id, None)
        .unwrap()
        .projection
        .get("racing")
        .is_none());
}

#[tokio::test]
async fn unpairing_releases_only_that_devices_holds_and_can_collect_without_its_unreceived_removal()
{
    let fixture = Fixture::new().await;
    crate::testing::insert_memory(&fixture.world.pool, "waiting", Some("coast waiting"), None)
        .await;
    crate::testing::insert_memory(&fixture.world.pool, "other", Some("coast other"), None).await;
    sqlx::query("INSERT INTO device_identity (id, device_index, device_name, device_platform, master_pub, device_pub, device_cert, x25519_pub) VALUES (1, 1, 'local', 'test', x'00', ?1, x'00', x'00')")
        .bind(&[1u8;32][..]).execute(&fixture.world.pool).await.unwrap();
    crate::sync::devices::note_authenticated_peer(&fixture.world.pool, 9, &[2; 32])
        .await
        .unwrap();
    for (id, peer) in [
        ("waiting", hex::encode([2u8; 32])),
        ("other", hex::encode([3u8; 32])),
    ] {
        sqlx::query("INSERT INTO automatic_space_pending_receives VALUES (?, ?)")
            .bind(id)
            .bind(peer)
            .execute(&fixture.world.pool)
            .await
            .unwrap();
    }
    fixture.unlock().await;
    assert!(fixture.open().await.joined.is_empty());
    crate::sync::devices::remove_remote_device(&fixture.world.pool, 9)
        .await
        .unwrap();
    assert_eq!(fixture.open().await.joined, vec!["waiting"]);
    assert_eq!(
        fixture
            .world
            .count(
                "SELECT COUNT(*) FROM automatic_space_pending_receives WHERE memory_id = 'other'"
            )
            .await,
        1
    );
    assert_eq!(
        fixture
            .world
            .count("SELECT COUNT(*) FROM memories WHERE id = 'other'")
            .await,
        1
    );
}

#[tokio::test]
async fn a_protected_query_edit_previews_only_sealed_members_and_saves_only_ciphertext() {
    use crate::vault_write::save_automatic_query;

    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let query = SpaceQuery {
        blocks: vec![Block::word("new-private-needle-d47e84")],
        ..Default::default()
    };
    crate::testing::insert_memory(
        &fixture.world.pool,
        "public-match",
        Some("new-private-needle-d47e84"),
        None,
    )
    .await;
    let preview = protected::preview_query(&fixture.world.pool, &session, query.clone())
        .await
        .unwrap();
    assert_eq!(preview.leaving, ["old"]);
    assert!(preview.memory_ids.is_empty());
    assert!(preview.joining.is_empty());
    assert_eq!(
        preview
            .memories
            .iter()
            .map(|card| card.id.as_str())
            .collect::<Vec<_>>(),
        ["old"]
    );

    sqlx::query("UPDATE memories SET title = 'different plain text' WHERE id = 'public-match'")
        .execute(&fixture.world.pool)
        .await
        .unwrap();
    let query = SpaceQuery {
        blocks: vec![Block::word("saved-vault-query-1fb39b")],
        ..Default::default()
    };
    save_automatic_query(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        session.epoch,
        query,
    )
    .await
    .unwrap();
    fixture.sessions.release_all();
    fixture.unlock().await;
    let reopened = fixture.sessions.get(&fixture.vault_id, None).unwrap();
    let mut conn = fixture.world.pool.acquire().await.unwrap();
    let profile = crate::vault_session::latest_profile(&mut conn, &reopened.key())
        .await
        .unwrap();
    assert!(profile
        .space
        .query_string
        .contains("saved-vault-query-1fb39b"));
    assert!(reopened.projection.get("old").is_some());
    let plain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM spaces WHERE query_string LIKE '%saved-vault-query-1fb39b%'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(plain, 0);
    for file in ["memories.db", "memories.db-wal"] {
        let path = fixture.root.path().join("config").join(file);
        if path.exists() {
            let bytes = std::fs::read(path).unwrap();
            let query = b"saved-vault-query-1fb39b";
            assert!(!bytes.windows(query.len()).any(|chunk| chunk == query));
        }
    }
}

#[tokio::test]
async fn removing_protection_keeps_the_saved_search_its_members_and_what_was_removed_by_hand() {
    let fixture = Fixture::new().await;
    fixture.unlock().await;
    let session = fixture.sessions.get(&fixture.vault_id, None).unwrap();

    let removed = crate::vault_write::remove_protection(
        &fixture.ctx(),
        &fixture.sessions,
        &fixture.vault_id,
        session.epoch,
    )
    .await
    .unwrap();

    let pool = &fixture.world.pool;
    let (automatic, query): (bool, String) =
        sqlx::query_as("SELECT is_automatic, query_string FROM spaces WHERE id = $1")
            .bind(&removed.space_id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(automatic);
    assert!(query.contains(PRIVATE_QUERY));
    let old = &removed.renamed["old"];
    let members: Vec<String> =
        sqlx::query_scalar("SELECT memory_id FROM effective_space_memories WHERE space_id = $1")
            .bind(&removed.space_id)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(members, vec![old.clone()]);
    let kept_out: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM space_memory_removals WHERE space_id = $1 AND memory_id = 'removed'",
    )
    .bind(&removed.space_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(kept_out, 1);
}
