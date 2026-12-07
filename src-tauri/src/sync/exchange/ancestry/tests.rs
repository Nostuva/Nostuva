use super::*;
use crate::sync::exchange::receive_plain::{decode, Prepared};
use crate::sync::exchange::tests::ancestry::{head, offline_pair};
use crate::sync::exchange::tests::fixture::Peer;
use crate::sync::exchange::{serve, PeerIdentity};
use crate::sync::protocol::FrameIo;
use crate::sync::versions::{commit_dirty, load_bundle};

async fn prepared(peer: &Peer, id: &str) -> Prepared {
    let resource = ResourceRef::new(ResourceKind::Memory, id);
    let mut conn = peer.pool().acquire().await.unwrap();
    let header = local_head(&mut conn, &resource).await.unwrap().unwrap();
    let bundle = load_bundle(&mut conn, &header.version_id)
        .await
        .unwrap()
        .unwrap();
    let decoded = decode(&header, bundle.payload.as_deref()).unwrap();
    Prepared { bundle, decoded }
}

#[tokio::test]
async fn shared_pool_exhaustion_defers_one_resource_while_another_applies_and_acks() {
    let (alpha, beta) = offline_pair(2).await;
    alpha.add_note("unrelated", "Other", "Other content").await;
    commit_dirty(alpha.pool(), &alpha.id).await.unwrap();
    let items = vec![
        prepared(&alpha, "ancestry-note").await,
        prepared(&alpha, "unrelated").await,
    ];
    let previous = head(&beta).await;
    let (client, server) = tokio::io::duplex(256 * 1024);
    let (read, write) = tokio::io::split(client);
    let (server_read, server_write) = tokio::io::split(server);
    let serving_ctx = alpha.ctx.clone();
    let identity = PeerIdentity {
        device: beta.id.clone(),
    };
    let serving = tokio::spawn(async move {
        let mut io = FrameIo::new(server_read, server_write, PROOF_TIMEOUT);
        serve(&serving_ctx, &identity, &mut io).await
    });
    let mut io = FrameIo::new(read, write, PROOF_TIMEOUT);
    io.send(&Frame::Hello(
        crate::sync::exchange::provider::local_hello(&beta.ctx).await,
    ))
    .await
    .unwrap();
    assert!(matches!(io.receive_frame().await.unwrap(), Frame::Hello(_)));
    let peer = PeerIdentity {
        device: alpha.id.clone(),
    };
    let mut pull = Pull {
        ctx: &beta.ctx,
        peer: &peer,
        io: &mut io,
        report: Default::default(),
        chunks_seen: 0,
        peer_dashboard_visibility: true,
        stream_usable: true,
        peer_automatic_spaces: true,
        peer_private_membership: true,
    };
    let mut proof = BatchProof::new();
    proof.bytes = AUXILIARY_BYTES;
    pull.receive_usable(items, &mut proof).await.unwrap();
    assert!(!pull.report.is_complete());
    assert_eq!(pull.report.conflicts, 0);
    assert_eq!(pull.report.acked, 1);
    assert_eq!(pull.report.inserted, 1);
    assert_eq!(
        beta.body("unrelated").await.as_deref(),
        Some("Other content")
    );
    assert_eq!(head(&beta).await.version_id, previous.version_id);
    assert_eq!(beta.open_conflicts().await, 0);
    pull.io.send(&Frame::Bye).await.unwrap();
    drop(pull);
    drop(io);
    serving.await.unwrap().unwrap();
}

#[test]
fn resource_caps_are_distinct_from_exhausting_the_shared_pool() {
    let header = VersionHeader::successor(
        &crate::sync::versions::DeviceId::parse("alpha").unwrap(),
        &ResourceRef::new(ResourceKind::Memory, "m"),
        &[],
        Some("a".repeat(64)),
    );
    let mut resource_limited = BatchProof::new();
    resource_limited
        .resources
        .entry(header.resource.clone())
        .or_default()
        .header_bytes = HEADER_BYTES;
    assert!(!resource_limited.add_header(header.clone()).unwrap());
    assert!(resource_limited.deferred.is_empty());
    let mut pool_limited = BatchProof::new();
    pool_limited.bytes = AUXILIARY_BYTES;
    assert!(!pool_limited.add_header(header.clone()).unwrap());
    assert!(pool_limited.deferred.contains(&header.resource));
    assert!(matches!(
        pool_limited.memory_limit(&header.resource),
        ProofLimit::Pool
    ));
    let mut own = BatchProof::new();
    own.bytes = AUXILIARY_BYTES;
    own.resources
        .entry(header.resource.clone())
        .or_default()
        .auxiliary_bytes = AUXILIARY_BYTES - WORKSPACE_BYTES;
    assert!(!own.add_header(header.clone()).unwrap());
    assert!(matches!(
        own.memory_limit(&header.resource),
        ProofLimit::Resource
    ));
    assert!(own.deferred.is_empty());
    assert!(own.unavailable.contains(&header.resource));
}

#[tokio::test]
async fn backoff_is_bounded_and_specific_to_an_offered_head_and_expiry() {
    let (alpha, _) = offline_pair(0).await;
    let header = head(&alpha).await;
    let bundle = load_bundle(
        &mut alpha.pool().acquire().await.unwrap(),
        &header.version_id,
    )
    .await
    .unwrap()
    .unwrap();
    let mut backoff = ProofBackoff::default();
    assert_eq!(backoff.postpone(&bundle).as_secs(), 30);
    assert!(backoff.remaining(&bundle).is_some());
    let mut other = bundle.clone();
    other.header.version_id = "a".repeat(32);
    assert!(backoff.remaining(&other).is_none());
    for _ in 0..8 {
        assert!(backoff.postpone(&bundle).as_secs() <= 300);
    }
    backoff
        .items
        .values_mut()
        .for_each(|retry| retry.until = Instant::now() - std::time::Duration::from_secs(1));
    assert!(backoff.remaining(&bundle).is_none());
    for index in 0..1100 {
        other.header.version_id = format!("{index:032x}");
        backoff.postpone(&other);
    }
    assert_eq!(backoff.items.len(), HEADER_LIMIT);
}
