use super::node::{memory, Node};
use crate::sync::versions::{
    content_hash, is_version_id, new_version_id, Causality, DeviceId, VersionError, VersionVector,
};

fn vector(entries: &[(&str, i64)]) -> VersionVector {
    VersionVector::from_entries(entries.iter().map(|(device, n)| (device.to_string(), *n))).unwrap()
}

#[test]
fn vectors_tell_newer_from_both_changed() {
    let base = vector(&[("a", 1)]);
    let a_edit = vector(&[("a", 2)]);
    let b_edit = vector(&[("a", 1), ("b", 1)]);
    let merged = a_edit.merged(&b_edit);

    assert_eq!(a_edit.compare(&base), Causality::Dominates);
    assert_eq!(base.compare(&a_edit), Causality::Dominated);
    assert_eq!(base.compare(&base), Causality::Equal);
    assert_eq!(a_edit.compare(&b_edit), Causality::Concurrent);
    assert_eq!(merged.compare(&a_edit), Causality::Dominates);
    assert_eq!(merged.compare(&b_edit), Causality::Dominates);
}

#[test]
fn advancing_counts_per_device_and_json_is_canonical() {
    let device = DeviceId::parse("b").unwrap();
    let (next, dot) = vector(&[("a", 4), ("b", 2)]).advanced(&device);
    assert_eq!(dot, 3);
    assert_eq!(next.to_json(), r#"{"a":4,"b":3}"#);
    assert_eq!(VersionVector::from_json(&next.to_json()).unwrap(), next);
}

#[test]
fn vectors_and_device_ids_are_bounded() {
    assert!(VersionVector::from_json(r#"{"a":0}"#).is_err());
    assert!(VersionVector::from_json(r#"{"a":-1}"#).is_err());
    assert!(VersionVector::from_json(r#"{"bad id":1}"#).is_err());
    let too_many: Vec<(String, i64)> = (0..65).map(|i| (format!("d{i}"), 1)).collect();
    assert!(VersionVector::from_entries(too_many).is_err());
    assert!(DeviceId::parse("").is_err());
    assert!(DeviceId::parse(&"x".repeat(65)).is_err());
    assert!(DeviceId::parse("phone-1:a_b.c").is_ok());
}

#[test]
fn version_ids_are_random_and_well_formed() {
    let first = new_version_id();
    assert!(is_version_id(&first));
    assert_ne!(first, new_version_id());
    assert!(!is_version_id("ABCDEF"));
}

#[tokio::test]
async fn a_reused_version_id_with_different_metadata_is_refused() {
    let alpha = Node::with_note("alpha", "first").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    let genuine = alpha.bundle(&m1).await;
    beta.receive(&alpha.id, &genuine).await.unwrap();

    let mut forged = genuine.clone();
    forged.header.vector = vector(&[("alpha", 1), ("mallory", 1)]);
    let outcome = beta.receive(&alpha.id, &forged).await;

    assert!(matches!(outcome, Err(VersionError::VersionIdReused { .. })));
}

#[tokio::test]
async fn malformed_bundles_are_refused_before_anything_is_stored() {
    let alpha = Node::with_note("alpha", "first").await;
    let other = Node::with_note("alpha2", "other").await;
    other.add_note("m2", "second").await;
    other.commit().await;
    let beta = Node::new("beta").await;
    let genuine = alpha.bundle(&memory("m1")).await;

    let mut wrong_hash = genuine.clone();
    wrong_hash.header.content_hash = Some(content_hash(b"something else"));
    let mut missing_payload = genuine.clone();
    missing_payload.payload = None;
    let mut tombstone_with_payload = genuine.clone();
    tombstone_with_payload.header.tombstone = true;
    tombstone_with_payload.header.content_hash = None;
    let mut other_resource = other.bundle(&memory("m2")).await;
    other_resource.header.resource = memory("m1");
    let mut dot_mismatch = genuine.clone();
    dot_mismatch.header.dot = 7;
    let mut bad_parent = genuine.clone();
    bad_parent.header.parents = vec!["not-a-version".to_string()];
    let mut self_parent = genuine.clone();
    self_parent.header.parents = vec![genuine.header.version_id.clone()];

    for (label, bundle) in [
        ("wrong hash", wrong_hash),
        ("missing payload", missing_payload),
        ("tombstone with payload", tombstone_with_payload),
        ("payload of another resource", other_resource),
        ("dot is not the origin entry", dot_mismatch),
        ("malformed parent", bad_parent),
        ("self parent", self_parent),
    ] {
        let outcome = beta.receive(&alpha.id, &bundle).await;
        assert!(
            matches!(outcome, Err(VersionError::InvalidVersion(_))),
            "{label}: {outcome:?}"
        );
    }
    assert_eq!(beta.memory_versions().await, 0);
}

#[tokio::test]
async fn a_version_that_does_not_come_after_its_known_parent_is_refused() {
    let alpha = Node::with_note("alpha", "first").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    let root = alpha.bundle(&m1).await;
    beta.receive(&alpha.id, &root).await.unwrap();
    alpha.set_body("m1", "second").await;
    alpha.commit().await;
    let mut regress = alpha.bundle(&m1).await;
    regress.header.parents = vec![root.header.version_id.clone()];
    regress.header.vector = vector(&[("alpha", 1)]);
    regress.header.dot = 1;

    let outcome = beta.receive(&alpha.id, &regress).await;

    assert!(matches!(outcome, Err(VersionError::InvalidVersion(_))));
}
