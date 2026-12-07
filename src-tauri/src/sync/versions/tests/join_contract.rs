use super::join_fixture::{changed, event, install, joined, remember, renamed};
use super::node::{device, memory, Node};
use crate::sync::versions::{
    open_conflicts, payload::content_hash, record_resolution, store, Received, VersionError,
};

#[tokio::test]
async fn opposite_three_peer_associations_and_arrival_orders_settle_without_events() {
    let seed = Node::with_note("seed", "Words").await;
    let base = seed.bundle(&memory("m1")).await;
    let a = event(&base, "alpha", &[&base], None, Some("A"));
    let b = event(&base, "beta", &[&base], None, Some("B"));
    let c = event(&base, "gamma", &[&base], None, Some("C"));
    let originals = [&a, &b, &c];
    let expected_vector = a
        .header
        .vector
        .merged(&b.header.vector)
        .merged(&c.header.vector);
    let expected_hash = originals
        .iter()
        .map(|bundle| bundle.header.content_hash.clone())
        .min()
        .unwrap();
    let mut nodes = vec![];
    for (index, order) in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ]
    .iter()
    .enumerate()
    {
        let node = Node::new(&format!("receiver-{index}")).await;
        node.receive(&seed.id, &base).await.unwrap();
        for i in order {
            let result = node
                .receive(&originals[*i].header.origin, originals[*i])
                .await
                .unwrap();
            assert!(!matches!(result, Received::Conflict { .. }), "{result:?}");
        }
        let head = node.head(&memory("m1")).await.unwrap();
        assert_eq!(head.vector, expected_vector);
        assert_eq!(head.content_hash, expected_hash);
        nodes.push(node);
    }
    let mut ids = vec![];
    for node in &nodes {
        ids.push(node.head_id(&memory("m1")).await);
    }
    let representative = ids.into_iter().min().unwrap();
    for _ in 0..4 {
        let mut heads = vec![];
        for node in &nodes {
            heads.push(node.bundle(&memory("m1")).await);
        }
        for node in &nodes {
            for bundle in &heads {
                node.receive(&device("relay"), bundle).await.unwrap();
            }
            let head = node.head(&memory("m1")).await.unwrap();
            assert_eq!(head.vector, expected_vector);
            assert_eq!(head.version_id, representative);
            assert_eq!(node.count("sync_conflicts").await, 0);
        }
    }
}

#[tokio::test]
async fn equal_vectors_with_different_automatic_bytes_choose_the_hash_minimum() {
    let alpha = Node::with_note("alpha", "Words").await;
    let base = alpha.bundle(&memory("m1")).await;
    let a = event(&base, "alpha", &[&base], None, Some("A"));
    let b = event(&base, "beta", &[&base], None, Some("B"));
    let left = joined(&a, &b);
    let right = joined(&b, &a);
    assert_eq!(left.header.vector, right.header.vector);
    assert_ne!(left.header.content_hash, right.header.content_hash);
    let expected = if left.header.content_hash < right.header.content_hash {
        &left
    } else {
        &right
    };
    for (local, remote) in [(&left, &right), (&right, &left)] {
        let node = Node::new("receiver").await;
        remember(&node, &[&base, &a, &b]).await;
        install(&node, local).await;
        node.receive(&device("relay"), remote).await.unwrap();
        let actual = node.bundle(&memory("m1")).await;
        assert!(actual.header.same_version_as(&expected.header));
        assert_eq!(actual.payload, expected.payload);
        assert_eq!(node.count("sync_conflicts").await, 0);
    }
}

#[tokio::test]
async fn equivalent_join_bases_allow_a_late_edit_but_never_hide_a_revert() {
    let node = Node::with_note("alpha", "Old words").await;
    let base = node.bundle(&memory("m1")).await;
    let shared = event(&base, "alpha", &[&base], Some("Shared words"), None);
    let a = event(&shared, "alpha", &[&shared], None, Some("A"));
    let b = event(&shared, "beta", &[&shared], None, Some("B"));
    let j = joined(&a, &b);
    let equivalent = renamed(&j, "00000000000000000000000000000001");
    remember(&node, &[&base, &shared, &a, &b, &j, &equivalent]).await;
    for revert in [false, true] {
        let local = event(
            &j,
            "alpha",
            &[&j, &base],
            Some(if revert { "Old words" } else { "New words" }),
            None,
        );
        let remote = event(
            &equivalent,
            "beta",
            &[&equivalent, &base],
            if revert { Some("Other edit") } else { None },
            Some("Fresh OCR"),
        );
        install(&node, &local).await;
        let outcome = node.receive(&device("beta"), &remote).await.unwrap();
        if revert {
            assert!(matches!(outcome, Received::Conflict { .. }), "{outcome:?}");
            assert_eq!(node.body("m1").await.as_deref(), Some("Old words"));
        } else {
            assert!(
                matches!(outcome, Received::AnalysisMerged { apply: false, .. }),
                "{outcome:?}"
            );
            assert_eq!(node.body("m1").await.as_deref(), Some("New words"));
        }
    }
}

