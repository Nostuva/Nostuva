use super::fixture::{pull_between, Peer};
use crate::aggregate::{apply_memory_aggregate, MemoryAggregateV1, Package, SignalRecord};
use crate::sync::capture::{ReceiveTransaction, ResourceKind, ResourceRef};
use crate::sync::versions::{
    content_hash, load_bundle, local_head, record_peer_holds, versions_to_send, VersionBundle,
};

fn resource() -> ResourceRef {
    ResourceRef::new(ResourceKind::Memory, "m1")
}

async fn bundle(peer: &Peer) -> VersionBundle {
    let mut conn = peer.pool().acquire().await.unwrap();
    let header = local_head(&mut conn, &resource()).await.unwrap().unwrap();
    load_bundle(&mut conn, &header.version_id)
        .await
        .unwrap()
        .unwrap()
}

async fn fork_equal_vector(peer: &Peer, id: &str, change: Option<bool>) -> VersionBundle {
    let original = bundle(peer).await;
    let mut fork = original.clone();
    fork.header.version_id = id.to_string();
    if let Some(person) = change {
        let mut package = MemoryAggregateV1::decode(fork.payload.as_ref().unwrap()).unwrap();
        if person {
            package.memory.body = Some("Other person edit".to_string());
        } else {
            package.signals.push(SignalRecord {
                id: "ocr-test".to_string(),
                signal_type: "ocr".to_string(),
                producer: "local:test".to_string(),
                confidence: None,
                data_json: "{\"text\":\"New OCR\"}".to_string(),
                version: None,
                created_at: 100,
                colors: vec![],
            });
        }
        let bytes = package.encode().unwrap();
        fork.header.content_hash = Some(content_hash(&bytes));
        fork.payload = Some(bytes);
    }
    let mut tx = ReceiveTransaction::begin(peer.pool(), &[resource()])
        .await
        .unwrap();
    sqlx::query("INSERT INTO sync_versions(version_id,resource_kind,resource_id,origin_device,dot,vector_json,tombstone,content_hash) VALUES ($1,'memory','m1',$2,$3,$4,0,$5)")
        .bind(id).bind(fork.header.origin.as_str()).bind(fork.header.dot).bind(fork.header.vector.to_json()).bind(&fork.header.content_hash).execute(tx.connection()).await.unwrap();
    for parent in &fork.header.parents {
        sqlx::query(
            "INSERT INTO sync_version_parents(version_id,parent_version_id) VALUES ($1,$2)",
        )
        .bind(id)
        .bind(parent)
        .execute(tx.connection())
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO sync_version_payloads(version_id,payload) VALUES ($1,$2)")
        .bind(id)
        .bind(&fork.payload)
        .execute(tx.connection())
        .await
        .unwrap();
    sqlx::query("UPDATE sync_local_heads SET version_id=$1 WHERE resource_kind='memory' AND resource_id='m1'").bind(id).execute(tx.connection()).await.unwrap();
    apply_memory_aggregate(
        tx.connection(),
        &MemoryAggregateV1::decode(fork.payload.as_ref().unwrap()).unwrap(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    fork
}

async fn pair() -> (Peer, Peer) {
    let a = Peer::new("alpha").await;
    let b = Peer::new("beta").await;
    a.add_note("m1", "Title", "Words").await;
    assert!(pull_between(&b, &a).await.unwrap().is_complete());
    let owed = versions_to_send(&mut b.pool().acquire().await.unwrap(), &a.id)
        .await
        .unwrap();
    let pending: Vec<_> = owed
        .iter()
        .map(|bundle| {
            (
                bundle.header.resource.kind.as_str(),
                bundle.header.resource.id.as_str(),
            )
        })
        .collect();
    assert_eq!(pending, vec![("tag", "reminder"), ("tag", "todo")]);
    eprintln!("fixture reverse bootstrap: {pending:?}");
    let reverse = pull_between(&a, &b).await.unwrap();
    assert!(reverse.is_complete(), "{:?}", reverse.rejected);
    assert_eq!(reverse.requested_versions, 2);
    let quiet = pull_between(&b, &a).await.unwrap();
    assert!(quiet.is_complete(), "{:?}", quiet.rejected);
    assert_eq!(quiet.requested_versions, 0);
    (a, b)
}

#[tokio::test]
async fn seeded_default_descriptors_reach_a_fixed_point_in_both_directions() {
    let (a, b) = pair().await;
    let mut heads = vec![];
    for tag in ["reminder", "todo"] {
        let resource = ResourceRef::new(ResourceKind::Tag, tag);
        let left = local_head(&mut a.pool().acquire().await.unwrap(), &resource)
            .await
            .unwrap()
            .unwrap();
        let right = local_head(&mut b.pool().acquire().await.unwrap(), &resource)
            .await
            .unwrap()
            .unwrap();
        assert!(left.same_version_as(&right));
        assert_eq!(left.vector.counter(a.id.as_str()), 1);
        assert_eq!(left.vector.counter(b.id.as_str()), 1);
        heads.push((resource, left));
    }
    let counts = (
        a.count("SELECT count(*) FROM sync_versions").await,
        b.count("SELECT count(*) FROM sync_versions").await,
    );
    for _ in 0..4 {
        for (puller, provider) in [(&a, &b), (&b, &a)] {
            let report = pull_between(puller, provider).await.unwrap();
            assert!(report.is_complete(), "{:?}", report.rejected);
            assert_eq!(report.requested_versions, 0);
            for (resource, initial) in &heads {
                let current = local_head(&mut puller.pool().acquire().await.unwrap(), resource)
                    .await
                    .unwrap()
                    .unwrap();
                assert!(current.same_version_as(initial));
            }
        }
        assert_eq!(
            (
                a.count("SELECT count(*) FROM sync_versions").await,
                b.count("SELECT count(*) FROM sync_versions").await
            ),
            counts
        );
    }
}

#[tokio::test]
async fn manifest_and_peer_holds_send_smaller_representatives_and_then_stop() {
    let (a, b) = pair().await;
    let large = fork_equal_vector(&a, "fffffffffffffffffffffffffffffffe", None).await;
    let small = fork_equal_vector(&b, "00000000000000000000000000000001", None).await;
    let incoming = pull_between(&a, &b).await.unwrap();
    assert!(incoming.is_complete(), "{:?}", incoming.rejected);
    assert_eq!(incoming.requested_versions, 1);
    assert_eq!(bundle(&a).await.header.version_id, small.header.version_id);
    let again = pull_between(&b, &a).await.unwrap();
    assert_eq!(again.requested_versions, 0);
    let mut conn = b.pool().acquire().await.unwrap();
    sqlx::query("INSERT INTO sync_versions(version_id,resource_kind,resource_id,origin_device,dot,vector_json,tombstone,content_hash) VALUES ($1,'memory','m1',$2,$3,$4,0,$5)")
        .bind(&large.header.version_id).bind(large.header.origin.as_str()).bind(large.header.dot).bind(large.header.vector.to_json()).bind(&large.header.content_hash).execute(&mut *conn).await.unwrap();
    sqlx::query("DELETE FROM sync_peer_heads WHERE peer_device_id=$1 AND resource_kind='memory' AND resource_id='m1'")
        .bind(a.id.as_str()).execute(&mut *conn).await.unwrap();
    record_peer_holds(&mut conn, &a.id, &large.header)
        .await
        .unwrap();
    let outgoing = versions_to_send(&mut conn, &a.id).await.unwrap();
    assert!(outgoing
        .iter()
        .any(|v| v.header.version_id == small.header.version_id));
    record_peer_holds(&mut conn, &a.id, &small.header)
        .await
        .unwrap();
    let outgoing = versions_to_send(&mut conn, &a.id).await.unwrap();
    assert!(outgoing.iter().all(|v| v.header.resource != resource()));
    drop(conn);
    for _ in 0..3 {
        assert_eq!(pull_between(&a, &b).await.unwrap().requested_versions, 0);
        assert_eq!(pull_between(&b, &a).await.unwrap().requested_versions, 0);
    }
}

#[tokio::test]
async fn equal_vectors_never_skip_different_automatic_or_person_content() {
    for person in [false, true] {
        let (a, b) = pair().await;
        let original = bundle(&a).await;
        let remote = fork_equal_vector(&b, "00000000000000000000000000000001", Some(person)).await;
        let mut conn = b.pool().acquire().await.unwrap();
        record_peer_holds(&mut conn, &a.id, &original.header)
            .await
            .unwrap();
        assert!(versions_to_send(&mut conn, &a.id)
            .await
            .unwrap()
            .iter()
            .any(|v| v.header.version_id == remote.header.version_id));
        drop(conn);
        let result = pull_between(&a, &b).await.unwrap();
        assert!(result.is_complete(), "{:?}", result.rejected);
        assert_eq!(result.requested_versions, 1);
        if person {
            assert_eq!(result.conflicts, 1);
            assert_eq!(a.body("m1").await.as_deref(), Some("Words"));
            assert_eq!(a.open_conflicts().await, 1);
        } else {
            assert_eq!(result.conflicts, 0);
            let expected = std::cmp::min(original.header.content_hash, remote.header.content_hash);
            assert_eq!(bundle(&a).await.header.content_hash, expected);
            pull_between(&b, &a).await.unwrap();
            assert_eq!(a.aggregate_bytes("m1").await, b.aggregate_bytes("m1").await);
            assert_eq!(
                bundle(&a).await.header.vector,
                bundle(&b).await.header.vector
            );
        }
    }
}

#[tokio::test]
async fn a_known_manifest_header_with_no_payload_is_fetched_and_hydrated() {
    let (a, b) = pair().await;
    let before = bundle(&b).await;
    sqlx::query("DELETE FROM sync_version_payloads WHERE version_id=$1")
        .bind(&before.header.version_id)
        .execute(b.pool())
        .await
        .unwrap();
    let report = pull_between(&b, &a).await.unwrap();
    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.requested_versions, 1);
    assert_eq!(bundle(&b).await, before);
    assert_eq!(pull_between(&b, &a).await.unwrap().requested_versions, 0);
}

#[tokio::test]
async fn a_dominated_known_head_with_pruned_payload_is_not_requested_again() {
    let (a, b) = pair().await;
    let old = bundle(&a).await;
    a.set_body("m1", "A later edit").await;
    crate::sync::versions::commit_dirty(a.pool(), &a.id)
        .await
        .unwrap();
    sqlx::query("DELETE FROM sync_version_payloads WHERE version_id=$1")
        .bind(&old.header.version_id)
        .execute(a.pool())
        .await
        .unwrap();
    let current = bundle(&a).await;
    for _ in 0..3 {
        let report = pull_between(&a, &b).await.unwrap();
        assert!(report.is_complete(), "{:?}", report.rejected);
        assert_eq!(report.requested_versions, 0);
        assert_eq!(bundle(&a).await, current);
        assert!(crate::sync::versions::load_payload(
            &mut a.pool().acquire().await.unwrap(),
            &old.header.version_id
        )
        .await
        .unwrap()
        .is_none());
    }
}
