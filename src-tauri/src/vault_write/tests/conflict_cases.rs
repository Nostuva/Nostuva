use super::trio::{Replica, Trio};
use crate::commands::spaces::protect::tests::fixture::s;
use crate::sync::resolution::{
    Choice, ConflictKind, Outcome, Resolution, ResolutionError, PROTECTED_LABEL,
};
use crate::vault_conflicts::{heads, load_versions, preview_protected, refresh_unlocked};
use crate::vault_session::{SessionError, SessionResult};
use crate::vault_write::{save_memory, MemoryDraft};
use super::lab::memory_in;

#[derive(Clone, Copy)]
enum Act {
    Edit(&'static str),
    Delete,
}

async fn apply(replica: &Replica, id: &str, act: Act) {
    match act {
        Act::Edit(label) => replica.edit(id, label).await,
        Act::Delete => replica.delete(id).await,
    }
}

async fn conflicted(kind: &str, on_a: Act, on_b: Act) -> (Trio, String) {
    let trio = Trio::new().await;
    let id = trio.memory_id(kind);
    trio.a.unlock().await;
    trio.b.unlock().await;
    apply(&trio.a, &id, on_a).await;
    apply(&trio.b, &id, on_b).await;
    trio.a.relock();
    trio.b.relock();
    trio.a.exchange_with(&trio.b).await;
    trio.b.unlock().await;
    (trio, id)
}

fn title(label: &str) -> String {
    s(&format!("{label}-title"))
}

async fn resolved(replica: &Replica, choice: Choice) -> Resolution {
    let entry = replica.only_entry().await;
    match replica.choose(&entry, choice).await {
        Outcome::Resolved { resolution } => resolution,
        Outcome::Stale { .. } => panic!("the choice was stale"),
    }
}

async fn settle_everywhere(trio: &Trio, memory_id: &str, shown: Option<&str>) {
    let all = [&trio.a, &trio.b, &trio.c];
    let mesh = || async {
        for puller in all {
            for provider in all {
                if !std::ptr::eq(puller, provider) {
                    puller.pull_from(provider).await;
                }
            }
        }
        for replica in all {
            replica.reunlock().await;
        }
    };
    mesh().await;
    let mut counts = Vec::new();
    for replica in all {
        assert_eq!(
            replica.conflict_rows().await,
            0,
            "{} sees a conflict",
            replica.device.as_str()
        );
        assert!(replica.entries().await.is_empty());
        match shown {
            Some(expected) => assert_eq!(
                replica.title_of(memory_id).as_deref(),
                Some(title(expected).as_str()),
                "{} shows the wrong text",
                replica.device.as_str()
            ),
            None => assert!(
                !replica.shows(memory_id),
                "{} still shows it",
                replica.device.as_str()
            ),
        }
        counts.push(replica.blob_count().await);
    }
    mesh().await;
    for (replica, before) in all.iter().zip(counts) {
        assert_eq!(replica.conflict_rows().await, 0);
        assert_eq!(
            replica.blob_count().await,
            before,
            "syncing again wrote more versions"
        );
    }
}

async fn head_parents(replica: &Replica, memory_id: &str) -> (String, Vec<String>) {
    let session = replica.session();
    let key = session.key();
    let mut conn = replica.world.pool.acquire().await.unwrap();
    let versions = load_versions(&mut conn, &key).await.unwrap();
    let group = versions.get(memory_id).unwrap();
    let current = heads(group);
    assert_eq!(current.len(), 1, "the resolution is the only head");
    (
        current[0].header.version_id.clone(),
        current[0].header.parents.clone(),
    )
}

#[tokio::test]
async fn a_protected_conflict_is_found_only_when_the_space_is_unlocked() {
    let trio = Trio::new().await;
    let id = trio.memory_id("note");
    trio.a.unlock().await;
    trio.b.unlock().await;
    trio.a.edit(&id, "a-edit").await;
    trio.b.edit(&id, "b-edit").await;
    trio.a.relock();
    trio.b.relock();

    trio.a.exchange_with(&trio.b).await;

    assert_eq!(
        trio.b.conflict_rows().await,
        0,
        "a locked device finds nothing"
    );
    assert!(trio.b.entries().await.is_empty());
    assert!(trio.b.leaks().is_empty());

    trio.b.unlock_without_detection().await;
    assert_eq!(trio.b.conflict_rows().await, 0);
    trio.b.relock();

    trio.b.unlock().await;
    assert_eq!(trio.b.conflict_rows().await, 1);
    let entry = trio.b.only_entry().await;
    assert!(entry.protected && !entry.locked);
    assert_eq!(entry.memory_id.as_deref(), Some(id.as_str()));
    assert_eq!(entry.kind, Some(ConflictKind::BothChanged));
    assert_eq!(entry.mine.as_ref().unwrap().device, "This device");
    assert_eq!(entry.theirs.as_ref().unwrap().device, "Another device");
    assert!(trio.b.session().projection.get(&id).unwrap().conflicted);
    let sealed_rows: Vec<Vec<u8>> = sqlx::query_scalar("SELECT bytes FROM vault_conflicts")
        .fetch_all(&trio.b.world.pool)
        .await
        .unwrap();
    for needle in [
        id.as_bytes(),
        entry.mine.as_ref().unwrap().version_id.as_bytes(),
        entry.theirs.as_ref().unwrap().version_id.as_bytes(),
        b"test-device-a".as_slice(),
    ] {
        assert!(sealed_rows
            .iter()
            .all(|row| !row.windows(needle.len()).any(|window| window == needle)));
    }

    trio.b.relock();
    let generic = trio.b.only_entry().await;
    assert!(generic.protected && generic.locked);
    assert_eq!(generic.label, PROTECTED_LABEL);
    assert_eq!(generic.conflict_id, entry.conflict_id);
    assert!(generic.memory_id.is_none() && generic.mine.is_none() && generic.theirs.is_none());
    assert!(generic.kind.is_none() && generic.detected_at.is_none());
    assert!(trio.b.leaks().is_empty());
}

#[tokio::test]
async fn the_preview_is_ephemeral_and_needs_the_password() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let entry = trio.b.only_entry().await;
    let attachments = &trio.b.world.dirs.attachments;

