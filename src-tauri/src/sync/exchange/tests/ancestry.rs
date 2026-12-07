use super::fixture::{pull_between, settle, Peer};
use crate::enrichment::persist::store_signal;
use crate::media::{Signal, SignalType};
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::versions::{commit_dirty, local_head, VersionHeader};

pub(super) fn resource() -> ResourceRef {
    ResourceRef::new(ResourceKind::Memory, "ancestry-note")
}

pub(crate) async fn head(peer: &Peer) -> VersionHeader {
    local_head(&mut peer.pool().acquire().await.unwrap(), &resource())
        .await
        .unwrap()
        .unwrap()
}

pub(super) async fn reading(peer: &Peer, value: usize) {
    let mut signal = Signal::new(
        "ancestry-note".to_string(),
        SignalType::OCR,
        "local:ancestry-test".to_string(),
        serde_json::json!({"text": format!("Automatic reading {value}")}),
    );
    signal.created_at = 1000 + value as i64;
    store_signal(peer.pool(), &signal).await.unwrap();
    commit_dirty(peer.pool(), &peer.id).await.unwrap();
}

pub(crate) async fn offline_pair(depth: usize) -> (Peer, Peer) {
    let alpha = Peer::new("alpha").await;
    let beta = Peer::new("beta").await;
    alpha
        .add_note("ancestry-note", "History", "Base words")
        .await;
    settle(&alpha, &beta).await;
    assert_eq!(head(&alpha).await.version_id, head(&beta).await.version_id);
    alpha
        .set_body("ancestry-note", "The only person edit")
        .await;
    commit_dirty(alpha.pool(), &alpha.id).await.unwrap();
    for value in 0..depth {
        reading(&alpha, value).await;
    }
    reading(&beta, depth + 1).await;
    assert_eq!(
        beta.body("ancestry-note").await.as_deref(),
        Some("Base words")
    );
    (alpha, beta)
}

#[tokio::test]
async fn missing_ancestry_longer_than_one_page_adopts_the_only_person_edit() {
    let (alpha, beta) = offline_pair(300).await;
    let offered = head(&alpha).await;
    let local = head(&beta).await;
    let known: i64 = beta.count("SELECT count(*) FROM sync_versions WHERE resource_kind='memory' AND resource_id='ancestry-note'").await;
    assert_eq!(known, 2);

    let report = pull_between(&beta, &alpha).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.conflicts, 0, "{report:?}");
    assert!(report.ancestry_pages >= 5, "{report:?}");
    assert_eq!(
        beta.body("ancestry-note").await.as_deref(),
        Some("The only person edit")
    );
    assert_eq!(
        beta.aggregate_bytes("ancestry-note").await,
        alpha.aggregate_bytes("ancestry-note").await
    );
    let adopted = head(&beta).await;
    assert_eq!(adopted.vector, offered.vector.merged(&local.vector));
    assert_eq!(
        adopted.vector.counter("alpha"),
        offered.vector.counter("alpha")
    );
    assert_eq!(adopted.vector.counter("beta"), 1);
    assert_eq!(beta.open_conflicts().await, 0);
    assert!(beta.count("SELECT count(*) FROM sync_versions WHERE resource_kind='memory' AND resource_id='ancestry-note'").await > 64);
}

#[tokio::test]
async fn missing_ancestry_past_1024_preserves_both_choices_without_applying_partial_history() {
    let (alpha, beta) = offline_pair(1025).await;
    let before = head(&beta).await;
    let before_bytes = beta.aggregate_bytes("ancestry-note").await;
    let count = beta.count("SELECT count(*) FROM sync_versions WHERE resource_kind='memory' AND resource_id='ancestry-note'").await;

    let report = pull_between(&beta, &alpha).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.conflicts, 1);
    assert_eq!(head(&beta).await.version_id, before.version_id);
    assert_eq!(beta.aggregate_bytes("ancestry-note").await, before_bytes);
    assert_eq!(beta.open_conflicts().await, 1);
    let remote = head(&alpha).await;
    let branch: Option<Vec<u8>> = crate::sync::versions::load_payload(
        &mut beta.pool().acquire().await.unwrap(),
        &remote.version_id,
    )
    .await
    .unwrap();
    assert!(branch.is_some());
    assert_eq!(beta.count("SELECT count(*) FROM sync_versions WHERE resource_kind='memory' AND resource_id='ancestry-note'").await, count + 1);
}
