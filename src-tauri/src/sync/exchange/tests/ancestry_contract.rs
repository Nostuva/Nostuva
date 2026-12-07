use super::fixture::Peer;
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::exchange::ancestry::{BatchProof, PageValidator};
use crate::sync::exchange::ancestry_provider::{self, AncestryCursor};
use crate::sync::protocol::{AncestorEntry, AncestryRequest, Frame, ProtocolError, WireVersion};
use crate::sync::versions::automatic::MissingHeader;
use crate::sync::versions::history::{persist_proof, ProofOverlay, ProofReads};
use crate::sync::versions::{DeviceId, VersionHeader};

fn resource() -> ResourceRef {
    ResourceRef::new(ResourceKind::Memory, "proof-note")
}

fn chain(length: usize) -> Vec<VersionHeader> {
    let device = DeviceId::parse("alpha").unwrap();
    let mut headers: Vec<VersionHeader> = Vec::new();
    for _ in 0..length {
        let parents: Vec<_> = headers.last().into_iter().collect();
        headers.push(VersionHeader::successor(
            &device,
            &resource(),
            &parents,
            Some("a".repeat(64)),
        ));
    }
    headers
}

fn need(parent: &VersionHeader, child: &VersionHeader) -> MissingHeader {
    MissingHeader {
        id: parent.version_id.clone(),
        child: child.clone(),
        walk: child.clone(),
    }
}

fn entry(header: &VersionHeader) -> AncestorEntry {
    AncestorEntry::Header {
        version: WireVersion::from_header(header),
    }
}

async fn store(peer: &Peer, headers: &[VersionHeader]) {
    let mut overlay = ProofOverlay::default();
    let mut used = ProofReads::default();
    for header in headers {
        overlay
            .headers
            .insert(header.version_id.clone(), header.clone());
        used.headers.insert(header.version_id.clone());
    }
    let mut tx = peer.pool().begin().await.unwrap();
    persist_proof(&mut tx, &overlay, &used).await.unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn ancestry_pages_reject_disconnected_out_of_order_duplicate_stopped_and_non_ancestral_headers(
) {
    let peer = Peer::new("beta").await;
    let headers = chain(3);
    let root = need(&headers[1], &headers[2]);
    let mut foreign = headers[1].clone();
    foreign.resource.id = "another-memory".into();
    let mut equal = headers[1].clone();
    equal.vector = headers[2].vector.clone();
    equal.dot = headers[2].dot;
    let cases = [
        vec![entry(&chain(1)[0])],
        vec![entry(&headers[0]), entry(&headers[1])],
        vec![entry(&headers[1]), entry(&headers[1])],
        vec![entry(&foreign)],
        vec![entry(&equal)],
    ];
    for entries in cases {
        let mut validator = PageValidator::new(resource(), &[root.clone()], &[]);
        let mut proof = BatchProof::new();
        let result = validator
            .accept(
                &mut peer.pool().acquire().await.unwrap(),
                &mut proof,
                entries,
                false,
                false,
            )
            .await;
        assert!(matches!(result, Err(ProtocolError::Malformed(_))));
        assert_eq!(peer.count("SELECT count(*) FROM sync_versions").await, 0);
    }
    let mut stopped = PageValidator::new(resource(), &[root], &[headers[1].version_id.clone()]);
    assert!(matches!(
        stopped
            .accept(
                &mut peer.pool().acquire().await.unwrap(),
                &mut BatchProof::new(),
                vec![entry(&headers[1])],
                false,
                false
            )
            .await,
        Err(ProtocolError::Malformed(_))
    ));
}

#[tokio::test]
async fn ancestry_pages_accept_known_metadata_and_reject_mismatch_or_omitted_answers() {
    let peer = Peer::new("beta").await;
    let headers = chain(3);
    store(&peer, &headers[..2]).await;
    let roots = [need(&headers[1], &headers[2])];
    let mut validator = PageValidator::new(resource(), &roots, &[]);
    let mut proof = BatchProof::new();
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut proof,
            vec![entry(&headers[1]), entry(&headers[0])],
            false,
            false
        )
        .await
        .unwrap());
    let before = proof.available();
    let mut repeat = PageValidator::new(resource(), &roots, &[]);
    assert!(repeat
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut proof,
            vec![entry(&headers[1]), entry(&headers[0])],
            false,
            false
        )
        .await
        .unwrap());
    assert_eq!(
        proof.available(),
        before,
        "the shared batch charges each id once"
    );
    let mut changed = headers[1].clone();
    changed.content_hash = Some("b".repeat(64));
    let mut mismatch = PageValidator::new(resource(), &roots, &[]);
    assert!(matches!(
        mismatch
            .accept(
                &mut peer.pool().acquire().await.unwrap(),
                &mut BatchProof::new(),
                vec![entry(&changed)],
                true,
                false
            )
            .await,
        Err(ProtocolError::Malformed(_))
    ));
    for continuation in [false, true] {
        let mut omitted = PageValidator::new(resource(), &roots, &[]);
        assert!(matches!(
            omitted
                .accept(
                    &mut peer.pool().acquire().await.unwrap(),
                    &mut BatchProof::new(),
                    vec![],
                    continuation,
                    false
                )
                .await,
            Err(ProtocolError::Malformed(_))
        ));
    }
}