#[tokio::test]
async fn unmatched_opposite_association_frontiers_cannot_replace_a_person_revert() {
    let node = Node::with_note("root", "Old words").await;
    let x = node.bundle(&memory("m1")).await;
    let p = event(&x, "root", &[&x], Some("Shared words"), None);
    let a = event(&p, "alpha", &[&p], None, Some("A"));
    let b = event(&p, "beta", &[&p], None, Some("B"));
    let c = event(&p, "gamma", &[&p], None, Some("C"));
    let m = joined(&a, &b);
    let j = joined(&m, &c);
    let y = event(&x, "yankee", &[&x], None, None);
    let z = event(&x, "zulu", &[&x], None, None);
    let local = event(&j, "local", &[&j, &y], Some("Old words"), None);
    let remote = event(&m, "remote", &[&m, &c, &z], Some("Other edit"), None);
    remember(&node, &[&x, &p, &a, &b, &c, &m, &j, &y, &z]).await;
    install(&node, &local).await;
    let outcome = node.receive(&device("remote"), &remote).await.unwrap();
    assert!(matches!(outcome, Received::Conflict { .. }), "{outcome:?}");
    assert_eq!(node.body("m1").await.as_deref(), Some("Old words"));
}

#[tokio::test]
async fn representative_switch_keeps_person_choices_open_and_old_resolution_stale() {
    let node = Node::with_note("alpha", "Words").await;
    let base = node.bundle(&memory("m1")).await;
    let a = event(&base, "alpha", &[&base], None, None);
    let b = event(&base, "beta", &[&base], None, None);
    let local = renamed(&joined(&a, &b), "fffffffffffffffffffffffffffffffe");
    let representative = renamed(&local, "00000000000000000000000000000001");
    let mut remote = renamed(&local, "fffffffffffffffffffffffffffffffd");
    remote.payload = Some(changed(&local, Some("Other person edit"), None));
    remote.header.content_hash = Some(content_hash(remote.payload.as_ref().unwrap()));
    remember(&node, &[&a, &b]).await;
    install(&node, &local).await;
    let Received::Conflict { conflict_id } = node.receive(&device("beta"), &remote).await.unwrap()
    else {
        panic!("person choices must conflict")
    };
    let mut other = renamed(&remote, "fffffffffffffffffffffffffffffffc");
    other.payload = Some(changed(&remote, Some("Third person edit"), None));
    other.header.content_hash = Some(content_hash(other.payload.as_ref().unwrap()));
    node.receive(&device("gamma"), &other).await.unwrap();
    let equivalent_remote = renamed(&remote, "00000000000000000000000000000002");
    node.receive(&device("relay"), &equivalent_remote)
        .await
        .unwrap();
    assert_eq!(node.count("sync_conflicts").await, 2);
    node.receive(&device("relay"), &representative)
        .await
        .unwrap();
    let mut conn = node.pool.acquire().await.unwrap();
    let choices = open_conflicts(&mut conn).await.unwrap();
    assert_eq!(choices.len(), 2);
    assert!(choices
        .iter()
        .all(|choice| choice.local_version_id == representative.header.version_id));
    let before = node.bundle(&memory("m1")).await;
    let error = record_resolution(
        &mut conn,
        &node.id,
        &conflict_id,
        &local.header.version_id,
        &remote.header.version_id,
        local.payload.as_deref(),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(error, VersionError::StaleConflict { .. }),
        "{error:?}"
    );
    assert_eq!(node.bundle(&memory("m1")).await, before);
    let current = choices
        .iter()
        .find(|choice| choice.conflict_id == conflict_id)
        .unwrap();
    let result = record_resolution(
        &mut conn,
        &node.id,
        &conflict_id,
        &current.local_version_id,
        &current.remote_version_id,
        before.payload.as_deref(),
    )
    .await
    .unwrap();
    let resolved = store::require_header(&mut conn, &result).await.unwrap();
    assert_eq!(
        resolved.vector.counter("alpha"),
        representative.header.vector.counter("alpha") + 1
    );
    assert!(resolved.parents.contains(&representative.header.version_id));
}