    let preview = preview_protected(
        &trio.b.world.pool,
        attachments,
        &trio.b.sessions,
        &trio.b.device,
        &trio.b.vault_id,
        None,
        &entry.conflict_id,
    )
    .await
    .unwrap();

    assert_eq!(preview.entry.memory_id.as_deref(), Some(id.as_str()));
    assert_eq!(
        preview.mine.summary.as_ref().unwrap().title,
        Some(title("b-edit"))
    );
    assert_eq!(
        preview.theirs.summary.as_ref().unwrap().title,
        Some(title("a-edit"))
    );
    assert_eq!(preview.mine.missing_files, 0);
    assert!(
        trio.b.leaks().is_empty(),
        "the preview wrote plaintext somewhere"
    );

    trio.b.relock();
    let locked = preview_protected(
        &trio.b.world.pool,
        attachments,
        &trio.b.sessions,
        &trio.b.device,
        &trio.b.vault_id,
        None,
        &entry.conflict_id,
    )
    .await;
    assert!(matches!(locked, Err(ResolutionError::Session(_))));
    assert!(trio.b.leaks().is_empty());
}

#[tokio::test]
async fn keep_mine_keeps_the_local_text_and_the_resolution_descends_from_both_heads() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let entry = trio.b.only_entry().await;

    let resolution = resolved(&trio.b, Choice::Mine).await;

    assert_eq!(trio.b.title_of(&id), Some(title("b-edit")));
    assert_eq!(resolution.copy_memory_id, None);
    let (head, parents) = head_parents(&trio.b, &id).await;
    assert_eq!(head, resolution.resolution_version_id);
    let mut expected = vec![
        entry.mine.unwrap().version_id,
        entry.theirs.unwrap().version_id,
    ];
    expected.sort();
    assert_eq!(parents, expected);
    assert_eq!(trio.b.conflict_rows().await, 0);
    settle_everywhere(&trio, &id, Some("b-edit")).await;
    assert!(trio.b.leaks().is_empty());
}