#[tokio::test]
async fn local_walk_bounds_do_not_require_coverage_by_the_remote_head() {
    let peer = Peer::new("beta").await;
    let headers = chain(3);
    let remote = VersionHeader::successor(
        &DeviceId::parse("beta").unwrap(),
        &resource(),
        &[&headers[0]],
        Some("b".repeat(64)),
    );
    assert!(!remote.vector.covers(&headers[1].vector));
    let mut validator = PageValidator::new(
        resource(),
        &[need(&headers[1], &headers[2])],
        &[headers[0].version_id.clone()],
    );
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut BatchProof::new(),
            vec![entry(&headers[1])],
            false,
            false
        )
        .await
        .unwrap());
}

fn query(root: &VersionHeader, known: &[VersionHeader]) -> AncestryRequest {
    AncestryRequest {
        resource_id: root.resource.id.clone(),
        roots: vec![root.version_id.clone()],
        known_ids: known
            .iter()
            .map(|header| header.version_id.clone())
            .collect(),
        continuation: None,
    }
}

#[tokio::test]
async fn ancestry_cursor_pages_rotate_tokens_and_reject_replay_resource_root_and_stop_changes() {
    let peer = Peer::new("alpha").await;
    let headers = chain(80);
    store(&peer, &headers).await;
    for change in 0..4 {
        let mut cursor = None;
        let first = query(headers.last().unwrap(), &headers[..1]);
        let page = ancestry_provider::page(&peer.ctx, &mut cursor, first.clone())
            .await
            .unwrap();
        let Frame::AncestryPage {
            entries,
            continuation: Some(token),
            limited: false,
        } = page
        else {
            panic!("expected a full first page")
        };
        assert_eq!(entries.len(), 64);
        let mut next = first.clone();
        next.continuation = Some(token.clone());
        match change {
            0 => {
                ancestry_provider::page(&peer.ctx, &mut cursor, next.clone())
                    .await
                    .unwrap();
            }
            1 => next.resource_id = "another-memory".into(),
            2 => next.roots = vec![headers[0].version_id.clone()],
            _ => next.known_ids.clear(),
        }
        assert!(matches!(
            ancestry_provider::page(&peer.ctx, &mut cursor, next).await,
            Err(ProtocolError::Malformed(_))
        ));
    }
    let mut cursor = AncestryCursor::start(query(headers.last().unwrap(), &[])).unwrap();
    let Frame::AncestryPage {
        continuation: Some(token),
        ..
    } = cursor.page(&peer.ctx).await.unwrap()
    else {
        panic!("cursor expected")
    };
    assert!(cursor.cancel(&token).is_ok());
    assert!(cursor.cancel(&headers[0].version_id).is_err());
}

#[tokio::test]
async fn protected_and_cross_resource_ancestry_roots_are_refused() {
    let peer = Peer::new("alpha").await;
    let headers = chain(1);
    store(&peer, &headers).await;
    let mut wrong = query(&headers[0], &[]);
    wrong.resource_id = "another-memory".into();
    assert!(matches!(
        ancestry_provider::page(&peer.ctx, &mut None, wrong).await,
        Err(ProtocolError::Malformed(_))
    ));
    crate::vault_locks::remember_sealed(
        &mut peer.pool().acquire().await.unwrap(),
        "memory",
        &[resource().id],
    )
    .await
    .unwrap();
    assert!(matches!(
        ancestry_provider::page(&peer.ctx, &mut None, query(&headers[0], &[])).await,
        Err(ProtocolError::Malformed(_))
    ));
}

