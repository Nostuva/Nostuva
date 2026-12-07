use super::node::{memory, Node};
use crate::enrichment::persist::store_signal;
use crate::media::{Signal, SignalType};
use crate::sync::capture::ResourceRef;
use crate::sync::versions::{open_conflicts, Received};

async fn crossed_heads(alpha: &Node, beta: &Node, resource: &ResourceRef) {
    let a = alpha.bundle(resource).await;
    let b = beta.bundle(resource).await;
    let received_a = alpha.receive(&beta.id, &b).await.unwrap();
    let received_b = beta.receive(&alpha.id, &a).await.unwrap();
    assert!(
        !matches!(received_a, Received::Conflict { .. }),
        "{received_a:?}"
    );
    assert!(
        !matches!(received_b, Received::Conflict { .. }),
        "{received_b:?}"
    );
}

async fn require_quiet_fixed_point(alpha: &Node, beta: &Node, resource: &ResourceRef) {
    let expected = alpha
        .head(resource)
        .await
        .unwrap()
        .vector
        .merged(&beta.head(resource).await.unwrap().vector);
    for round in 0..4 {
        crossed_heads(alpha, beta, resource).await;
        let a = alpha.bundle(resource).await;
        let b = beta.bundle(resource).await;
        assert_eq!(a.header.content_hash, b.header.content_hash);
        assert_eq!(a.header.version_id, b.header.version_id);
        assert_eq!(a.header.vector, expected);
        assert_eq!(b.header.vector, expected);
        assert!(alpha.dirty().await.is_empty());
        assert!(beta.dirty().await.is_empty());
        eprintln!(
            "quiet round {round}: alpha={} vector={} beta={} vector={} hash={:?}",
            a.header.version_id,
            a.header.vector.to_json(),
            b.header.version_id,
            b.header.vector.to_json(),
            a.header.content_hash
        );
    }
    let before = (alpha.head_id(resource).await, beta.head_id(resource).await);
    crossed_heads(alpha, beta, resource).await;
    let after = (alpha.head_id(resource).await, beta.head_id(resource).await);
    assert_eq!(
        after, before,
        "quiet equal-content exchange must not create more causal successors"
    );
    for node in [alpha, beta] {
        assert!(open_conflicts(&mut node.pool.acquire().await.unwrap())
            .await
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn simultaneous_equal_content_merges_reach_a_fixed_point() {
    let alpha = Node::with_note("alpha", "Base words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "The same edit").await;
    beta.set_body("m1", "The same edit").await;
    alpha.commit().await;
    beta.commit().await;
    require_quiet_fixed_point(&alpha, &beta, &resource).await;
}

#[tokio::test]
async fn simultaneous_automatic_only_merges_reach_a_fixed_point() {
    let alpha = Node::with_note("alpha", "Unchanged words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    for (node, text, at) in [(&alpha, "Alpha reading", 100), (&beta, "Beta reading", 200)] {
        let mut signal = Signal::new(
            "m1".to_string(),
            SignalType::OCR,
            "local:quiet-test".to_string(),
            serde_json::json!({"text":text}),
        );
        signal.created_at = at;
        store_signal(&node.pool, &signal).await.unwrap();
        node.commit().await;
    }
    require_quiet_fixed_point(&alpha, &beta, &resource).await;
}

#[tokio::test]
async fn one_person_edit_after_quiet_crossed_merges_does_not_conflict_with_unchanged_content() {
    let alpha = Node::with_note("alpha", "Base words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "The same edit").await;
    beta.set_body("m1", "The same edit").await;
    alpha.commit().await;
    beta.commit().await;
    for _ in 0..4 {
        crossed_heads(&alpha, &beta, &resource).await;
    }
    assert_eq!(alpha.body("m1").await, beta.body("m1").await);
    let missing: Vec<String> = sqlx::query_scalar("SELECT v.version_id FROM sync_versions v LEFT JOIN sync_version_payloads p ON p.version_id = v.version_id WHERE v.resource_kind = 'memory' AND v.resource_id = 'm1' AND p.version_id IS NULL ORDER BY v.version_id")
        .fetch_all(&beta.pool).await.unwrap();
    eprintln!("known beta headers with no retained payload: {missing:?}");
    assert!(
        missing.is_empty(),
        "every received payload must be retained: {missing:?}"
    );
    alpha.set_body("m1", "The only new person edit").await;
    alpha.commit().await;
    let received = beta.pull_head(&alpha, &resource).await;
    assert!(
        matches!(
            received,
            Received::FastForwarded | Received::AnalysisMerged { apply: true, .. }
        ),
        "one unchanged branch must yield to the only edit: {received:?}"
    );
    assert_eq!(
        beta.body("m1").await.as_deref(),
        Some("The only new person edit")
    );
}