#[tokio::test]
async fn keep_theirs_shows_the_other_branch_everywhere() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;

    resolved(&trio.b, Choice::Theirs).await;

    assert_eq!(trio.b.title_of(&id), Some(title("a-edit")));
    settle_everywhere(&trio, &id, Some("a-edit")).await;
}

#[tokio::test]
async fn keep_both_keeps_the_local_memory_and_copies_the_other_branch_to_a_new_one() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;

    let resolution = resolved(&trio.b, Choice::Both).await;

    let copy = resolution.copy_memory_id.clone().expect("a copy");
    assert_ne!(copy, id);
    assert_eq!(trio.b.title_of(&id), Some(title("b-edit")));
    assert_eq!(trio.b.title_of(&copy), Some(title("a-edit")));
    settle_everywhere(&trio, &id, Some("b-edit")).await;
    for replica in [&trio.a, &trio.b, &trio.c] {
        assert_eq!(replica.title_of(&copy), Some(title("a-edit")));
    }
    assert!(trio.b.leaks().is_empty());
}

#[tokio::test]
async fn keep_both_reseals_the_files_of_the_copy_with_new_object_ids() {
    let (trio, id) = conflicted("image", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let before = trio
        .b
        .session()
        .projection
        .get(&id)
        .unwrap()
        .lineage
        .clone();
    assert!(!before.object_refs.is_empty());

    let resolution = resolved(&trio.b, Choice::Both).await;
    let copy = resolution.copy_memory_id.unwrap();

    let session = trio.b.session();
    let original_refs = session
        .projection
        .get(&id)
        .unwrap()
        .lineage
        .clone()
        .object_refs;
    let copy_refs = session
        .projection
        .get(&copy)
        .unwrap()
        .lineage
        .clone()
        .object_refs;
    assert!(!copy_refs.is_empty());
    for reference in &copy_refs {
        assert!(original_refs
            .iter()
            .all(|r| r.object_id != reference.object_id));
        assert!(before
            .object_refs
            .iter()
            .all(|r| r.object_id != reference.object_id));
        assert!(original_refs
            .iter()
            .all(|r| r.ciphertext_sha256 != reference.ciphertext_sha256));
    }
    let key = session.key();
    let attachments = &trio.b.world.dirs.attachments;
    let first_original = original_refs
        .iter()
        .find(|r| r.role == crate::vault::ObjectRole::Original)
        .unwrap();
    let first_copy = copy_refs
        .iter()
        .find(|r| r.role == crate::vault::ObjectRole::Original)
        .unwrap();
    let read = |reference| {
        crate::vault_write::sealed_source(attachments, &key, reference)
            .unwrap()
            .read_all(u64::MAX)
            .unwrap()
    };
    let a_bytes = read(first_original);
    let b_bytes = read(first_copy);
    assert_eq!(a_bytes[..], b_bytes[..]);
    assert!(trio.b.leaks().is_empty());
    settle_everywhere(&trio, &id, Some("b-edit")).await;
}

#[tokio::test]
async fn a_local_delete_against_a_remote_edit_resolves_under_every_choice() {
    for (choice, expect_original, expect_copy) in [
        (Choice::Mine, None, false),
        (Choice::Theirs, Some("a-edit"), false),
        (Choice::Both, None, true),
    ] {
        let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Delete).await;
        let entry = trio.b.only_entry().await;
        assert_eq!(entry.kind, Some(ConflictKind::LocalDeleted));
        assert!(entry.mine.as_ref().unwrap().deleted);
        assert!(!entry.theirs.as_ref().unwrap().deleted);

        let resolution = resolved(&trio.b, choice).await;

        assert_eq!(
            resolution.copy_memory_id.is_some(),
            expect_copy,
            "{choice:?}"
        );
        settle_everywhere(&trio, &id, expect_original).await;
        if let Some(copy) = &resolution.copy_memory_id {
            for replica in [&trio.a, &trio.b, &trio.c] {
                assert_eq!(replica.title_of(copy), Some(title("a-edit")));
            }
        }
    }
}