#[tokio::test]
async fn pending_private_membership_blocks_fresh_and_continued_ancestry_without_blocking_other_memories(
) {
    let peer = Peer::new("alpha").await;
    peer.add_note("proof-note", "Waiting", "Plain phase").await;
    let headers = chain(65);
    store(&peer, &headers).await;
    let first = query(headers.last().unwrap(), &[]);
    let mut cursor = None;
    let Frame::AncestryPage {
        entries,
        continuation: Some(token),
        ..
    } = ancestry_provider::page(&peer.ctx, &mut cursor, first.clone())
        .await
        .unwrap()
    else {
        panic!("continuation expected")
    };
    assert_eq!(entries.len(), 64);
    sqlx::query("INSERT INTO automatic_space_pending_receives(memory_id, peer_id) VALUES ('proof-note', 'source-peer')")
        .execute(peer.pool()).await.unwrap();
    let mut next = first.clone();
    next.continuation = Some(token);
    for result in [
        ancestry_provider::page(&peer.ctx, &mut cursor, next).await,
        ancestry_provider::page(&peer.ctx, &mut None, first.clone()).await,
    ] {
        assert!(
            matches!(result, Err(ProtocolError::Malformed(message)) if message == "protected ancestry is not available")
        );
    }
    let mut other = chain(1).remove(0);
    other.resource.id = "independent".into();
    store(&peer, &[other.clone()]).await;
    let other = crate::sync::versions::load_header(
        &mut peer.pool().acquire().await.unwrap(),
        &other.version_id,
    )
    .await
    .unwrap()
    .unwrap();
    assert!(matches!(
        ancestry_provider::page(&peer.ctx, &mut None, query(&other, &[])).await.unwrap(),
        Frame::AncestryPage { entries, .. } if entries == vec![entry(&other)]
    ));
    sqlx::query("DELETE FROM automatic_space_pending_receives WHERE memory_id = 'proof-note'")
        .execute(peer.pool())
        .await
        .unwrap();
    assert!(matches!(
        ancestry_provider::page(&peer.ctx, &mut None, first).await.unwrap(),
        Frame::AncestryPage { entries, .. } if entries.len() == 64
    ));
}

#[tokio::test]
async fn explicit_unavailable_ancestors_are_distinguished_from_silent_omission() {
    let peer = Peer::new("alpha").await;
    let headers = chain(2);
    let mut validator = PageValidator::new(resource(), &[need(&headers[0], &headers[1])], &[]);
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut BatchProof::new(),
            vec![AncestorEntry::Unavailable {
                version_id: headers[0].version_id.clone()
            }],
            false,
            false
        )
        .await
        .unwrap());
    let query = query(&headers[0], &[]);
    let Frame::AncestryPage {
        entries,
        continuation: None,
        limited: false,
    } = ancestry_provider::page(&peer.ctx, &mut None, query)
        .await
        .unwrap()
    else {
        panic!("terminal page expected")
    };
    assert_eq!(
        entries,
        vec![AncestorEntry::Unavailable {
            version_id: headers[0].version_id.clone()
        }]
    );
}

#[test]
fn ancestry_request_round_trip_keeps_exact_frontier_and_continuation() {
    let headers = chain(2);
    let mut query = query(&headers[1], &headers[..1]);
    query.continuation = Some("a".repeat(32));
    let frame = Frame::NeedAncestry(query);
    let bytes = serde_json::to_vec(&frame).unwrap();
    assert_eq!(serde_json::from_slice::<Frame>(&bytes).unwrap(), frame);
    assert!(AncestryCursor::start(AncestryRequest {
        resource_id: "m".into(),
        roots: vec![],
        known_ids: vec![],
        continuation: None
    })
    .is_err());
}

