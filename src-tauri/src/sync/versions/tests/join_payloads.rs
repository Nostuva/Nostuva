use super::join_fixture::{changed, event, install, joined, remember, renamed};
use super::node::{device, memory, Node};
use crate::sync::protocol::WireVersion;
use crate::sync::versions::{conflicts, payload::content_hash, store, Received};

#[tokio::test]
async fn known_headers_hydrate_only_after_full_bundle_validation() {
    let node = Node::with_note("alpha", "Words").await;
    let base = node.bundle(&memory("m1")).await;
    let next = event(&base, "beta", &[&base], Some("Later words"), None);
    store::insert_header(&mut node.pool.acquire().await.unwrap(), &next.header)
        .await
        .unwrap();
    let before = node.bundle(&memory("m1")).await;
    let counts = (node.memory_versions().await, node.memory_payloads().await);
    let mut invalid = vec![];
    let mut missing = next.clone();
    missing.payload = None;
    invalid.push(missing);
    let mut bad_bytes = next.clone();
    bad_bytes.payload = Some(b"invalid bytes".to_vec());
    invalid.push(bad_bytes);
    let mut bad_hash = next.clone();
    bad_hash.header.content_hash = base.header.content_hash.clone();
    invalid.push(bad_hash);
    let mut bad_resource = next.clone();
    bad_resource.header.resource = memory("other-memory");
    invalid.push(bad_resource);
    let mut bad_metadata = next.clone();
    bad_metadata.header.parents.clear();
    invalid.push(bad_metadata);
    for bundle in invalid {
        assert!(node.receive(&device("beta"), &bundle).await.is_err());
        assert_eq!(node.bundle(&memory("m1")).await, before);
        assert_eq!(
            (node.memory_versions().await, node.memory_payloads().await),
            counts
        );
        assert!(store::load_payload(
            &mut node.pool.acquire().await.unwrap(),
            &next.header.version_id
        )
        .await
        .unwrap()
        .is_none());
    }
    assert_eq!(
        node.receive(&device("beta"), &next).await.unwrap(),
        Received::FastForwarded
    );
    assert_eq!(node.bundle(&memory("m1")).await.payload, next.payload);
    assert_eq!(
        node.receive(&device("beta"), &next).await.unwrap(),
        Received::AlreadyKnown
    );
    assert_eq!(node.memory_versions().await, counts.0);
    assert_eq!(node.memory_payloads().await, counts.1 + 1);
    sqlx::query("DELETE FROM sync_version_payloads WHERE version_id = $1")
        .bind(&next.header.version_id)
        .execute(&node.pool)
        .await
        .unwrap();
    assert_eq!(
        node.receive(&device("beta"), &next).await.unwrap(),
        Received::AlreadyKnown
    );
    assert_eq!(node.bundle(&memory("m1")).await.payload, next.payload);
}

#[tokio::test]
async fn historical_hash_lookup_is_resource_scoped_and_revalidates_its_first_copy() {
    let node = Node::with_note("alpha", "Words").await;
    let base = node.bundle(&memory("m1")).await;
    let historical = renamed(&base, "00000000000000000000000000000002");
    store::insert_header(&mut node.pool.acquire().await.unwrap(), &historical.header)
        .await
        .unwrap();
    let mut conn = node.pool.acquire().await.unwrap();
    assert_eq!(
        store::load_verified_payload(&mut conn, &historical.header)
            .await
            .unwrap(),
        base.payload
    );
    let mut foreign = historical.header.clone();
    foreign.version_id = "00000000000000000000000000000003".to_string();
    foreign.resource = memory("foreign");
    store::insert_header(&mut conn, &foreign).await.unwrap();
    assert!(store::load_verified_payload(&mut conn, &foreign)
        .await
        .unwrap()
        .is_none());
    let corrupt = renamed(&base, "00000000000000000000000000000001");
    store::insert_header(&mut conn, &corrupt.header)
        .await
        .unwrap();
    store::insert_payload(&mut conn, &corrupt.header.version_id, b"corrupt")
        .await
        .unwrap();
    assert!(store::load_verified_payload(&mut conn, &historical.header)
        .await
        .is_err());
}

#[tokio::test]
async fn a_representative_has_valid_wire_bytes_and_local_edits_advance_from_it() {
    let node = Node::with_note("alpha", "Words").await;
    let base = node.bundle(&memory("m1")).await;
    let a = event(&base, "alpha", &[&base], None, None);
    let b = event(&base, "beta", &[&base], None, None);
    let join = renamed(&joined(&a, &b), "fffffffffffffffffffffffffffffffe");
    let representative = renamed(&join, "00000000000000000000000000000001");
    assert_eq!(
        WireVersion::from_header(&representative.header)
            .into_header()
            .unwrap(),
        representative.header
    );
    remember(&node, &[&a, &b]).await;
    install(&node, &join).await;
    node.receive(&device("relay"), &representative)
        .await
        .unwrap();
    assert_eq!(node.bundle(&memory("m1")).await.payload, join.payload);
    let before = node.head(&memory("m1")).await.unwrap();
    node.set_body("m1", "Person edit").await;
    node.commit().await;
    let after = node.head(&memory("m1")).await.unwrap();
    assert_eq!(
        after.parents,
        vec![representative.header.version_id.clone()]
    );
    assert_eq!(
        after.vector.counter("alpha"),
        before.vector.counter("alpha") + 1
    );
    assert_eq!(after.vector.counter("beta"), before.vector.counter("beta"));
    assert_eq!(
        store::load_verified_payload(&mut node.pool.acquire().await.unwrap(), &before)
            .await
            .unwrap(),
        representative.payload
    );
}

#[tokio::test]
async fn a_head_only_automatic_adoption_cannot_change_the_head() {
    let node = Node::with_note("alpha", "Words").await;
    let base = node.bundle(&memory("m1")).await;
    let a = event(&base, "alpha", &[&base], None, None);
    let mut b = event(&base, "beta", &[&base], None, Some("B"));
    b.payload = None;
    let count = node.memory_versions().await;
    assert!(
        conflicts::merge_adopting(&mut node.pool.acquire().await.unwrap(), &a.header, &b)
            .await
            .is_err()
    );
    assert_eq!(node.memory_versions().await, count);
    assert_eq!(node.bundle(&memory("m1")).await, base);
}

#[tokio::test]
async fn equal_vector_person_payloads_cannot_be_hidden_by_a_known_header() {
    let node = Node::with_note("alpha", "Words").await;
    let base = node.bundle(&memory("m1")).await;
    let mut remote = renamed(&base, "00000000000000000000000000000001");
    remote.payload = Some(changed(&base, Some("Other person edit"), None));
    remote.header.content_hash = Some(content_hash(remote.payload.as_ref().unwrap()));
    remember(&node, &[&remote]).await;
    assert!(matches!(
        node.receive(&device("beta"), &remote).await.unwrap(),
        Received::Conflict { .. }
    ));
    assert_eq!(node.body("m1").await.as_deref(), Some("Words"));
}