#[tokio::test]
async fn a_remote_delete_against_a_local_edit_resolves_under_every_choice() {
    for (choice, expect_original) in [
        (Choice::Mine, Some("b-edit")),
        (Choice::Theirs, None),
        (Choice::Both, Some("b-edit")),
    ] {
        let (trio, id) = conflicted("note", Act::Delete, Act::Edit("b-edit")).await;
        let entry = trio.b.only_entry().await;
        assert_eq!(entry.kind, Some(ConflictKind::RemoteDeleted));
        assert!(!entry.mine.as_ref().unwrap().deleted);
        assert!(entry.theirs.as_ref().unwrap().deleted);

        let resolution = resolved(&trio.b, choice).await;

        assert_eq!(
            resolution.copy_memory_id, None,
            "{choice:?}: a deletion has nothing to copy"
        );
        settle_everywhere(&trio, &id, expect_original).await;
    }
}

#[tokio::test]
async fn two_deletions_are_not_a_conflict_and_stay_stable() {
    let (trio, id) = conflicted("note", Act::Delete, Act::Delete).await;

    assert_eq!(trio.b.conflict_rows().await, 0);
    assert!(trio.b.entries().await.is_empty());
    assert!(!trio.b.shows(&id));
    settle_everywhere(&trio, &id, None).await;
}

#[tokio::test]
async fn a_choice_made_on_an_old_screen_is_refreshed_and_loses_no_branch() {
    let trio = Trio::new().await;
    let id = trio.memory_id("note");
    trio.a.unlock().await;
    trio.b.unlock().await;
    trio.a.edit(&id, "a-edit").await;
    trio.b.edit(&id, "b-edit").await;
    trio.b.relock();
    trio.b.pull_from(&trio.a).await;
    trio.b.unlock().await;
    let shown = trio.b.only_entry().await;
    trio.a.edit(&id, "a-second").await;
    trio.b.pull_from(&trio.a).await;
    let blobs_before = trio.b.blob_count().await;

    let outcome = trio.b.choose(&shown, Choice::Mine).await;

    let refresh = outcome.refresh().expect("stale").clone();
    assert_eq!(refresh.current.len(), 1);
    let refreshed = &refresh.current[0];
    assert_eq!(refreshed.conflict_id, shown.conflict_id);
    assert_eq!(
        refreshed.mine.as_ref().unwrap().version_id,
        shown.mine.as_ref().unwrap().version_id
    );
    assert_ne!(
        refreshed.theirs.as_ref().unwrap().version_id,
        shown.theirs.as_ref().unwrap().version_id
    );
    assert_eq!(
        trio.b.blob_count().await,
        blobs_before,
        "nothing was written"
    );
    assert_eq!(trio.b.conflict_rows().await, 1);
    let session = trio.b.session();
    let key = session.key();
    let mut conn = trio.b.world.pool.acquire().await.unwrap();
    let versions = load_versions(&mut conn, &key).await.unwrap();
    drop(conn);
    let known: Vec<&str> = versions[&id]
        .iter()
        .map(|v| v.header.version_id.as_str())
        .collect();
    assert!(known.contains(&shown.theirs.as_ref().unwrap().version_id.as_str()));
    assert!(known.contains(&shown.mine.as_ref().unwrap().version_id.as_str()));
    drop(session);

    let outcome = trio.b.choose(refreshed, Choice::Theirs).await;
    assert!(outcome.resolution().is_some());
    assert_eq!(trio.b.title_of(&id), Some(title("a-second")));
    settle_everywhere(&trio, &id, Some("a-second")).await;
}

#[tokio::test]
async fn a_choice_for_a_conflict_that_was_resolved_in_the_meantime_is_stale_and_empty() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let shown = trio.b.only_entry().await;
    trio.b.choose(&shown, Choice::Mine).await;

    let outcome = trio.b.choose(&shown, Choice::Theirs).await;

    assert!(outcome.refresh().unwrap().current.is_empty());
    assert_eq!(trio.b.title_of(&id), Some(title("b-edit")));
}