#[tokio::test]
async fn an_unavailable_ancestor_below_a_matched_frontier_does_not_force_a_conflict() {
    use crate::aggregate::{MemoryAggregateV1, Package};
    use crate::sync::versions::automatic::{plan, AutomaticDecision, AutomaticWinner};
    use crate::sync::versions::{content_hash, VersionBundle};
    use std::sync::Arc;

    let peer = Peer::new("beta").await;
    peer.add_note("proof-note", "Words", "Original").await;
    let original = peer.aggregate_bytes("proof-note").await.unwrap();
    let mut changed = MemoryAggregateV1::decode(&original).unwrap();
    changed.memory.body = Some("Only person edit".into());
    let changed = changed.encode().unwrap();
    let mut headers = chain(2);
    headers[1].content_hash = Some(content_hash(&original));
    let common = headers[1].clone();
    let mut equivalent = common.clone();
    equivalent.version_id = "0".repeat(32);
    let local = VersionHeader::successor(
        &DeviceId::parse("beta").unwrap(),
        &resource(),
        &[&equivalent],
        Some(content_hash(&original)),
    );
    let remote = VersionHeader::successor(
        &DeviceId::parse("alpha").unwrap(),
        &resource(),
        &[&common],
        Some(content_hash(&changed)),
    );
    let mut stored = ProofOverlay::default();
    let mut used = ProofReads::default();
    for header in [&equivalent, &local] {
        stored
            .headers
            .insert(header.version_id.clone(), header.clone());
        stored
            .payloads
            .insert(header.version_id.clone(), Arc::from(original.clone()));
        used.headers.insert(header.version_id.clone());
        used.payloads.insert(header.version_id.clone());
    }
    let mut conn = peer.pool().acquire().await.unwrap();
    persist_proof(&mut conn, &stored, &used).await.unwrap();
    let mut proof = BatchProof::new();
    let mut validator = PageValidator::new(resource(), &[need(&common, &remote)], &[]);
    assert!(validator
        .accept(
            &mut conn,
            &mut proof,
            vec![
                entry(&common),
                AncestorEntry::Unavailable {
                    version_id: headers[0].version_id.clone()
                }
            ],
            false,
            false
        )
        .await
        .unwrap());
    let incoming = VersionBundle {
        header: remote,
        payload: Some(changed),
    };
    assert!(matches!(
        plan(
            &mut conn,
            &proof.overlay,
            &local,
            &incoming,
            proof.available()
        )
        .await
        .unwrap(),
        AutomaticDecision::Winner(AutomaticWinner::Remote, _)
    ));
    assert!(
        crate::sync::versions::load_header(&mut conn, &headers[0].version_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn ancestry_page_boundary_with_only_a_known_stop_is_terminal_and_accepted() {
    let peer = Peer::new("alpha").await;
    let headers = chain(66);
    store(&peer, &headers[..65]).await;
    let known = vec![headers[0].version_id.clone()];
    let roots = [need(&headers[64], &headers[65])];
    let mut validator = PageValidator::new(resource(), &roots, &known);
    let page = ancestry_provider::page(&peer.ctx, &mut None, query(&headers[64], &headers[..1]))
        .await
        .unwrap();
    let Frame::AncestryPage {
        entries,
        continuation,
        limited,
    } = page
    else {
        panic!("ancestry page expected")
    };
    assert_eq!(entries.len(), 64);
    assert!(!limited);
    assert_eq!(
        continuation, None,
        "a queue containing only a known stop is exhausted"
    );
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut BatchProof::new(),
            entries,
            false,
            false
        )
        .await
        .unwrap());
}

#[tokio::test]
async fn ancestry_page_boundary_with_only_a_seen_diamond_parent_is_terminal_and_accepted() {
    let peer = Peer::new("alpha").await;
    let mut headers = chain(63);
    let short = VersionHeader::successor(
        &DeviceId::parse("beta").unwrap(),
        &resource(),
        &[&headers[0]],
        Some("a".repeat(64)),
    );
    let child = VersionHeader::successor(
        &DeviceId::parse("gamma").unwrap(),
        &resource(),
        &[&short, &headers[62]],
        Some("b".repeat(64)),
    );
    let roots = [need(&short, &child), need(&headers[62], &child)];
    let mut request = query(&short, &[]);
    request.roots.push(headers[62].version_id.clone());
    headers.push(short);
    store(&peer, &headers).await;
    let mut validator = PageValidator::new(resource(), &roots, &[]);
    let page = ancestry_provider::page(&peer.ctx, &mut None, request)
        .await
        .unwrap();
    let Frame::AncestryPage {
        entries,
        continuation,
        limited,
    } = page
    else {
        panic!("ancestry page expected")
    };
    assert_eq!(entries.len(), 64);
    assert!(!limited);
    assert_eq!(
        continuation, None,
        "a queue containing only a sent parent is exhausted"
    );
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut BatchProof::new(),
            entries,
            false,
            false
        )
        .await
        .unwrap());
}

#[tokio::test]
async fn ancestry_page_boundary_keeps_a_live_parent_for_the_next_page() {
    let peer = Peer::new("alpha").await;
    let headers = chain(67);
    store(&peer, &headers[..66]).await;
    let roots = [need(&headers[65], &headers[66])];
    let mut validator = PageValidator::new(resource(), &roots, &[headers[0].version_id.clone()]);
    let mut request = query(&headers[65], &headers[..1]);
    let mut cursor = None;
    let page = ancestry_provider::page(&peer.ctx, &mut cursor, request.clone())
        .await
        .unwrap();
    let Frame::AncestryPage {
        entries,
        continuation: Some(token),
        limited: false,
    } = page
    else {
        panic!("a live parent must keep the cursor")
    };
    assert_eq!(entries.len(), 64);
    let mut proof = BatchProof::new();
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut proof,
            entries,
            true,
            false
        )
        .await
        .unwrap());
    request.continuation = Some(token);
    let page = ancestry_provider::page(&peer.ctx, &mut cursor, request)
        .await
        .unwrap();
    let Frame::AncestryPage {
        entries,
        continuation: None,
        limited: false,
    } = page
    else {
        panic!("the final live parent must exhaust the cursor")
    };
    assert_eq!(entries.len(), 1);
    let AncestorEntry::Header { version } = &entries[0] else {
        panic!("a live parent header is required")
    };
    assert!(version
        .clone()
        .into_header()
        .unwrap()
        .same_version_as(&headers[1]));
    assert!(validator
        .accept(
            &mut peer.pool().acquire().await.unwrap(),
            &mut proof,
            entries,
            false,
            false
        )
        .await
        .unwrap());
    assert!(cursor.is_none());
}
