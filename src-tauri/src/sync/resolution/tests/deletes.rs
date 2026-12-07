use super::fixture::*;
use crate::sync::exchange::tests::fixture::{pull_between, Peer};
use crate::sync::resolution::{Choice, ConflictKind};
use crate::sync::versions::open_conflicts;

async fn edit_against_local_delete() -> (Peer, Peer) {
    let (a, b) = shared_pair().await;
    b.exec("DELETE FROM memories WHERE id = 'shared'").await;
    a.set_body("shared", "edited while b deleted").await;
    exchange_both_ways(&a, &b).await;
    assert_eq!(b.open_conflicts().await, 1);
    assert_eq!(a.open_conflicts().await, 1);
    (a, b)
}

async fn edit_against_remote_delete() -> (Peer, Peer) {
    let (a, b) = shared_pair().await;
    a.exec("DELETE FROM memories WHERE id = 'shared'").await;
    b.set_body("shared", "edited while a deleted").await;
    exchange_both_ways(&a, &b).await;
    assert_eq!(b.open_conflicts().await, 1);
    assert_eq!(a.open_conflicts().await, 1);
    (a, b)
}

#[tokio::test]
async fn local_delete_against_remote_edit_keep_mine_stays_deleted_everywhere() {
    let (a, b) = edit_against_local_delete().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Mine).await;

    assert!(!exists(&b, "shared").await);
    assert!(
        header(&b, &resolution.resolution_version_id)
            .await
            .tombstone
    );
    assert_eq!(b.open_conflicts().await, 0);
    pull_between(&a, &b).await.unwrap();
    assert!(!exists(&a, "shared").await);
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn local_delete_against_remote_edit_keep_theirs_restores_the_edit() {
    let (a, b) = edit_against_local_delete().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Theirs).await;

    assert_eq!(
        b.body("shared").await.as_deref(),
        Some("edited while b deleted")
    );
    assert!(
        !header(&b, &resolution.resolution_version_id)
            .await
            .tombstone
    );
    assert_eq!(b.open_conflicts().await, 0);
    assert_eq!(b.dirty_count().await, 0);
    pull_between(&a, &b).await.unwrap();
    assert_eq!(
        a.body("shared").await.as_deref(),
        Some("edited while b deleted")
    );
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn local_delete_against_remote_edit_keep_both_keeps_the_deletion_and_copies_the_edit() {
    let (a, b) = edit_against_local_delete().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Both).await;

    let copy_id = resolution.copy_memory_id.expect("the edit is copied");
    assert!(!exists(&b, "shared").await);
    assert_eq!(
        b.body(&copy_id).await.as_deref(),
        Some("edited while b deleted")
    );
    assert!(
        header(&b, &resolution.resolution_version_id)
            .await
            .tombstone
    );
    pull_between(&a, &b).await.unwrap();
    assert!(!exists(&a, "shared").await);
    assert_eq!(
        a.body(&copy_id).await.as_deref(),
        Some("edited while b deleted")
    );
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn local_edit_against_remote_delete_keep_mine_brings_the_memory_back_on_the_other_device() {
    let (a, b) = edit_against_remote_delete().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Mine).await;

    assert_eq!(
        b.body("shared").await.as_deref(),
        Some("edited while a deleted")
    );
    assert!(
        !header(&b, &resolution.resolution_version_id)
            .await
            .tombstone
    );
    assert!(!resolution.deleted_memory);
    pull_between(&a, &b).await.unwrap();
    assert_eq!(
        a.body("shared").await.as_deref(),
        Some("edited while a deleted")
    );
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn local_edit_against_remote_delete_keep_theirs_deletes_the_memory() {
    let (a, b) = edit_against_remote_delete().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Theirs).await;

    assert!(!exists(&b, "shared").await);
    assert!(resolution.deleted_memory);
    assert!(
        header(&b, &resolution.resolution_version_id)
            .await
            .tombstone
    );
    assert_eq!(b.open_conflicts().await, 0);
    assert_eq!(b.dirty_count().await, 0);
    pull_between(&a, &b).await.unwrap();
    assert!(!exists(&a, "shared").await);
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn local_edit_against_remote_delete_keep_both_has_nothing_to_copy_and_keeps_the_edit() {
    let (a, b) = edit_against_remote_delete().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Both).await;

    assert_eq!(resolution.copy_memory_id, None);
    assert_eq!(
        b.body("shared").await.as_deref(),
        Some("edited while a deleted")
    );
    assert_eq!(b.count("SELECT COUNT(*) FROM memories").await, 1);
    pull_between(&a, &b).await.unwrap();
    assert_eq!(
        a.body("shared").await.as_deref(),
        Some("edited while a deleted")
    );
}

async fn two_deletions_written_by_hand() -> (Peer, String) {
    let (a, b) = shared_pair().await;
    a.exec("DELETE FROM memories WHERE id = 'shared'").await;
    b.exec("DELETE FROM memories WHERE id = 'shared'").await;
    exchange_both_ways(&a, &b).await;
    assert_eq!(
        b.open_conflicts().await,
        0,
        "equal deletions converge by themselves"
    );
    let head = head_of(&b, "shared").await;
    let remote = {
        let mut conn = b.pool().acquire().await.unwrap();
        let own_tombstone: String = sqlx::query_scalar(
            "SELECT version_id FROM sync_versions
             WHERE resource_id = 'shared' AND origin_device = 'device-b' AND tombstone = 1",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        own_tombstone
    };
    let conflict_id = "c0ffee00c0ffee00c0ffee00c0ffee00".to_string();
    sqlx::query(
        "INSERT INTO sync_conflicts
           (conflict_id, resource_kind, resource_id, peer_device_id, local_version_id,
            remote_version_id, reason)
         VALUES ($1, 'memory', 'shared', 'device-a', $2, $3, 'local_deleted')",
    )
    .bind(&conflict_id)
    .bind(&head.version_id)
    .bind(&remote)
    .execute(b.pool())
    .await
    .unwrap();
    (b, conflict_id)
}

async fn resolve_two_deletions(choice: Choice) {
    let (b, conflict_id) = two_deletions_written_by_hand().await;
    let found = current(&b, &conflict_id).await;
    let mut conn = b.pool().acquire().await.unwrap();
    assert_eq!(open_conflicts(&mut conn).await.unwrap().len(), 1);
    drop(conn);

    let resolution = resolved(&b, &found, choice).await;

    assert!(
        header(&b, &resolution.resolution_version_id)
            .await
            .tombstone
    );
    assert_eq!(resolution.copy_memory_id, None);
    assert!(!resolution.deleted_memory);
    assert!(!exists(&b, "shared").await);
    assert_eq!(b.open_conflicts().await, 0);
    let preview_kind = ConflictKind::between(true, true);
    assert_eq!(preview_kind, ConflictKind::BothDeleted);
}

#[tokio::test]
async fn two_deletions_resolve_to_a_deletion_under_keep_mine() {
    resolve_two_deletions(Choice::Mine).await;
}

#[tokio::test]
async fn two_deletions_resolve_to_a_deletion_under_keep_theirs() {
    resolve_two_deletions(Choice::Theirs).await;
}

#[tokio::test]
async fn two_deletions_resolve_to_a_deletion_under_keep_both() {
    resolve_two_deletions(Choice::Both).await;
}