#[tokio::test]
async fn a_choice_after_relock_is_refused_and_writes_nothing() {
    let (trio, _id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let shown = trio.b.only_entry().await;
    let blobs = trio.b.blob_count().await;
    trio.b.relock();

    let refused = trio.b.try_choose(&shown, Choice::Mine).await;

    assert!(matches!(refused, Err(ResolutionError::Session(_))));
    assert_eq!(trio.b.blob_count().await, blobs);
    assert_eq!(trio.b.conflict_rows().await, 1);
}

#[tokio::test]
async fn a_branch_whose_files_have_not_arrived_cannot_be_chosen() {
    let (trio, id) = conflicted("image", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let shown = trio.b.only_entry().await;
    let refs = trio
        .b
        .session()
        .projection
        .get(&id)
        .unwrap()
        .lineage
        .clone()
        .object_refs;
    for reference in &refs {
        let path = crate::vault_files::object_path(
            &trio.b.world.dirs.attachments,
            &reference.object_id.to_hex(),
        )
        .unwrap();
        std::fs::remove_file(path).unwrap();
    }
    let blobs = trio.b.blob_count().await;

    let refused = trio.b.try_choose(&shown, Choice::Theirs).await;

    assert!(matches!(
        refused,
        Err(ResolutionError::FilesUnavailable { .. })
    ));
    assert_eq!(trio.b.blob_count().await, blobs);
    assert_eq!(trio.b.conflict_rows().await, 1);
    let preview = preview_protected(
        &trio.b.world.pool,
        &trio.b.world.dirs.attachments,
        &trio.b.sessions,
        &trio.b.device,
        &trio.b.vault_id,
        None,
        &shown.conflict_id,
    )
    .await
    .unwrap();
    assert!(preview.theirs.missing_files > 0);
}

#[tokio::test]
async fn a_third_device_that_holds_both_branches_resolves_its_conflict_from_the_resolution() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    trio.c.pull_from(&trio.a).await;
    trio.c.pull_from(&trio.b).await;
    trio.c.unlock().await;
    assert_eq!(trio.c.conflict_rows().await, 1);
    resolved(&trio.b, Choice::Theirs).await;

    trio.c.pull_from(&trio.b).await;
    trio.c.reunlock().await;

    assert_eq!(trio.c.conflict_rows().await, 0);
    assert_eq!(trio.c.title_of(&id), Some(title("a-edit")));
}

#[tokio::test]
async fn a_third_device_that_only_syncs_after_the_resolution_never_sees_a_conflict() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    resolved(&trio.b, Choice::Mine).await;

    trio.c.pull_from(&trio.b).await;
    trio.c.pull_from(&trio.a).await;
    trio.c.unlock().await;

    assert_eq!(trio.c.conflict_rows().await, 0);
    assert!(trio.c.entries().await.is_empty());
    assert_eq!(trio.c.title_of(&id), Some(title("b-edit")));
    assert!(!trio.c.session().projection.get(&id).unwrap().conflicted);
}

#[tokio::test]
async fn a_whole_memory_save_of_a_conflicted_memory_is_refused_and_both_branches_stay() {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    assert_eq!(trio.b.conflict_rows().await, 1);
    let mut aggregate = memory_in(&trio.b.session(), &id);
    aggregate.memory.title = Some(title("b-again"));

    let refused = save_memory(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await;

    assert!(matches!(refused, Err(SessionError::Invalid(_))));
    trio.b.reunlock().await;
    assert_eq!(trio.b.conflict_rows().await, 1);
    assert_ne!(trio.b.title_of(&id), Some(title("b-again")));
}

#[tokio::test]
async fn three_branches_are_resolved_one_pair_at_a_time() {
    let trio = Trio::new().await;
    let id = trio.memory_id("note");
    for replica in [&trio.a, &trio.b, &trio.c] {
        replica.unlock().await;
    }
    trio.a.edit(&id, "a-edit").await;
    trio.b.edit(&id, "b-edit").await;
    trio.c.edit(&id, "c-edit").await;
    for replica in [&trio.a, &trio.b, &trio.c] {
        replica.relock();
    }
    trio.b.pull_from(&trio.a).await;
    trio.b.pull_from(&trio.c).await;
    trio.b.unlock().await;
    let entries = trio.b.entries().await;
    assert_eq!(entries.len(), 2);
    let first = entries[0].clone();
    let second = entries[1].clone();

    trio.b.choose(&first, Choice::Theirs).await;

    let remaining = trio.b.only_entry().await;
    assert_eq!(remaining.conflict_id, second.conflict_id);
    assert_ne!(
        remaining.mine.as_ref().unwrap().version_id,
        second.mine.as_ref().unwrap().version_id
    );
    assert_eq!(
        remaining.theirs.as_ref().unwrap().version_id,
        second.theirs.as_ref().unwrap().version_id
    );

    trio.b.choose(&remaining, Choice::Mine).await;

    assert_eq!(trio.b.conflict_rows().await, 0);
    let (_, parents) = head_parents(&trio.b, &id).await;
    assert_eq!(parents.len(), 2);
}

#[tokio::test]
async fn a_device_that_stays_unlocked_finds_the_conflict_when_the_refresh_runs_after_a_sync() {
    let trio = Trio::new().await;
    let id = trio.memory_id("note");
    trio.a.unlock().await;
    trio.b.unlock().await;
    trio.a.edit(&id, "a-edit").await;
    trio.b.edit(&id, "b-edit").await;
    assert_eq!(trio.b.conflict_rows().await, 0);

    trio.b.pull_from(&trio.a).await;
    assert_eq!(
        trio.b.conflict_rows().await,
        0,
        "the sync itself decrypts nothing"
    );
    assert!(!trio.b.session().projection.get(&id).unwrap().conflicted);
    let refreshed = refresh_unlocked(&trio.b.world.pool, &trio.b.device, &trio.b.sessions)
        .await
        .unwrap();

    assert_eq!(refreshed, 1);
    assert_eq!(trio.b.conflict_rows().await, 1);
    assert!(trio.b.session().projection.get(&id).unwrap().conflicted);
    assert!(trio.b.leaks().is_empty());
}

#[tokio::test]
async fn a_field_patch_on_a_conflicted_memory_is_refused_until_it_is_resolved() {
    let (trio, id) = conflicted("note", Act::Edit("on-a"), Act::Edit("on-b")).await;
    assert!(trio.b.session().projection.get(&id).unwrap().conflicted);
    let blobs = trio.b.blob_count().await;

    let refused = crate::vault_write::patch_memory(
        &trio.b.ctx(),
        &trio.b.sessions,
        &trio.b.vault_id,
        None,
        &id,
        crate::vault_write::MemoryPatch {
            is_pinned: Some(true),
            ..crate::vault_write::MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await;

    assert!(refused.is_err());
    assert_eq!(trio.b.blob_count().await, blobs);
}

#[tokio::test]
async fn trash_restore_delete_and_move_out_of_a_conflicted_memory_are_refused_and_a_mixed_batch_changes_nothing(
) {
    let (trio, id) = conflicted("note", Act::Edit("a-edit"), Act::Edit("b-edit")).await;
    let clean = trio.memory_id("todo");
    let both = [id.clone(), clean.clone()];
    let b = &trio.b;
    let blobs_before = b.blob_count().await;

    let refused = |result: SessionResult<()>| matches!(result, Err(SessionError::Invalid(_)));
    assert!(refused(
        crate::vault_write::trash_memories(&b.ctx(), &b.sessions, &b.vault_id, None, &both)
            .await
            .map(|_| ())
    ));
    assert!(refused(
        crate::vault_write::restore_memories(&b.ctx(), &b.sessions, &b.vault_id, None, &[id.clone()])
            .await
            .map(|_| ())
    ));
    assert!(refused(
        crate::vault_write::delete_trashed(&b.ctx(), &b.sessions, &b.vault_id, None, &[id.clone()])
            .await
            .map(|_| ())
    ));
    assert!(refused(
        crate::vault_write::move_out_to_library(&b.ctx(), &b.sessions, &b.vault_id, None, &both)
            .await
            .map(|_| ())
    ));

    assert_eq!(b.blob_count().await, blobs_before);
    assert!(b.session().projection.get(&clean).is_some());
    assert!(b.session().projection.get(&id).unwrap().conflicted);
    assert_eq!(b.conflict_rows().await, 1);

    resolved(b, Choice::Both).await;
    assert_eq!(b.conflict_rows().await, 0);
}
